//! Git integration through the `git` CLI: branch, file status, gutter change
//! markers, commit/push/pull/checkout and the log.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use eframe::egui::{self, Color32};
use similar::{DiffOp, TextDiff};

use crate::{theme, tools};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FileStatus {
    Modified,
    Added,
    Untracked,
    Deleted,
    Renamed,
    Conflict,
}

impl FileStatus {
    pub fn color(self) -> Color32 {
        match self {
            FileStatus::Modified | FileStatus::Renamed => theme::p().file_modified,
            FileStatus::Added => theme::p().file_added,
            FileStatus::Untracked | FileStatus::Conflict => theme::p().file_untracked,
            FileStatus::Deleted => theme::p().text_disabled,
        }
    }

    pub fn letter(self) -> &'static str {
        match self {
            FileStatus::Modified => "M",
            FileStatus::Added => "A",
            FileStatus::Untracked => "U",
            FileStatus::Deleted => "D",
            FileStatus::Renamed => "R",
            FileStatus::Conflict => "C",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ChangeKind {
    Added,
    Modified,
    /// Lines were removed just before `start`.
    Deleted,
}

/// Changed lines of a file against HEAD, zero-based `[start, end)`.
#[derive(Clone, Debug, PartialEq)]
pub struct LineChange {
    pub kind: ChangeKind,
    pub start: u32,
    pub end: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Commit {
    pub hash: String,
    pub author: String,
    pub date: String,
    pub subject: String,
}

/// A merge in progress in one repository (`MERGE_HEAD` exists), for GoLand's
/// Merge/Rebase toolbar widget and the Conflicts dialog.
#[derive(Clone, Debug, PartialEq)]
pub struct MergeState {
    pub repo: PathBuf,
    /// The current branch ("Yours").
    pub ours: String,
    /// The branch being merged in ("Theirs").
    pub theirs: String,
    /// The prepared merge commit message (`MERGE_MSG`).
    pub message: String,
}

#[derive(Default)]
pub struct Snapshot {
    pub branch: Option<String>,
    pub branches: Vec<String>,
    pub statuses: HashMap<PathBuf, FileStatus>,
    pub merges: Vec<MergeState>,
}

enum Msg {
    Snapshot(Snapshot),
    Log(Vec<Commit>),
    Output(String),
    Done,
}

pub struct Git {
    /// Every repository of the project, like GoLand's VCS roots: the one containing
    /// the project folder, plus the repositories below it (a folder of services).
    repos: Vec<PathBuf>,
    /// The current repository (the active file's): its top-level directory, which
    /// may be above the project folder. Branch, log, push/pull and checkout use it.
    top: PathBuf,
    pub is_repo: bool,
    pub branch: Option<String>,
    pub branches: Vec<String>,
    pub statuses: HashMap<PathBuf, FileStatus>,
    /// Repositories in the middle of a merge.
    pub merges: Vec<MergeState>,
    pub log: Vec<Commit>,
    pub output: Vec<String>,
    pub busy: usize,
    /// Bumped whenever status is reloaded, so cached gutter markers are recomputed.
    pub generation: u64,
    /// HEAD contents per file, for gutter markers (`None` = not in HEAD).
    head: HashMap<PathBuf, Option<String>>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
}

impl Git {
    pub fn new(root: &Path, ctx: &egui::Context) -> Self {
        let (tx, rx) = mpsc::channel();
        let repos = find_repos(root);
        let top = repos.first().cloned().unwrap_or_else(|| root.to_owned());
        let mut git = Self {
            is_repo: !repos.is_empty(),
            repos,
            top,
            branch: None,
            branches: Vec::new(),
            statuses: HashMap::new(),
            merges: Vec::new(),
            log: Vec::new(),
            output: Vec::new(),
            busy: 0,
            generation: 0,
            head: HashMap::new(),
            tx,
            rx,
        };
        git.refresh(ctx);
        git
    }

    /// Reloads branch and file status in the background.
    pub fn refresh(&mut self, ctx: &egui::Context) {
        if !self.is_repo {
            return;
        }
        self.head.clear();
        let (tx, ctx, repos, top) = (self.tx.clone(), ctx.clone(), self.repos.clone(), self.top.clone());
        thread::spawn(move || {
            let _ = tx.send(Msg::Snapshot(snapshot(&repos, &top)));
            ctx.request_repaint();
        });
    }

    pub fn load_log(&mut self, ctx: &egui::Context) {
        if !self.is_repo {
            return;
        }
        let (tx, ctx, root) = (self.tx.clone(), ctx.clone(), self.top.clone());
        thread::spawn(move || {
            let out = run(&root, &["log", "-n", "300", "--pretty=format:%h%x1f%an%x1f%ar%x1f%s"]).unwrap_or_default();
            let _ = tx.send(Msg::Log(parse_log(&out)));
            ctx.request_repaint();
        });
    }

    /// Runs `git <args>` in the background, logging its output, then refreshes.
    pub fn run(&mut self, args: Vec<String>, ctx: &egui::Context) {
        self.run_steps(vec![args], ctx);
    }

    /// Runs several git commands in the current repository, stopping at the first failure.
    pub fn run_steps(&mut self, steps: Vec<Vec<String>>, ctx: &egui::Context) {
        let top = self.top.clone();
        self.run_in(top, steps, ctx);
    }

    /// Runs several git commands in `repo`, stopping at the first failure.
    pub fn run_in(&mut self, repo: PathBuf, steps: Vec<Vec<String>>, ctx: &egui::Context) {
        self.busy += 1;
        let (tx, ctx, root) = (self.tx.clone(), ctx.clone(), repo);
        thread::spawn(move || {
            for args in steps {
                let _ = tx.send(Msg::Output(format!("$ git {}", args.join(" "))));
                let mut cmd = Command::new(tools::resolve("git"));
                cmd.current_dir(&root).args(&args);
                let (ok, out, err) = tools::run_capture(&mut cmd);
                for line in out.lines().chain(err.lines()) {
                    let _ = tx.send(Msg::Output(line.to_owned()));
                }
                if !ok {
                    let _ = tx.send(Msg::Output("[failed]".to_owned()));
                    break;
                }
            }
            let _ = tx.send(Msg::Done);
            ctx.request_repaint();
        });
    }

    /// `git show --stat` of one commit, for the log details pane.
    pub fn show_commit(&self, hash: &str) -> String {
        run(&self.top, &["show", "--stat", "--format=commit %H%nAuthor: %an <%ae>%nDate:   %ad%n%n    %s%n%n%b", hash]).unwrap_or_else(|e| e)
    }

    /// Applies finished background work. Returns true when a command completed.
    pub fn poll(&mut self, ctx: &egui::Context) -> bool {
        let mut done = false;
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Snapshot(s) => {
                    self.branch = s.branch;
                    self.branches = s.branches;
                    self.statuses = s.statuses;
                    self.merges = s.merges;
                    self.generation += 1;
                }
                Msg::Log(log) => self.log = log,
                Msg::Output(line) => self.output.push(line),
                Msg::Done => {
                    self.busy = self.busy.saturating_sub(1);
                    done = true;
                }
            }
        }
        if done {
            self.refresh(ctx);
            self.load_log(ctx);
        }
        done
    }

    pub fn status(&self, path: &Path) -> Option<FileStatus> {
        self.statuses.get(path).copied()
    }

    /// The file as committed in HEAD (cached until the next refresh).
    pub fn head_text(&mut self, path: &Path) -> Option<&str> {
        if !self.is_repo {
            return None;
        }
        if !self.head.contains_key(path) {
            let top = self.repo_of(path)?;
            let rel = path.strip_prefix(&top).ok()?.to_string_lossy().replace('\\', "/");
            let text = run(&top, &["show", &format!("HEAD:{rel}")]).ok();
            self.head.insert(path.to_owned(), text);
        }
        self.head.get(path).and_then(|t| t.as_deref())
    }
}

/// One line of `git blame`.
#[derive(Clone, Debug, PartialEq)]
pub struct BlameLine {
    pub hash: String,
    pub author: String,
    pub email: String,
    /// `YYYY-MM-DD`.
    pub date: String,
    /// Unix seconds of the commit (0 when not committed).
    pub time: i64,
    pub summary: String,
}

impl BlameLine {
    pub fn uncommitted(&self) -> bool {
        self.time == 0 && self.date.is_empty()
    }
}

/// What the Annotate column shows, like GoLand's annotation View/Names/Colors options.
#[derive(Clone, Debug, PartialEq, Hash)]
pub struct AnnotateStyle {
    pub author: bool,
    pub date: bool,
    pub revision: bool,
    /// "full", "first", "last", "initials" or "email".
    pub names: String,
    /// "order" (by commit age), "author" or "hide".
    pub colors: String,
    /// Column width in points, set by dragging its edge; 0 = fit the text.
    pub width: u32,
}

impl AnnotateStyle {
    pub fn name(&self, b: &BlameLine) -> String {
        let words: Vec<&str> = b.author.split_whitespace().collect();
        match self.names.as_str() {
            "first" => words.first().copied().unwrap_or_default().to_owned(),
            "last" => words.last().copied().unwrap_or_default().to_owned(),
            "initials" => words.iter().filter_map(|w| w.chars().next()).flat_map(char::to_uppercase).collect(),
            "email" if !b.email.is_empty() => b.email.clone(),
            _ => b.author.clone(),
        }
    }

