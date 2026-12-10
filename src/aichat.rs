//! AI Chat tool window: an agent chat backed by the Claude Code CLI
//! (`claude -p --output-format stream-json`), run in the project folder.
//! Conversations continue with `--resume <session>` and are listed under
//! Chat History.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command as Process, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use eframe::egui::{self, vec2, Color32, Key, Modifiers, RichText, ScrollArea, Stroke};
use serde_json::{json, Value};

use crate::commands::Command;
use crate::{recent, theme, tools};

const MAX_CHATS: usize = 50;
const MODELS: [(&str, &str); 5] = [("", "Default model"), ("opus", "Opus"), ("sonnet", "Sonnet"), ("haiku", "Haiku"), ("fable", "Fable")];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    /// Edits files without asking; other risky tools are refused.
    AcceptEdits,
    /// Reads and plans only.
    Plan,
    /// Claude Code decides what is safe to run.
    Auto,
}

impl Mode {
    fn arg(self) -> &'static str {
        match self {
            Mode::AcceptEdits => "acceptEdits",
            Mode::Plan => "plan",
            Mode::Auto => "auto",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Mode::AcceptEdits => "Agent: edit files",
            Mode::Plan => "Plan: read only",
            Mode::Auto => "Auto",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    User(String),
    Assistant(String),
    Tool { name: String, detail: String, error: Option<String> },
    Info(String),
    Error(String),
}

#[derive(Clone, Debug, PartialEq)]
struct Chat {
    session: String,
    root: PathBuf,
    title: String,
    items: Vec<Item>,
}

enum Msg {
    Event(Value),
    Exit { ok: bool, stderr: String },
}

struct Running {
    child: Arc<Mutex<Child>>,
    rx: Receiver<Msg>,
    started: Instant,
}

pub struct AiChat {
    input: String,
    items: Vec<Item>,
    session: Option<String>,
    mode: Mode,
    model: &'static str,
    running: Option<Running>,
    /// Index of the assistant item receiving streamed text.
    streaming: Option<usize>,
    /// Text arrives as partial deltas, so full assistant messages only add tool calls.
    partial: bool,
    chats: Vec<Chat>,
    loaded: bool,
}

impl Default for AiChat {
    fn default() -> Self {
        Self {
            input: String::new(),
            items: Vec::new(),
            session: None,
            mode: Mode::AcceptEdits,
            model: "",
            running: None,
            streaming: None,
            partial: false,
            chats: Vec::new(),
            loaded: false,
        }
    }
}

fn store() -> Option<PathBuf> {
    recent::config_dir().map(|d| d.join("ai-chats.json"))
}

fn item_json(item: &Item) -> Value {
    match item {
        Item::User(t) => json!({ "kind": "user", "text": t }),
        Item::Assistant(t) => json!({ "kind": "assistant", "text": t }),
        Item::Tool { name, detail, error } => json!({ "kind": "tool", "name": name, "text": detail, "error": error }),
        Item::Info(t) => json!({ "kind": "info", "text": t }),
        Item::Error(t) => json!({ "kind": "error", "text": t }),
    }
}

fn item_from(v: &Value) -> Option<Item> {
    let text = v["text"].as_str().unwrap_or_default().to_owned();
    Some(match v["kind"].as_str()? {
        "user" => Item::User(text),
        "assistant" => Item::Assistant(text),
        "tool" => Item::Tool { name: v["name"].as_str().unwrap_or_default().to_owned(), detail: text, error: v["error"].as_str().map(str::to_owned) },
        "info" => Item::Info(text),
        _ => Item::Error(text),
    })
}

fn load_chats() -> Vec<Chat> {
    let Some(v) = store().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|s| serde_json::from_str::<Value>(&s).ok()) else {
        return Vec::new();
    };
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| {
            Some(Chat {
                session: c["session"].as_str()?.to_owned(),
                root: PathBuf::from(c["root"].as_str()?),
                title: c["title"].as_str().unwrap_or_default().to_owned(),
                items: c["items"].as_array().into_iter().flatten().filter_map(item_from).collect(),
            })
        })
        .collect()
}

