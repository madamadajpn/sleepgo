//! Go setup, as in GoLand's Settings › Go: GOROOT (detect, add local,
//! download), GOPATH, Go Modules environment and Build Tags.
//!
//! GOROOT, GOPATH and the module environment apply to every go command
//! SleepGo runs (they are set on this process, so children inherit them);
//! Build Tags are editor constraints and only go to gopls.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::sync::Mutex;

use serde_json::{json, Value};

use crate::settings::Settings;
use crate::tools;

/// A Go SDK: its GOROOT and version ("go1.23.2").
#[derive(Clone, Debug, PartialEq)]
pub struct Sdk {
    pub path: PathBuf,
    pub version: String,
}

/// `GOROOT/VERSION`'s first line, e.g. "go1.23.2".
pub fn sdk_version(goroot: &Path) -> Option<String> {
    let text = std::fs::read_to_string(goroot.join("VERSION")).ok()?;
    let v = text.lines().next()?.trim().to_owned();
    (goroot.join("bin/go").is_file() && v.starts_with("go")).then_some(v)
}

fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
}

fn children(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect()
}

/// Go SDKs found in the usual places (Homebrew, /usr/local/go, ~/sdk, ~/go, PATH).
pub fn detect_sdks() -> Vec<Sdk> {
    let mut candidates: Vec<PathBuf> =
        vec![PathBuf::from("/usr/local/go"), PathBuf::from("/opt/homebrew/opt/go/libexec"), PathBuf::from("/usr/local/opt/go/libexec")];
    for cellar in ["/opt/homebrew/Cellar/go", "/usr/local/Cellar/go"] {
        candidates.extend(children(Path::new(cellar)).into_iter().map(|p| p.join("libexec")));
    }
    for dir in [home().join("sdk"), home().join("go")] {
        candidates.extend(children(&dir));
    }
    // The go on PATH (or the configured GOROOT).
    let mut cmd = Command::new(tools::resolve("go"));
    cmd.args(["env", "GOROOT"]);
    if let (true, out, _) = tools::run_capture(&mut cmd) {
        candidates.push(PathBuf::from(out.trim()));
    }
    let mut sdks: Vec<Sdk> = Vec::new();
    for path in candidates {
        let path = path.canonicalize().unwrap_or(path);
        if sdks.iter().any(|s| s.path == path) {
            continue;
        }
        if let Some(version) = sdk_version(&path) {
            sdks.push(Sdk { path, version });
        }
    }
    sdks.sort_by_key(|s| std::cmp::Reverse(version_key(&s.version)));
    sdks
}

/// "go1.21.3" → (1, 21, 3) for sorting newest first.
fn version_key(v: &str) -> (u32, u32, u32) {
    let nums: Vec<u32> = v.trim_start_matches("go").split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).collect();
    (nums.first().copied().unwrap_or(0), nums.get(1).copied().unwrap_or(0), nums.get(2).copied().unwrap_or(0))
}

/// Each variable's value before SleepGo first changed it, so settings can be undone.
static ORIGINAL: Mutex<Option<HashMap<String, Option<String>>>> = Mutex::new(None);

fn original(key: &str) -> Option<String> {
    let mut map = ORIGINAL.lock().unwrap();
    map.get_or_insert_with(HashMap::new).entry(key.to_owned()).or_insert_with(|| std::env::var(key).ok()).clone()
}

fn set(key: &str, value: &str) {
    original(key);
    std::env::set_var(key, value);
}

fn restore(key: &str) {
    match original(key) {
        Some(v) => std::env::set_var(key, v),
        None => std::env::remove_var(key),
    }
}

/// Variables set from the Go Modules environment, to undo them when removed.
static MODULE_VARS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// `KEY=VALUE` lines (also `;`-separated), skipping blanks and comments.
pub fn parse_env(text: &str) -> Vec<(String, String)> {
    text.split(['\n', ';'])
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.split_once('=').map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned())))
        .filter(|(k, _)| !k.is_empty())
        .collect()
}

