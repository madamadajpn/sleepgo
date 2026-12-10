//! The `sleepgo` command, modeled on GoLand's `goland` launcher:
//!
//! ```text
//! sleepgo [--wait] [--line N] [--column N] [path…]   open in the running SleepGo
//! sleepgo diff <left> <right>                         compare two files
//! sleepgo format [-d] <path…>                         gofmt files, no window
//! ```
//!
//! Like GoLand, a second launch hands its request to the running instance
//! (here over a Unix socket) and exits, so projects open as new project tabs.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::time::Duration;

use eframe::egui;
use serde_json::{json, Value};

use crate::{recent, tools};

const MARKER: &str = "# Created by SleepGo (Launch SleepGo from Terminal).";

/// What a command line asks the GUI to do.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Request {
    pub paths: Vec<PathBuf>,
    pub line: Option<u32>,
    pub column: Option<u32>,
    pub wait: bool,
    pub diff: Option<(PathBuf, PathBuf)>,
}

/// A request from another `sleepgo` process, with the connection to answer on.
pub struct Incoming {
    pub request: Request,
    /// Kept open for `--wait`; gets "done" when the file or project closes.
    pub stream: Option<UnixStream>,
}

pub enum Parsed {
    Open(Request),
    /// Handled without a window; the process exits with this code.
    Exit(i32),
}

fn absolute(cwd: &Path, arg: &str) -> PathBuf {
    let p = PathBuf::from(arg);
    let p = if p.is_absolute() { p } else { cwd.join(p) };
    p.canonicalize().unwrap_or(p)
}

/// Parses `sleepgo …` arguments (without the program name).
pub fn parse(args: &[String], cwd: &Path) -> Result<Parsed, String> {
    match args.first().map(String::as_str) {
        Some("format") => return Ok(Parsed::Exit(format(&args[1..], cwd))),
        Some("install-cli") => {
            return Ok(Parsed::Exit(match install() {
                Ok(msg) => {
                    println!("{msg}");
                    0
                }
                Err(e) => {
                    eprintln!("{e}");
                    1
                }
            }))
        }
        Some("-h" | "--help" | "help") => {
            println!("{}", usage());
            return Ok(Parsed::Exit(0));
        }
        Some("diff") => {
            let [left, right] = &args[1..] else {
                return Err("usage: sleepgo diff <left> <right>".to_owned());
            };
            return Ok(Parsed::Open(Request { diff: Some((absolute(cwd, left), absolute(cwd, right))), ..Request::default() }));
        }
        _ => {}
    }
    let mut req = Request::default();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let number = |v: Option<&String>, name: &str| v.and_then(|s| s.parse::<u32>().ok()).ok_or(format!("{name} needs a number"));
        match arg.as_str() {
            "--wait" | "-w" => req.wait = true,
            "--line" | "-l" => req.line = Some(number(it.next(), "--line")?),
            "--column" | "-c" => req.column = Some(number(it.next(), "--column")?),
            // macOS adds this when an app is started from Finder.
            a if a.starts_with("-psn_") => {}
            a if a.starts_with('-') => return Err(format!("unknown option {a}\n{}", usage())),
            a => req.paths.push(absolute(cwd, a)),
        }
    }
    Ok(Parsed::Open(req))
}

fn usage() -> &'static str {
    "Usage:\n  sleepgo [--wait] [--line N] [--column N] [path…]\n  sleepgo diff <left> <right>\n  sleepgo format [-d] <path…>"
}

