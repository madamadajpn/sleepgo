//! Minimal Debug Adapter Protocol client for Delve (`dlv dap`).

use std::io::{self, BufRead, BufReader, Read};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui;
use serde_json::{json, Value};

use crate::framing::{read_msg, write_msg};
use crate::tools;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

pub enum DapMsg {
    Event {
        event: String,
        body: Value,
    },
    Response {
        request_seq: i64,
        command: String,
        success: bool,
        message: String,
        body: Value,
    },
    /// A line printed by the dlv process itself.
    Output(String),
    Closed,
}

pub struct DapClient {
    stream: Mutex<TcpStream>,
    seq: AtomicI64,
    child: Child,
}

impl DapClient {
    /// Starts `dlv dap` and lets it dial back to us, which avoids racing on a port.
    pub fn connect(root: &Path, tx: Sender<DapMsg>, ctx: egui::Context) -> io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let addr = listener.local_addr()?;
        let mut child = Command::new(tools::resolve("dlv"))
            .args(["dap", "--client-addr", &addr.to_string()])
            .current_dir(root)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        if let Some(out) = child.stdout.take() {
            pipe(out, tx.clone(), ctx.clone());
        }
        if let Some(err) = child.stderr.take() {
            pipe(err, tx.clone(), ctx.clone());
        }

        listener.set_nonblocking(true)?;
        let deadline = Instant::now() + CONNECT_TIMEOUT;
        let stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    if let Some(status) = child.try_wait()? {
                        return Err(io::Error::other(format!("dlv exited early ({status})")));
                    }
                    if Instant::now() > deadline {
                        let _ = child.kill();
                        return Err(io::Error::new(io::ErrorKind::TimedOut, "dlv did not connect"));
                    }
                    thread::sleep(Duration::from_millis(20));
                }
                Err(e) => {
                    let _ = child.kill();
                    return Err(e);
                }
            }
        };
        stream.set_nonblocking(false)?;

        let reader = stream.try_clone()?;
        thread::spawn(move || {
            let mut reader = BufReader::new(reader);
            while let Some(msg) = read_msg(&mut reader) {
                if let Some(msg) = parse(&msg) {
                    if tx.send(msg).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            }
            let _ = tx.send(DapMsg::Closed);
            ctx.request_repaint();
        });

        Ok(Self { stream: Mutex::new(stream), seq: AtomicI64::new(1), child })
    }

    /// Sends a request and returns its `seq`, which the response echoes as `request_seq`.
    pub fn request(&self, command: &str, arguments: Value) -> i64 {
        let seq = self.seq.fetch_add(1, Ordering::Relaxed);
        let msg = json!({ "seq": seq, "type": "request", "command": command, "arguments": arguments });
        let _ = write_msg(&mut *self.stream.lock().unwrap(), &msg);
        seq
    }
}

impl Drop for DapClient {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn parse(msg: &Value) -> Option<DapMsg> {
    let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    match msg["type"].as_str()? {
        "event" => Some(DapMsg::Event { event: text(&msg["event"]), body: msg["body"].clone() }),
        "response" => Some(DapMsg::Response {
            request_seq: msg["request_seq"].as_i64().unwrap_or(-1),
            command: text(&msg["command"]),
            success: msg["success"].as_bool().unwrap_or(false),
            message: text(&msg["message"]),
            body: msg["body"].clone(),
        }),
        _ => None,
    }
}

fn pipe(stream: impl Read + Send + 'static, tx: Sender<DapMsg>, ctx: egui::Context) {
    thread::spawn(move || {
        for line in BufReader::new(stream).lines().map_while(Result::ok) {
            if tx.send(DapMsg::Output(line)).is_err() {
                break;
            }
            ctx.request_repaint();
        }
    });
}