/// Applies GOROOT, GOPATH and the module environment to this process.
pub fn apply_env(s: &Settings) {
    // GOROOT: its bin goes first in PATH so `go` resolves to that SDK.
    let path = original("PATH").unwrap_or_default();
    let goroot = s.goroot.trim();
    if !goroot.is_empty() && sdk_version(Path::new(goroot)).is_some() {
        set("GOROOT", goroot);
        set("PATH", &format!("{goroot}/bin:{path}"));
    } else {
        restore("GOROOT");
        restore("PATH");
    }
    if !s.use_system_gopath && !s.gopath.trim().is_empty() {
        set("GOPATH", s.gopath.trim());
    } else {
        restore("GOPATH");
    }
    if s.go_modules {
        restore("GO111MODULE");
    } else {
        set("GO111MODULE", "off");
    }
    let mut vars = MODULE_VARS.lock().unwrap();
    for key in vars.drain(..) {
        restore(&key);
    }
    let mut flags: Vec<String> = original("GOFLAGS").unwrap_or_default().split_whitespace().map(str::to_owned).collect();
    for (k, v) in parse_env(&s.go_env) {
        if k == "GOFLAGS" {
            flags.extend(v.split_whitespace().map(str::to_owned));
        } else {
            set(&k, &v);
            vars.push(k);
        }
    }
    if !s.vendoring {
        flags.retain(|f| !f.starts_with("-mod="));
        flags.push("-mod=mod".to_owned());
    }
    if flags.is_empty() {
        restore("GOFLAGS");
    } else {
        set("GOFLAGS", &flags.join(" "));
    }
    *GOPLS.lock().unwrap() = gopls_overrides(s);
}

static GOPLS: Mutex<Value> = Mutex::new(Value::Null);

/// Build Tags → gopls `buildFlags` and `env` (editor constraints).
fn gopls_overrides(s: &Settings) -> Value {
    let mut env = serde_json::Map::new();
    for (key, value) in [("GOOS", &s.build_os), ("GOARCH", &s.build_arch), ("GOEXPERIMENT", &s.go_experiments)] {
        if !value.trim().is_empty() {
            env.insert(key.to_owned(), json!(value.trim()));
        }
    }
    match s.cgo.as_str() {
        "yes" => drop(env.insert("CGO_ENABLED".to_owned(), json!("1"))),
        "no" => drop(env.insert("CGO_ENABLED".to_owned(), json!("0"))),
        _ => {}
    }
    let tags: Vec<&str> = s.build_tags.split([' ', ',']).filter(|t| !t.is_empty()).collect();
    let mut out = serde_json::Map::new();
    if !tags.is_empty() {
        out.insert("buildFlags".to_owned(), json!([format!("-tags={}", tags.join(","))]));
    }
    if !env.is_empty() {
        out.insert("env".to_owned(), Value::Object(env));
    }
    if !s.complete_unimported {
        out.insert("completeUnimported".to_owned(), json!(false));
    }
    Value::Object(out)
}

/// gopls settings with the Build Tags merged in.
pub fn gopls_settings(base: Value) -> Value {
    let mut base = base;
    if let (Some(b), Some(o)) = (base.as_object_mut(), GOPLS.lock().unwrap().as_object()) {
        for (k, v) in o {
            b.insert(k.clone(), v.clone());
        }
    }
    base
}

/// `GOOS` values for the Build Tags OS list.
pub const OSES: [&str; 9] = ["darwin", "linux", "windows", "freebsd", "netbsd", "openbsd", "android", "ios", "js"];
pub const ARCHES: [&str; 8] = ["arm64", "amd64", "386", "arm", "wasm", "riscv64", "ppc64le", "s390x"];

/// A release from go.dev/dl.
#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub stable: bool,
    pub filename: String,
    pub sha256: String,
}

fn host_arch() -> &'static str {
    match std::env::consts::ARCH {
        "aarch64" => "arm64",
        "x86_64" => "amd64",
        other => other,
    }
}

/// Parses go.dev/dl/?mode=json into this Mac's archives.
pub fn parse_releases(json: &str, os: &str, arch: &str) -> Vec<Release> {
    let Ok(v) = serde_json::from_str::<Value>(json) else {
        return Vec::new();
    };
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let file = r["files"].as_array()?.iter().find(|f| f["os"] == os && f["arch"] == arch && f["kind"] == "archive")?;
            Some(Release {
                version: r["version"].as_str()?.to_owned(),
                stable: r["stable"].as_bool().unwrap_or(false),
                filename: file["filename"].as_str()?.to_owned(),
                sha256: file["sha256"].as_str().unwrap_or_default().to_owned(),
            })
        })
        .collect()
}

/// Loads the release list in the background ("Show all" includes archived ones).
pub fn load_releases(all: bool) -> Receiver<Result<Vec<Release>, String>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let url = if all { "https://go.dev/dl/?mode=json&include=all" } else { "https://go.dev/dl/?mode=json" };
        let mut cmd = Command::new("curl");
        cmd.args(["-fsSL", "--max-time", "30", url]);
        let (ok, out, err) = tools::run_capture(&mut cmd);
        let _ =
            tx.send(if ok { Ok(parse_releases(&out, std::env::consts::OS, host_arch())) } else { Err(format!("Cannot load SDK versions. {}", err.trim())) });
    });
    rx
}

