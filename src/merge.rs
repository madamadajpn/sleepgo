//! Three-way merge of a conflicted file, the model behind GoLand's Conflicts dialog and
//! "Merge Revisions" window: the file is split into unchanged runs and changes from the
//! left ("Yours") and right ("Theirs") side against their common base; a change made on
//! both sides differently is a conflict. Changes are applied (») or ignored (✕) one by
//! one into the Result, or in bulk (Apply non-conflicting changes, Resolve Simple Conflicts).

use std::hash::Hash;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::Command;

use similar::{Algorithm, DiffOp};

use crate::tools;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Side {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Equal,
    /// Changed on one side, or the same way on both.
    Change,
    Conflict,
}

/// How a side's text differs from the base, for its color (DIFF_INSERTED/DELETED/MODIFIED).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ChangeType {
    Inserted,
    Deleted,
    Modified,
}

/// A run of whole lines in all three versions plus the Result being built.
#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    pub kind: Kind,
    pub base: String,
    pub left: String,
    pub right: String,
    pub result: String,
    /// The left change still waits to be applied or ignored.
    pub left_pending: bool,
    pub right_pending: bool,
    left_applied: bool,
    right_applied: bool,
}

impl Segment {
    pub fn resolved(&self) -> bool {
        !self.left_pending && !self.right_pending
    }

    pub fn text(&self, side: Side) -> &str {
        match side {
            Side::Left => &self.left,
            Side::Right => &self.right,
        }
    }

    pub fn pending(&self, side: Side) -> bool {
        match side {
            Side::Left => self.left_pending,
            Side::Right => self.right_pending,
        }
    }

    /// Whether `side` changed this run against the base.
    pub fn changed(&self, side: Side) -> bool {
        self.kind != Kind::Equal && self.text(side) != self.base
    }

    pub fn change_type(&self, side: Side) -> ChangeType {
        let text = self.text(side);
        if self.base.is_empty() {
            ChangeType::Inserted
        } else if text.is_empty() {
            ChangeType::Deleted
        } else {
            ChangeType::Modified
        }
    }

    /// Applying `side` appends it (the other side of a conflict is already in the Result).
    pub fn appends(&self, side: Side) -> bool {
        self.kind == Kind::Conflict
            && match side {
                Side::Left => self.right_applied,
                Side::Right => self.left_applied,
            }
    }
}

#[derive(Clone, Debug, Default)]
pub struct MergeModel {
    pub segments: Vec<Segment>,
    undo: Vec<Vec<Segment>>,
}

impl MergeModel {
    /// Starts with the base in the Result, as GoLand does without "Automatically apply
    /// non-conflicting changes".
    pub fn new(base: &str, left: &str, right: &str) -> Self {
        let (b, l, r) = (lines(base), lines(left), lines(right));
        let join = |v: &[&str], range: Range<usize>| v[range].concat();
        let segments = diff3(&b, &l, &r, true)
            .into_iter()
            .map(|piece| match piece {
                Piece::Same(range) => {
                    let text = join(&b, range);
                    Segment {
                        kind: Kind::Equal,
                        base: text.clone(),
                        left: text.clone(),
                        right: text.clone(),
                        result: text,
                        left_pending: false,
                        right_pending: false,
                        left_applied: false,
                        right_applied: false,
                    }
                }
                Piece::Diff { base, left, right } => {
                    let (base, left, right) = (join(&b, base), join(&l, left), join(&r, right));
                    let kind = if left != base && right != base && left != right { Kind::Conflict } else { Kind::Change };
                    Segment {
                        kind,
                        left_pending: left != base,
                        right_pending: right != base,
                        result: base.clone(),
                        base,
                        left,
                        right,
                        left_applied: false,
                        right_applied: false,
                    }
                }
            })
            .collect();
        Self { segments, undo: Vec::new() }
    }

    pub fn result(&self) -> String {
        self.segments.iter().map(|s| s.result.as_str()).collect()
    }

    /// Unresolved (changes, conflicts), for "3 changes, 1 conflict".
    pub fn counts(&self) -> (usize, usize) {
        let open = self.segments.iter().filter(|s| !s.resolved());
        let (conflicts, changes): (Vec<&Segment>, Vec<&Segment>) = open.partition(|s| s.kind == Kind::Conflict);
        (changes.len(), conflicts.len())
    }

    pub fn all_resolved(&self) -> bool {
        self.segments.iter().all(Segment::resolved)
    }

