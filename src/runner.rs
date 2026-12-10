//! Runs `go` commands in the background and collects their output; test runs
//! (`go test -json`) also feed a [`TestRun`].

use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use eframe::egui;

use crate::runconfig::{RunConfig, TestRun};

pub struct Runner {
    child: Option<Child>,
    tx: Sender<String>,
    rx: Receiver<String>,
    pub output: Vec<String>,
    /// Results of the current or last test run.
    pub test_run: Option<TestRun>,
    /// The configuration last started, for Rerun.
    pub last_config: Option<RunConfig>,
}

impl Runner {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        Self { child: None, tx, rx, output: Vec::new(), test_run: None, last_config: None }
    }

    pub fn is_running(&self) -> bool {
        self.child.is_some()
    }

    pub fn start(&mut self, root: &Path, args: &[&str], ctx: &egui::Context) {
        self.test_run = None;
        self.last_config = None;
        let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        self.spawn(root, &args, &[], ctx);
    }

    pub fn start_config(&mut self, root: &Path, config: &RunConfig, ctx: &egui::Context) {
        self.test_run = config.is_test().then(TestRun::default);
        self.last_config = Some(config.clone());
        let (dir, config) = crate::runconfig::in_module(root, config);
        self.spawn(&dir, &config.go_args(), &config.env_pairs(), ctx);
    }

    fn spawn(&mut self, root: &Path, args: &[String], env: &[(String, String)], ctx: &egui::Context) {
        self.stop();
        // Fresh channel: lines still in flight from a previous run are dropped.
        let (tx, rx) = mpsc::channel();
        (self.tx, self.rx) = (tx, rx);
        self.output.clear();
        self.output.push(format!("$ go {}", args.join(" ")));

        let mut cmd = Command::new(crate::tools::resolve("go"));
        cmd.args(args).current_dir(root).envs(env.iter().cloned()).stdout(Stdio::piped()).stderr(Stdio::piped());
        // Own process group, so Stop also kills the binary `go run` spawns.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut cmd, 0);

        match cmd.spawn() {
            Ok(mut child) => {
                if let Some(out) = child.stdout.take() {
                    pipe(out, self.tx.clone(), ctx.clone());
                }
                if let Some(err) = child.stderr.take() {
                    pipe(err, self.tx.clone(), ctx.clone());
                }
                self.child = Some(child);
            }
            Err(e) => self.output.push(format!("failed to start go: {e}")),
        }
    }

    pub fn stop(&mut self) {
        let Some(mut child) = self.child.take() else {
            return;
        };
        #[cfg(unix)]
        let _ = Command::new("kill").args(["-TERM", &format!("-{}", child.id())]).status();
        let _ = child.kill();
        let _ = child.wait();
        self.drain();
        self.output.push("[stopped]".to_owned());
    }

    /// Call once per frame. Returns true when the process has just finished.
    pub fn poll(&mut self) -> bool {
        self.drain();
        if let Some(child) = &mut self.child {
            if let Ok(Some(status)) = child.try_wait() {
                self.child = None;
                self.drain();
                self.output.push(format!("[{status}]"));
                return true;
            }
        }
        false
    }

    fn drain(&mut self) {
        for line in self.rx.try_iter() {
            match &mut self.test_run {
                Some(run) => self.output.extend(run.handle_line(&line)),
                None => self.output.push(line),
            }
        }
    }
}

fn pipe(stream: impl Read + Send + 'static, tx: Sender<String>, ctx: egui::Context) {
    thread::spawn(move || {
        for line in BufReader::new(stream).lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
            ctx.request_repaint();
        }
    });
}
