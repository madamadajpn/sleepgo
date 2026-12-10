use std::path::PathBuf;

/// Finds a Go tool (go, gopls, dlv). Looks in PATH first, then the usual install
/// locations, since an app started from Finder does not inherit the shell's PATH.
pub fn resolve(name: &str) -> PathBuf {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    if let Some(gopath) = std::env::var_os("GOPATH") {
        dirs.push(PathBuf::from(gopath).join("bin"));
    }
    if let Some(home) = std::env::var_os("HOME") {
        dirs.push(PathBuf::from(&home).join("go/bin"));
        dirs.push(PathBuf::from(home).join(".local/bin"));
    }
    dirs.extend(["/opt/homebrew/bin", "/usr/local/go/bin", "/usr/local/bin"].map(PathBuf::from));
    dirs.into_iter().map(|d| d.join(name)).find(|p| p.is_file()).unwrap_or_else(|| PathBuf::from(name))
}

/// Appends the usual Go install locations to PATH, so child processes
/// (gopls runs `go`) work when SleepGo is started from the Dock or Finder.
pub fn augment_path() {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(gopath) = std::env::var_os("GOPATH") {
        dirs.push(PathBuf::from(gopath).join("bin"));
    }
    if let Some(home) = std::env::var_os("HOME") {
        dirs.push(PathBuf::from(&home).join("go/bin"));
        dirs.push(PathBuf::from(home).join(".local/bin"));
    }
    dirs.extend(["/opt/homebrew/bin", "/usr/local/go/bin", "/usr/local/bin"].map(PathBuf::from));
    let current: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    let missing: Vec<PathBuf> = dirs.into_iter().filter(|d| d.is_dir() && !current.contains(d)).collect();
    if let Ok(path) = std::env::join_paths(current.iter().chain(&missing)) {
        std::env::set_var("PATH", path);
    }
}

/// Runs a command to completion: (success, stdout, stderr). Meant for worker threads.
pub fn run_capture(cmd: &mut std::process::Command) -> (bool, String, String) {
    match cmd.output() {
        Ok(out) => (out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned()),
        Err(e) => (false, String::new(), e.to_string()),
    }
}