fn save_chats(chats: &[Chat]) {
    let Some(path) = store() else {
        return;
    };
    let v: Vec<Value> = chats
        .iter()
        .map(|c| json!({ "session": c.session, "root": c.root.display().to_string(), "title": c.title, "items": c.items.iter().map(item_json).collect::<Vec<_>>() }))
        .collect();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, serde_json::to_string(&v).unwrap_or_default());
}

/// The most telling input of a tool call: file, command, pattern or URL.
fn tool_detail(input: &Value, root: &Path) -> String {
    let s = ["file_path", "path", "command", "pattern", "url", "query", "description", "prompt"].iter().find_map(|k| input[*k].as_str()).unwrap_or_default();
    let s = s.strip_prefix(&format!("{}/", root.display())).unwrap_or(s);
    let first = s.lines().next().unwrap_or_default();
    if first.chars().count() > 90 {
        format!("{}…", first.chars().take(90).collect::<String>())
    } else {
        first.to_owned()
    }
}

impl AiChat {
    fn ensure_loaded(&mut self) {
        if !self.loaded {
            self.loaded = true;
            self.chats = load_chats();
        }
    }

    fn new_chat(&mut self) {
        self.stop();
        self.items.clear();
        self.session = None;
        self.streaming = None;
    }

    fn stop(&mut self) {
        if let Some(run) = self.running.take() {
            if let Ok(mut child) = run.child.lock() {
                let _ = child.kill();
            }
            self.items.push(Item::Info("Stopped".to_owned()));
        }
    }

