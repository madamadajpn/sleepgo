//! External change detection, the job of GoLand's file watcher (fsnotifier): a background
//! thread polls the open files and the project's folders and reports what changed on disk
//! (edits from the terminal, `git checkout`, an AI agent, another editor).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime};

use eframe::egui;

const INTERVAL: Duration = Duration::from_millis(700);

#[derive(Default)]
struct Watched {
    files: Vec<PathBuf>,
    dirs: Vec<PathBuf>,
    git: Vec<PathBuf>,
}

#[derive(Debug, PartialEq)]
pub enum Change {
    /// Open files whose modification time or existence changed.
    Files(Vec<PathBuf>),
    /// A folder gained or lost entries: the Project tree is stale.
    Tree,
    /// A repository's index, HEAD or MERGE_HEAD changed (commit, merge, checkout outside).
    Git,
}

pub struct Watcher {
    watched: Arc<Mutex<Watched>>,
    rx: Receiver<Change>,
}

fn stamp(path: &PathBuf) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

impl Watcher {
    pub fn start(ctx: &egui::Context) -> Self {
        let watched = Arc::new(Mutex::new(Watched::default()));
        let (tx, rx) = mpsc::channel();
        let shared = Arc::clone(&watched);
        let ctx = ctx.clone();
        thread::spawn(move || {
            let mut files: HashMap<PathBuf, Option<SystemTime>> = HashMap::new();
            let mut dirs: HashMap<PathBuf, Option<SystemTime>> = HashMap::new();
            let mut git: HashMap<PathBuf, Option<SystemTime>> = HashMap::new();
            // Stops with its project (the last other owner of `shared`).
            while Arc::strong_count(&shared) > 1 {
                let (now_files, now_dirs, now_git) = {
                    let w = shared.lock().unwrap_or_else(|e| e.into_inner());
                    (w.files.clone(), w.dirs.clone(), w.git.clone())
                };
                let mut changed = Vec::new();
                files.retain(|p, _| now_files.contains(p));
                for path in now_files {
                    let s = stamp(&path);
                    match files.insert(path.clone(), s) {
                        Some(old) if old != s => changed.push(path),
                        _ => {}
                    }
                }
                dirs.retain(|p, _| now_dirs.contains(p));
                let mut tree = false;
                for dir in now_dirs {
                    let s = stamp(&dir);
                    tree |= dirs.insert(dir, s).is_some_and(|old| old != s);
                }
                git.retain(|p, _| now_git.contains(p));
                let mut git_changed = false;
                for file in now_git {
                    let s = stamp(&file);
                    git_changed |= git.insert(file, s).is_some_and(|old| old != s);
                }
                let mut sent = false;
                if !changed.is_empty() {
                    sent = true;
                    if tx.send(Change::Files(changed)).is_err() {
                        break;
                    }
                }
                if tree {
                    sent = true;
                    if tx.send(Change::Tree).is_err() {
                        break;
                    }
                }
                if git_changed {
                    sent = true;
                    if tx.send(Change::Git).is_err() {
                        break;
                    }
                }
                if sent {
                    ctx.request_repaint();
                }
                thread::sleep(INTERVAL);
            }
        });
        Self { watched, rx }
    }

    /// Sets what to watch: the open files and the folders shown in the Project tree.
    pub fn watch(&self, files: Vec<PathBuf>, dirs: Option<Vec<PathBuf>>) {
        let mut w = self.watched.lock().unwrap_or_else(|e| e.into_inner());
        w.files = files;
        if let Some(dirs) = dirs {
            w.dirs = dirs;
        }
    }

    /// Sets the git state files to watch (see `Git::state_files`).
    pub fn watch_git(&self, files: Vec<PathBuf>) {
        self.watched.lock().unwrap_or_else(|e| e.into_inner()).git = files;
    }

    pub fn poll(&self) -> Vec<Change> {
        self.rx.try_iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_changed_files_and_folders() {
        let dir = std::env::temp_dir().join(format!("sleepgo-watch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.go");
        std::fs::write(&file, "package a\n").unwrap();
        let w = Watcher::start(&egui::Context::default());
        w.watch(vec![file.clone()], Some(vec![dir.clone()]));
        thread::sleep(INTERVAL * 2);
        assert!(w.poll().is_empty());
        // Modification times have one-second resolution on some file systems.
        thread::sleep(Duration::from_millis(1100));
        std::fs::write(&file, "package b\n").unwrap();
        std::fs::write(dir.join("new.go"), "").unwrap();
        thread::sleep(INTERVAL * 3);
        let changes = w.poll();
        assert!(changes.contains(&Change::Files(vec![file])), "{changes:?}");
        assert!(changes.contains(&Change::Tree), "{changes:?}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
