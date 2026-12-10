//! HTTP Client: compose a request, send it with curl, and inspect the response.

use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Instant;

use eframe::egui::{self, RichText, ScrollArea};

use crate::theme;

const METHODS: [&str; 7] = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];

#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub method: String,
    pub url: String,
    /// One `Name: value` per line.
    pub headers: String,
    pub body: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Response {
    pub status: String,
    pub headers: Vec<String>,
    pub body: String,
    pub millis: u128,
}

pub struct HttpClient {
    request: Request,
    response: Option<Result<Response, String>>,
    history: Vec<Request>,
    show_headers: bool,
    tx: Sender<Result<Response, String>>,
    rx: Receiver<Result<Response, String>>,
    busy: bool,
}

impl Default for HttpClient {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            request: Request {
                method: "GET".to_owned(),
                url: "https://httpbin.org/get".to_owned(),
                headers: "Accept: application/json".to_owned(),
                body: String::new(),
            },
            response: None,
            history: Vec::new(),
            show_headers: false,
            tx,
            rx,
            busy: false,
        }
    }
}

/// curl arguments for `req`; the body goes to stdin.
fn curl_args(req: &Request) -> Vec<String> {
    let mut args: Vec<String> = vec!["-sS".into(), "-i".into(), "-L".into(), "--max-time".into(), "60".into()];
    if req.method == "HEAD" {
        args.push("-I".into());
    } else {
        args.extend(["-X".into(), req.method.clone()]);
    }
    for line in req.headers.lines().map(str::trim).filter(|l| l.contains(':')) {
        args.extend(["-H".into(), line.to_owned()]);
    }
    if !req.body.is_empty() {
        args.extend(["--data-binary".into(), "@-".into()]);
    }
    args.push(req.url.trim().to_owned());
    args
}

/// Splits curl's `-i` output into status, headers and body, skipping
/// intermediate responses (100 Continue, redirects).
fn parse_response(raw: &str) -> Response {
    let mut rest = raw;
    loop {
        let Some(end) = rest.find("\r\n\r\n").map(|i| (i, 4)).or_else(|| rest.find("\n\n").map(|i| (i, 2))) else {
            return Response { body: rest.to_owned(), ..Response::default() };
        };
        let (head, body) = (&rest[..end.0], &rest[end.0 + end.1..]);
        if body.starts_with("HTTP/") {
            rest = body;
            continue;
        }
        let mut lines = head.lines();
        let status = lines.next().unwrap_or_default().trim().to_owned();
        let headers = lines.map(|l| l.trim().to_owned()).filter(|l| !l.is_empty()).collect();
        return Response { status, headers, body: pretty(body), millis: 0 };
    }
}

/// Pretty-prints JSON bodies; returns anything else unchanged.
fn pretty(body: &str) -> String {
    serde_json::from_str::<serde_json::Value>(body).ok().and_then(|v| serde_json::to_string_pretty(&v).ok()).unwrap_or_else(|| body.to_owned())
}

fn send(req: Request) -> Result<Response, String> {
    let start = Instant::now();
    let mut child =
        Command::new("curl").args(curl_args(&req)).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
    if let Some(mut stdin) = child.stdin.take() {
        use std::io::Write;
        let _ = stdin.write_all(req.body.as_bytes());
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
    }
    let mut response = parse_response(&String::from_utf8_lossy(&out.stdout));
    response.millis = start.elapsed().as_millis();
    Ok(response)
}

