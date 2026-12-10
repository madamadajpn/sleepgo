//! Find/replace in a file and Find in Files.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::thread;

use eframe::egui;
use regex::{NoExpand, Regex, RegexBuilder};

use crate::highlight::{Highlighter, Kind};

const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_HITS: usize = 5000;

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Options {
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
}

pub fn build(query: &str, opts: Options) -> Result<Regex, String> {
    let pattern = if opts.regex { query.to_owned() } else { regex::escape(query) };
    let pattern = if opts.whole_word { format!(r"\b(?:{pattern})\b") } else { pattern };
    RegexBuilder::new(&pattern).case_insensitive(!opts.case_sensitive).multi_line(true).build().map_err(|e| e.to_string())
}

/// Char ranges of all matches in `text`.
pub fn find_all(text: &str, query: &str, opts: Options) -> Result<Vec<(usize, usize)>, String> {
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let re = build(query, opts)?;
    let mut out = Vec::new();
    let (mut byte, mut chars) = (0, 0);
    for m in re.find_iter(text).filter(|m| !m.is_empty()) {
        chars += text[byte..m.start()].chars().count();
        let len = m.as_str().chars().count();
        out.push((chars, chars + len));
        chars += len;
        byte = m.end();
    }
    Ok(out)
}

/// Replaces every match; `$1` group references work in regex mode.
pub fn replace_all(text: &str, query: &str, replacement: &str, opts: Options) -> Result<String, String> {
    let re = build(query, opts)?;
    Ok(if opts.regex { re.replace_all(text, replacement).into_owned() } else { re.replace_all(text, NoExpand(replacement)).into_owned() })
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub path: PathBuf,
    /// Zero-based line and char column.
    pub line: u32,
    pub col: u32,
    pub preview: String,
}

pub fn search_files(files: &[PathBuf], query: &str, opts: Options) -> Result<Vec<Hit>, String> {
    let re = build(query, opts)?;
    let mut hits = Vec::new();
    for path in files {
        if std::fs::metadata(path).map_or(true, |m| m.len() > MAX_FILE_BYTES) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(path) else {
            continue;
        };
        for (line_no, line) in text.lines().enumerate() {
            if let Some(m) = re.find(line) {
                hits.push(Hit {
                    path: path.clone(),
                    line: line_no as u32,
                    col: line[..m.start()].chars().count() as u32,
                    preview: line.trim().chars().take(200).collect(),
                });
                if hits.len() >= MAX_HITS {
                    return Ok(hits);
                }
            }
        }
    }
    Ok(hits)
}

/// Where a match may be, like GoLand's Find in Files filter (Go files only;
/// other files count as "code").
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Context {
    #[default]
    Anywhere,
    InComments,
    InStrings,
    ExceptComments,
    ExceptStrings,
    ExceptCommentsAndStrings,
}

impl Context {
    pub const ALL: [Context; 6] =
        [Context::Anywhere, Context::InComments, Context::InStrings, Context::ExceptComments, Context::ExceptStrings, Context::ExceptCommentsAndStrings];

    pub fn title(self) -> &'static str {
        match self {
            Context::Anywhere => "Anywhere",
            Context::InComments => "In Comments",
            Context::InStrings => "In String Literals",
            Context::ExceptComments => "Except Comments",
            Context::ExceptStrings => "Except String Literals",
            Context::ExceptCommentsAndStrings => "Except Comments and String Literals",
        }
    }

    fn allows(self, kind: Option<Kind>) -> bool {
        let comment = kind == Some(Kind::Comment);
        let string = kind == Some(Kind::String);
        match self {
            Context::Anywhere => true,
            Context::InComments => comment,
            Context::InStrings => string,
            Context::ExceptComments => !comment,
            Context::ExceptStrings => !string,
            Context::ExceptCommentsAndStrings => !comment && !string,
        }
    }
}

/// A Find in Files query.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Query {
    pub text: String,
    pub opts: Options,
    pub context: Context,
    /// File mask like `*.go, !*_test.go`; None = all files.
    pub mask: Option<String>,
}