    fn send(&mut self, root: &Path, ctx: &egui::Context) {
        let prompt = self.input.trim().to_owned();
        if prompt.is_empty() || self.running.is_some() {
            return;
        }
        self.input.clear();
        self.items.push(Item::User(prompt.clone()));
        self.streaming = None;
        let mut cmd = Process::new(tools::resolve("claude"));
        cmd.current_dir(root)
            .args(["-p", "--output-format", "stream-json", "--verbose", "--include-partial-messages", "--permission-mode", self.mode.arg()])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(session) = &self.session {
            cmd.args(["--resume", session]);
        }
        if !self.model.is_empty() {
            cmd.args(["--model", self.model]);
        }
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                self.items.push(Item::Error(format!("Cannot start Claude Code (claude): {e}. Install it from https://claude.com/claude-code")));
                return;
            }
        };
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(prompt.as_bytes());
        }
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let child = Arc::new(Mutex::new(child));
        let (tx, rx) = mpsc::channel();
        let (waiter, ctx) = (child.clone(), ctx.clone());
        std::thread::spawn(move || {
            if let Some(out) = stdout {
                for line in BufReader::new(out).lines().map_while(Result::ok) {
                    if let Ok(v) = serde_json::from_str::<Value>(&line) {
                        let _ = tx.send(Msg::Event(v));
                        ctx.request_repaint();
                    }
                }
            }
            let mut err = String::new();
            if let Some(mut e) = stderr {
                let _ = e.read_to_string(&mut err);
            }
            let ok = waiter.lock().ok().and_then(|mut c| c.wait().ok()).is_some_and(|s| s.success());
            let _ = tx.send(Msg::Exit { ok, stderr: err });
            ctx.request_repaint();
        });
        self.running = Some(Running { child, rx, started: Instant::now() });
    }

    fn handle(&mut self, v: &Value, root: &Path) {
        match v["type"].as_str().unwrap_or_default() {
            "system" if v["subtype"] == "init" => {
                if let Some(id) = v["session_id"].as_str() {
                    self.session = Some(id.to_owned());
                }
            }
            "stream_event" => {
                let e = &v["event"];
                match e["type"].as_str().unwrap_or_default() {
                    "content_block_start" if e["content_block"]["type"] == "text" => {
                        self.items.push(Item::Assistant(String::new()));
                        self.streaming = Some(self.items.len() - 1);
                    }
                    "content_block_delta" if e["delta"]["type"] == "text_delta" => {
                        self.partial = true;
                        let text = e["delta"]["text"].as_str().unwrap_or_default();
                        match self.streaming.and_then(|i| self.items.get_mut(i)) {
                            Some(Item::Assistant(t)) => t.push_str(text),
                            _ => {
                                self.items.push(Item::Assistant(text.to_owned()));
                                self.streaming = Some(self.items.len() - 1);
                            }
                        }
                    }
                    "content_block_stop" | "message_stop" => self.streaming = None,
                    _ => {}
                }
            }
            "assistant" => {
                for block in v["message"]["content"].as_array().into_iter().flatten() {
                    match block["type"].as_str().unwrap_or_default() {
                        "text" if !self.partial => self.items.push(Item::Assistant(block["text"].as_str().unwrap_or_default().to_owned())),
                        "tool_use" => self.items.push(Item::Tool {
                            name: block["name"].as_str().unwrap_or_default().to_owned(),
                            detail: tool_detail(&block["input"], root),
                            error: None,
                        }),
                        _ => {}
                    }
                }
            }
            "user" => {
                for block in v["message"]["content"].as_array().into_iter().flatten() {
                    if block["type"] == "tool_result" && block["is_error"] == true {
                        let text = match &block["content"] {
                            Value::String(s) => s.clone(),
                            other => other[0]["text"].as_str().unwrap_or_default().to_owned(),
                        };
                        if let Some(Item::Tool { error, .. }) = self.items.iter_mut().rev().find(|i| matches!(i, Item::Tool { .. })) {
                            *error = Some(text.lines().next().unwrap_or_default().to_owned());
                        }
                    }
                }
            }
            "result" => {
                if let Some(id) = v["session_id"].as_str() {
                    self.session = Some(id.to_owned());
                }
                if v["is_error"] == true || v["subtype"] != "success" {
                    let msg = v["result"].as_str().or(v["subtype"].as_str()).unwrap_or("Failed");
                    self.items.push(Item::Error(msg.to_owned()));
                } else {
                    let secs = v["duration_ms"].as_f64().unwrap_or(0.0) / 1000.0;
                    let cost = v["total_cost_usd"].as_f64().map(|c| format!(" · ${c:.3}")).unwrap_or_default();
                    self.items.push(Item::Info(format!("Done in {secs:.1}s{cost}")));
                }
            }
            _ => {}
        }
    }

    fn poll(&mut self, root: &Path) {
        let Some(run) = &self.running else {
            return;
        };
        let msgs: Vec<Msg> = run.rx.try_iter().collect();
        for msg in msgs {
            match msg {
                Msg::Event(v) => self.handle(&v, root),
                Msg::Exit { ok, stderr } => {
                    self.running = None;
                    self.streaming = None;
                    let finished = self.items.last().is_some_and(|i| matches!(i, Item::Info(_) | Item::Error(_)));
                    if !ok && !finished {
                        let err = stderr.trim();
                        self.items.push(Item::Error(if err.is_empty() { "Claude Code exited with an error".to_owned() } else { err.to_owned() }));
                    }
                    self.remember(root);
                }
            }
        }
    }

    /// Saves the current conversation in Chat History.
    fn remember(&mut self, root: &Path) {
        let Some(session) = self.session.clone() else {
            return;
        };
        let title = self
            .items
            .iter()
            .find_map(|i| if let Item::User(t) = i { Some(t.lines().next().unwrap_or_default().to_owned()) } else { None })
            .unwrap_or_default();
        self.chats.retain(|c| c.session != session);
        self.chats.insert(0, Chat { session, root: root.to_owned(), title, items: self.items.clone() });
        self.chats.truncate(MAX_CHATS);
        save_chats(&self.chats);
    }

    /// Draws the chat. `root` is the project folder (None on the Welcome screen).
    /// Returns a command for the app (Open/New Project from the Welcome screen).
    pub fn ui(&mut self, ui: &mut egui::Ui, root: Option<&Path>, current_file: Option<&Path>) -> Option<Command> {
        self.ensure_loaded();
        if let Some(root) = root {
            self.poll(root);
        }
        let mut command = None;

        // Header: Chat History ▾ and + New Chat.
        ui.horizontal(|ui| {
            let mut pick = None;
            ui.menu_button(RichText::new("Chat History ⏷").color(theme::p().text), |ui| {
                ui.set_min_width(320.0);
                let chats: Vec<&Chat> = self.chats.iter().filter(|c| Some(c.root.as_path()) == root).collect();
                if chats.is_empty() {
                    ui.label(RichText::new("No chats in this project yet").color(theme::p().text_muted));
                }
                for c in chats {
                    let title: String = c.title.chars().take(60).collect();
                    if ui.button(if title.is_empty() { "(untitled)".to_owned() } else { title }).clicked() {
                        pick = Some(c.clone());
                        ui.close_menu();
                    }
                }
            });
            if let Some(c) = pick {
                self.stop();
                self.items = c.items;
                self.session = Some(c.session);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("+ New Chat").clicked() {
                    self.new_chat();
                }
            });
        });
        ui.separator();

        let footer = 150.0;
        let body = (ui.available_height() - footer).max(60.0);
        ScrollArea::vertical().id_salt("ai-chat").max_height(body).auto_shrink(false).stick_to_bottom(true).show(ui, |ui| {
            if self.items.is_empty() {
                ui.add_space(body * 0.35);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("Ask Claude about this project").size(15.0).color(theme::p().text));
                    ui.label(RichText::new("It can read, explain and edit your code.").color(theme::p().text_muted));
                });
            }
            for item in &self.items {
                item_ui(ui, item);
            }
            if let Some(run) = &self.running {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(format!("Working… {}s", run.started.elapsed().as_secs())).color(theme::p().text_muted));
                });
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
            }
        });

        let Some(root) = root else {
            // As in GoLand, agents need a project.
            egui::Frame::new().fill(theme::p().selection.gamma_multiply(0.5)).corner_radius(8).inner_margin(10).show(ui, |ui| {
                ui.label(RichText::new("To start working with agents, create a new project or open an existing one.").color(theme::p().text));
                ui.horizontal(|ui| {
                    if ui.link("Open project…").clicked() {
                        command = Some(Command::OpenFolder);
                    }
                    ui.add_space(12.0);
                    if ui.link("Create new…").clicked() {
                        command = Some(Command::NewProject);
                    }
                });
            });
            return command;
        };

        // Prompt box.
        let busy = self.running.is_some();
        let mut send = false;
        egui::Frame::new().stroke(Stroke::new(1.0_f32, theme::p().accent)).corner_radius(8).inner_margin(8).show(ui, |ui| {
            let id = ui.id().with("ai-input");
            // Enter sends; ⇧Enter adds a line.
            if ui.memory(|m| m.has_focus(id)) && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
                send = true;
            }
            ui.add(
                egui::TextEdit::multiline(&mut self.input)
                    .id(id)
                    .hint_text("Type your task, use @ to add files")
                    .desired_rows(3)
                    .desired_width(f32::INFINITY)
                    .frame(false),
            );
            ui.horizontal(|ui| {
                let add = ui.add_enabled(current_file.is_some(), egui::Button::new("+").min_size(vec2(24.0, 24.0)));
                if add.on_hover_text("Mention the current file").clicked() {
                    if let Some(file) = current_file {
                        let rel = file.strip_prefix(root).unwrap_or(file);
                        if !self.input.is_empty() && !self.input.ends_with(' ') {
                            self.input.push(' ');
                        }
                        self.input.push_str(&format!("@{} ", rel.display()));
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if busy {
                        if ui.button(RichText::new("Stop").color(theme::p().red)).clicked() {
                            self.stop();
                        }
                    } else {
                        let ok = !self.input.trim().is_empty();
                        send |= ui.add_enabled(ok, egui::Button::new(RichText::new("Send").color(Color32::WHITE)).fill(theme::p().accent)).clicked();
                    }
                });
            });
        });
        if send && !busy {
            self.send(root, ui.ctx());
        }
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("ai-model")
                .selected_text(format!("✳ Claude Agent · {}", MODELS.iter().find(|m| m.0 == self.model).map_or("", |m| m.1)))
                .show_ui(ui, |ui| {
                    for (id, name) in MODELS {
                        ui.selectable_value(&mut self.model, id, name);
                    }
                });
            egui::ComboBox::from_id_salt("ai-mode").selected_text(self.mode.title()).show_ui(ui, |ui| {
                for mode in [Mode::AcceptEdits, Mode::Plan, Mode::Auto] {
                    ui.selectable_value(&mut self.mode, mode, mode.title());
                }
            });
        });
        command
    }
}