    /// The column text for one line (empty for lines not committed yet).
    pub fn label(&self, b: &BlameLine) -> String {
        if b.uncommitted() {
            return String::new();
        }
        let mut parts = Vec::new();
        if self.date {
            parts.push(b.date.clone());
        }
        if self.revision {
            parts.push(b.hash.clone());
        }
        if self.author {
            parts.push(self.name(b));
        }
        parts.join("  ")
    }
}

/// The Git author for `root`: `user.name` and `user.email` (repository config wins over global).
pub fn user(root: &Path) -> (String, String) {
    let get = |key: &str| run(root, &["config", "--get", key]).map(|s| s.trim().to_owned()).unwrap_or_default();
    (get("user.name"), get("user.email"))
}

/// The global Git author (`git config --global`).
pub fn global_user() -> (String, String) {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let get = |key: &str| run(&home, &["config", "--global", "--get", key]).map(|s| s.trim().to_owned()).unwrap_or_default();
    (get("user.name"), get("user.email"))
}

/// Sets the author for this repository (`global == false`) or for every repository.
pub fn set_user(root: &Path, global: bool, name: &str, email: &str) -> Result<(), String> {
    let scope = if global { "--global" } else { "--local" };
    run(root, &["config", scope, "user.name", name])?;
    run(root, &["config", scope, "user.email", email])?;
    Ok(())
}

/// Annotate of `path` in the repository at `top`, for use off the UI thread.
pub fn blame_file(top: &Path, path: &Path) -> Result<Vec<BlameLine>, String> {
    let rel = path.strip_prefix(top).map_err(|_| "File is outside the repository".to_owned())?;
    let rel = rel.to_string_lossy().replace('\\', "/");
    run(top, &["blame", "--porcelain", "--", &rel]).map(|out| parse_blame(&out))
}

/// Code Vision "code author" labels: for each declaration `(first, last)` line
/// range, the author of most of its lines, plus "+N" for the others.
pub fn code_authors(blame: &[BlameLine], decls: &[(u32, u32)]) -> Vec<(u32, String)> {
    decls
        .iter()
        .filter_map(|&(first, last)| {
            let mut counts: Vec<(String, usize)> = Vec::new();
            for b in blame.get(first as usize..=(last as usize).min(blame.len().saturating_sub(1)))? {
                let who = if b.author == "Not Committed Yet" { "You".to_owned() } else { b.author.clone() };
                match counts.iter_mut().find(|(a, _)| *a == who) {
                    Some((_, n)) => *n += 1,
                    None => counts.push((who, 1)),
                }
            }
            counts.sort_by_key(|c| std::cmp::Reverse(c.1));
            let (top, _) = counts.first()?;
            let label = if counts.len() > 1 { format!("{top} +{}", counts.len() - 1) } else { top.clone() };
            Some((first, label))
        })
        .collect()
}

impl Git {
    /// The current repository's top-level directory.
    pub fn top(&self) -> PathBuf {
        self.top.clone()
    }