/// One result row: a line with one or more matches.
#[derive(Clone, Debug, PartialEq)]
pub struct LineHit {
    pub path: PathBuf,
    /// Zero-based line; char column of the first match in the full line.
    pub line: u32,
    pub col: u32,
    /// The line without leading whitespace (at most 300 chars).
    pub preview: String,
    /// Leading whitespace chars removed from `preview`.
    pub trim: usize,
    /// Match char ranges within `preview`.
    pub ranges: Vec<(usize, usize)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Results {
    pub hits: Vec<LineHit>,
    pub matches: usize,
    pub files: usize,
    /// Stopped at the match limit ("5000+ matches").
    pub truncated: bool,
}

const MAX_MATCHES: usize = 5000;
const PREVIEW_CHARS: usize = 300;

/// Glob with `*` and `?` against a file name.
fn glob(pattern: &str, name: &str) -> bool {
    let (p, n): (Vec<char>, Vec<char>) = (pattern.chars().collect(), name.chars().collect());
    let (mut pi, mut ni, mut star, mut mark) = (0, 0, None, 0);
    while ni < n.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == n[ni]) {
            pi += 1;
            ni += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ni;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ni = mark;
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|&c| c == '*')
}

/// `*.go, *.mod, !*_test.go`: any include must match and no `!` exclude may.
pub fn mask_matches(mask: &str, name: &str) -> bool {
    let parts: Vec<&str> = mask.split([',', ';']).map(str::trim).filter(|p| !p.is_empty()).collect();
    let (excludes, includes): (Vec<&str>, Vec<&str>) = parts.into_iter().partition(|p| p.starts_with('!'));
    (includes.is_empty() || includes.iter().any(|p| glob(p, name))) && !excludes.iter().any(|p| glob(&p[1..], name))
}

/// Token kinds of a Go file, to apply a `Context` filter.
struct Kinds(Vec<(usize, usize, Kind)>);

impl Kinds {
    fn of(path: &Path, text: &str, context: Context) -> Self {
        let go = path.extension().is_some_and(|e| e == "go");
        Kinds(if go && context != Context::Anywhere { Highlighter::new().spans(text) } else { Vec::new() })
    }

    fn at(&self, byte: usize) -> Option<Kind> {
        let i = self.0.partition_point(|s| s.0 <= byte);
        i.checked_sub(1).map(|i| self.0[i]).filter(|s| byte < s.1).map(|s| s.2)
    }
}

/// Matches of `q` in `text` that pass its context filter.
fn matches<'t>(re: &Regex, text: &'t str, path: &Path, q: &Query) -> Vec<regex::Match<'t>> {
    let kinds = Kinds::of(path, text, q.context);
    re.find_iter(text).filter(|m| !m.is_empty() && q.context.allows(kinds.at(m.start()))).collect()
}

/// Groups the matches of one file into result rows.
fn line_hits(path: &Path, text: &str, found: &[regex::Match]) -> Vec<LineHit> {
    let mut hits: Vec<LineHit> = Vec::new();
    let (mut line, mut line_start, mut scanned) = (0u32, 0usize, 0usize);
    for m in found {
        for (i, b) in text[scanned..m.start()].bytes().enumerate() {
            if b == b'\n' {
                line += 1;
                line_start = scanned + i + 1;
            }
        }
        scanned = m.start();
        let line_end = text[line_start..].find('\n').map_or(text.len(), |i| line_start + i);
        let full = &text[line_start..line_end];
        let trim = full.chars().take_while(|c| c.is_whitespace()).count();
        let start = text[line_start..m.start()].chars().count();
        let end = start + text[m.start()..m.end().min(line_end)].chars().count();
        let range = (start.saturating_sub(trim), end.saturating_sub(trim).min(PREVIEW_CHARS));
        match hits.last_mut() {
            Some(h) if h.line == line => h.ranges.push(range),
            _ => hits.push(LineHit {
                path: path.to_owned(),
                line,
                col: start as u32,
                preview: full.chars().skip(trim).take(PREVIEW_CHARS).collect(),
                trim,
                ranges: vec![range],
            }),
        }
    }
    hits
}

