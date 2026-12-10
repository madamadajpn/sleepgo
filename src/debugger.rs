//! Debug session state on top of the DAP client.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

use eframe::egui;
use serde_json::{json, Value};

use crate::dap::{DapClient, DapMsg};

/// File → 1-based breakpoint lines.
pub type Breakpoints = HashMap<PathBuf, BTreeSet<u32>>;

/// What Delve launches: a program, or a package's tests.
pub struct LaunchSpec {
    /// `debug` or `test`.
    pub mode: &'static str,
    /// Package directory.
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

#[cfg(test)]
impl LaunchSpec {
    pub fn program(dir: &Path) -> Self {
        Self { mode: "debug", program: dir.to_owned(), args: Vec::new(), env: Vec::new() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    Starting,
    Running,
    Paused,
    Ended,
}

pub struct Frame {
    pub id: i64,
    pub name: String,
    pub path: Option<PathBuf>,
    pub line: u32,
}

pub struct Scope {
    pub name: String,
    pub reference: i64,
}

pub struct Variable {
    pub name: String,
    pub value: String,
    pub type_name: String,
    pub reference: i64,
}

enum Pending {
    StackTrace,
    Scopes,
    Variables(i64),
}

pub struct Debugger {
    client: DapClient,
    rx: Receiver<DapMsg>,
    pub state: State,
    pub console: Vec<String>,
    thread_id: i64,
    pub frames: Vec<Frame>,
    pub selected_frame: usize,
    pub scopes: Vec<Scope>,
    pub variables: HashMap<i64, Vec<Variable>>,
    requested: HashSet<i64>,
    pending: HashMap<i64, Pending>,
}

impl Debugger {
    pub fn start(root: &Path, spec: &LaunchSpec, ctx: &egui::Context) -> io::Result<Self> {
        let (tx, rx) = mpsc::channel();
        let client = DapClient::connect(root, tx, ctx.clone())?;
        client.request(
            "initialize",
            json!({
                "clientID": "sleepgo",
                "adapterID": "go",
                "linesStartAt1": true,
                "columnsStartAt1": true,
                "pathFormat": "path",
                "supportsVariableType": true
            }),
        );
        client.request(
            "launch",
            json!({
                "request": "launch",
                "mode": spec.mode,
                "program": spec.program,
                "cwd": root,
                "args": spec.args,
                "env": spec.env.iter().cloned().collect::<HashMap<String, String>>()
            }),
        );
        Ok(Self {
            client,
            rx,
            state: State::Starting,
            console: vec![format!("Building and launching {} …", spec.program.display())],
            thread_id: 1,
            frames: Vec::new(),
            selected_frame: 0,
            scopes: Vec::new(),
            variables: HashMap::new(),
            requested: HashSet::new(),
            pending: HashMap::new(),
        })
    }

    pub fn is_active(&self) -> bool {
        self.state != State::Ended
    }

    /// Processes adapter messages. Returns a location to show when execution stops.
    pub fn poll(&mut self, breakpoints: &Breakpoints) -> Option<(PathBuf, u32)> {
        let mut jump = None;
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                DapMsg::Event { event, body } => match event.as_str() {
                    "initialized" => {
                        for (path, lines) in breakpoints {
                            self.set_breakpoints(path, lines);
                        }
                        self.client.request("configurationDone", json!({}));
                    }
                    "stopped" => {
                        self.state = State::Paused;
                        self.thread_id = body["threadId"].as_i64().unwrap_or(self.thread_id);
                        self.clear_frames();
                        if body["reason"] == "exception" {
                            let text = body["text"].as_str().or(body["description"].as_str()).unwrap_or_default();
                            self.console.push(format!("Exception: {text}"));
                        }
                        let seq = self.client.request("stackTrace", json!({ "threadId": self.thread_id, "startFrame": 0, "levels": 50 }));
                        self.pending.insert(seq, Pending::StackTrace);
                    }
                    "continued" => {
                        self.state = State::Running;
                        self.clear_frames();
                    }
                    "output" => {
                        if let Some(text) = body["output"].as_str() {
                            self.console.extend(text.lines().map(str::to_owned));
                        }
                    }
                    "exited" => self.console.push(format!("[process exited with code {}]", body["exitCode"])),
                    "terminated" => {
                        self.state = State::Ended;
                        self.clear_frames();
                    }
                    _ => {}
                },
                DapMsg::Response { request_seq, command, success, message, body } => {
                    let pending = self.pending.remove(&request_seq);
                    if !success {
                        self.console.push(format!("{command} failed: {message}"));
                        if command == "launch" {
                            self.state = State::Ended;
                        }
                        continue;
                    }
                    if command == "launch" && self.state == State::Starting {
                        self.state = State::Running;
                    }
                    match pending {
                        Some(Pending::StackTrace) => {
                            self.frames = parse_frames(&body);
                            jump = self.select_frame(0);
                        }
                        Some(Pending::Scopes) => {
                            let scopes = body["scopes"].as_array().cloned().unwrap_or_default();
                            self.scopes = scopes
                                .iter()
                                .map(|s| Scope {
                                    name: s["name"].as_str().unwrap_or_default().to_owned(),
                                    reference: s["variablesReference"].as_i64().unwrap_or(0),
                                })
                                .collect();
                            for s in scopes.iter().filter(|s| s["expensive"] != true) {
                                self.ensure_variables(s["variablesReference"].as_i64().unwrap_or(0));
                            }
                        }
                        Some(Pending::Variables(reference)) => {
                            self.variables.insert(reference, parse_variables(&body));
                        }
                        None => {}
                    }
                }
                DapMsg::Output(line) => self.console.push(line),
                DapMsg::Closed => {
                    if self.state != State::Ended {
                        self.state = State::Ended;
                        self.console.push("[debugger disconnected]".to_owned());
                    }
                    self.clear_frames();
                }
            }
        }
        jump
    }