    /// All repositories of the project.
    pub fn repos(&self) -> &[PathBuf] {
        &self.repos
    }

    /// The innermost repository containing `path`.
    pub fn repo_of(&self, path: &Path) -> Option<PathBuf> {
        self.repos.iter().filter(|r| path.starts_with(r)).max_by_key(|r| r.as_os_str().len()).cloned()
    }

    /// Makes the repository of `path` (the active file) current, like GoLand's branch
    /// widget following the selected file when a project has several repositories.
    pub fn follow(&mut self, path: &Path, ctx: &egui::Context) {
        if let Some(repo) = self.repo_of(path).filter(|r| *r != self.top) {
            self.top = repo;
            self.branch = None;
            self.branches.clear();
            self.log.clear();
            self.refresh(ctx);
            self.load_log(ctx);
        }
    }

    /// The merge to show in the toolbar: the current repository's, else any other one's.
    pub fn merge(&self) -> Option<&MergeState> {
        self.merges.iter().find(|m| m.repo == self.top).or_else(|| self.merges.first())
    }

    /// Files whose change means git state changed outside SleepGo (a commit, merge or
    /// checkout in the terminal): each repository's index, HEAD and MERGE_HEAD.
    pub fn state_files(&self) -> Vec<PathBuf> {
        let mut files = Vec::new();
        for repo in &self.repos {
            let dir = repo.join(".git");
            if dir.is_dir() {
                files.extend(["index", "HEAD", "MERGE_HEAD"].map(|f| dir.join(f)));
            }
        }
        files
    }