fn read(path: &Path, unsaved: &HashMap<PathBuf, String>) -> Option<String> {
    if let Some(text) = unsaved.get(path) {
        return Some(text.clone());
    }
    if std::fs::metadata(path).map_or(true, |m| m.len() > MAX_FILE_BYTES) {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

/// Searches `files` (unsaved editor text wins over the disk).
pub fn search(files: &[PathBuf], q: &Query, unsaved: &HashMap<PathBuf, String>) -> Result<Results, String> {
    if q.text.is_empty() {
        return Ok(Results::default());
    }
    let re = build(&q.text, q.opts)?;
    let mut out = Results::default();
    for path in files {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if q.mask.as_deref().is_some_and(|m| !mask_matches(m, &name)) {
            continue;
        }
        let Some(text) = read(path, unsaved) else {
            continue;
        };
        let found = matches(&re, &text, path, q);
        if found.is_empty() {
            continue;
        }
        let room = MAX_MATCHES - out.matches;
        let found = &found[..found.len().min(room)];
        out.matches += found.len();
        out.files += 1;
        out.hits.extend(line_hits(path, &text, found));
        if out.matches >= MAX_MATCHES {
            out.truncated = true;
            break;
        }
    }
    Ok(out)
}

/// Keeps the case pattern of `matched` (UPPER, Capitalized, lower) in `replacement`.
pub fn preserve_case(matched: &str, replacement: &str) -> String {
    let letters: Vec<char> = matched.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.len() > 1 && letters.iter().all(|c| c.is_uppercase()) {
        return replacement.to_uppercase();
    }
    let mut chars = replacement.chars();
    match (matched.chars().next(), chars.next()) {
        (Some(m), Some(r)) if m.is_uppercase() => r.to_uppercase().chain(chars).collect(),
        (Some(m), Some(r)) if m.is_lowercase() => r.to_lowercase().chain(chars).collect(),
        _ => replacement.to_owned(),
    }
}

/// Replaces the matches of `q` in `text` (only on `line` when given).
/// Returns the new text and the number of replacements.
pub fn replace_in(text: &str, path: &Path, q: &Query, replacement: &str, keep_case: bool, line: Option<u32>) -> Result<(String, usize), String> {
    let re = build(&q.text, q.opts)?;
    let found = matches(&re, text, path, q);
    let mut out = String::with_capacity(text.len());
    let (mut last, mut count) = (0, 0);
    for m in found {
        if let Some(line) = line {
            if text[..m.start()].matches('\n').count() as u32 != line {
                continue;
            }
        }
        let mut with = String::new();
        if q.opts.regex {
            if let Some(caps) = re.captures_at(text, m.start()) {
                caps.expand(replacement, &mut with);
            }
        } else {
            with.push_str(replacement);
        }
        if keep_case {
            with = preserve_case(m.as_str(), &with);
        }
        out.push_str(&text[last..m.start()]);
        out.push_str(&with);
        last = m.end();
        count += 1;
    }
    out.push_str(&text[last..]);
    Ok((out, count))
}

/// Find in Files running in the background.
#[derive(Default)]
pub struct FindInFiles {
    pub query: String,
    pub opts: Options,
    pub hits: Vec<Hit>,
    pub error: Option<String>,
    rx: Option<Receiver<Result<Vec<Hit>, String>>>,
}

impl FindInFiles {
    pub fn running(&self) -> bool {
        self.rx.is_some()
    }

    pub fn start(&mut self, files: Vec<PathBuf>, ctx: &egui::Context) {
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let (query, opts, ctx) = (self.query.clone(), self.opts, ctx.clone());
        thread::spawn(move || {
            let _ = tx.send(search_files(&files, &query, opts));
            ctx.request_repaint();
        });
    }

    /// Returns true when a search has just finished.
    pub fn poll(&mut self) -> bool {
        let Some(result) = self.rx.as_ref().and_then(|rx| rx.try_recv().ok()) else {
            return false;
        };
        self.rx = None;
        match result {
            Ok(hits) => {
                self.hits = hits;
                self.error = None;
            }
            Err(e) => self.error = Some(e),
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_and_replaces() {
        let text = "Foo foo food\nfoo.bar";
        let o = Options::default();
        assert_eq!(find_all(text, "foo", o).unwrap(), [(0, 3), (4, 7), (8, 11), (13, 16)]);
        let case = Options { case_sensitive: true, ..o };
        assert_eq!(find_all(text, "foo", case).unwrap().len(), 3);
        let word = Options { whole_word: true, ..o };
        assert_eq!(find_all(text, "foo", word).unwrap().len(), 3);
        assert_eq!(find_all("é foo", "foo", o).unwrap(), [(2, 5)]);
        let re = Options { regex: true, ..o };
        assert_eq!(replace_all("a1 b22", r"(\w)(\d+)", "$2$1", re).unwrap(), "1a 22b");
        assert_eq!(replace_all("a.b", ".", "$x", o).unwrap(), "a$xb");
        assert!(find_all("x", "(", re).is_err());
    }

    #[test]
    fn masks() {
        assert!(mask_matches("*.go", "main.go"));
        assert!(!mask_matches("*.go", "go.mod"));
        assert!(mask_matches("*.go, go.?od", "go.mod"));
        assert!(!mask_matches("*.go, !*_test.go", "a_test.go"));
        assert!(mask_matches("!*_test.go", "README.md"));
        assert!(mask_matches("", "x"));
    }

    #[test]
    fn line_hits_with_context_and_ranges() {
        let dir = std::env::temp_dir().join(format!("sleepgo-fif-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.go");
        std::fs::write(&file, "package a\n\n// user user\nfunc f() { user := \"user\" }\n").unwrap();
        let files = vec![file.clone()];
        let q = Query { text: "user".into(), ..Query::default() };
        let r = search(&files, &q, &HashMap::new()).unwrap();
        assert_eq!((r.matches, r.files, r.hits.len()), (4, 1, 2));
        assert_eq!(r.hits[0].preview, "// user user");
        assert_eq!(r.hits[0].ranges, [(3, 7), (8, 12)]);
        assert_eq!((r.hits[1].line, r.hits[1].col), (3, 11));
        let in_comments = Query { context: Context::InComments, ..q.clone() };
        assert_eq!(search(&files, &in_comments, &HashMap::new()).unwrap().matches, 2);
        let code = Query { context: Context::ExceptCommentsAndStrings, ..q.clone() };
        assert_eq!(search(&files, &code, &HashMap::new()).unwrap().matches, 1);
        let masked = Query { mask: Some("*.mod".into()), ..q.clone() };
        assert_eq!(search(&files, &masked, &HashMap::new()).unwrap().matches, 0);
        let unsaved = HashMap::from([(file.clone(), "user".to_owned())]);
        assert_eq!(search(&files, &q, &unsaved).unwrap().matches, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn replaces_with_case_lines_and_groups() {
        let p = Path::new("x.txt");
        let q = Query { text: "user".into(), ..Query::default() };
        assert_eq!(replace_in("User user\nUSER", p, &q, "member", true, None).unwrap(), ("Member member\nMEMBER".to_owned(), 3));
        assert_eq!(replace_in("user\nuser", p, &q, "x", false, Some(1)).unwrap(), ("user\nx".to_owned(), 1));
        let re = Query { text: r"(\w+)@(\w+)".into(), opts: Options { regex: true, ..Options::default() }, ..Query::default() };
        assert_eq!(replace_in("a@b", p, &re, "$2@$1", false, None).unwrap().0, "b@a");
    }

    #[test]
    fn searches_files() {
        let dir = std::env::temp_dir().join(format!("sleepgo-find-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.go"), "package a\n\n// TODO: fix\nfunc A() {}\n").unwrap();
        let hits = search_files(&[dir.join("a.go")], "todo", Options::default()).unwrap();
        assert_eq!(hits, [Hit { path: dir.join("a.go"), line: 2, col: 3, preview: "// TODO: fix".into() }]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