    /// Whether anything was applied, ignored or edited.
    pub fn touched(&self) -> bool {
        !self.undo.is_empty() || self.segments.iter().any(|s| s.result != s.base)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn undo(&mut self) {
        if let Some(prev) = self.undo.pop() {
            self.segments = prev;
        }
    }

    fn checkpoint(&mut self) {
        self.undo.push(self.segments.clone());
    }

    /// » / «: takes `side`'s text into the Result (appends it for the second side of a conflict).
    pub fn apply(&mut self, i: usize, side: Side) {
        self.checkpoint();
        self.apply_quiet(i, side);
    }

    fn apply_quiet(&mut self, i: usize, side: Side) {
        let s = &mut self.segments[i];
        if !s.pending(side) {
            return;
        }
        let text = s.text(side).to_owned();
        if s.appends(side) {
            s.result.push_str(&text);
        } else {
            s.result = text;
        }
        match side {
            Side::Left => (s.left_pending, s.left_applied) = (false, true),
            Side::Right => (s.right_pending, s.right_applied) = (false, true),
        }
        // The same change on both sides is applied once.
        if s.kind == Kind::Change && s.left == s.right {
            (s.left_pending, s.right_pending) = (false, false);
        }
    }

    /// ✕: leaves `side`'s change out of the Result.
    pub fn ignore(&mut self, i: usize, side: Side) {
        self.checkpoint();
        let s = &mut self.segments[i];
        match side {
            Side::Left => s.left_pending = false,
            Side::Right => s.right_pending = false,
        }
        if s.kind == Kind::Change && s.left == s.right {
            (s.left_pending, s.right_pending) = (false, false);
        }
    }

    /// Apply non-conflicting changes: from one side, or from both (`None`, "All").
    pub fn apply_non_conflicting(&mut self, only: Option<Side>) -> usize {
        let todo: Vec<(usize, Side)> = self
            .segments
            .iter()
            .enumerate()
            .filter(|(_, s)| s.kind == Kind::Change)
            .flat_map(|(i, s)| [Side::Left, Side::Right].into_iter().filter(move |&side| s.pending(side)).map(move |side| (i, side)))
            .filter(|(_, side)| only.is_none_or(|o| o == *side))
            .collect();
        if !todo.is_empty() {
            self.checkpoint();
        }
        for &(i, side) in &todo {
            self.apply_quiet(i, side);
        }
        todo.len()
    }

    pub fn has_non_conflicting(&self, only: Option<Side>) -> bool {
        self.segments
            .iter()
            .any(|s| s.kind == Kind::Change && [Side::Left, Side::Right].into_iter().any(|side| s.pending(side) && only.is_none_or(|o| o == side)))
    }

    /// A conflict whose two changes touch different words: merged without asking.
    pub fn simple(&self, i: usize) -> Option<String> {
        let s = &self.segments[i];
        (s.kind == Kind::Conflict && s.left_pending && s.right_pending).then(|| merge_words(&s.base, &s.left, &s.right)).flatten()
    }

    pub fn has_simple(&self) -> bool {
        (0..self.segments.len()).any(|i| self.simple(i).is_some())
    }

    /// The magic wand on one conflict ("Resolve Automatically").
    pub fn resolve(&mut self, i: usize) -> bool {
        let Some(text) = self.simple(i) else {
            return false;
        };
        self.checkpoint();
        let s = &mut self.segments[i];
        s.result = text;
        (s.left_pending, s.right_pending, s.left_applied, s.right_applied) = (false, false, true, true);
        true
    }

    /// Resolve Simple Conflicts: every conflict that can be merged word by word.
    pub fn resolve_simple(&mut self) -> usize {
        let todo: Vec<(usize, String)> = (0..self.segments.len()).filter_map(|i| self.simple(i).map(|t| (i, t))).collect();
        if !todo.is_empty() {
            self.checkpoint();
        }
        for (i, text) in &todo {
            let s = &mut self.segments[*i];
            s.result = text.clone();
            (s.left_pending, s.right_pending, s.left_applied, s.right_applied) = (false, false, true, true);
        }
        todo.len()
    }
}

/// Lines with their line breaks.
pub fn lines(text: &str) -> Vec<&str> {
    text.split_inclusive('\n').collect()
}

/// A run of the base that both sides kept, or a base range with what each side made of it.
#[derive(Debug, PartialEq)]
enum Piece {
    Same(Range<usize>),
    Diff { base: Range<usize>, left: Range<usize>, right: Range<usize> },
}

/// Changed base ranges of `other`: (base range, other range).
fn hunks<T: Hash + Eq + Ord>(base: &[T], other: &[T]) -> Vec<(Range<usize>, Range<usize>)> {
    similar::capture_diff_slices(Algorithm::Myers, base, other)
        .into_iter()
        .filter(|op| !matches!(op, DiffOp::Equal { .. }))
        .map(|op| (op.old_range(), op.new_range()))
        .collect()
}

/// diff3: groups the changes of both sides by the base lines they touch. With
/// `touching`, changes that only meet (adjacent lines) form one group, as git does;
/// otherwise only overlapping changes and insertions at the same place do.
fn diff3<T: Hash + Eq + Ord>(base: &[T], left: &[T], right: &[T], touching: bool) -> Vec<Piece> {
    let mut events: Vec<(Range<usize>, Range<usize>, Side)> = hunks(base, left).into_iter().map(|(b, o)| (b, o, Side::Left)).collect();
    events.extend(hunks(base, right).into_iter().map(|(b, o)| (b, o, Side::Right)));
    events.sort_by_key(|(b, _, _)| (b.start, b.end));
    let mut out = Vec::new();
    let (mut b, mut l, mut r) = (0, 0, 0);
    let mut k = 0;
    while k < events.len() {
        let start = events[k].0.start;
        if start > b {
            out.push(Piece::Same(b..start));
            (l, r) = (l + start - b, r + start - b);
            b = start;
        }
        let mut end = events[k].0.end;
        let mut insert_at = (events[k].0.is_empty()).then_some(end);
        let (mut dl, mut dr) = (0isize, 0isize);
        loop {
            let (range, other, side) = &events[k];
            let delta = other.len() as isize - range.len() as isize;
            match side {
                Side::Left => dl += delta,
                Side::Right => dr += delta,
            }
            end = end.max(range.end);
            if range.is_empty() {
                insert_at = Some(range.end);
            }
            k += 1;
            let Some((next, _, _)) = events.get(k) else {
                break;
            };
            let joins = next.start < end || (next.start == end && (touching || next.is_empty() || insert_at == Some(end)));
            if !joins {
                break;
            }
        }
        let len = end - b;
        let (le, re) = ((l + len).saturating_add_signed(dl), (r + len).saturating_add_signed(dr));
        out.push(Piece::Diff { base: b..end, left: l..le, right: r..re });
        (b, l, r) = (end, le, re);
    }
    if b < base.len() {
        out.push(Piece::Same(b..base.len()));
    }
    out
}

/// Words, runs of spaces and single symbols. Dots stay inside words so a version such
/// as `1.26.6` is one token and is never merged digit by digit.
fn tokens(text: &str) -> Vec<&str> {
    let class = |c: char| {
        if c.is_alphanumeric() || c == '_' || c == '.' {
            0
        } else if c == '\n' {
            1
        } else if c.is_whitespace() {
            2
        } else {
            3
        }
    };
    let mut out = Vec::new();
    let mut start = 0;
    let mut prev: Option<u8> = None;
    for (i, c) in text.char_indices() {
        let k = class(c);
        // Newlines and symbols are single tokens.
        if prev.is_some_and(|p| p != k || k == 1 || k == 3) {
            out.push(&text[start..i]);
            start = i;
        }
        prev = Some(k);
    }
    if start < text.len() {
        out.push(&text[start..]);
    }
    out
}

/// Merges two edits of `base` when they change different words; `None` when they overlap.
fn merge_words(base: &str, left: &str, right: &str) -> Option<String> {
    let (b, l, r) = (tokens(base), tokens(left), tokens(right));
    let mut out = String::new();
    for piece in diff3(&b, &l, &r, false) {
        match piece {
            Piece::Same(range) => out.push_str(&b[range].concat()),
            Piece::Diff { base, left, right } => {
                let (lt, rt) = (l[left].concat(), r[right].concat());
                let bt = b[base].concat();
                if lt == bt {
                    out.push_str(&rt);
                } else if rt == bt || lt == rt {
                    out.push_str(&lt);
                } else {
                    return None;
                }
            }
        }
    }
    Some(out)
}

// ---- git: the conflicted files of a repository ----

/// The three versions of a conflicted file (`None`: the file is absent in that version).
#[derive(Clone, Debug, Default)]
pub struct Versions {
    pub base: Option<String>,
    pub ours: Option<String>,
    pub theirs: Option<String>,
}

impl Versions {
    pub fn binary(&self) -> bool {
        [&self.base, &self.ours, &self.theirs].iter().any(|v| v.as_deref().is_some_and(|t| t.contains('\0')))
    }
}

fn git(repo: &Path, args: &[&str]) -> Result<String, String> {
    let mut cmd = Command::new(tools::resolve("git"));
    cmd.current_dir(repo).args(args);
    let (ok, out, err) = tools::run_capture(&mut cmd);
    if ok {
        Ok(out)
    } else {
        Err(err.trim().to_owned())
    }
}

/// Unmerged files of `repo` with their stages (`git ls-files -u`), sorted by path.
pub fn conflicted_files(repo: &Path) -> Result<Vec<(PathBuf, Versions)>, String> {
    let out = git(repo, &["ls-files", "-u", "-z"])?;
    let mut files: Vec<(PathBuf, [Option<String>; 3])> = Vec::new();
    for entry in out.split('\0').filter(|e| !e.is_empty()) {
        // <mode> <object> <stage>\t<path>
        let Some((meta, path)) = entry.split_once('\t') else {
            continue;
        };
        let mut f = meta.split(' ');
        let (Some(_), Some(object), Some(stage)) = (f.next(), f.next(), f.next()) else {
            continue;
        };
        let Ok(stage @ 1..=3) = stage.parse::<usize>() else {
            continue;
        };
        let path = repo.join(path);
        let i = match files.iter().position(|(p, _)| *p == path) {
            Some(i) => i,
            None => {
                files.push((path, [None, None, None]));
                files.len() - 1
            }
        };
        files[i].1[stage - 1] = Some(object.to_owned());
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    files
        .into_iter()
        .map(|(path, [base, ours, theirs])| {
            let blob = |o: Option<String>| o.map(|o| git(repo, &["cat-file", "blob", &o])).transpose();
            Ok((path, Versions { base: blob(base)?, ours: blob(ours)?, theirs: blob(theirs)? }))
        })
        .collect()
}

/// Commits of one side that touched `path` since the merge base, for "Show Details".
pub fn side_commits(repo: &Path, path: &Path, side: Side) -> String {
    let rev = match side {
        Side::Left => "MERGE_HEAD..HEAD",
        Side::Right => "HEAD..MERGE_HEAD",
    };
    let rel = path.strip_prefix(repo).unwrap_or(path).to_string_lossy().into_owned();
    git(repo, &["log", "-n", "50", "--format=%h  %an  %ar  %s", rev, "--", &rel]).unwrap_or_else(|e| e)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_changes_and_conflicts() {
        let base = "module m\n\ngo 1.26.6\n\nrequire (\n\ta v1\n\tb v1\n)\n";
        let left = "module m\n\ngo 1.26.9\n\nrequire (\n\ta v1\n\tb v2\n)\n";
        let right = "module m\n\ngo 1.27.3\n\nrequire (\n\ta v1\n\tb v1\n\tc v1\n)\n";
        let m = MergeModel::new(base, left, right);
        let kinds: Vec<Kind> = m.segments.iter().map(|s| s.kind).collect();
        // go line: conflict; b v2 (left) and the new c line (right) touch: conflict too.
        assert_eq!(kinds, [Kind::Equal, Kind::Conflict, Kind::Equal, Kind::Conflict, Kind::Equal]);
        assert_eq!(m.segments[1].left, "go 1.26.9\n");
        assert_eq!(m.segments[1].right, "go 1.27.3\n");
        assert_eq!(m.result(), base);
        assert_eq!(m.counts(), (0, 2));
        // The versions never merge digit by digit; adjacent line edits do.
        assert!(m.simple(1).is_none());
        assert_eq!(m.simple(3).as_deref(), Some("\tb v2\n\tc v1\n"));
    }

    #[test]
    fn applies_ignores_appends_and_undoes() {
        let base = "a\nb\nc\nd\ne\n";
        let left = "a\nB\nc\nd\nE1\n";
        let right = "a\nb\nc\nD\nE2\n";
        let mut m = MergeModel::new(base, left, right);
        let kinds: Vec<Kind> = m.segments.iter().map(|s| s.kind).collect();
        assert_eq!(kinds, [Kind::Equal, Kind::Change, Kind::Equal, Kind::Conflict]);
        assert_eq!(m.counts(), (1, 1));
        assert_eq!(m.segments[3].right, "D\nE2\n");
        assert_eq!(m.apply_non_conflicting(Some(Side::Right)), 0);
        assert_eq!(m.apply_non_conflicting(None), 1);
        assert_eq!(m.result(), "a\nB\nc\nd\ne\n");
        m.apply(3, Side::Left);
        assert!(m.segments[3].appends(Side::Right));
        m.apply(3, Side::Right);
        assert_eq!(m.result(), "a\nB\nc\nd\nE1\nD\nE2\n");
        assert!(m.all_resolved());
        m.undo();
        m.ignore(3, Side::Right);
        assert_eq!(m.result(), "a\nB\nc\nd\nE1\n");
        assert!(m.all_resolved() && m.touched());
    }

    #[test]
    fn same_change_on_both_sides_is_one_change() {
        let mut m = MergeModel::new("x\ny\n", "x\nz\n", "x\nz\n");
        assert_eq!(m.counts(), (1, 0));
        m.apply(1, Side::Right);
        assert!(m.all_resolved());
        assert_eq!(m.result(), "x\nz\n");
    }

    #[test]
    fn resolves_word_level_conflicts() {
        let base = "\tdb.Connect(host, 5432)\n";
        let left = "\tdb.Connect(primaryHost, 5432)\n";
        let right = "\tdb.Connect(host, 6432)\n";
        let mut m = MergeModel::new(base, left, right);
        assert_eq!(m.counts(), (0, 1));
        assert!(m.has_simple());
        assert_eq!(m.resolve_simple(), 1);
        assert_eq!(m.result(), "\tdb.Connect(primaryHost, 6432)\n");
        // Both rename the same word: a real conflict.
        let m = MergeModel::new(base, "\tdb.Connect(a, 5432)\n", "\tdb.Connect(b, 5432)\n");
        assert!(!m.has_simple());
    }

    #[test]
    fn insertions_and_deletions() {
        // Left deletes a line, right inserts one elsewhere.
        let mut m = MergeModel::new("a\nb\nc\nd\n", "a\nc\nd\n", "a\nb\nc\nd\nnew\n");
        assert_eq!(m.counts(), (2, 0));
        assert_eq!(m.segments[1].change_type(Side::Left), ChangeType::Deleted);
        assert_eq!(m.segments.last().unwrap().change_type(Side::Right), ChangeType::Inserted);
        m.apply_non_conflicting(None);
        assert_eq!(m.result(), "a\nc\nd\nnew\n");
        // Both insert at the same place: conflict.
        let m = MergeModel::new("a\n", "a\nl\n", "a\nr\n");
        assert_eq!(m.counts(), (0, 1));
        assert!(m.segments[1].base.is_empty());
        // A file without a final newline.
        let m = MergeModel::new("a\nb", "a\nB", "a\nb");
        assert_eq!(m.segments[1].left, "B");
    }

    /// Uses the git CLI: `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn reads_conflicted_files() {
        let dir = std::env::temp_dir().join(format!("sleepgo-merge-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let g = |args: &[&str]| git(&dir, args);
        g(&["init", "-q", "-b", "main"]).unwrap();
        g(&["config", "user.email", "t@example.com"]).unwrap();
        g(&["config", "user.name", "T"]).unwrap();
        std::fs::write(dir.join("go.mod"), "module m\n\ngo 1.26.6\n").unwrap();
        std::fs::write(dir.join("gone.go"), "package m\n").unwrap();
        g(&["add", "."]).unwrap();
        g(&["commit", "-q", "-m", "base"]).unwrap();
        g(&["checkout", "-q", "-b", "feature"]).unwrap();
        std::fs::write(dir.join("go.mod"), "module m\n\ngo 1.27.3\n").unwrap();
        std::fs::write(dir.join("gone.go"), "package m\n\nfunc F() {}\n").unwrap();
        g(&["commit", "-q", "-am", "feature"]).unwrap();
        g(&["checkout", "-q", "main"]).unwrap();
        std::fs::write(dir.join("go.mod"), "module m\n\ngo 1.26.9\n").unwrap();
        g(&["rm", "-q", "gone.go"]).unwrap();
        g(&["commit", "-q", "-am", "main"]).unwrap();
        assert!(g(&["merge", "feature"]).is_err());
        let files = conflicted_files(&dir).unwrap();
        assert_eq!(files.len(), 2, "{files:?}");
        assert_eq!(files[0].0, dir.join("go.mod"));
        assert_eq!(files[0].1.ours.as_deref(), Some("module m\n\ngo 1.26.9\n"));
        assert_eq!(files[0].1.theirs.as_deref(), Some("module m\n\ngo 1.27.3\n"));
        assert_eq!(files[0].1.base.as_deref(), Some("module m\n\ngo 1.26.6\n"));
        assert!(files[1].1.ours.is_none() && files[1].1.theirs.is_some());
        assert!(side_commits(&dir, &dir.join("go.mod"), Side::Right).contains("feature"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