/// `sleepgo format [-d|-dry] paths…`: gofmt in place (or only list with -d).
fn format(args: &[String], cwd: &Path) -> i32 {
    let dry = args.iter().any(|a| a == "-d" || a == "-dry");
    let paths: Vec<PathBuf> = args.iter().filter(|a| !a.starts_with('-')).map(|a| absolute(cwd, a)).collect();
    if paths.is_empty() {
        eprintln!("usage: sleepgo format [-d] <path…>");
        return 2;
    }
    let mut cmd = std::process::Command::new(tools::resolve("gofmt"));
    cmd.arg("-l");
    if !dry {
        cmd.arg("-w");
    }
    cmd.args(&paths);
    let (ok, out, err) = tools::run_capture(&mut cmd);
    let files: Vec<&str> = out.lines().filter(|l| !l.is_empty()).collect();
    for f in &files {
        println!("{} {f}", if dry { "Needs formatting:" } else { "Formatted" });
    }
    eprint!("{err}");
    if !ok {
        return 1;
    }
    println!("{} file(s) {}", files.len(), if dry { "need formatting" } else { "formatted" });
    i32::from(dry && !files.is_empty())
}

fn socket_path() -> Option<PathBuf> {
    recent::config_dir().map(|d| d.join("sleepgo.sock"))
}

fn to_json(r: &Request) -> Value {
    let s = |p: &PathBuf| p.display().to_string();
    json!({
        "paths": r.paths.iter().map(s).collect::<Vec<_>>(),
        "line": r.line,
        "column": r.column,
        "wait": r.wait,
        "diff": r.diff.as_ref().map(|(a, b)| [s(a), s(b)]),
    })
}

fn from_json(v: &Value) -> Request {
    let path = |v: &Value| PathBuf::from(v.as_str().unwrap_or_default());
    Request {
        paths: v["paths"].as_array().into_iter().flatten().map(path).collect(),
        line: v["line"].as_u64().map(|n| n as u32),
        column: v["column"].as_u64().map(|n| n as u32),
        wait: v["wait"].as_bool().unwrap_or(false),
        diff: v["diff"].as_array().filter(|a| a.len() == 2).map(|a| (path(&a[0]), path(&a[1]))),
    }
}

/// Hands `req` to a running SleepGo. Returns false when none is running.
/// With `--wait`, blocks until that instance reports the file closed.
pub fn send_to_running(req: &Request) -> bool {
    let Some(sock) = socket_path() else {
        return false;
    };
    let Ok(mut stream) = UnixStream::connect(&sock) else {
        return false;
    };
    let line = to_json(req).to_string() + "\n";
    if stream.write_all(line.as_bytes()).is_err() {
        return false;
    }
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut reader = BufReader::new(stream);
    let mut reply = String::new();
    if reader.read_line(&mut reply).is_err() || reply.trim() != "ok" {
        return false;
    }
    if req.wait {
        let _ = reader.get_ref().set_read_timeout(None);
        reply.clear();
        let _ = reader.read_line(&mut reply);
    }
    true
}

/// Accepts requests from later `sleepgo` launches.
pub fn listen(tx: Sender<Incoming>, ctx: egui::Context) {
    let Some(sock) = socket_path() else {
        return;
    };
    if let Some(dir) = sock.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    // A socket file left by a crashed instance: nobody answers, so replace it.
    if UnixStream::connect(&sock).is_err() {
        let _ = std::fs::remove_file(&sock);
    }
    let Ok(listener) = UnixListener::bind(&sock) else {
        return;
    };
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut line = String::new();
            let mut reader = BufReader::new(&stream);
            if reader.read_line(&mut line).is_err() {
                continue;
            }
            let Ok(v) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            let request = from_json(&v);
            let mut stream = stream;
            if stream.write_all(b"ok\n").is_err() {
                continue;
            }
            let stream = request.wait.then_some(stream);
            if tx.send(Incoming { request, stream }).is_err() {
                break;
            }
            ctx.request_repaint();
        }
    });
}

/// Removes the socket when this instance quits.
pub fn stop_listening() {
    if let Some(sock) = socket_path() {
        let _ = std::fs::remove_file(sock);
    }
}

