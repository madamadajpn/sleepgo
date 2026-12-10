//! CPU and memory profiling of a package's tests and benchmarks with pprof.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::thread;

use eframe::egui::{self, RichText, ScrollArea, Sense};

use crate::tools;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Cpu,
    Memory,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub flat: String,
    pub flat_pct: String,
    pub sum_pct: String,
    pub cum: String,
    pub cum_pct: String,
    pub function: String,
}

enum Msg {
    Log(String),
    Done(Vec<Row>),
}

pub enum ProfilerAction {
    Start(Kind),
    FindSymbol(String),
}

#[derive(Default)]
pub struct Profiler {
    rx: Option<Receiver<Msg>>,
    pub title: String,
    pub log: Vec<String>,
    pub rows: Vec<Row>,
}

impl Profiler {
    pub fn running(&self) -> bool {
        self.rx.is_some()
    }

    /// Profiles `go test -run . -bench .` for `package` (e.g. `./internal/x`).
    pub fn start(&mut self, root: &Path, package: &str, kind: Kind, ctx: &egui::Context) {
        let dir = std::env::temp_dir().join(format!("sleepgo-profile-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let (profile, binary) = (dir.join("profile.out"), dir.join("pkg.test"));
        let _ = std::fs::remove_file(&profile);
        let flag = if kind == Kind::Cpu { "-cpuprofile" } else { "-memprofile" };
        self.title = format!("{kind:?} profile of {package}");
        self.log = vec![format!("$ go test -run . -bench . {flag} … {package}")];
        self.rows.clear();

        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let root: PathBuf = root.to_owned();
        let package = package.to_owned();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let send = |m: Msg| {
                let _ = tx.send(m);
                ctx.request_repaint();
            };
            let mut test = Command::new(tools::resolve("go"));
            test.current_dir(&root).args(["test", "-run", ".", "-bench", ".", flag]).arg(&profile).arg("-o").arg(&binary).arg(&package);
            let (ok, out, err) = tools::run_capture(&mut test);
            for line in out.lines().chain(err.lines()) {
                send(Msg::Log(line.to_owned()));
            }
            if !ok || !profile.exists() {
                send(Msg::Log("[profiling failed]".to_owned()));
                send(Msg::Done(Vec::new()));
                return;
            }
            let mut pprof = Command::new(tools::resolve("go"));
            pprof.current_dir(&root).args(["tool", "pprof", "-top", "-nodecount=80"]);
            if kind == Kind::Memory {
                pprof.arg("-sample_index=alloc_space");
            }
            pprof.arg(&binary).arg(&profile);
            let (ok, out, err) = tools::run_capture(&mut pprof);
            if !ok {
                send(Msg::Log(err));
            }
            send(Msg::Done(parse_top(&out)));
        });
    }