impl HttpClient {
    fn send(&mut self, ctx: &egui::Context) {
        if self.request.url.trim().is_empty() || self.busy {
            return;
        }
        self.busy = true;
        self.history.retain(|r| *r != self.request);
        self.history.insert(0, self.request.clone());
        self.history.truncate(20);
        let (tx, ctx, req) = (self.tx.clone(), ctx.clone(), self.request.clone());
        thread::spawn(move || {
            let _ = tx.send(send(req));
            ctx.request_repaint();
        });
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if let Ok(result) = self.rx.try_recv() {
            self.busy = false;
            self.response = Some(result);
        }
        let mut send = false;
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("http-method").selected_text(&self.request.method).width(84.0).show_ui(ui, |ui| {
                for m in METHODS {
                    ui.selectable_value(&mut self.request.method, m.to_owned(), m);
                }
            });
            let url = ui.add(
                egui::TextEdit::singleline(&mut self.request.url)
                    .hint_text("https://example.com/api")
                    .desired_width(ui.available_width() - 90.0)
                    .font(egui::TextStyle::Monospace),
            );
            send |= url.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let label = if self.busy { "Sending…" } else { "Send" };
            send |= ui.add_enabled(!self.busy, egui::Button::new(RichText::new(label).color(egui::Color32::WHITE)).fill(theme::p().accent)).clicked();
            if !self.history.is_empty() {
                let mut pick = None;
                ui.menu_button("⏷", |ui| {
                    for (i, r) in self.history.iter().enumerate() {
                        if ui.button(format!("{} {}", r.method, r.url)).clicked() {
                            pick = Some(i);
                            ui.close_menu();
                        }
                    }
                });
                if let Some(i) = pick {
                    self.request = self.history[i].clone();
                }
            }
        });
        if send {
            self.send(&ctx);
        }
        ui.label(RichText::new("Headers").small().color(theme::p().text_muted));
        ui.add(egui::TextEdit::multiline(&mut self.request.headers).desired_rows(2).desired_width(f32::INFINITY).font(egui::TextStyle::Monospace));
        if !matches!(self.request.method.as_str(), "GET" | "HEAD") {
            ui.label(RichText::new("Body").small().color(theme::p().text_muted));
            ui.add(egui::TextEdit::multiline(&mut self.request.body).desired_rows(4).desired_width(f32::INFINITY).font(egui::TextStyle::Monospace));
        }
        ui.separator();
        match &self.response {
            None => {
                ui.label(RichText::new("Press Send (or Enter in the URL) to run the request.").color(theme::p().text_muted));
            }
            Some(Err(e)) => {
                ui.colored_label(theme::p().red, e);
            }
            Some(Ok(r)) => {
                ui.horizontal(|ui| {
                    let code: u32 = r.status.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
                    let color = match code {
                        200..=299 => theme::p().green,
                        300..=399 => theme::p().yellow,
                        _ => theme::p().red,
                    };
                    ui.label(RichText::new(&r.status).color(color).family(theme::semibold()));
                    ui.label(RichText::new(format!("{} ms · {} bytes", r.millis, r.body.len())).color(theme::p().text_muted));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.selectable_value(&mut self.show_headers, true, "Headers");
                        ui.selectable_value(&mut self.show_headers, false, "Body");
                    });
                });
                let text = if self.show_headers { r.headers.join("\n") } else { r.body.clone() };
                ScrollArea::both().id_salt("http-response").auto_shrink(false).show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(text).monospace().size(12.0)).extend().selectable(true));
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_curl_args() {
        let req = Request { method: "POST".into(), url: " https://x/api ".into(), headers: "A: 1\nnot a header\nB: 2".into(), body: "{}".into() };
        assert_eq!(curl_args(&req), ["-sS", "-i", "-L", "--max-time", "60", "-X", "POST", "-H", "A: 1", "-H", "B: 2", "--data-binary", "@-", "https://x/api"]);
    }

    #[test]
    fn parses_final_response_and_pretty_prints_json() {
        let raw = "HTTP/1.1 301 Moved\r\nLocation: /b\r\n\r\nHTTP/2 200 \r\ncontent-type: application/json\r\n\r\n{\"a\":1}";
        let r = parse_response(raw);
        assert_eq!(r.status, "HTTP/2 200");
        assert_eq!(r.headers, ["content-type: application/json"]);
        assert_eq!(r.body, "{\n  \"a\": 1\n}");
    }
}
