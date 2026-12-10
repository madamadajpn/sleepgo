//! Kubernetes panel: contexts, and pods/deployments/services with logs,
//! describe, restart and delete, through `kubectl`.

use std::process::Command;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use eframe::egui::{self, RichText, ScrollArea};
use serde_json::Value;

use crate::{theme, tools};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Pods,
    Deployments,
    Services,
}

impl Kind {
    fn arg(self) -> &'static str {
        match self {
            Kind::Pods => "pods",
            Kind::Deployments => "deployments",
            Kind::Services => "services",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Kind::Pods => "Pods",
            Kind::Deployments => "Deployments",
            Kind::Services => "Services",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Resource {
    pub name: String,
    pub namespace: String,
    /// Phase / ready replicas / service type.
    pub status: String,
    /// Restarts / image / cluster IP and ports.
    pub detail: String,
}

enum Msg {
    Contexts(Vec<String>, String, String),
    Resources(Result<Vec<Resource>, String>),
    Output(String),
    /// A command finished; reload the list if it changed something.
    Finished {
        refresh: bool,
    },
}

pub struct Kube {
    contexts: Vec<String>,
    current: String,
    namespace: String,
    all_namespaces: bool,
    kind: Kind,
    resources: Vec<Resource>,
    output: String,
    error: Option<String>,
    confirm_delete: Option<Resource>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    busy: usize,
    loaded: bool,
}

impl Default for Kube {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            contexts: Vec::new(),
            current: String::new(),
            namespace: "default".to_owned(),
            all_namespaces: false,
            kind: Kind::Pods,
            resources: Vec::new(),
            output: String::new(),
            error: None,
            confirm_delete: None,
            tx,
            rx,
            busy: 0,
            loaded: false,
        }
    }
}

fn kubectl(args: &[&str]) -> (bool, String, String) {
    let mut cmd = Command::new(tools::resolve("kubectl"));
    cmd.arg("--request-timeout=10s").args(args);
    tools::run_capture(&mut cmd)
}

impl Kube {
    fn load_contexts(&mut self, ctx: &egui::Context) {
        self.loaded = true;
        self.busy += 1;
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        thread::spawn(move || {
            let (_, names, _) = kubectl(&["config", "get-contexts", "-o", "name"]);
            let (_, current, _) = kubectl(&["config", "current-context"]);
            let (_, ns, _) = kubectl(&["config", "view", "--minify", "-o", "jsonpath={..namespace}"]);
            let names = names.lines().map(str::to_owned).filter(|l| !l.is_empty()).collect();
            let _ = tx.send(Msg::Contexts(names, current.trim().to_owned(), ns.trim().to_owned()));
            ctx.request_repaint();
        });
    }

    fn refresh(&mut self, ctx: &egui::Context) {
        self.busy += 1;
        let (tx, ctx, kind) = (self.tx.clone(), ctx.clone(), self.kind);
        let scope = if self.all_namespaces { vec!["-A".to_owned()] } else { vec!["-n".to_owned(), self.namespace.clone()] };
        thread::spawn(move || {
            let mut args = vec!["get", kind.arg(), "-o", "json"];
            args.extend(scope.iter().map(String::as_str));
            let (ok, out, err) = kubectl(&args);
            let result = if ok { Ok(parse(kind, &out)) } else { Err(err.trim().to_owned()) };
            let _ = tx.send(Msg::Resources(result));
            ctx.request_repaint();
        });
    }

    /// Runs kubectl in the background and shows its output; `refresh` reloads the list afterwards.
    fn run(&mut self, args: Vec<String>, refresh: bool, ctx: &egui::Context) {
        self.busy += 1;
        self.output = format!("$ kubectl {}\n", args.join(" "));
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        thread::spawn(move || {
            let refs: Vec<&str> = args.iter().map(String::as_str).collect();
            let (_, out, err) = kubectl(&refs);
            let _ = tx.send(Msg::Output(out + &err));
            let _ = tx.send(Msg::Finished { refresh });
            ctx.request_repaint();
        });
    }

