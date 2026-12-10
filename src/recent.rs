//! Recently opened projects, persisted as one path per line.

use std::fs;
use std::path::PathBuf;

/// GoLand's advanced setting ide.max.recent.projects (default 50).
const MAX: usize = 50;

/// SleepGo's configuration directory.
pub fn config_dir() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    Some(if cfg!(target_os = "macos") { home.join("Library/Application Support/SleepGo") } else { home.join(".config/sleepgo") })
}

/// Copies settings and recent projects from the app's former name (GoLite) once.
pub fn migrate_old_config() {
    let Some(new) = config_dir() else {
        return;
    };
    let old = new.with_file_name(if cfg!(target_os = "macos") { "GoLite" } else { "golite" });
    if new.exists() || !old.is_dir() {
        return;
    }
    if fs::create_dir_all(&new).is_ok() {
        for name in ["recent.txt", "settings.json"] {
            let _ = fs::copy(old.join(name), new.join(name));
        }
    }
}

fn store_path() -> Option<PathBuf> {
    config_dir().map(|d| d.join("recent.txt"))
}

pub fn load() -> Vec<PathBuf> {
    let Some(text) = store_path().and_then(|p| fs::read_to_string(p).ok()) else {
        return Vec::new();
    };
    text.lines().map(PathBuf::from).filter(|p| p.is_dir()).take(MAX).collect()
}

pub fn push(list: &mut Vec<PathBuf>, path: PathBuf) {
    list.retain(|p| *p != path);
    list.insert(0, path);
    list.truncate(MAX);
    save(list);
}

fn open_projects_path() -> Option<PathBuf> {
    config_dir().map(|d| d.join("open-projects.txt"))
}

/// A project tab to reopen: its folder and editor tabs (with the selected one).
#[derive(Debug, Default, PartialEq)]
pub struct OpenProject {
    pub root: PathBuf,
    pub files: Vec<PathBuf>,
    pub active_file: Option<usize>,
}

/// One line per project: `[* ]root` then `\t[* ]file` per editor tab; `* ` marks the active ones.
fn format_open(list: &[OpenProject], active: usize) -> String {
    let mark = |on: bool| if on { "* " } else { "" };
    let lines: Vec<String> = list
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let mut line = format!("{}{}", mark(i == active), p.root.display());
            for (f, file) in p.files.iter().enumerate() {
                line.push_str(&format!("\t{}{}", mark(p.active_file == Some(f)), file.display()));
            }
            line
        })
        .collect();
    lines.join("\n")
}

fn parse_open(text: &str) -> (Vec<OpenProject>, usize) {
    let unmark = |s: &str| s.strip_prefix("* ").map_or((false, PathBuf::from(s)), |p| (true, PathBuf::from(p)));
    let mut active = 0;
    let mut list = Vec::new();
    for line in text.lines() {
        let mut parts = line.split('\t');
        let (is_active, root) = unmark(parts.next().unwrap_or_default());
        if !root.is_dir() {
            continue;
        }
        let mut project = OpenProject { root, ..OpenProject::default() };
        for (on, file) in parts.map(unmark).filter(|(_, f)| f.is_file()) {
            if on {
                project.active_file = Some(project.files.len());
            }
            project.files.push(file);
        }
        if is_active {
            active = list.len();
        }
        list.push(project);
    }
    (list, active)
}

/// Remembers the open project tabs for "Reopen projects on startup".
pub fn save_open(list: &[OpenProject], active: usize) {
    let Some(file) = open_projects_path() else {
        return;
    };
    if let Some(dir) = file.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let _ = fs::write(file, format_open(list, active));
}

/// The project tabs open at the last quit (those still existing) and the active one's index.
pub fn load_open() -> (Vec<OpenProject>, usize) {
    parse_open(&open_projects_path().and_then(|p| fs::read_to_string(p).ok()).unwrap_or_default())
}

pub fn save(list: &[PathBuf]) {
    let Some(file) = store_path() else {
        return;
    };
    if let Some(dir) = file.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let text: Vec<String> = list.iter().map(|p| p.display().to_string()).collect();
    let _ = fs::write(file, text.join("\n"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_projects_round_trip() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let list = vec![
            OpenProject { root: root.join("src"), files: vec![root.join("src/main.rs"), root.join("src/app.rs")], active_file: Some(1) },
            OpenProject { root: root.clone(), files: Vec::new(), active_file: None },
        ];
        assert_eq!(parse_open(&format_open(&list, 1)), (list, 1));
        // Folders and files that are gone are skipped.
        let text = format!("/no/such/dir\n* {}\t/no/such/file\t* {}", root.display(), root.join("Cargo.toml").display());
        let (list, active) = parse_open(&text);
        assert_eq!((list.len(), active, list[0].files.len(), list[0].active_file), (1, 0, 1, Some(0)));
    }
}
