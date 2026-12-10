//! Go Tools: the command-line tools SleepGo builds on (gopls, Delve, linters),
//! with their installed versions and one-click `go install …@latest`.

use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use eframe::egui::{self, RichText};

use crate::{theme, tools};

/// (binary, module path to install, what SleepGo uses it for)
pub const TOOLS: &[(&str, &str, &str)] = &[
    ("gopls", "golang.org/x/tools/gopls", "Code insight: completion, navigation, refactoring"),
    ("dlv", "github.com/go-delve/delve/cmd/dlv", "Debugger"),
    ("staticcheck", "honnef.co/go/tools/cmd/staticcheck", "Extra inspections"),
    ("goimports", "golang.org/x/tools/cmd/goimports", "Optimize imports"),
    ("gofumpt", "mvdan.cc/gofumpt", "Stricter formatting"),
    ("golangci-lint", "github.com/golangci/golangci-lint/v2/cmd/golangci-lint", "Linter aggregator"),
];

enum Msg {
    Versions(Vec<Option<String>>),
    Installed(usize, Result<(), String>),
}

pub struct GoTools {
    versions: Vec<Option<String>>,
    installing: Vec<usize>,
    log: Vec<String>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    loaded: bool,
}

impl Default for GoTools {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self { versions: vec![None; TOOLS.len()], installing: Vec::new(), log: Vec::new(), tx, rx, loaded: false }
    }
}

/// The module version from `go version -m` output, e.g. "v0.18.1".
fn module_version(output: &str) -> Option<String> {
    output.lines().find_map(|l| {
        let mut cols = l.split_whitespace();
        (cols.next() == Some("mod")).then(|| cols.nth(1).map(str::to_owned)).flatten()
    })
}

fn installed(binary: &str) -> Option<PathBuf> {
    let p = tools::resolve(binary);
    p.is_file().then_some(p)
}

impl GoTools {
    fn refresh(&mut self, ctx: &egui::Context) {
        self.loaded = true;
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        thread::spawn(move || {
            let versions = TOOLS
                .iter()
                .map(|(bin, _, _)| {
                    let path = installed(bin)?;
                    let mut cmd = Command::new(tools::resolve("go"));
                    cmd.args(["version", "-m"]).arg(&path);
                    let (_, out, _) = tools::run_capture(&mut cmd);
                    Some(module_version(&out).unwrap_or_else(|| "installed".to_owned()))
                })
                .collect();
            let _ = tx.send(Msg::Versions(versions));
            ctx.request_repaint();
        });
    }

    fn install(&mut self, i: usize, ctx: &egui::Context) {
        self.installing.push(i);
        let (bin, module, _) = TOOLS[i];
        self.log.push(format!("$ go install {module}@latest"));
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        thread::spawn(move || {
            let mut cmd = Command::new(tools::resolve("go"));
            cmd.args(["install", &format!("{module}@latest")]);
            let (ok, _, err) = tools::run_capture(&mut cmd);
            let result = if ok { Ok(()) } else { Err(format!("{bin}: {}", err.trim())) };
            let _ = tx.send(Msg::Installed(i, result));
            ctx.request_repaint();
        });
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if !self.loaded {
            self.refresh(&ctx);
        }
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Versions(v) => self.versions = v,
                Msg::Installed(i, result) => {
                    self.installing.retain(|&j| j != i);
                    self.log.push(match result {
                        Ok(()) => format!("{} installed", TOOLS[i].0),
                        Err(e) => e,
                    });
                    self.refresh(&ctx);
                }
            }
        }
        let mut install = None;
        egui::Grid::new("go-tools").num_columns(3).spacing([16.0, 10.0]).show(ui, |ui| {
            for (i, (bin, _, about)) in TOOLS.iter().enumerate() {
                ui.vertical(|ui| {
                    ui.label(RichText::new(*bin).family(theme::semibold()).color(theme::p().text));
                    ui.label(RichText::new(*about).small().color(theme::p().text_muted));
                });
                match &self.versions[i] {
                    Some(v) => ui.label(RichText::new(v).color(theme::p().green)),
                    None => ui.label(RichText::new("Not installed").color(theme::p().text_muted)),
                };
                if self.installing.contains(&i) {
                    ui.spinner();
                } else {
                    let label = if self.versions[i].is_some() { "Update" } else { "Install" };
                    if ui.button(label).on_hover_text(format!("go install {}@latest", TOOLS[i].1)).clicked() {
                        install = Some(i);
                    }
                }
                ui.end_row();
            }
        });
        if let Some(i) = install {
            self.install(i, &ctx);
        }
        if !self.log.is_empty() {
            ui.separator();
            for line in self.log.iter().rev().take(6).rev() {
                ui.label(RichText::new(line).monospace().size(11.5).color(theme::p().text_muted));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_module_version() {
        let out = "/Users/a/go/bin/gopls: go1.23.2\n\tpath\tgolang.org/x/tools/gopls\n\tmod\tgolang.org/x/tools/gopls\tv0.16.2\th1:abc=\n\tdep\tx\tv1\n";
        assert_eq!(module_version(out).as_deref(), Some("v0.16.2"));
        assert_eq!(module_version("nothing"), None);
    }
}
