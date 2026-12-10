//! Docker panel: containers with start/stop/restart/logs, image build and compose.

use std::path::Path;
use std::process::Command;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use eframe::egui::{self, Color32, RichText, ScrollArea};
use serde_json::Value;

use crate::tools;

#[derive(Clone, Debug, PartialEq)]
pub struct Container {
    pub id: String,
    pub name: String,
    pub image: String,
    pub status: String,
    pub state: String,
    pub ports: String,
}

enum Msg {
    Containers(Result<Vec<Container>, String>),
    Log(String),
    Done,
}

pub struct Docker {
    pub containers: Vec<Container>,
    pub log: Vec<String>,
    error: Option<String>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    busy: usize,
    loaded: bool,
}

impl Default for Docker {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self { containers: Vec::new(), log: Vec::new(), error: None, tx, rx, busy: 0, loaded: false }
    }
}

const COMPOSE_FILES: &[&str] = &["compose.yaml", "compose.yml", "docker-compose.yml", "docker-compose.yaml"];

impl Docker {
    fn refresh(&mut self, ctx: &egui::Context) {
        self.loaded = true;
        self.busy += 1;
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        thread::spawn(move || {
            let mut cmd = Command::new(tools::resolve("docker"));
            cmd.args(["ps", "-a", "--format", "{{json .}}"]);
            let (ok, out, err) = tools::run_capture(&mut cmd);
            let result = if ok { Ok(parse_ps(&out)) } else { Err(err.trim().to_owned()) };
            let _ = tx.send(Msg::Containers(result));
            ctx.request_repaint();
        });
    }

    /// Runs `docker <args>` in `cwd`, streaming its output to the log, then refreshes.
    fn run(&mut self, args: Vec<String>, cwd: &Path, ctx: &egui::Context) {
        self.busy += 1;
        self.log.push(format!("$ docker {}", args.join(" ")));
        let (tx, ctx, cwd) = (self.tx.clone(), ctx.clone(), cwd.to_owned());
        thread::spawn(move || {
            let mut cmd = Command::new(tools::resolve("docker"));
            cmd.args(&args).current_dir(cwd);
            let (_, out, err) = tools::run_capture(&mut cmd);
            for line in out.lines().chain(err.lines()) {
                let _ = tx.send(Msg::Log(line.to_owned()));
            }
            let _ = tx.send(Msg::Done);
            ctx.request_repaint();
        });
    }

    fn poll(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Containers(result) => {
                    self.busy = self.busy.saturating_sub(1);
                    match result {
                        Ok(containers) => {
                            self.containers = containers;
                            self.error = None;
                        }
                        Err(e) => self.error = Some(e),
                    }
                }
                Msg::Log(line) => self.log.push(line),
                Msg::Done => {
                    self.busy = self.busy.saturating_sub(1);
                    self.refresh(ctx);
                }
            }
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, root: &Path) {
        let ctx = ui.ctx().clone();
        if !self.loaded {
            self.refresh(&ctx);
        }
        self.poll(&ctx);
        let project = root.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        let has_dockerfile = root.join("Dockerfile").is_file();
        let compose = COMPOSE_FILES.iter().find(|f| root.join(f).is_file());

        let mut run: Option<Vec<String>> = None;
        ui.horizontal(|ui| {
            if ui.button("Refresh").clicked() {
                self.refresh(&ctx);
            }
            if ui.add_enabled(has_dockerfile, egui::Button::new("Build Image")).on_disabled_hover_text("No Dockerfile in the project root").clicked() {
                run = Some(vec!["build".into(), "-t".into(), tag(&project), ".".into()]);
            }
            if ui.add_enabled(compose.is_some(), egui::Button::new("Compose Up")).clicked() {
                run = Some(vec!["compose".into(), "up".into(), "-d".into()]);
            }
            if ui.add_enabled(compose.is_some(), egui::Button::new("Compose Down")).clicked() {
                run = Some(vec!["compose".into(), "down".into()]);
            }
            if self.busy > 0 {
                ui.spinner();
            }
        });
        if let Some(error) = &self.error {
            ui.colored_label(Color32::from_rgb(240, 90, 90), error);
        }
        ui.separator();
        let list_height = (ui.available_height() * 0.6).max(80.0);
        ScrollArea::both().id_salt("docker-containers").max_height(list_height).auto_shrink([false, true]).show(ui, |ui| {
            if self.containers.is_empty() && self.error.is_none() {
                ui.label(RichText::new("No containers").weak());
            }
            egui::Grid::new("docker-grid").striped(true).show(ui, |ui| {
                for c in &self.containers {
                    let running = c.state == "running";
                    let color = if running { Color32::from_rgb(98, 181, 67) } else { Color32::GRAY };
                    let (dot, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                    ui.painter().circle_filled(dot.center(), 4.0, color);
                    ui.label(RichText::new(&c.name).strong()).on_hover_text(&c.id);
                    ui.label(RichText::new(&c.image).weak());
                    ui.label(&c.status).on_hover_text(&c.ports);
                    ui.horizontal(|ui| {
                        let action = if running { "stop" } else { "start" };
                        if ui.small_button(if running { "Stop" } else { "Start" }).clicked() {
                            run = Some(vec![action.into(), c.id.clone()]);
                        }
                        if ui.small_button("Restart").clicked() {
                            run = Some(vec!["restart".into(), c.id.clone()]);
                        }
                        if ui.small_button("Logs").clicked() {
                            run = Some(vec!["logs".into(), "--tail".into(), "200".into(), c.id.clone()]);
                        }
                    });
                    ui.end_row();
                }
            });
        });
        ui.separator();
        ScrollArea::vertical().id_salt("docker-log").auto_shrink(false).stick_to_bottom(true).show(ui, |ui| {
            for line in &self.log {
                ui.label(RichText::new(line).monospace());
            }
        });
        if let Some(args) = run {
            self.run(args, root, &ctx);
        }
    }
}

/// An image tag derived from the project directory name.
fn tag(project: &str) -> String {
    let tag: String = project.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
    if tag.is_empty() {
        "sleepgo-app".to_owned()
    } else {
        format!("{tag}:latest")
    }
}

/// One JSON object per line from `docker ps --format '{{json .}}'`.
fn parse_ps(out: &str) -> Vec<Container> {
    out.lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .map(|v| {
            let s = |k: &str| v[k].as_str().unwrap_or_default().to_owned();
            Container { id: s("ID"), name: s("Names"), image: s("Image"), status: s("Status"), state: s("State"), ports: s("Ports") }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_docker_ps() {
        let out = r#"{"ID":"abc","Names":"db","Image":"postgres:16","Status":"Up 2 hours","State":"running","Ports":"5432/tcp"}
{"ID":"def","Names":"old","Image":"redis","Status":"Exited (0)","State":"exited","Ports":""}
"#;
        let list = parse_ps(out);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "db");
        assert_eq!(list[1].state, "exited");
        assert_eq!(tag("My App"), "my-app:latest");
    }
}