/// The launcher script, like the `goland` script JetBrains Toolbox writes.
pub fn launcher_script(exe: &Path) -> String {
    let exe = exe.display().to_string().replace('"', "\\\"");
    format!(
        r#"#!/bin/bash
{MARKER}
# Usage: sleepgo [--wait] [--line N] [--column N] [path…] | diff <a> <b> | format <path…>
APP="{exe}"
case "$1" in
  format|install-cli|help|-h|--help) exec "$APP" "$@" ;;
esac
wait=""
for o in "$@"; do
  if [[ "$o" = "--wait" || "$o" = "-w" ]]; then
    wait="-W"
  fi
done
open -na "$APP" $wait --env "SLEEPGO_CWD=$PWD" --args "$@"
"#
    )
}

/// Installs `sleepgo` next to `goland` (/usr/local/bin), else in ~/.local/bin.
pub fn install() -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let local = home.join(".local/bin");
    let system = PathBuf::from("/usr/local/bin");
    let dir = if is_writable(&system) { system } else { local.clone() };
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let target = dir.join("sleepgo");
    if target.exists() && !is_ours(&target) {
        return Err(format!("{} already exists and was not created by SleepGo", target.display()));
    }
    std::fs::write(&target, launcher_script(&exe)).map_err(|e| e.to_string())?;
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    // An older launcher from SleepGo elsewhere would shadow or confuse this one.
    let old = local.join("sleepgo");
    if old != target && is_ours(&old) {
        let _ = std::fs::remove_file(&old);
    }
    Ok(format!("Installed {}", target.display()))
}

/// Rewrites an installed launcher so it points at this build of SleepGo.
pub fn refresh_installed() {
    for dir in ["/usr/local/bin", "~/.local/bin"] {
        let dir = PathBuf::from(dir.replace('~', &std::env::var("HOME").unwrap_or_default()));
        let target = dir.join("sleepgo");
        if is_ours(&target) {
            if let Ok(exe) = std::env::current_exe() {
                let script = launcher_script(&exe);
                if std::fs::read_to_string(&target).ok().as_deref() != Some(script.as_str()) {
                    let _ = std::fs::write(&target, script);
                }
            }
        }
    }
}

fn is_ours(path: &Path) -> bool {
    std::fs::read_to_string(path).is_ok_and(|s| s.contains(MARKER))
}

fn is_writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".sleepgo-probe-{}", std::process::id()));
    let ok = std::fs::write(&probe, b"").is_ok();
    let _ = std::fs::remove_file(&probe);
    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn parses_goland_style_arguments() {
        let cwd = Path::new("/work");
        let Ok(Parsed::Open(r)) = parse(&args("--line 12 --column 3 -w main.go /abs/dir"), cwd) else { panic!() };
        assert_eq!(r.paths, [PathBuf::from("/work/main.go"), PathBuf::from("/abs/dir")]);
        assert_eq!((r.line, r.column, r.wait), (Some(12), Some(3), true));
        let Ok(Parsed::Open(r)) = parse(&args("diff a.go /b.go"), cwd) else { panic!() };
        assert_eq!(r.diff, Some((PathBuf::from("/work/a.go"), PathBuf::from("/b.go"))));
        assert!(parse(&args("diff onlyone"), cwd).is_err());
        assert!(parse(&args("--line x"), cwd).is_err());
        assert!(parse(&args("--bogus"), cwd).is_err());
        let Ok(Parsed::Open(r)) = parse(&args("-psn_0_1234"), cwd) else { panic!() };
        assert!(r.paths.is_empty());
    }

    #[test]
    fn request_json_round_trip() {
        let r = Request { paths: vec!["/a".into()], line: Some(4), column: None, wait: true, diff: Some(("/x".into(), "/y".into())) };
        assert_eq!(from_json(&to_json(&r)), r);
    }

    #[test]
    fn launcher_matches_goland_shape() {
        let s = launcher_script(Path::new("/Apps/SleepGo.app/Contents/MacOS/sleepgo"));
        assert!(s.starts_with("#!/bin/bash\n"));
        assert!(s.contains(MARKER));
        assert!(s.contains(r#"open -na "$APP" $wait --env "SLEEPGO_CWD=$PWD" --args "$@""#));
    }
}