    /// Display name of the current repository (its folder).
    pub fn repo_name(&self) -> String {
        self.top.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    }

    /// Annotate (git blame) of the file on disk.
    pub fn blame(&self, path: &Path) -> Result<Vec<BlameLine>, String> {
        let top = self.repo_of(path).ok_or_else(|| "File is outside the repository".to_owned())?;
        blame_file(&top, path)
    }
}

pub fn parse_blame(out: &str) -> Vec<BlameLine> {
    use std::collections::HashMap;
    let mut info: HashMap<String, (String, i64, String, String)> = HashMap::new();
    let mut lines = Vec::new();
    let mut current = String::new();
    for line in out.lines() {
        if let Some(text) = line.strip_prefix('\t') {
            let _ = text;
            let (author, time, summary, email) = info.get(&current).cloned().unwrap_or_default();
            let uncommitted = current.chars().all(|c| c == '0');
            lines.push(BlameLine {
                hash: current.chars().take(8).collect(),
                author: if uncommitted { "Not Committed Yet".to_owned() } else { author },
                email: if uncommitted { String::new() } else { email },
                date: if uncommitted { String::new() } else { civil_date(time) },
                time: if uncommitted { 0 } else { time },
                summary,
            });
            continue;
        }
        let mut parts = line.splitn(2, ' ');
        let key = parts.next().unwrap_or_default();
        let value = parts.next().unwrap_or_default().to_owned();
        if key.len() == 40 && key.chars().all(|c| c.is_ascii_hexdigit()) {
            current = key.to_owned();
            info.entry(current.clone()).or_default();
            continue;
        }
        let entry = info.entry(current.clone()).or_default();
        match key {
            "author" => entry.0 = value,
            "author-time" => entry.1 = value.parse().unwrap_or(0),
            "summary" => entry.2 = value,
            "author-mail" => entry.3 = value.trim_matches(|c| c == '<' || c == '>').to_owned(),
            _ => {}
        }
    }
    lines
}

/// Unix seconds to `YYYY-MM-DD` (UTC).
fn civil_date(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

fn run(root: &Path, args: &[&str]) -> Result<String, String> {
    let mut cmd = Command::new(tools::resolve("git"));
    // Reading status must not rewrite the index: SleepGo watches it for outside changes.
    cmd.current_dir(root).args(args).env("GIT_OPTIONAL_LOCKS", "0");
    let (ok, out, err) = tools::run_capture(&mut cmd);
    if ok {
        Ok(out)
    } else {
        Err(err)
    }
}

/// The repositories of a project folder: the one containing it, and every repository
/// below it (GoLand detects these as VCS roots, e.g. one per service).
pub fn find_repos(root: &Path) -> Vec<PathBuf> {
    let mut repos = Vec::new();
    if let Ok(top) = run(root, &["rev-parse", "--show-toplevel"]) {
        let top = PathBuf::from(top.trim());
        // Keep the project's spelling of the path when it is the top itself.
        let top = if top.canonicalize().ok() == root.canonicalize().ok() { root.to_owned() } else { top };
        repos.push(top);
    }
    nested_repos(root, 8, &mut repos);
    repos
}

/// The repositories below a folder (not the folder's own), sorted.
pub fn repos_below(dir: &Path) -> Vec<PathBuf> {
    let mut repos = Vec::new();
    nested_repos(dir, 8, &mut repos);
    repos.sort();
    repos
}

fn nested_repos(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') || matches!(name.as_ref(), "node_modules" | "vendor" | "target") || !entry.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let path = entry.path();
        // `.git` is a folder, or a file in worktrees and submodules.
        if path.join(".git").exists() && !out.contains(&path) {
            out.push(path.clone());
        }
        if depth > 0 {
            nested_repos(&path, depth - 1, out);
        }
    }
}

/// Branches of the current repository and the status of every repository.
fn snapshot(repos: &[PathBuf], current: &Path) -> Snapshot {
    // symbolic-ref also names a branch without commits; a detached HEAD shows its hash.
    let branch =
        run(current, &["symbolic-ref", "--short", "HEAD"]).or_else(|_| run(current, &["rev-parse", "--short", "HEAD"])).ok().map(|s| s.trim().to_owned());
    let branches = run(current, &["branch", "--format=%(refname:short)"]).map(|s| s.lines().map(str::to_owned).collect()).unwrap_or_default();
    let status = |top: &PathBuf| {
        let map = run(top, &["status", "--porcelain=v1", "-z", "--untracked-files=all"]).map(|s| parse_status(&s, top)).unwrap_or_default();
        (map, merge_state(top))
    };
    // A folder of services can hold a hundred repositories: a few at a time.
    let mut statuses = HashMap::new();
    let mut merges = Vec::new();
    let workers = repos.len().clamp(1, 8);
    let chunk = repos.len().div_ceil(workers).max(1);
    thread::scope(|scope| {
        let handles: Vec<_> = repos.chunks(chunk).map(|part| scope.spawn(move || part.iter().map(status).collect::<Vec<_>>())).collect();
        for handle in handles {
            for (map, merge) in handle.join().unwrap_or_default() {
                statuses.extend(map);
                merges.extend(merge);
            }
        }
    });
    Snapshot { branch, branches, statuses, merges }
}

/// The repository's git directory (`.git`, or where a worktree's `.git` file points).
fn git_dir(repo: &Path) -> Option<PathBuf> {
    let dir = repo.join(".git");
    if dir.is_dir() {
        return Some(dir);
    }
    run(repo, &["rev-parse", "--absolute-git-dir"]).ok().map(|s| PathBuf::from(s.trim()))
}

fn merge_state(repo: &Path) -> Option<MergeState> {
    let dir = git_dir(repo)?;
    if !dir.join("MERGE_HEAD").exists() {
        return None;
    }
    let message = std::fs::read_to_string(dir.join("MERGE_MSG")).unwrap_or_default();
    let ours = run(repo, &["symbolic-ref", "--short", "HEAD"]).map(|s| s.trim().to_owned()).unwrap_or_else(|_| "HEAD".to_owned());
    let theirs = merged_name(&message)
        .unwrap_or_else(|| run(repo, &["rev-parse", "--short", "MERGE_HEAD"]).map(|s| s.trim().to_owned()).unwrap_or_else(|_| "MERGE_HEAD".to_owned()));
    Some(MergeState { repo: repo.to_owned(), ours, theirs, message })
}

/// The branch named by git's merge message: `Merge branch 'x' into y`,
/// `Merge remote-tracking branch 'origin/x'`, `Merge commit 'abc'`.
fn merged_name(message: &str) -> Option<String> {
    let first = message.lines().next()?;
    let start = first.find('\'')? + 1;
    let len = first[start..].find('\'')?;
    Some(first[start..start + len].to_owned())
}

/// `git status --porcelain=v1 -z` entries: `XY path\0` (renames add `orig\0`).
pub fn parse_status(out: &str, top: &Path) -> HashMap<PathBuf, FileStatus> {
    let mut map = HashMap::new();
    let mut entries = out.split('\0').filter(|e| !e.is_empty());
    while let Some(entry) = entries.next() {
        if entry.len() < 4 {
            continue;
        }
        let (code, path) = entry.split_at(2);
        let path = top.join(&path[1..]);
        let status = match code {
            "??" => FileStatus::Untracked,
            c if c.contains('U') || c == "AA" || c == "DD" => FileStatus::Conflict,
            c if c.starts_with('R') || c.ends_with('R') => {
                entries.next();
                FileStatus::Renamed
            }
            c if c.contains('D') => FileStatus::Deleted,
            c if c.starts_with('A') => FileStatus::Added,
            _ => FileStatus::Modified,
        };
        map.insert(path, status);
    }
    map
}

fn parse_log(out: &str) -> Vec<Commit> {
    out.lines()
        .filter_map(|l| {
            let mut f = l.split('\x1f');
            Some(Commit {
                hash: f.next()?.to_owned(),
                author: f.next()?.to_owned(),
                date: f.next()?.to_owned(),
                subject: f.next().unwrap_or_default().to_owned(),
            })
        })
        .collect()
}

/// Line changes of `current` against `head`, for the gutter.
pub fn line_changes(head: &str, current: &str) -> Vec<LineChange> {
    let diff = TextDiff::from_lines(head, current);
    diff.ops()
        .iter()
        .filter_map(|op| match *op {
            DiffOp::Insert { new_index, new_len, .. } => {
                Some(vec![LineChange { kind: ChangeKind::Added, start: new_index as u32, end: (new_index + new_len) as u32 }])
            }
            DiffOp::Replace { old_len, new_index, new_len, .. } => {
                // Lines beyond the replaced ones are additions.
                let modified = old_len.min(new_len);
                let mut out = vec![LineChange { kind: ChangeKind::Modified, start: new_index as u32, end: (new_index + modified) as u32 }];
                if new_len > modified {
                    out.push(LineChange { kind: ChangeKind::Added, start: (new_index + modified) as u32, end: (new_index + new_len) as u32 });
                }
                Some(out)
            }
            DiffOp::Delete { new_index, .. } => Some(vec![LineChange { kind: ChangeKind::Deleted, start: new_index as u32, end: new_index as u32 }]),
            DiffOp::Equal { .. } => None,
        })
        .flatten()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_changes_against_head() {
        let head = "a\nb\nc\nd\n";
        let now = "a\nB\nc\nnew\nd\n";
        assert_eq!(
            line_changes("x\n", "y\nz\n"),
            [LineChange { kind: ChangeKind::Modified, start: 0, end: 1 }, LineChange { kind: ChangeKind::Added, start: 1, end: 2 },]
        );
        assert_eq!(
            line_changes(head, now),
            [LineChange { kind: ChangeKind::Modified, start: 1, end: 2 }, LineChange { kind: ChangeKind::Added, start: 3, end: 4 },]
        );
        assert_eq!(line_changes("a\nb\n", "a\n"), [LineChange { kind: ChangeKind::Deleted, start: 1, end: 1 }]);
    }

    #[test]
    fn parses_blame() {
        let out = "1111111111111111111111111111111111111111 1 1 1\nauthor Ana\nauthor-mail <ana@x.io>\nauthor-time 1700000000\nsummary First\n\tpackage a\n0000000000000000000000000000000000000000 2 2 1\nauthor Not Committed Yet\nauthor-time 1700000001\nsummary Version of a.go from a.go\n\tfunc F() {}\n1111111111111111111111111111111111111111 3 3\n\t}\n";
        let b = parse_blame(out);
        assert_eq!(b.len(), 3);
        assert_eq!(
            b[0],
            BlameLine {
                hash: "11111111".into(),
                author: "Ana".into(),
                email: "ana@x.io".into(),
                date: "2023-11-14".into(),
                time: 1_700_000_000,
                summary: "First".into()
            }
        );
        assert_eq!(b[1].author, "Not Committed Yet");
        assert!(b[1].uncommitted());
        let style = AnnotateStyle { author: true, date: true, revision: true, names: "initials".into(), colors: "order".into(), width: 0 };
        assert_eq!(style.label(&b[0]), "2023-11-14  11111111  A");
        assert_eq!(style.label(&b[1]), "");
        let full = BlameLine { author: "Budi Santoso".into(), ..b[0].clone() };
        let name = |n: &str| AnnotateStyle { names: n.into(), ..style.clone() }.name(&full);
        assert_eq!((name("first"), name("last"), name("initials"), name("email")), ("Budi".into(), "Santoso".into(), "BS".into(), "ana@x.io".into()));
        assert_eq!(b[2].summary, "First");
        assert_eq!(civil_date(0), "1970-01-01");
    }

    #[test]
    fn names_the_merged_branch() {
        assert_eq!(
            merged_name("Merge branch 'feature-NSA-51611-add-tls-3party' into tencent-staging\n\n# Conflicts:\n").as_deref(),
            Some("feature-NSA-51611-add-tls-3party")
        );
        assert_eq!(merged_name("Merge remote-tracking branch 'origin/main'\n").as_deref(), Some("origin/main"));
        assert_eq!(merged_name("Merge commit 'abc1234'").as_deref(), Some("abc1234"));
        assert_eq!(merged_name(""), None);
    }

    #[test]
    fn parses_porcelain_status() {
        let top = Path::new("/r");
        let out = " M src/a.go\0?? new.go\0A  added.go\0R  to.go\0from.go\0 D gone.go\0";
        let s = parse_status(out, top);
        assert_eq!(s[&top.join("src/a.go")], FileStatus::Modified);
        assert_eq!(s[&top.join("new.go")], FileStatus::Untracked);
        assert_eq!(s[&top.join("added.go")], FileStatus::Added);
        assert_eq!(s[&top.join("to.go")], FileStatus::Renamed);
        assert_eq!(s[&top.join("gone.go")], FileStatus::Deleted);
        assert_eq!(s.len(), 5);
    }

    /// Uses the git CLI: `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn reads_a_real_repository() {
        let dir = std::env::temp_dir().join(format!("sleepgo-git-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        let git = |args: &[&str]| run(&dir, args).unwrap();
        git(&["init", "-q", "-b", "main"]);
        git(&["config", "user.email", "t@example.com"]);
        git(&["config", "user.name", "T"]);
        std::fs::write(dir.join("a.go"), "package a\n").unwrap();
        git(&["add", "."]);
        git(&["commit", "-q", "-m", "first"]);
        std::fs::write(dir.join("a.go"), "package a\n\nfunc F() {}\n").unwrap();
        std::fs::write(dir.join("b.go"), "package a\n").unwrap();
        let s = snapshot(&find_repos(&dir), &dir);
        assert_eq!(s.branch.as_deref(), Some("main"));
        assert_eq!(s.statuses[&dir.join("a.go")], FileStatus::Modified);
        assert_eq!(s.statuses[&dir.join("b.go")], FileStatus::Untracked);
        assert_eq!(run(&dir, &["show", "HEAD:a.go"]).unwrap(), "package a\n");
        assert_eq!(parse_log(&git(&["log", "--pretty=format:%h%x1f%an%x1f%ar%x1f%s"]))[0].subject, "first");

        // A folder of services, each its own repository (GoLand's VCS roots).
        let services = dir.with_file_name(format!("sleepgo-git-services-{}", std::process::id()));
        for name in ["api", "worker"] {
            let repo = services.join(name);
            std::fs::create_dir_all(&repo).unwrap();
            run(&repo, &["init", "-q", "-b", name]).unwrap();
            std::fs::write(repo.join("main.go"), "package main\n").unwrap();
        }
        let repos = find_repos(&services);
        assert_eq!(repos.len(), 2, "{repos:?}");
        let s = snapshot(&repos, &services.join("worker"));
        assert_eq!(s.branch.as_deref(), Some("worker"));
        assert_eq!(s.statuses[&services.join("api/main.go")], FileStatus::Untracked);
        assert_eq!(s.statuses[&services.join("worker/main.go")], FileStatus::Untracked);
        let _ = std::fs::remove_dir_all(&services);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