fn item_ui(ui: &mut egui::Ui, item: &Item) {
    let c = theme::p();
    match item {
        Item::User(text) => {
            ui.add_space(6.0);
            egui::Frame::new().fill(c.selection.gamma_multiply(0.6)).corner_radius(8).inner_margin(8).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(egui::Label::new(RichText::new(text).color(c.text)).wrap().selectable(true));
            });
        }
        Item::Assistant(text) => {
            ui.add_space(4.0);
            markdown(ui, text);
        }
        Item::Tool { name, detail, error } => {
            ui.horizontal_wrapped(|ui| {
                let color = if error.is_some() { c.red } else { c.green };
                ui.label(RichText::new("●").color(color).size(10.0));
                ui.label(RichText::new(name).family(theme::semibold()).color(c.text));
                ui.label(RichText::new(detail).monospace().size(12.0).color(c.text_muted));
            });
            if let Some(e) = error {
                ui.label(RichText::new(format!("   {e}")).small().color(c.red));
            }
        }
        Item::Info(text) => {
            ui.label(RichText::new(text).small().color(c.text_muted));
        }
        Item::Error(text) => {
            ui.add(egui::Label::new(RichText::new(text).color(c.red)).wrap().selectable(true));
        }
    }
}

/// Plain text with ``` fenced code blocks shown as code.
fn markdown(ui: &mut egui::Ui, text: &str) {
    for (i, part) in text.split("```").enumerate() {
        if i % 2 == 1 {
            // Drop the language tag on the fence line.
            let code = part.split_once('\n').map_or(part, |(_, rest)| rest).trim_end();
            egui::Frame::new().fill(theme::overlay(14)).corner_radius(6).inner_margin(8).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(egui::Label::new(RichText::new(code).monospace().size(12.0)).wrap().selectable(true));
            });
        } else if !part.trim().is_empty() {
            ui.add(egui::Label::new(RichText::new(part.trim()).color(theme::p().text)).wrap().selectable(true));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_stream_json_events() {
        let root = Path::new("/proj");
        let mut chat = AiChat::default();
        let events = [
            json!({"type":"system","subtype":"init","session_id":"s1"}),
            json!({"type":"stream_event","event":{"type":"content_block_start","content_block":{"type":"text"}}}),
            json!({"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"Hel"}}}),
            json!({"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"lo"}}}),
            json!({"type":"stream_event","event":{"type":"content_block_stop"}}),
            json!({"type":"assistant","message":{"content":[{"type":"text","text":"Hello"},
                {"type":"tool_use","name":"Read","input":{"file_path":"/proj/main.go"}}]}}),
            json!({"type":"user","message":{"content":[{"type":"tool_result","is_error":true,"content":"denied\nmore"}]}}),
            json!({"type":"result","subtype":"success","is_error":false,"duration_ms":1500,"total_cost_usd":0.0123,"session_id":"s1"}),
        ];
        for e in &events {
            chat.handle(e, root);
        }
        assert_eq!(chat.session.as_deref(), Some("s1"));
        assert_eq!(
            chat.items,
            [
                Item::Assistant("Hello".into()),
                Item::Tool { name: "Read".into(), detail: "main.go".into(), error: Some("denied".into()) },
                Item::Info("Done in 1.5s · $0.012".into()),
            ]
        );
    }

    #[test]
    fn items_round_trip_through_json() {
        let items = [
            Item::User("u".into()),
            Item::Assistant("a".into()),
            Item::Tool { name: "Bash".into(), detail: "ls".into(), error: None },
            Item::Info("i".into()),
            Item::Error("e".into()),
        ];
        for item in items {
            assert_eq!(item_from(&item_json(&item)), Some(item));
        }
    }
}