pub enum DownloadMsg {
    Status(String),
    Done(Result<PathBuf, String>),
}

/// Downloads, verifies and unpacks `release` into `location` (which becomes GOROOT).
pub fn download(release: Release, location: PathBuf, ctx: eframe::egui::Context) -> Receiver<DownloadMsg> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let step = |s: String| {
            let _ = tx.send(DownloadMsg::Status(s));
            ctx.request_repaint();
        };
        let result = (|| {
            if location.exists() {
                return Err(format!("{} already exists", location.display()));
            }
            let parent = location.parent().ok_or("Specify the target directory.")?;
            std::fs::create_dir_all(parent).map_err(|_| "Cannot create directory in given path.".to_owned())?;
            let work = parent.join(format!(".sleepgo-download-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&work);
            std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
            let archive = work.join(&release.filename);
            step(format!("Downloading Go SDK {}", release.version));
            let mut cmd = Command::new("curl");
            cmd.args(["-fsSL", "-o"]).arg(&archive).arg(format!("https://go.dev/dl/{}", release.filename));
            let (ok, _, err) = tools::run_capture(&mut cmd);
            if !ok {
                let _ = std::fs::remove_dir_all(&work);
                return Err(format!("Failed to download SDK: {}", err.trim()));
            }
            step("Verifying downloaded archive…".to_owned());
            let mut cmd = Command::new("shasum");
            cmd.args(["-a", "256"]).arg(&archive);
            let (_, out, _) = tools::run_capture(&mut cmd);
            if !release.sha256.is_empty() && out.split_whitespace().next() != Some(release.sha256.as_str()) {
                let _ = std::fs::remove_dir_all(&work);
                return Err("Checksum of downloaded file mismatched".to_owned());
            }
            step("Unpacking SDK…".to_owned());
            let mut cmd = Command::new("tar");
            cmd.arg("-xzf").arg(&archive).arg("-C").arg(&work);
            let (ok, _, _) = tools::run_capture(&mut cmd);
            let unpacked = work.join("go");
            if !ok || !unpacked.join("bin/go").is_file() {
                let _ = std::fs::remove_dir_all(&work);
                return Err("Cannot find the go directory in the downloaded file".to_owned());
            }
            std::fs::rename(&unpacked, &location).map_err(|_| "Cannot copy the unpacked SDK".to_owned())?;
            let _ = std::fs::remove_dir_all(&work);
            Ok(location.clone())
        })();
        let _ = tx.send(DownloadMsg::Done(result));
        ctx.request_repaint();
    });
    rx
}

/// Default download location, like GoLand: ~/sdk/<version>.
pub fn default_location(version: &str) -> PathBuf {
    home().join("sdk").join(version)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_env_lines() {
        assert_eq!(
            parse_env("GOPROXY=https://proxy.golang.org,direct\n# c\n\nGOPRIVATE=gitrepo.x.id/*; GOFLAGS=-v"),
            [("GOPROXY".into(), "https://proxy.golang.org,direct".into()), ("GOPRIVATE".into(), "gitrepo.x.id/*".into()), ("GOFLAGS".into(), "-v".into())]
        );
    }

    #[test]
    fn parses_releases_for_this_platform() {
        let json = r#"[{"version":"go1.23.2","stable":true,"files":[
            {"filename":"go1.23.2.darwin-arm64.tar.gz","os":"darwin","arch":"arm64","kind":"archive","sha256":"ab"},
            {"filename":"go1.23.2.darwin-arm64.pkg","os":"darwin","arch":"arm64","kind":"installer","sha256":"cd"}]},
            {"version":"go1.24rc1","stable":false,"files":[{"filename":"x.linux-amd64.tar.gz","os":"linux","arch":"amd64","kind":"archive"}]}]"#;
        let r = parse_releases(json, "darwin", "arm64");
        assert_eq!(r, [Release { version: "go1.23.2".into(), stable: true, filename: "go1.23.2.darwin-arm64.tar.gz".into(), sha256: "ab".into() }]);
    }

    #[test]
    fn build_tags_go_to_gopls() {
        let s = Settings { build_os: "linux".into(), build_tags: "integration, e2e".into(), cgo: "no".into(), ..Settings::default() };
        assert_eq!(gopls_overrides(&s), json!({ "buildFlags": ["-tags=integration,e2e"], "env": { "GOOS": "linux", "CGO_ENABLED": "0" } }));
        assert_eq!(gopls_overrides(&Settings::default()), json!({}));
        assert!(version_key("go1.21.3") > version_key("go1.9"));
    }
}