    /// Location of the selected frame while paused, as (file, 1-based line).
    pub fn current_location(&self) -> Option<(&Path, u32)> {
        if self.state != State::Paused {
            return None;
        }
        let frame = self.frames.get(self.selected_frame)?;
        Some((frame.path.as_deref()?, frame.line))
    }

    pub fn select_frame(&mut self, i: usize) -> Option<(PathBuf, u32)> {
        self.selected_frame = i;
        self.scopes.clear();
        self.variables.clear();
        self.requested.clear();
        let frame = self.frames.get(i)?;
        let seq = self.client.request("scopes", json!({ "frameId": frame.id }));
        self.pending.insert(seq, Pending::Scopes);
        frame.path.clone().map(|p| (p, frame.line))
    }

    /// Fetches the children of a variable or scope unless already requested.
    pub fn ensure_variables(&mut self, reference: i64) {
        if reference > 0 && self.requested.insert(reference) {
            let seq = self.client.request("variables", json!({ "variablesReference": reference }));
            self.pending.insert(seq, Pending::Variables(reference));
        }
    }

    pub fn set_breakpoints(&self, path: &Path, lines: &BTreeSet<u32>) {
        if self.is_active() {
            let breakpoints: Vec<Value> = lines.iter().map(|l| json!({ "line": l })).collect();
            self.client.request("setBreakpoints", json!({ "source": { "path": path }, "breakpoints": breakpoints }));
        }
    }

    pub fn resume(&mut self) {
        self.step("continue");
    }

    pub fn step_over(&mut self) {
        self.step("next");
    }

    pub fn step_into(&mut self) {
        self.step("stepIn");
    }

    pub fn step_out(&mut self) {
        self.step("stepOut");
    }

    pub fn stop(&mut self) {
        if self.is_active() {
            self.client.request("disconnect", json!({ "terminateDebuggee": true }));
            self.state = State::Ended;
            self.console.push("[stopped]".to_owned());
        }
        self.clear_frames();
    }

    fn step(&mut self, command: &str) {
        if self.state == State::Paused {
            self.client.request(command, json!({ "threadId": self.thread_id }));
            self.state = State::Running;
            self.clear_frames();
        }
    }

    fn clear_frames(&mut self) {
        self.frames.clear();
        self.scopes.clear();
        self.variables.clear();
        self.requested.clear();
    }
}

fn parse_frames(body: &Value) -> Vec<Frame> {
    body["stackFrames"]
        .as_array()
        .map(|frames| {
            frames
                .iter()
                .map(|f| Frame {
                    id: f["id"].as_i64().unwrap_or(0),
                    name: f["name"].as_str().unwrap_or_default().to_owned(),
                    path: f["source"]["path"].as_str().map(|p| {
                        let p = PathBuf::from(p);
                        p.canonicalize().unwrap_or(p)
                    }),
                    line: f["line"].as_u64().unwrap_or(0) as u32,
                })
                .collect()
        })
        .unwrap_or_default()
}

fn parse_variables(body: &Value) -> Vec<Variable> {
    body["variables"]
        .as_array()
        .map(|vars| {
            vars.iter()
                .map(|v| Variable {
                    name: v["name"].as_str().unwrap_or_default().to_owned(),
                    value: v["value"].as_str().unwrap_or_default().to_owned(),
                    type_name: v["type"].as_str().unwrap_or_default().to_owned(),
                    reference: v["variablesReference"].as_i64().unwrap_or(0),
                })
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn poll_until(dbg: &mut Debugger, bps: &Breakpoints, mut done: impl FnMut(&Debugger) -> bool) -> Option<(PathBuf, u32)> {
        let deadline = Instant::now() + Duration::from_secs(60);
        let mut jump = None;
        while Instant::now() < deadline {
            jump = dbg.poll(bps).or(jump);
            if done(dbg) {
                return jump;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("timed out; console:\n{}", dbg.console.join("\n"));
    }

    /// Needs go and dlv installed: `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn delve_end_to_end() {
        let dir = std::env::temp_dir().join(format!("sleepgo-dap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        let file = dir.join("main.go");
        std::fs::write(dir.join("go.mod"), "module sample\n\ngo 1.21\n").unwrap();
        std::fs::write(&file, "package main\n\nimport \"fmt\"\n\nfunc main() {\n\tcount := 42\n\tfmt.Println(count)\n}\n").unwrap();

        let mut bps = Breakpoints::new();
        bps.entry(file.clone()).or_default().insert(7);
        let mut dbg = Debugger::start(&dir, &LaunchSpec::program(&dir), &egui::Context::default()).unwrap();

        let jump = poll_until(&mut dbg, &bps, |d| d.state == State::Paused && !d.variables.is_empty());
        assert_eq!(jump, Some((file.clone(), 7)));
        assert_eq!(dbg.current_location(), Some((file.as_path(), 7)));
        assert_eq!(dbg.frames[0].name, "main.main");
        let count = dbg.variables.values().flatten().find(|v| v.name == "count").expect("count variable");
        assert_eq!(count.value, "42");

        dbg.resume();
        poll_until(&mut dbg, &bps, |d| d.state == State::Ended);
        assert!(dbg.console.iter().any(|l| l.trim() == "42"), "{:?}", dbg.console);

        drop(dbg);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