    fn poll(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Contexts(names, current, ns) => {
                    self.busy = self.busy.saturating_sub(1);
                    self.contexts = names;
                    self.current = current;
                    if !ns.is_empty() {
                        self.namespace = ns;
                    }
                    if !self.contexts.is_empty() {
                        self.refresh(ctx);
                    }
                }
                Msg::Resources(result) => {
                    self.busy = self.busy.saturating_sub(1);
                    match result {
                        Ok(r) => {
                            self.resources = r;
                            self.error = None;
                        }
                        Err(e) => self.error = Some(e),
                    }
                }
                Msg::Output(text) => self.output.push_str(&text),
                Msg::Finished { refresh } => {
                    self.busy = self.busy.saturating_sub(1);
                    if refresh {
                        self.refresh(ctx);
                    }
                }
            }
        }
    }

    fn scope(&self, r: &Resource) -> Vec<String> {
        vec!["-n".to_owned(), r.namespace.clone()]
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if !self.loaded {
            self.load_contexts(&ctx);
        }
        self.poll(&ctx);
        if self.contexts.is_empty() && self.busy == 0 {
            ui.add_space(8.0);
            ui.label(RichText::new("No Kubernetes contexts found.").color(theme::p().text_muted));
            ui.label(RichText::new("Install kubectl and configure ~/.kube/config, then refresh.").small().color(theme::p().text_muted));
            if ui.button("Refresh").clicked() {
                self.load_contexts(&ctx);
            }
            return;
        }

        let mut reload = false;
        ui.horizontal_wrapped(|ui| {
            let mut chosen = None;
            egui::ComboBox::from_id_salt("kube-context").selected_text(&self.current).width(200.0).show_ui(ui, |ui| {
                for c in &self.contexts {
                    if ui.selectable_label(*c == self.current, c).clicked() && *c != self.current {
                        chosen = Some(c.clone());
                    }
                }
            });
            if let Some(c) = chosen {
                self.current = c.clone();
                self.run(vec!["config".into(), "use-context".into(), c], true, &ctx);
            }
            for kind in [Kind::Pods, Kind::Deployments, Kind::Services] {
                if ui.selectable_label(self.kind == kind, kind.title()).clicked() && self.kind != kind {
                    self.kind = kind;
                    self.resources.clear();
                    reload = true;
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label("Namespace:");
            let r = ui.add_enabled(!self.all_namespaces, egui::TextEdit::singleline(&mut self.namespace).desired_width(140.0));
            reload |= r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            reload |= ui.checkbox(&mut self.all_namespaces, "All").changed();
            reload |= ui.button("Refresh").clicked();
            if self.busy > 0 {
                ui.spinner();
            }
        });
        if reload {
            self.refresh(&ctx);
        }
        if let Some(e) = &self.error {
            ui.colored_label(theme::p().red, e);
        }
        ui.separator();

        let mut action: Option<(Vec<String>, bool)> = None;
        let mut delete = None;
        let list_height = (ui.available_height() * 0.55).max(80.0);
        ScrollArea::both().id_salt("kube-list").max_height(list_height).auto_shrink([false, true]).show(ui, |ui| {
            if self.resources.is_empty() && self.error.is_none() && self.busy == 0 {
                ui.label(RichText::new(format!("No {} found.", self.kind.arg())).color(theme::p().text_muted));
            }
            egui::Grid::new("kube-grid").striped(true).num_columns(5).spacing([14.0, 4.0]).show(ui, |ui| {
                for r in &self.resources {
                    ui.label(RichText::new(&r.name).color(theme::p().text));
                    ui.label(RichText::new(&r.namespace).color(theme::p().text_muted));
                    let color = match r.status.as_str() {
                        "Running" | "Succeeded" => theme::p().green,
                        "Pending" => theme::p().yellow,
                        "Failed" | "Unknown" => theme::p().red,
                        _ => theme::p().text,
                    };
                    ui.label(RichText::new(&r.status).color(color));
                    ui.label(RichText::new(&r.detail).color(theme::p().text_muted));
                    ui.horizontal(|ui| {
                        let target = format!("{}/{}", self.kind.arg(), r.name);
                        if self.kind == Kind::Pods && ui.small_button("Logs").clicked() {
                            let mut args = vec!["logs".into(), "--tail=300".into(), r.name.clone()];
                            args.extend(self.scope(r));
                            action = Some((args, false));
                        }
                        if ui.small_button("Describe").clicked() {
                            let mut args = vec!["describe".into(), target.clone()];
                            args.extend(self.scope(r));
                            action = Some((args, false));
                        }
                        if self.kind == Kind::Deployments && ui.small_button("Restart").clicked() {
                            let mut args = vec!["rollout".into(), "restart".into(), target.clone()];
                            args.extend(self.scope(r));
                            action = Some((args, true));
                        }
                        if ui.small_button("Delete").clicked() {
                            delete = Some(r.clone());
                        }
                    });
                    ui.end_row();
                }
            });
        });
        if delete.is_some() {
            self.confirm_delete = delete;
        }
        if let Some(r) = self.confirm_delete.clone() {
            ui.horizontal(|ui| {
                ui.colored_label(theme::p().red, format!("Delete {} {} in {}?", self.kind.arg(), r.name, r.namespace));
                if ui.button("Delete").clicked() {
                    let mut args = vec!["delete".into(), format!("{}/{}", self.kind.arg(), r.name)];
                    args.extend(self.scope(&r));
                    action = Some((args, true));
                    self.confirm_delete = None;
                }
                if ui.button("Cancel").clicked() {
                    self.confirm_delete = None;
                }
            });
        }
        if let Some((args, refresh)) = action {
            self.run(args, refresh, &ctx);
        }
        ui.separator();
        ScrollArea::both().id_salt("kube-output").auto_shrink(false).stick_to_bottom(true).show(ui, |ui| {
            ui.add(egui::Label::new(RichText::new(&self.output).monospace().size(12.0)).extend());
        });
    }
}

fn parse(kind: Kind, json: &str) -> Vec<Resource> {
    let Ok(v) = serde_json::from_str::<Value>(json) else {
        return Vec::new();
    };
    let s = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    v["items"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|item| {
            let meta = &item["metadata"];
            let (status, detail) = match kind {
                Kind::Pods => {
                    let statuses = item["status"]["containerStatuses"].as_array().cloned().unwrap_or_default();
                    let ready = statuses.iter().filter(|c| c["ready"].as_bool() == Some(true)).count();
                    let restarts: u64 = statuses.iter().filter_map(|c| c["restartCount"].as_u64()).sum();
                    // A waiting container's reason (CrashLoopBackOff, …) says more than the phase.
                    let waiting = statuses.iter().find_map(|c| c["state"]["waiting"]["reason"].as_str()).map(str::to_owned);
                    let status = waiting.unwrap_or_else(|| s(&item["status"]["phase"]));
                    (status, format!("{ready}/{} ready · {restarts} restarts", statuses.len()))
                }
                Kind::Deployments => {
                    let want = item["spec"]["replicas"].as_u64().unwrap_or(0);
                    let ready = item["status"]["readyReplicas"].as_u64().unwrap_or(0);
                    let image = item["spec"]["template"]["spec"]["containers"][0]["image"].as_str().unwrap_or_default();
                    (format!("{ready}/{want}"), image.to_owned())
                }
                Kind::Services => {
                    let ports: Vec<String> = item["spec"]["ports"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|p| format!("{}/{}", p["port"].as_u64().unwrap_or(0), p["protocol"].as_str().unwrap_or("TCP")))
                        .collect();
                    (s(&item["spec"]["type"]), format!("{}  {}", s(&item["spec"]["clusterIP"]), ports.join(",")))
                }
            };
            Resource { name: s(&meta["name"]), namespace: s(&meta["namespace"]), status, detail }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pods_deployments_and_services() {
        let pods = r#"{"items":[{"metadata":{"name":"api-1","namespace":"prod"},"status":{"phase":"Running",
            "containerStatuses":[{"ready":true,"restartCount":2,"state":{"running":{}}},
                                 {"ready":false,"restartCount":1,"state":{"waiting":{"reason":"CrashLoopBackOff"}}}]}}]}"#;
        let p = parse(Kind::Pods, pods);
        assert_eq!(p[0].name, "api-1");
        assert_eq!(p[0].namespace, "prod");
        assert_eq!(p[0].status, "CrashLoopBackOff");
        assert_eq!(p[0].detail, "1/2 ready · 3 restarts");

        let deps = r#"{"items":[{"metadata":{"name":"api","namespace":"prod"},"spec":{"replicas":3,
            "template":{"spec":{"containers":[{"image":"api:1.2"}]}}},"status":{"readyReplicas":2}}]}"#;
        let d = parse(Kind::Deployments, deps);
        assert_eq!((d[0].status.as_str(), d[0].detail.as_str()), ("2/3", "api:1.2"));

        let svcs = r#"{"items":[{"metadata":{"name":"api","namespace":"prod"},"spec":{"type":"ClusterIP",
            "clusterIP":"10.0.0.1","ports":[{"port":80,"protocol":"TCP"}]}}]}"#;
        let s = parse(Kind::Services, svcs);
        assert_eq!((s[0].status.as_str(), s[0].detail.as_str()), ("ClusterIP", "10.0.0.1  80/TCP"));
        assert!(parse(Kind::Pods, "not json").is_empty());
    }
}