    fn poll(&mut self) {
        let Some(rx) = &self.rx else {
            return;
        };
        while let Ok(msg) = rx.try_recv() {
            match msg {
                Msg::Log(line) => self.log.push(line),
                Msg::Done(rows) => {
                    self.rows = rows;
                    self.rx = None;
                    return;
                }
            }
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, package: &str) -> Option<ProfilerAction> {
        self.poll();
        let mut action = None;
        ui.horizontal(|ui| {
            let idle = !self.running();
            if ui.add_enabled(idle, egui::Button::new("CPU Profile")).clicked() {
                action = Some(ProfilerAction::Start(Kind::Cpu));
            }
            if ui.add_enabled(idle, egui::Button::new("Memory Profile")).clicked() {
                action = Some(ProfilerAction::Start(Kind::Memory));
            }
            ui.label(RichText::new(format!("tests + benchmarks of {package}")).weak());
            if self.running() {
                ui.spinner();
            }
        });
        ui.separator();
        if self.rows.is_empty() {
            ScrollArea::vertical().id_salt("profile-log").auto_shrink(false).stick_to_bottom(true).show(ui, |ui| {
                if self.log.is_empty() {
                    ui.label(RichText::new("Profile the package of the open file, like GoLand's profiler.").weak());
                }
                for line in &self.log {
                    ui.label(RichText::new(line).monospace());
                }
            });
            return action;
        }
        ui.strong(&self.title);
        ScrollArea::both().id_salt("profile-rows").auto_shrink(false).show(ui, |ui| {
            egui::Grid::new("profile-grid").striped(true).num_columns(6).show(ui, |ui| {
                for h in ["flat", "flat%", "sum%", "cum", "cum%", "function"] {
                    ui.strong(h);
                }
                ui.end_row();
                for row in &self.rows {
                    for cell in [&row.flat, &row.flat_pct, &row.sum_pct, &row.cum, &row.cum_pct] {
                        ui.label(RichText::new(cell).monospace());
                    }
                    let link = ui.add(egui::Label::new(RichText::new(&row.function).monospace()).sense(Sense::click())).on_hover_text("Go to symbol");
                    if link.clicked() {
                        action = Some(ProfilerAction::FindSymbol(symbol_name(&row.function)));
                    }
                    ui.end_row();
                }
            });
        });
        action
    }
}

/// Rows of `pprof -top` output.
pub fn parse_top(output: &str) -> Vec<Row> {
    output
        .lines()
        .skip_while(|l| !l.contains("flat%"))
        .skip(1)
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            (f.len() >= 6).then(|| Row {
                flat: f[0].to_owned(),
                flat_pct: f[1].to_owned(),
                sum_pct: f[2].to_owned(),
                cum: f[3].to_owned(),
                cum_pct: f[4].to_owned(),
                function: f[5..].join(" "),
            })
        })
        .collect()
}

/// `main.(*Server).Handle` → `Handle`, `main.fib` → `fib`; a closure
/// (`main.main.func1`) maps to its enclosing function.
fn symbol_name(function: &str) -> String {
    let base = function.split_whitespace().next().unwrap_or(function);
    let is_closure = |s: &&str| s.strip_prefix("func").is_some_and(|n| n.chars().all(|c| c.is_ascii_digit()));
    base.rsplit('.').find(|s| !s.is_empty() && !is_closure(s)).unwrap_or(base).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pprof_top() {
        let out = "File: x.test\nType: cpu\nShowing nodes accounting for 1.20s, 100% of 1.20s total\n      flat  flat%   sum%        cum   cum%\n     1.10s 91.67% 91.67%      1.10s 91.67%  sample.fib\n     0.10s  8.33%   100%      0.10s  8.33%  runtime.(*mheap).alloc (inline)\n";
        let rows = parse_top(out);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].function, "sample.fib");
        assert_eq!(rows[1].function, "runtime.(*mheap).alloc (inline)");
        assert_eq!(symbol_name(&rows[1].function), "alloc");
        assert_eq!(symbol_name("main.main.func1"), "main");
    }

    /// Needs go: `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn profiles_a_benchmark() {
        let dir = std::env::temp_dir().join(format!("sleepgo-prof-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("go.mod"), "module sample\n\ngo 1.21\n").unwrap();
        std::fs::write(dir.join("fib.go"), "package sample\n\nfunc Fib(n int) int {\n\tif n < 2 {\n\t\treturn n\n\t}\n\treturn Fib(n-1) + Fib(n-2)\n}\n")
            .unwrap();
        std::fs::write(
            dir.join("fib_test.go"),
            "package sample\n\nimport \"testing\"\n\nfunc BenchmarkFib(b *testing.B) {\n\tfor i := 0; i < b.N; i++ {\n\t\tFib(25)\n\t}\n}\n",
        )
        .unwrap();
        let mut p = Profiler::default();
        p.start(&dir, ".", Kind::Cpu, &egui::Context::default());
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
        while p.running() {
            p.poll();
            assert!(std::time::Instant::now() < deadline, "{:?}", p.log);
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        assert!(p.rows.iter().any(|r| r.function.contains("Fib")), "{:?}\n{:?}", p.rows, p.log);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
