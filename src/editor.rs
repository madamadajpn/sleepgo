//! The code editor widget: gutter (line numbers, breakpoints, folding, run
//! markers, execution line), highlighted text with inlay hints and folded
//! regions, typing aids (auto-close, smart Enter, templates with placeholders),
//! completion popup, parameter info, hover tooltips and Cmd+click.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::text::{CCursor, CCursorRange, LayoutJob};
use eframe::egui::{self, vec2, Align, Align2, Color32, CursorIcon, Event, FontId, Id, Key, Modifiers, Rect, RichText, Sense, Shape, Stroke, TextFormat};

use crate::git::{AnnotateStyle, BlameLine, ChangeKind, LineChange};
use crate::highlight::{self, Decor, Highlighter};
use crate::lsp::{self, CompletionItem, Severity, TextEdit};
use crate::templates::{self, Expansion};
use crate::{icons, textpos, theme};

const HOVER_DELAY: Duration = Duration::from_millis(500);
const BREAKPOINT_COLOR: Color32 = Color32::from_rgb(219, 88, 96);
const BREAKPOINT_LINE_BG: Color32 = Color32::from_rgba_premultiplied(60, 20, 22, 60);
const EXEC_LINE_BG: Color32 = Color32::from_rgba_premultiplied(30, 55, 90, 90);
const EXEC_ARROW_COLOR: Color32 = Color32::from_rgb(90, 160, 240);
const RUN_MARKER_COLOR: Color32 = Color32::from_rgb(98, 181, 67);
const FOLD_MARKER_COLOR: Color32 = Color32::from_rgb(130, 136, 145);
const ACTIVE_PARAM_COLOR: Color32 = Color32::from_rgb(255, 198, 109);
const SNIPPET_STOP: Color32 = Color32::from_rgb(90, 160, 240);
/// Gutter strips right of the line numbers: icons (breakpoints, run markers), folding, VCS.
const ICON_WIDTH: f32 = 16.0;
const FOLD_WIDTH: f32 = 12.0;
const VCS_WIDTH: f32 = 6.0;

/// The TextEdit id of `path` in split pane `pane` (0 = left, 1 = right).
pub fn editor_id(path: &Path, pane: usize) -> Id {
    Id::new(("sleepgo-editor", path, pane))
}

const BLAME_FONT: f32 = 11.5;
const MIN_BLAME_WIDTH: f32 = 40.0;
const MAX_BLAME_WIDTH: f32 = 700.0;

/// An expanded template whose placeholders Tab moves through.
pub struct Snippet {
    /// Absolute char ranges; the last one is the final cursor.
    stops: Vec<(usize, usize)>,
    /// (stop index, char range) of text mirroring a placeholder.
    mirrors: Vec<(usize, usize, usize)>,
    current: usize,
    /// Text length (chars) when last tracked.
    len: usize,
}

pub struct Tab {
    pub path: PathBuf,
    pub text: String,
    pub version: i32,
    pub dirty: bool,
    /// Present only for `.go` files; those are also the ones synced to gopls.
    pub hl: Option<Highlighter>,
    /// Highlighting for YAML, JSON, Markdown, Dockerfile, … (not Go).
    pub lang: Option<crate::langs::LangHighlighter>,
    /// Markdown files: the preview and its settings (layout, sync scroll, font size).
    pub md: Option<crate::markdown::MdState>,
    /// The first line visible in the editor (for the Markdown preview's scroll sync).
    pub first_visible_line: u32,
    /// Scroll the editor so this line is at the top, without moving the caret.
    pub scroll_to_line: Option<u32>,
    /// Cursor as a char index.
    pub cursor: usize,
    /// Selected char range (min, max); equal ends mean no selection.
    pub selection: (usize, usize),
    /// Select this char range (anchor, cursor) and scroll to it on the next frame.
    pub pending_jump: Option<(usize, usize)>,
    /// Screen rect of the cursor in the last frame, for anchoring popups.
    pub cursor_rect: Option<Rect>,
    pub snippet: Option<Snippet>,
    /// Foldable line ranges from gopls (zero-based, inclusive).
    pub folds: Vec<(u32, u32)>,
    /// Start lines of collapsed folds.
    pub folded: BTreeSet<u32>,
    /// Inlay hints as (char index, label).
    pub hints: Vec<(usize, String)>,
    /// Code Vision: (zero-based declaration line, "Author +N").
    pub authors: Vec<(u32, String)>,
    /// Implementation gutter icons: (zero-based line, char index of the name, `true` = has
    /// implementations ↓ / `false` = implements ↑), and the request generation they belong to.
    pub impl_marks: Vec<(u32, usize, bool)>,
    pub impl_generation: u64,
    /// Code Vision usage/implementation counts per declaration name.
    pub vision: Vec<VisionEntry>,
    /// Changed lines against git HEAD, and the text hash they were computed for.
    pub changes: Vec<LineChange>,
    pub changes_key: u64,
    /// Git blame shown in the gutter (Annotate).
    pub blame: Option<Vec<BlameLine>>,
    /// Annotate column cache: (style/blame key, per-line labels and age ranks, width).
    blame_view: Option<(u64, BlameView)>,
    /// The gutter's context menu was opened on the Annotate column (and for which line).
    blame_menu: Option<usize>,
    /// Annotate column width while its edge is being dragged.
    blame_drag: Option<f32>,
    /// Extra carets/selections besides the TextEdit's own (multi-caret), as char ranges.
    pub carets: Vec<(usize, usize)>,
}

impl Tab {
    pub fn new(path: PathBuf, text: String) -> Self {
        let is_go = path.extension().is_some_and(|e| e == "go");
        Self {
            hl: is_go.then(Highlighter::new),
            lang: crate::langs::Lang::for_path(&path).map(crate::langs::LangHighlighter::new),
            md: path.extension().is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown")).then(crate::markdown::MdState::default),
            first_visible_line: 0,
            scroll_to_line: None,
            path,
            text,
            version: 1,
            dirty: false,
            cursor: 0,
            selection: (0, 0),
            pending_jump: None,
            cursor_rect: None,
            snippet: None,
            folds: Vec::new(),
            folded: BTreeSet::new(),
            hints: Vec::new(),
            authors: Vec::new(),
            impl_marks: Vec::new(),
            impl_generation: 0,
            vision: Vec::new(),
            blame_view: None,
            blame_menu: None,
            blame_drag: None,
            changes: Vec::new(),
            changes_key: 0,
            blame: None,
            carets: Vec::new(),
        }
    }

    pub fn is_go(&self) -> bool {
        self.hl.is_some()
    }

    pub fn name(&self) -> String {
        self.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    }

    pub fn jump(&mut self, idx: usize) {
        self.select(idx, idx);
    }

    pub fn select(&mut self, anchor: usize, cursor: usize) {
        self.pending_jump = Some((anchor, cursor));
        self.cursor = cursor;
        self.selection = (anchor.min(cursor), anchor.max(cursor));
    }

    pub fn set_text(&mut self, text: String) {
        self.text = text;
        self.version += 1;
        self.dirty = true;
        let len = self.text.chars().count();
        self.cursor = self.cursor.min(len);
        self.selection = (self.cursor, self.cursor);
    }

    /// Replaces the char range `[start, end)`.
    pub fn replace(&mut self, start: usize, end: usize, new_text: &str) {
        let (a, b) = (textpos::char_to_byte(&self.text, start), textpos::char_to_byte(&self.text, end));
        let mut text = std::mem::take(&mut self.text);
        text.replace_range(a..b, new_text);
        self.set_text(text);
    }

    fn char_at(&self, idx: usize) -> Option<char> {
        self.text.chars().nth(idx)
    }

    pub fn line_of_cursor(&self) -> u32 {
        self.line_of(self.cursor)
    }

    fn line_of(&self, idx: usize) -> u32 {
        textpos::char_to_lsp(&self.text, idx).0
    }

    fn line_start(&self, line: u32) -> usize {
        textpos::lsp_to_char(&self.text, line, 0)
    }

    fn line_end(&self, line: u32) -> usize {
        textpos::lsp_to_char(&self.text, line, u32::MAX)
    }

    /// Lines covered by the selection, or the cursor line.
    fn selected_lines(&self) -> (u32, u32) {
        let (a, b) = self.selection;
        if a == b {
            let line = self.line_of(self.cursor);
            return (line, line);
        }
        let (first, mut last) = (self.line_of(a), self.line_of(b));
        // A selection ending at column 0 doesn't include that line.
        if last > first && self.line_start(last) == b {
            last -= 1;
        }
        (first, last)
    }

    /// Toggles `// ` on the selected lines (⌘/).
    /// ⌃⇧J: joins the next line onto this one (trimming its indent), like GoLand.
    pub fn join_lines(&mut self) {
        let line = self.line_of(self.cursor);
        let end = self.line_end(line);
        if end >= self.text.chars().count() {
            return;
        }
        let next: String = self.text.chars().skip(end + 1).take_while(|&c| c != '\n').collect();
        let indent = next.chars().take_while(|c| c.is_whitespace()).count();
        let rest = next.trim_start();
        let before = self.text.chars().take(end).last();
        let sep =
            if rest.is_empty() || matches!(rest.chars().next(), Some(')' | ']' | '}' | ',' | '.')) || before.is_some_and(|c| c.is_whitespace() || c == '(') {
                ""
            } else {
                " "
            };
        self.replace(end, end + 1 + indent, sep);
        self.jump(end);
    }

    /// ⇧Enter: a new line below the current one, keeping the indent.
    pub fn start_new_line(&mut self) {
        let line = self.line_of(self.cursor);
        let start = self.line_start(line);
        let end = self.line_end(line);
        let indent: String = self.text.chars().skip(start).take_while(|&c| c == ' ' || c == '\t').collect();
        let extra = if self.char_at(end.saturating_sub(1)) == Some('{') { "\t" } else { "" };
        let insert = format!("\n{indent}{extra}");
        self.replace(end, end, &insert);
        self.jump(end + insert.chars().count());
    }

    /// ⌃M: the bracket matching the one at (or just before) the caret.
    pub fn matching_brace(&self) -> Option<usize> {
        let chars: Vec<char> = self.text.chars().collect();
        let at = [self.cursor, self.cursor.wrapping_sub(1)].into_iter().find(|&i| chars.get(i).is_some_and(|c| "()[]{}".contains(*c)))?;
        let (open, close, forward) = match chars[at] {
            '(' => ('(', ')', true),
            '[' => ('[', ']', true),
            '{' => ('{', '}', true),
            ')' => ('(', ')', false),
            ']' => ('[', ']', false),
            _ => ('{', '}', false),
        };
        let mut depth = 0i32;
        let mut i = at as isize;
        while i >= 0 && (i as usize) < chars.len() {
            let c = chars[i as usize];
            if c == open {
                depth += if forward { 1 } else { -1 };
            } else if c == close {
                depth += if forward { -1 } else { 1 };
            }
            if depth == 0 {
                return Some(i as usize);
            }
            i += if forward { 1 } else { -1 };
        }
        None
    }

    /// ⌥⌘/: wraps the selection in /* */, or removes it.
    pub fn toggle_block_comment(&mut self) {
        let (a, b) = self.selection;
        if a == b {
            return;
        }
        let sel: String = self.text.chars().skip(a).take(b - a).collect();
        let new = match sel.strip_prefix("/*").and_then(|s| s.strip_suffix("*/")) {
            Some(inner) => inner.to_owned(),
            None => format!("/*{sel}*/"),
        };
        let len = new.chars().count();
        self.replace(a, b, &new);
        self.select(a, a + len);
    }

    /// ⌃A/⌃E/⌃K/⌃N/⌃P/⌃F/⌃B: the macOS (emacs) caret keys GoLand's keymap has.
    fn emacs_move(&mut self, key: Key) {
        let line = self.line_of(self.cursor);
        let col = self.cursor - self.line_start(line);
        let last_line = self.text.split('\n').count() as u32 - 1;
        let target = match key {
            Key::A => self.line_start(line),
            Key::E => self.line_end(line),
            Key::F => (self.cursor + 1).min(self.text.chars().count()),
            Key::B => self.cursor.saturating_sub(1),
            Key::N if line < last_line => (self.line_start(line + 1) + col).min(self.line_end(line + 1)),
            Key::P if line > 0 => (self.line_start(line - 1) + col).min(self.line_end(line - 1)),
            _ => self.cursor,
        };
        self.jump(target);
    }

    pub fn toggle_comment(&mut self) {
        let (first, last) = self.selected_lines();
        let had_selection = self.selection.0 != self.selection.1;
        let mut lines: Vec<String> = self.text.split('\n').map(str::to_owned).collect();
        let range = first as usize..=(last as usize).min(lines.len() - 1);
        let filled: Vec<usize> = range.clone().filter(|&i| !lines[i].trim().is_empty()).collect();
        let commented = !filled.is_empty() && filled.iter().all(|&i| lines[i].trim_start().starts_with("//"));
        let indent = filled.iter().map(|&i| lines[i].len() - lines[i].trim_start().len()).min().unwrap_or(0);
        for i in filled {
            let line = &mut lines[i];
            if commented {
                let at = line.find("//").unwrap_or(0);
                let end = if line[at + 2..].starts_with(' ') { at + 3 } else { at + 2 };
                line.replace_range(at..end, "");
            } else {
                line.insert_str(indent, "// ");
            }
        }
        self.set_text(lines.join("\n"));
        if had_selection {
            let start = self.line_start(first);
            let end = self.line_end(last);
            self.select(start, end);
        } else {
            // Like GoLand, move down a line after commenting one.
            let next = (last + 1).min(self.line_of(self.text.chars().count()));
            let target = self.line_start(next);
            self.jump(target);
        }
    }

    /// Duplicates the selection, or the cursor line (⌘D).
    pub fn duplicate(&mut self) {
        let (a, b) = self.selection;
        if a != b {
            let copy: String = self.text.chars().skip(a).take(b - a).collect();
            self.replace(b, b, &copy);
            self.select(b, b + (b - a));
            return;
        }
        let line = self.line_of(self.cursor);
        let (start, end) = (self.line_start(line), self.line_end(line));
        let content: String = self.text.chars().skip(start).take(end - start).collect();
        let col = self.cursor - start;
        self.replace(end, end, &format!("\n{content}"));
        self.jump(end + 1 + col);
    }

    /// Deletes the selected lines, or the cursor line (⌘⌫).
    pub fn delete_lines(&mut self) {
        let (first, last) = self.selected_lines();
        let start = self.line_start(first);
        let mut end = self.line_end(last);
        let total = self.text.chars().count();
        let start = if end < total {
            end += 1;
            start
        } else {
            start.saturating_sub(usize::from(start > 0))
        };
        self.replace(start, end, "");
        let target = self.line_start(self.line_of(start.min(self.text.chars().count())));
        self.jump(target);
    }

    /// The selection, or the identifier around the cursor.
    fn selection_or_word(&self) -> (usize, usize) {
        if self.selection.0 != self.selection.1 {
            return self.selection;
        }
        let start = textpos::word_start(&self.text, self.cursor);
        let end = self.cursor + self.text.chars().skip(self.cursor).take_while(|c| textpos::is_ident(*c)).count();
        (start, end)
    }

    /// ⌃G: select the word, or add the next occurrence of the selection as a caret.
    pub fn select_next_occurrence(&mut self) {
        let (a, b) = self.selection_or_word();
        if a == b {
            return;
        }
        if self.selection.0 == self.selection.1 {
            self.select(a, b);
            return;
        }
        let needle: String = self.text.chars().skip(a).take(b - a).collect();
        let taken: Vec<(usize, usize)> = self.carets.iter().copied().chain([(a, b)]).collect();
        let from = taken.iter().map(|r| r.1).max().unwrap_or(b);
        let found = occurrences(&self.text, &needle)
            .into_iter()
            .find(|&(s, _)| s >= from)
            .or_else(|| occurrences(&self.text, &needle).into_iter().find(|r| !taken.contains(r)));
        if let Some((s, e)) = found.filter(|r| !taken.contains(r)) {
            self.carets.push((a, b));
            self.select(s, e);
        }
    }

    /// ⌃⇧G: drop the most recently added occurrence.
    pub fn unselect_occurrence(&mut self) {
        if let Some((a, b)) = self.carets.pop() {
            self.select(a, b);
        }
    }

    /// ⌃⌘G: select every occurrence of the selection or word.
    pub fn select_all_occurrences(&mut self) {
        let (a, b) = self.selection_or_word();
        if a == b {
            return;
        }
        let needle: String = self.text.chars().skip(a).take(b - a).collect();
        let all = occurrences(&self.text, &needle);
        self.carets = all.iter().copied().filter(|&r| r != (a, b)).collect();
        self.select(a, b);
    }

    /// Applies one keystroke at the primary selection and every extra caret.
    fn multi_edit(&mut self, op: &MultiOp) {
        let primary = if self.selection.0 != self.selection.1 { self.selection } else { (self.cursor, self.cursor) };
        let mut ranges: Vec<(usize, usize)> = self.carets.iter().copied().chain([primary]).collect();
        ranges.sort_unstable();
        ranges.dedup();
        let primary_index = ranges.iter().position(|&r| r == primary).unwrap_or(0);
        let chars: Vec<char> = self.text.chars().collect();
        let mut out = String::with_capacity(self.text.len());
        let (mut last, mut delta) = (0usize, 0isize);
        let mut positions = Vec::with_capacity(ranges.len());
        for &(s, e) in &ranges {
            let (s, e) = (s.max(last).min(chars.len()), e.max(last).min(chars.len()));
            let (cut_start, cut_end, insert): (usize, usize, &str) = match op {
                MultiOp::Insert(t) => (s, e, t),
                MultiOp::Backspace if s == e => (s.saturating_sub(1).max(last), s, ""),
                MultiOp::Delete if s == e => (s, (s + 1).min(chars.len()), ""),
                _ => (s, e, ""),
            };
            out.extend(&chars[last..cut_start]);
            out.push_str(insert);
            let inserted = insert.chars().count();
            positions.push((cut_start as isize + delta) as usize + inserted);
            delta += inserted as isize - (cut_end - cut_start) as isize;
            last = cut_end;
        }
        out.extend(&chars[last..]);
        self.set_text(out);
        let p = positions[primary_index];
        self.carets = positions.iter().enumerate().filter(|(i, _)| *i != primary_index).map(|(_, &c)| (c, c)).collect();
        self.jump(p);
    }

    /// Moves the selected lines, or the cursor line, up or down (⌥⇧↑/↓).
    pub fn move_lines(&mut self, up: bool) {
        let (first, last) = self.selected_lines();
        let mut lines: Vec<String> = self.text.split('\n').map(str::to_owned).collect();
        if (up && first == 0) || (!up && last as usize + 1 >= lines.len()) {
            return;
        }
        let cursor_line = self.line_of(self.cursor);
        let col = self.cursor - self.line_start(cursor_line);
        if up {
            let moved = lines.remove(first as usize - 1);
            lines.insert(last as usize, moved);
        } else {
            let moved = lines.remove(last as usize + 1);
            lines.insert(first as usize, moved);
        }
        self.set_text(lines.join("\n"));
        let line = if up { cursor_line - 1 } else { cursor_line + 1 };
        let target = (self.line_start(line) + col).min(self.line_end(line));
        self.jump(target);
    }

    // ---- Templates ----------------------------------------------------------------

    fn start_snippet(&mut self, e: Expansion) {
        self.replace(e.start, e.end, &e.text);
        let (a, b) = e.stops[0];
        self.select(a, b);
        self.snippet = (e.stops.len() > 1).then(|| Snippet { stops: e.stops, mirrors: e.mirrors, current: 0, len: self.text.chars().count() });
    }

    /// Keeps placeholder ranges in sync with typing; leaving the current one ends the session.
    fn track_snippet(&mut self) {
        let len = self.text.chars().count();
        let cursor = self.cursor;
        let Some(sn) = self.snippet.as_mut() else {
            return;
        };
        let delta = len as isize - sn.len as isize;
        sn.len = len;
        let (start, end) = sn.stops[sn.current];
        let new_end = (end as isize + delta).max(start as isize) as usize;
        if cursor < start || cursor > new_end {
            self.snippet = None;
            return;
        }
        if delta != 0 {
            sn.stops[sn.current].1 = new_end;
            shift_snippet(sn, end, delta, Some(sn.current));
        }
    }

    /// Tab inside a template: fill mirrors of the current placeholder and move to the next.
    fn next_stop(&mut self) {
        let Some(mut sn) = self.snippet.take() else {
            return;
        };
        let (start, end) = sn.stops[sn.current];
        let value: String = self.text.chars().skip(start).take(end - start).collect();
        let value_len = value.chars().count();
        let mut mine: Vec<usize> = (0..sn.mirrors.len()).filter(|&i| sn.mirrors[i].0 == sn.current).collect();
        mine.sort_by_key(|&i| std::cmp::Reverse(sn.mirrors[i].1));
        for i in mine {
            let (_, a, b) = sn.mirrors[i];
            self.replace(a, b, &value);
            let delta = value_len as isize - (b - a) as isize;
            sn.mirrors[i].2 = a + value_len;
            shift_snippet(&mut sn, b, delta, None);
        }
        sn.current += 1;
        sn.len = self.text.chars().count();
        let (a, b) = sn.stops[sn.current];
        self.select(a, b);
        // The last stop is the final cursor, which ends the session.
        if sn.current + 1 < sn.stops.len() {
            self.snippet = Some(sn);
        }
    }

    // ---- Folding ------------------------------------------------------------------

    /// Line ranges hidden by collapsed folds (zero-based, inclusive, merged).
    pub fn hidden_lines(&self) -> Vec<(u32, u32)> {
        let mut ranges: Vec<(u32, u32)> = self.folds.iter().filter(|(s, _)| self.folded.contains(s)).map(|&(s, e)| (s + 1, e)).collect();
        ranges.sort_unstable();
        let mut merged: Vec<(u32, u32)> = Vec::new();
        for r in ranges {
            match merged.last_mut() {
                Some(last) if r.0 <= last.1 + 1 => last.1 = last.1.max(r.1),
                _ => merged.push(r),
            }
        }
        merged
    }

    fn innermost_fold(&self, line: u32) -> Option<(u32, u32)> {
        self.folds.iter().filter(|(s, e)| *s <= line && line <= *e).min_by_key(|(s, e)| e - s).copied()
    }

    pub fn collapse_at_cursor(&mut self) {
        if let Some((start, _)) = self.innermost_fold(self.line_of(self.cursor)) {
            self.folded.insert(start);
            let target = self.line_start(start);
            self.jump(target);
        }
    }

    pub fn expand_at_cursor(&mut self) {
        let line = self.line_of(self.cursor);
        let folds = self.folds.clone();
        self.folded.retain(|s| !folds.iter().any(|(fs, fe)| fs == s && *fs <= line && line <= *fe));
    }

    pub fn collapse_all(&mut self) {
        self.folded = self.folds.iter().map(|f| f.0).collect();
        let line = self.line_of(self.cursor);
        // Keep the cursor visible: move it to the start of the outermost fold hiding it.
        if let Some(&(start, _)) = self.folds.iter().filter(|(s, e)| *s < line && line <= *e).min_by_key(|f| f.0) {
            let target = self.line_start(start);
            self.jump(target);
        }
    }

    pub fn expand_all(&mut self) {
        self.folded.clear();
    }

    fn toggle_fold(&mut self, line: u32) {
        if !self.folded.remove(&line) && self.folds.iter().any(|f| f.0 == line) {
            self.folded.insert(line);
        }
    }

    /// Opens folds hiding `line`, so the cursor never sits in folded text.
    fn reveal(&mut self, line: u32) {
        let folds = self.folds.clone();
        self.folded.retain(|s| !folds.iter().any(|(fs, fe)| fs == s && *fs < line && line <= *fe));
    }
}

enum MultiOp {
    Insert(String),
    Backspace,
    Delete,
}

/// Char ranges of every occurrence of `needle`.
fn occurrences(text: &str, needle: &str) -> Vec<(usize, usize)> {
    let n = needle.chars().count();
    let mut out = Vec::new();
    let (mut byte, mut chars) = (0, 0);
    for (b, _) in text.match_indices(needle) {
        chars += text[byte..b].chars().count();
        byte = b;
        out.push((chars, chars + n));
    }
    out
}

fn shift_snippet(sn: &mut Snippet, at: usize, delta: isize, skip: Option<usize>) {
    let shift = |v: &mut usize| *v = (*v as isize + delta).max(0) as usize;
    for (i, stop) in sn.stops.iter_mut().enumerate() {
        if Some(i) != skip && stop.0 >= at {
            shift(&mut stop.0);
            shift(&mut stop.1);
        }
    }
    for m in &mut sn.mirrors {
        if m.1 >= at {
            shift(&mut m.1);
            shift(&mut m.2);
        }
    }
}

pub struct CompletionPopup {
    pub path: PathBuf,
    /// Start of the word being completed (char index).
    pub anchor: usize,
    /// Cursor when the request was made.
    pub cursor: usize,
    pub request_id: Option<i64>,
    pub items: Vec<CompletionItem>,
    pub selected: usize,
}

pub struct SignaturePopup {
    pub path: PathBuf,
    pub label: String,
    pub active: Option<(usize, usize)>,
}

pub struct Hover {
    pub path: PathBuf,
    pub idx: usize,
    word: usize,
    since: Instant,
    pub request_id: Option<i64>,
    pub text: Option<String>,
}

/// Things the editor needs the project (LSP, runner, debugger) to do.
pub enum Action {
    Changed,
    /// The cursor moved or the text changed (for usage highlights).
    CursorMoved,
    Completion(usize),
    SignatureHelp(usize),
    Definition(usize),
    Hover(usize),
    ToggleBreakpoint(u32),
    RunMarker(u32),
    OrganizeImports,
    /// Show this commit (clicked in the Annotate gutter).
    ShowCommit(String),
    /// Code Vision "N usages" clicked: the Show Usages popup for the name at this char index.
    ShowUsagesAt(usize),
    /// Implementation gutter icon clicked: navigate from the name at this char index.
    GotoImplementation(usize),
    ToggleAnnotate,
    /// An Annotate View/Names/Colors choice ("date", "names:first", …).
    AnnotateOption(String),
}

pub struct Env<'a> {
    /// Split pane this editor is in (0 = left, 1 = right).
    pub pane: usize,
    /// How the Annotate (git blame) column looks.
    pub annotate: &'a AnnotateStyle,
    pub font_size: f32,
    pub show_indent_guides: bool,
    /// 1-based lines.
    pub breakpoints: Option<&'a BTreeSet<u32>>,
    /// Zero-based lines.
    pub bookmarks: Option<&'a BTreeSet<u32>>,
    /// Char ranges with a severity, for wavy underlines.
    pub diagnostics: &'a [(usize, usize, Severity)],
    /// Usages of the identifier under the cursor (char ranges).
    pub highlights: &'a [(usize, usize)],
    /// Find matches (char ranges) and the current one.
    pub search: &'a [(usize, usize)],
    pub search_current: Option<usize>,
    /// 1-based line where the debugger is paused.
    pub exec_line: Option<u32>,
    pub show_hints: bool,
    /// Code Vision code authors at the end of declaration lines.
    pub show_authors: bool,
    /// Code Vision usage and implementation counts.
    pub show_usages: bool,
    pub completion: &'a mut Option<CompletionPopup>,
    pub signature: &'a mut Option<SignaturePopup>,
    pub hover: &'a mut Option<Hover>,
}

pub fn show(ui: &mut egui::Ui, tab: &mut Tab, mut env: Env) -> Vec<Action> {
    let mut actions = Vec::new();
    let id = editor_id(&tab.path, env.pane);
    let focused = ui.memory(|m| m.has_focus(id));

    // Keys for popups must be taken before the TextEdit sees them.
    let mut scroll_to_selected = false;
    let popup_visible = env.completion.as_ref().is_some_and(|p| p.path == tab.path && !p.items.is_empty());
    if focused && popup_visible {
        let (up, down, accept, escape) = ui.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::ArrowUp),
                i.consume_key(Modifiers::NONE, Key::ArrowDown),
                i.consume_key(Modifiers::NONE, Key::Enter) || i.consume_key(Modifiers::NONE, Key::Tab),
                i.consume_key(Modifiers::NONE, Key::Escape),
            )
        });
        if let Some(popup) = env.completion.as_mut() {
            if up {
                popup.selected = popup.selected.saturating_sub(1);
                scroll_to_selected = true;
            }
            if down {
                popup.selected = (popup.selected + 1).min(popup.items.len() - 1);
                scroll_to_selected = true;
            }
        }
        if escape {
            *env.completion = None;
        } else if accept {
            if let Some(popup) = env.completion.take() {
                apply_completion(tab, popup.anchor, &popup.items[popup.selected], &mut actions);
                actions.push(Action::Changed);
            }
        }
    }
    if focused && env.signature.is_some() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
        *env.signature = None;
    }
    if focused && tab.snippet.is_some() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
        tab.snippet = None;
    }
    if focused && tab.is_go() && ui.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::Space)) {
        request_completion(tab, env.completion, &mut actions);
    }
    if focused {
        goland_editor_keys(ui, tab, &mut actions);
        handle_typing(ui, tab, &mut actions);
    }

    let jump = tab.pending_jump.take();
    if let Some((anchor, cursor)) = jump {
        let ctx = ui.ctx();
        let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
        state.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(anchor), CCursor::new(cursor))));
        egui::TextEdit::store_state(ctx, id, state);
        ctx.memory_mut(|m| m.request_focus(id));
    }

    egui::ScrollArea::both()
        .id_salt(("sleepgo-scroll", &tab.path))
        .auto_shrink(false)
        .show(ui, |ui| body(ui, tab, &mut env, id, focused, jump.map(|j| j.1), scroll_to_selected, &mut actions));
    actions
}

/// Layout decorations: inlay-hint gaps and folded lines, as byte offsets.
fn decor(tab: &Tab, hidden: &[(u32, u32)], show_hints: bool, hint_char_w: f32) -> Decor {
    let mut line_starts = vec![0];
    line_starts.extend(tab.text.match_indices('\n').map(|(i, _)| i + 1));
    let len = tab.text.len();
    let byte_of_line = |l: u32| line_starts.get(l as usize).copied().unwrap_or(len);
    let hidden = hidden.iter().map(|&(s, e)| (byte_of_line(s), byte_of_line(e + 1))).collect();
    let mut gaps = Vec::new();
    if show_hints && !tab.hints.is_empty() {
        let mut wanted: Vec<(usize, f32)> = tab.hints.iter().map(|(idx, label)| (*idx, hint_width(label, hint_char_w))).collect();
        wanted.sort_by_key(|w| w.0);
        let mut next = wanted.iter().peekable();
        for (char_idx, (byte, _)) in tab.text.char_indices().enumerate() {
            while let Some(&&(idx, w)) = next.peek() {
                if idx > char_idx {
                    break;
                }
                if idx == char_idx {
                    gaps.push((byte, (w * 100.0) as u32));
                }
                next.next();
            }
        }
    }
    Decor { gaps, hidden }
}

fn hint_width(label: &str, char_w: f32) -> f32 {
    label.trim().chars().count() as f32 * char_w + 8.0
}

/// Horizontal zones of the gutter, left to right.
struct Gutter {
    rect: Rect,
    /// Annotate (git blame) column at the left, when shown.
    blame: Option<std::ops::Range<f32>>,
    numbers_right: f32,
    icons: std::ops::Range<f32>,
    fold: std::ops::Range<f32>,
    vcs: std::ops::Range<f32>,
}

/// GoLand's Code Vision for one declaration: "3 usages  1 implementation".
#[derive(Clone, Debug, PartialEq)]
pub struct VisionEntry {
    pub line: u32,
    /// Char index of the name (to request usages / implementations from).
    pub idx: usize,
    pub usages: Option<usize>,
    /// Only for interfaces and their methods.
    pub implementations: Option<usize>,
}

/// What a Code Vision label does when clicked.
#[derive(Clone, Copy, Debug)]
enum VisionClick {
    Usages(usize),
    Implementations(usize),
    Author,
}

/// Per-line Annotate text and colors, recomputed when the blame or style changes.
#[derive(Clone)]
struct BlameView {
    labels: Vec<String>,
    /// Commit age rank, 0 = oldest … 1 = newest (for "order" colors).
    ranks: Vec<f32>,
    width: f32,
}

fn blame_view(ui: &egui::Ui, blame: &[BlameLine], style: &AnnotateStyle) -> BlameView {
    let labels: Vec<String> = blame.iter().map(|b| style.label(b)).collect();
    let mut times: Vec<i64> = blame.iter().filter(|b| !b.uncommitted()).map(|b| b.time).collect();
    times.sort_unstable();
    times.dedup();
    let n = times.len().max(1) as f32;
    let ranks = blame.iter().map(|b| times.binary_search(&b.time).map_or(1.0, |i| (i as f32 + 1.0) / n)).collect();
    let font = FontId::proportional(BLAME_FONT);
    let longest = labels.iter().max_by_key(|l| l.chars().count()).cloned().unwrap_or_default();
    let fit = ui.fonts(|f| f.layout_no_wrap(longest, font, Color32::WHITE).size().x) + 18.0;
    let width = if style.width > 0 { style.width as f32 } else { fit };
    BlameView { labels, ranks, width: width.clamp(MIN_BLAME_WIDTH, MAX_BLAME_WIDTH) }
}

/// GoLand's implementation gutter icon: a green "I" with ↓ (has implementations) or ↑ (implements).
fn paint_impl_icon(painter: &egui::Painter, c: egui::Pos2, down: bool) {
    let green = Color32::from_rgb(95, 184, 101);
    let ring = c - vec2(1.5, 0.0);
    painter.circle_stroke(ring, 5.2, Stroke::new(1.3_f32, green));
    painter.text(ring, Align2::CENTER_CENTER, "I", FontId::proportional(8.0), green);
    let x = c.x + 5.0;
    let (from, to) = if down { (c.y - 1.0, c.y + 5.5) } else { (c.y + 5.5, c.y - 1.0) };
    painter.line_segment([egui::pos2(x, from), egui::pos2(x, to)], Stroke::new(1.3_f32, green));
    let tip = if down { -2.2 } else { 2.2 };
    painter.line_segment([egui::pos2(x - 2.0, to + tip), egui::pos2(x, to)], Stroke::new(1.3_f32, green));
    painter.line_segment([egui::pos2(x + 2.0, to + tip), egui::pos2(x, to)], Stroke::new(1.3_f32, green));
}

/// Editor keys from GoLand's macOS keymap that egui's text editor doesn't have.
fn goland_editor_keys(ui: &egui::Ui, tab: &mut Tab, actions: &mut Vec<Action>) {
    let ctrl = Modifiers::CTRL;
    let pressed = |m: Modifiers, k: Key| ui.input_mut(|i| i.consume_key(m, k));
    let version = tab.version;
    for key in [Key::A, Key::E, Key::N, Key::P, Key::F, Key::B] {
        if pressed(ctrl, key) {
            tab.emacs_move(key);
        }
    }
    if pressed(ctrl, Key::K) {
        // Cut to the end of the line (the line break when already there).
        let line = tab.line_of(tab.cursor);
        let end = tab.line_end(line);
        let to = if end == tab.cursor { (end + 1).min(tab.text.chars().count()) } else { end };
        let cut: String = tab.text.chars().skip(tab.cursor).take(to - tab.cursor).collect();
        ui.ctx().copy_text(cut);
        let at = tab.cursor;
        tab.replace(at, to, "");
        tab.jump(at);
    }
    if pressed(Modifiers::SHIFT, Key::Enter) {
        tab.start_new_line();
    }
    if pressed(ctrl | Modifiers::SHIFT, Key::J) {
        tab.join_lines();
    }
    if pressed(ctrl, Key::M) {
        if let Some(i) = tab.matching_brace() {
            tab.jump(i);
        }
    }
    if pressed(Modifiers::COMMAND | Modifiers::ALT, Key::Slash) {
        tab.toggle_block_comment();
    }
    if tab.version != version {
        actions.push(Action::Changed);
    }
}

/// "3 days ago", for the Annotate tooltip.
fn ago(time: i64) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let s = (now - time).max(0);
    let unit = |n: i64, one: &str| if n == 1 { format!("1 {one} ago") } else { format!("{n} {one}s ago") };
    match s {
        0..=59 => "just now".to_owned(),
        60..=3599 => unit(s / 60, "minute"),
        3600..=86_399 => unit(s / 3600, "hour"),
        86_400..=2_591_999 => unit(s / 86_400, "day"),
        2_592_000..=31_535_999 => unit(s / 2_592_000, "month"),
        _ => unit(s / 31_536_000, "year"),
    }
}

/// `a` blended toward `b` by `t` (opaque), so text on it stays readable.
fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// Annotate background: commit age (newer = a little stronger) or a soft color per author.
fn blame_color(style: &AnnotateStyle, b: &BlameLine, rank: f32) -> Option<Color32> {
    if b.uncommitted() {
        return None;
    }
    let base = theme::p().panel_bg;
    match style.colors.as_str() {
        "order" => Some(mix(base, theme::p().accent, 0.04 + 0.12 * rank)),
        "author" => {
            let hue = b.author.bytes().fold(7u32, |h, c| h.wrapping_mul(31).wrapping_add(c as u32)) % 360;
            let tint: Color32 = egui::ecolor::Hsva::new(hue as f32 / 360.0, 0.5, 0.8, 1.0).into();
            Some(mix(base, tint, 0.16))
        }
        _ => None,
    }
}

impl Gutter {
    fn new(rect: Rect, blame_width: Option<f32>) -> Self {
        let vcs = rect.right() - VCS_WIDTH..rect.right();
        let fold = vcs.start - FOLD_WIDTH..vcs.start;
        let icons = fold.start - ICON_WIDTH..fold.start;
        let blame = blame_width.map(|w| rect.left()..rect.left() + w);
        Self { rect, blame, numbers_right: icons.start - 2.0, icons, fold, vcs }
    }
}

#[allow(clippy::too_many_arguments)]
fn body(ui: &mut egui::Ui, tab: &mut Tab, env: &mut Env, id: Id, focused: bool, jump: Option<usize>, scroll_to_selected: bool, actions: &mut Vec<Action>) {
    let font = FontId::monospace(env.font_size);
    let hint_font = FontId::monospace(env.font_size - 2.0);
    let row_height = ui.fonts(|f| f.row_height(&font));
    let char_width = ui.fonts(|f| f.glyph_width(&font, '0'));
    let hint_char_w = ui.fonts(|f| f.glyph_width(&hint_font, '0'));
    let line_count = tab.text.split('\n').count();
    let numbers_width = line_count.to_string().len().max(2) as f32 * char_width;
    // Annotate column: recompute labels and width when the blame or the style changes.
    if let Some(blame) = &tab.blame {
        use std::hash::{Hash, Hasher};
        let mut h = std::hash::DefaultHasher::new();
        (env.annotate, blame.len(), blame.first().map(|b| &b.hash), blame.last().map(|b| &b.hash)).hash(&mut h);
        let key = h.finish();
        if tab.blame_view.as_ref().is_none_or(|(k, _)| *k != key) {
            tab.blame_view = Some((key, blame_view(ui, blame, env.annotate)));
        }
    } else {
        tab.blame_view = None;
    }
    let blame_width = tab.blame_view.as_ref().map_or(0.0, |(_, v)| tab.blame_drag.unwrap_or(v.width));
    let gutter_width = blame_width + 14.0 + numbers_width + 2.0 + ICON_WIDTH + FOLD_WIDTH + VCS_WIDTH;
    let min_height = ui.available_height();
    let cursor_before = tab.cursor;
    let selection_before = tab.selection;
    let hidden = tab.hidden_lines();
    let decor = decor(tab, &hidden, env.show_hints, hint_char_w);
    // Filled once the layout is known, so it is painted under the text.
    let background = ui.painter().add(Shape::Noop);

    let (gutter_rect, gutter_response, output) = ui
        .horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let gutter_size = vec2(gutter_width, (line_count as f32 + 1.0) * row_height + 4.0).max(vec2(0.0, min_height));
            let (rect, response) = ui.allocate_exact_size(gutter_size, Sense::click());
            ui.add_space(6.0);
            let hl = &mut tab.hl;
            let lang = &mut tab.lang;
            let mut layouter = |ui: &egui::Ui, s: &str, _wrap_width: f32| {
                let mut job = match hl.as_mut() {
                    Some(h) => h.layout(s, font.clone(), &decor),
                    None => match lang.as_mut() {
                        Some(l) => l.layout(s, font.clone(), &decor),
                        None => highlight::plain(s, font.clone(), &decor),
                    },
                };
                // Code never wraps; the scroll area scrolls horizontally instead.
                job.wrap.max_width = f32::INFINITY;
                ui.fonts(|f| f.layout_job(job))
            };
            let output = egui::TextEdit::multiline(&mut tab.text)
                .id(id)
                .code_editor()
                .frame(false)
                .desired_width(f32::INFINITY)
                .min_size(vec2(0.0, min_height))
                .lock_focus(true)
                .layouter(&mut layouter)
                .show(ui);
            (rect, response, output)
        })
        .inner;

    let galley = &output.galley;
    let origin = output.galley_pos;
    // Scroll sync with the Markdown preview: report the top line, follow requests.
    let row_h = galley.rows.first().map_or(row_height, |r| r.rect.height()).max(1.0);
    tab.first_visible_line = ((ui.clip_rect().top() - origin.y) / row_h).max(0.0) as u32;
    if let Some(line) = tab.scroll_to_line.take() {
        let y = origin.y + line as f32 * row_h;
        // Spans the visible width, so only the vertical position changes.
        let clip = ui.clip_rect();
        ui.scroll_to_rect(Rect::from_min_size(egui::pos2(clip.left(), y), clip.size()), Some(egui::Align::TOP));
    }
    let changed = output.response.changed();
    if let Some(range) = output.cursor_range {
        tab.cursor = range.primary.ccursor.index;
        let (a, b) = (range.primary.ccursor.index, range.secondary.ccursor.index);
        tab.selection = (a.min(b), a.max(b));
    }
    if changed {
        tab.version += 1;
        tab.dirty = true;
        actions.push(Action::Changed);
    }
    if changed || tab.cursor != cursor_before {
        tab.track_snippet();
        let line = tab.line_of(tab.cursor);
        if hidden.iter().any(|&(s, e)| s <= line && line <= e) {
            tab.reveal(line);
            ui.ctx().request_repaint();
        }
    }
    tab.cursor_rect = Some(galley.pos_from_ccursor(CCursor::new(tab.cursor)).translate(origin.to_vec2()));

    // The gutter stays at the left edge when the code scrolls sideways (only moves vertically).
    let shift = (ui.clip_rect().left() - gutter_rect.left()).max(0.0);
    let gutter_rect = gutter_rect.translate(vec2(shift, 0.0));
    let gutter_response =
        if shift > 0.0 { ui.interact(gutter_rect.intersect(ui.clip_rect()), id.with("sticky-gutter"), Sense::click()) } else { gutter_response };
    let gutter = Gutter::new(gutter_rect, tab.blame_view.as_ref().map(|(_, v)| tab.blame_drag.unwrap_or(v.width)));
    // Drag the Annotate column's right edge to resize it; double-click to fit the text again.
    if let Some(zone) = gutter.blame.clone() {
        let ys = gutter.rect.intersect(ui.clip_rect()).y_range();
        let edge = Rect::from_x_y_ranges(zone.end - 5.0..=zone.end + 2.0, ys);
        let r = ui.interact(edge, id.with("blame-resize"), Sense::click_and_drag()).on_hover_cursor(CursorIcon::ResizeHorizontal);
        let active = r.hovered() || r.dragged();
        if r.dragged() {
            let w = (tab.blame_drag.unwrap_or(zone.end - zone.start) + r.drag_delta().x).clamp(MIN_BLAME_WIDTH, MAX_BLAME_WIDTH);
            tab.blame_drag = Some(w);
        }
        if r.drag_stopped() {
            if let (Some(w), Some((_, view))) = (tab.blame_drag.take(), tab.blame_view.as_mut()) {
                view.width = w;
                actions.push(Action::AnnotateOption(format!("width:{}", w.round() as u32)));
            }
        }
        if r.double_clicked() {
            tab.blame_drag = None;
            actions.push(Action::AnnotateOption("width:0".to_owned()));
        }
        if active {
            ui.painter().vline(zone.end - 2.0, ys, Stroke::new(2.0_f32, theme::p().accent));
        }
        r.on_hover_text("Drag to resize · double-click to fit");
    }
    if output.response.clicked() {
        let m = ui.input(|i| i.modifiers);
        if m.alt && m.shift {
            // ⌥⇧+click adds a caret where the cursor was.
            let previous = if selection_before.0 != selection_before.1 { selection_before } else { (cursor_before, cursor_before) };
            if !tab.carets.contains(&previous) {
                tab.carets.push(previous);
            }
        } else if !m.command {
            tab.carets.clear();
        }
    }
    let shapes = background_shapes(ui, tab, env, galley, origin, &gutter, &hidden, char_width);
    ui.painter().set(background, Shape::Vec(shapes));
    paint_gutter(ui, tab, env, galley, origin, &gutter, &font, &hidden);
    // Hints, authors and squiggles stay right of the (sticky) gutter.
    let text_area = Rect::from_min_max(egui::pos2(gutter.rect.right(), ui.clip_rect().top()), ui.clip_rect().max);
    let author_rects = {
        let mut text_ui = ui.new_child(egui::UiBuilder::new().max_rect(ui.max_rect()));
        text_ui.set_clip_rect(text_area);
        let rects = paint_text_decorations(&text_ui, tab, env, galley, origin, &hidden, &hint_font, hint_char_w);
        paint_diagnostics(&text_ui, tab, env, galley, origin, &hidden, char_width);
        rects.into_iter().filter(|r| text_area.contains(r.0.left_center())).collect::<Vec<_>>()
    };
    // Clicking a Code Vision author opens Annotate, as in GoLand.
    for (n, (rect, click)) in author_rects.into_iter().enumerate() {
        let r = ui.interact(rect, id.with(("code-vision", n)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        let hint = match click {
            VisionClick::Usages(_) => "Show usages",
            VisionClick::Implementations(_) => "Go to implementations",
            // Clicking again closes the annotations, like GoLand's Code Vision author.
            VisionClick::Author if tab.blame.is_some() => "Click to close annotations",
            VisionClick::Author => "Click to annotate with Git Blame",
        };
        if r.on_hover_text(hint).clicked() {
            actions.push(match click {
                VisionClick::Usages(idx) => Action::ShowUsagesAt(idx),
                VisionClick::Implementations(idx) => Action::GotoImplementation(idx),
                VisionClick::Author => Action::ToggleAnnotate,
            });
        }
    }

    let gutter_response = gutter_response.on_hover_cursor(CursorIcon::PointingHand);
    let row_at = |y: f32| galley.rows.iter().position(|r| y - origin.y >= r.rect.min.y && y - origin.y < r.rect.max.y);
    if let Some(pos) = gutter_response.hover_pos().filter(|p| gutter.icons.contains(&p.x)) {
        if let Some(&(_, _, down)) = row_at(pos.y).and_then(|i| tab.impl_marks.iter().find(|m| m.0 == i as u32)) {
            let text = if down { "Has implementations — click to navigate" } else { "Implements an interface — click to navigate" };
            egui::show_tooltip_at_pointer(ui.ctx(), ui.layer_id(), id.with("impl-mark"), |ui| ui.label(text));
        }
    }
    if let (Some(blame), Some(zone)) = (&tab.blame, &gutter.blame) {
        if let Some(pos) = gutter_response.hover_pos().filter(|p| zone.contains(&p.x)) {
            if let Some(b) = row_at(pos.y).and_then(|i| blame.get(i)) {
                egui::show_tooltip_at_pointer(ui.ctx(), ui.layer_id(), id.with("blame"), |ui| {
                    ui.set_max_width(420.0);
                    if b.uncommitted() {
                        ui.label("Not Committed Yet");
                        return;
                    }
                    ui.label(RichText::new(format!("{}  {} <{}>", b.hash, b.author, b.email)).monospace().size(12.0));
                    ui.label(RichText::new(format!("{}  ({})", b.date, ago(b.time))).color(theme::p().text_muted));
                    ui.add_space(4.0);
                    ui.label(&b.summary);
                    ui.add_space(4.0);
                    ui.label(RichText::new("Click to show the commit · right-click for options").small().color(theme::p().text_muted));
                });
            }
        }
    }
    if gutter_response.secondary_clicked() {
        let pos = gutter_response.interact_pointer_pos();
        tab.blame_menu = pos.filter(|p| gutter.blame.as_ref().is_some_and(|z| z.contains(&p.x))).and_then(|p| row_at(p.y));
    }
    gutter_response.context_menu(|ui| {
        let line = tab.blame_menu;
        if let (Some(line), Some(blame)) = (line, &tab.blame) {
            // GoLand's annotation menu.
            if let Some(b) = blame.get(line).filter(|b| !b.uncommitted()) {
                if ui.button(format!("Show Diff ({})", b.hash)).clicked() {
                    actions.push(Action::ShowCommit(b.hash.clone()));
                    ui.close_menu();
                }
                if ui.button("Copy Revision Number").clicked() {
                    ui.ctx().copy_text(b.hash.clone());
                    ui.close_menu();
                }
                ui.separator();
            }
            let style = env.annotate;
            ui.menu_button("View", |ui| {
                for (key, label, on) in [("author", "Author", style.author), ("date", "Date", style.date), ("revision", "Revision", style.revision)] {
                    if ui.selectable_label(on, label).clicked() {
                        actions.push(Action::AnnotateOption(key.to_owned()));
                    }
                }
            });
            ui.menu_button("Names", |ui| {
                for (key, label) in [("full", "Full Name"), ("first", "First Name"), ("last", "Last Name"), ("initials", "Initials"), ("email", "Email")] {
                    if ui.selectable_label(style.names == key, label).clicked() {
                        actions.push(Action::AnnotateOption(format!("names:{key}")));
                    }
                }
            });
            ui.menu_button("Colors", |ui| {
                for (key, label) in [("order", "Order"), ("author", "Author"), ("hide", "Hide")] {
                    if ui.selectable_label(style.colors == key, label).clicked() {
                        actions.push(Action::AnnotateOption(format!("colors:{key}")));
                    }
                }
            });
            ui.separator();
        }
        let label = if tab.blame.is_some() { "Close Annotations" } else { "Annotate with Git Blame" };
        if ui.button(label).clicked() {
            actions.push(Action::ToggleAnnotate);
            ui.close_menu();
        }
    });
    if gutter_response.clicked() {
        if let Some(pos) = gutter_response.interact_pointer_pos() {
            let in_blame = gutter.blame.as_ref().is_some_and(|z| z.contains(&pos.x));
            let blamed = row_at(pos.y).and_then(|i| tab.blame.as_ref()?.get(i)).map(|b| b.hash.clone());
            if let (true, Some(hash)) = (in_blame, blamed) {
                actions.push(Action::ShowCommit(hash));
            } else if let Some(i) = row_at(pos.y) {
                let line = i as u32 + 1;
                let has_marker = tab.is_go() && tab.text.split('\n').nth(i).and_then(run_marker).is_some();
                let has_breakpoint = env.breakpoints.is_some_and(|b| b.contains(&line));
                if gutter.fold.contains(&pos.x) && tab.folds.iter().any(|f| f.0 == i as u32) {
                    tab.toggle_fold(i as u32);
                } else if let Some(&(_, idx, _)) = tab.impl_marks.iter().find(|m| m.0 == i as u32).filter(|_| gutter.icons.contains(&pos.x)) {
                    actions.push(Action::GotoImplementation(idx));
                } else if gutter.icons.contains(&pos.x) && has_marker && !has_breakpoint {
                    actions.push(Action::RunMarker(line));
                } else if !gutter.vcs.contains(&pos.x) {
                    actions.push(Action::ToggleBreakpoint(line));
                }
            }
        }
    }

    if output.response.clicked() && ui.input(|i| i.modifiers.command) && tab.is_go() {
        *env.completion = None;
        actions.push(Action::Definition(tab.cursor));
    }

    if changed && tab.is_go() {
        let prev = tab.cursor.checked_sub(1).and_then(|i| tab.char_at(i));
        // Auto-popup completion while typing, like GoLand.
        match prev {
            Some(c) if c == '.' || textpos::is_ident(c) => request_completion(tab, env.completion, actions),
            _ => *env.completion = None,
        }
        if prev == Some(',') || env.signature.is_some() {
            actions.push(Action::SignatureHelp(tab.cursor));
        }
    } else if output.cursor_range.is_some() && tab.cursor != cursor_before {
        let moved = env.completion.as_ref().is_some_and(|p| p.path == tab.path && p.cursor != tab.cursor);
        if moved {
            *env.completion = None;
        }
        if env.signature.is_some() {
            actions.push(Action::SignatureHelp(tab.cursor));
        }
    }
    if tab.cursor != cursor_before || changed {
        actions.push(Action::CursorMoved);
    }

    if let Some(idx) = jump {
        let rect = galley.pos_from_ccursor(CCursor::new(idx)).translate(origin.to_vec2());
        ui.scroll_to_rect(rect.expand(row_height), Some(Align::Center));
    }

    completion_popup(ui, tab, env, galley, origin, focused, scroll_to_selected, actions);
    signature_popup(ui, tab, env, focused);
    hover(ui, tab, env, &output, id, gutter.rect.right(), actions);
}

/// Screen rect of the char range `[a, b)`, clipped to the row of `a`.
fn range_rect(galley: &egui::Galley, origin: egui::Pos2, a: usize, b: usize, min_width: f32) -> Rect {
    let ra = galley.pos_from_ccursor(CCursor::new(a));
    let mut rb = galley.pos_from_ccursor(CCursor::new(b));
    if (rb.min.y - ra.min.y).abs() > 1.0 {
        let row_end = galley.rows.iter().find(|r| (r.rect.min.y - ra.min.y).abs() < 1.0).map_or(ra.max.x, |r| r.rect.max.x);
        rb = Rect::from_min_max(egui::pos2(row_end, ra.min.y), egui::pos2(row_end, ra.max.y));
    }
    let mut rect = Rect::from_min_max(ra.min, egui::pos2(rb.max.x.max(ra.min.x + min_width), ra.max.y));
    rect = rect.translate(origin.to_vec2());
    rect
}

/// Caret row, indent guides, identifier and search highlights, matched braces.
#[allow(clippy::too_many_arguments)]
fn background_shapes(
    ui: &egui::Ui,
    tab: &Tab,
    env: &Env,
    galley: &egui::Galley,
    origin: egui::Pos2,
    gutter: &Gutter,
    hidden: &[(u32, u32)],
    char_width: f32,
) -> Vec<Shape> {
    let mut shapes = Vec::new();
    let clip = ui.clip_rect();
    let right = clip.right().max(gutter.rect.right());
    let is_hidden = |line: u32| hidden.iter().any(|&(s, e)| s <= line && line <= e);
    let cursor_line = tab.line_of(tab.cursor);
    if tab.selection.0 == tab.selection.1 {
        if let Some(row) = galley.rows.get(cursor_line as usize) {
            let y = origin.y + row.rect.min.y..=origin.y + row.rect.max.y;
            shapes.push(Shape::rect_filled(Rect::from_x_y_ranges(gutter.rect.right()..=right, y), 0.0, theme::p().caret_row));
        }
    }
    if env.show_indent_guides {
        let tab_width = tab
            .text
            .find('\t')
            .map(|b| tab.text[..b].chars().count())
            .map(|i| galley.pos_from_ccursor(CCursor::new(i + 1)).min.x - galley.pos_from_ccursor(CCursor::new(i)).min.x)
            .filter(|w| *w > 1.0)
            .unwrap_or(4.0 * char_width);
        let levels = indent_levels(&tab.text);
        for (i, row) in galley.rows.iter().enumerate() {
            let (top, bottom) = (origin.y + row.rect.min.y, origin.y + row.rect.max.y);
            if bottom < clip.top() || top > clip.bottom() || is_hidden(i as u32) {
                continue;
            }
            for level in 0..levels.get(i).copied().unwrap_or(0) {
                let x = (origin.x + level as f32 * tab_width + 1.0).round() + 0.5;
                shapes.push(Shape::line_segment([egui::pos2(x, top), egui::pos2(x, bottom)], Stroke::new(1.0_f32, theme::p().indent_guide)));
            }
        }
    }
    for &(a, b) in env.highlights {
        shapes.push(Shape::rect_filled(range_rect(galley, origin, a, b, 0.0), 2.0, theme::p().identifier_under_caret));
    }
    for (i, &(a, b)) in env.search.iter().enumerate() {
        let color = if env.search_current == Some(i) { theme::p().search_match_current } else { theme::p().search_match };
        shapes.push(Shape::rect_filled(range_rect(galley, origin, a, b, 2.0), 2.0, color));
    }
    for &(a, b) in tab.carets.iter().filter(|(a, b)| a != b) {
        shapes.push(Shape::rect_filled(range_rect(galley, origin, a, b, 0.0), 0.0, theme::p().selection));
    }
    if let Some((a, b)) = matching_brace(&tab.text, tab.cursor) {
        for idx in [a, b] {
            shapes.push(Shape::rect_filled(range_rect(galley, origin, idx, idx + 1, 0.0), 2.0, theme::p().matched_brace));
        }
    }
    shapes
}

/// Indentation depth of each line; blank lines take the depth of the next line.
fn indent_levels(text: &str) -> Vec<usize> {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut levels = vec![0; lines.len()];
    let mut next = 0;
    for (i, line) in lines.iter().enumerate().rev() {
        if line.trim().is_empty() {
            levels[i] = next;
        } else {
            let tabs = line.chars().take_while(|c| *c == '\t').count();
            let spaces = line.chars().take_while(|c| *c == ' ').count() / 4;
            levels[i] = tabs.max(spaces);
            next = levels[i];
        }
    }
    levels
}

/// The bracket next to the cursor and its partner (char indices).
fn matching_brace(text: &str, cursor: usize) -> Option<(usize, usize)> {
    let chars: Vec<char> = text.chars().collect();
    let pairs = [('(', ')'), ('[', ']'), ('{', '}')];
    let candidates = [cursor, cursor.wrapping_sub(1)];
    for at in candidates.into_iter().filter(|&i| i < chars.len()) {
        let c = chars[at];
        if let Some(&(open, close)) = pairs.iter().find(|(o, _)| *o == c) {
            let mut depth = 0;
            for (j, &d) in chars.iter().enumerate().skip(at) {
                depth += (d == open) as i32 - (d == close) as i32;
                if depth == 0 {
                    return Some((at, j));
                }
            }
        }
        if let Some(&(open, close)) = pairs.iter().find(|(_, cl)| *cl == c) {
            let mut depth = 0;
            for j in (0..=at).rev() {
                depth += (chars[j] == close) as i32 - (chars[j] == open) as i32;
                if depth == 0 {
                    return Some((j, at));
                }
            }
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn paint_gutter(ui: &egui::Ui, tab: &Tab, env: &Env, galley: &egui::Galley, origin: egui::Pos2, gutter: &Gutter, font: &FontId, hidden: &[(u32, u32)]) {
    let painter = ui.painter();
    let clip = ui.clip_rect();
    let right = clip.right().max(gutter.rect.right());
    painter.rect_filled(gutter.rect.intersect(clip), 0.0, theme::p().panel_bg);
    let cursor_line = tab.line_of(tab.cursor);
    let is_hidden = |line: u32| hidden.iter().any(|&(s, e)| s <= line && line <= e);
    // The commit under the pointer in the Annotate column.
    let hovered_commit: Option<String> = gutter.blame.as_ref().and_then(|zone| {
        let pos = ui.input(|i| i.pointer.hover_pos()).filter(|p| zone.contains(&p.x) && clip.contains(*p))?;
        let row = galley.rows.iter().position(|r| pos.y - origin.y >= r.rect.min.y && pos.y - origin.y < r.rect.max.y)?;
        tab.blame.as_ref()?.get(row).map(|b| b.hash.clone())
    });
    let mut lines = tab.text.split('\n');
    let icon_x = (gutter.icons.start + gutter.icons.end) / 2.0;
    // Without wrapping, galley row i is line i + 1.
    for (i, row) in galley.rows.iter().enumerate() {
        let text = lines.next().unwrap_or_default();
        let (top, bottom) = (origin.y + row.rect.min.y, origin.y + row.rect.max.y);
        let line0 = i as u32;
        if bottom < clip.top() || top > clip.bottom() || is_hidden(line0) {
            continue;
        }
        let line = line0 + 1;
        let mid = (top + bottom) / 2.0;
        let line_rect = Rect::from_x_y_ranges(gutter.rect.right()..=right, top..=bottom);
        let has_breakpoint = env.breakpoints.is_some_and(|b| b.contains(&line));
        if env.exec_line == Some(line) {
            painter.rect_filled(line_rect, 0.0, EXEC_LINE_BG);
        } else if has_breakpoint {
            painter.rect_filled(line_rect, 0.0, BREAKPOINT_LINE_BG);
        }
        if let (Some(blame), Some(zone), Some((_, view))) = (&tab.blame, &gutter.blame, &tab.blame_view) {
            if let Some(b) = blame.get(i) {
                // Every line shows its commit, like GoLand; the hovered commit's lines are highlighted.
                let cell = Rect::from_x_y_ranges(zone.start..=zone.end - 4.0, top..=bottom);
                let hovered = hovered_commit.as_deref() == Some(b.hash.as_str()) && !b.uncommitted();
                let fill = if hovered {
                    // The hovered commit's lines: one clear, solid highlight.
                    Some(mix(theme::p().panel_bg, theme::p().accent, 0.32))
                } else {
                    blame_color(env.annotate, b, view.ranks.get(i).copied().unwrap_or(1.0))
                };
                if let Some(c) = fill {
                    painter.rect_filled(cell, 0.0, c);
                }
                if let Some(label) = view.labels.get(i).filter(|l| !l.is_empty()) {
                    let color = if hovered { theme::p().text } else { theme::p().editor_text.gamma_multiply(0.7) };
                    // Cut with "…" when the column is narrower than the text.
                    let mut job = LayoutJob::simple_singleline(label.clone(), FontId::proportional(BLAME_FONT), color);
                    job.wrap = egui::text::TextWrapping {
                        max_width: (zone.end - zone.start - 14.0).max(8.0),
                        max_rows: 1,
                        break_anywhere: true,
                        overflow_character: Some('…'),
                    };
                    let galley = ui.fonts(|f| f.layout_job(job));
                    painter.galley(egui::pos2(zone.start + 8.0, mid - galley.size().y / 2.0), galley, color);
                }
            }
        }
        let number_color = if line0 == cursor_line { theme::p().line_number_current } else { theme::p().line_number };
        painter.text(egui::pos2(gutter.numbers_right, mid), Align2::RIGHT_CENTER, line.to_string(), font.clone(), number_color);
        if env.bookmarks.is_some_and(|b| b.contains(&line0)) {
            let r = Rect::from_center_size(egui::pos2(gutter.rect.left() + 6.0, mid), vec2(8.0, 11.0));
            icons::paint(painter, r.expand(2.0), icons::Icon::Bookmarks, theme::p().text_muted);
        }
        let impl_mark = tab.impl_marks.iter().find(|m| m.0 == line0).map(|m| m.2);
        if has_breakpoint {
            painter.circle_filled(egui::pos2(icon_x, mid), 5.5, BREAKPOINT_COLOR);
        } else if let Some(down) = impl_mark {
            paint_impl_icon(painter, egui::pos2(icon_x, mid), down);
        } else if tab.is_go() && run_marker(text).is_some() {
            let x = icon_x - 3.5;
            painter.add(Shape::convex_polygon(
                vec![egui::pos2(x, mid - 5.0), egui::pos2(x + 8.5, mid), egui::pos2(x, mid + 5.0)],
                RUN_MARKER_COLOR,
                Stroke::NONE,
            ));
        }
        if env.exec_line == Some(line) {
            let x = icon_x - 4.0;
            painter.add(Shape::convex_polygon(
                vec![egui::pos2(x, mid - 5.0), egui::pos2(x + 9.0, mid), egui::pos2(x, mid + 5.0)],
                EXEC_ARROW_COLOR,
                Stroke::NONE,
            ));
        }
        if tab.folds.iter().any(|f| f.0 == line0) {
            let x = (gutter.fold.start + gutter.fold.end) / 2.0;
            let points = if tab.folded.contains(&line0) {
                vec![egui::pos2(x - 2.5, mid - 4.0), egui::pos2(x + 3.0, mid), egui::pos2(x - 2.5, mid + 4.0)]
            } else {
                vec![egui::pos2(x - 4.0, mid - 2.0), egui::pos2(x + 4.0, mid - 2.0), egui::pos2(x, mid + 3.0)]
            };
            painter.add(Shape::convex_polygon(points, FOLD_MARKER_COLOR, Stroke::NONE));
        }
    }
    // VCS change markers next to the text.
    let row_y = |line: u32| galley.rows.get(line as usize).map(|r| (origin.y + r.rect.min.y, origin.y + r.rect.max.y));
    for change in &tab.changes {
        let x = gutter.vcs.start + 1.0..=gutter.vcs.start + 4.0;
        match change.kind {
            ChangeKind::Added | ChangeKind::Modified => {
                let (Some((top, _)), Some((_, bottom))) = (row_y(change.start), row_y(change.end.saturating_sub(1).max(change.start))) else {
                    continue;
                };
                let color = if change.kind == ChangeKind::Added { theme::p().added_lines } else { theme::p().modified_lines };
                painter.rect_filled(Rect::from_x_y_ranges(x, top + 1.0..=bottom - 1.0), 1.0, color);
            }
            ChangeKind::Deleted => {
                let y = row_y(change.start).map_or_else(|| row_y(change.start.saturating_sub(1)).map_or(0.0, |r| r.1), |r| r.0);
                let x0 = gutter.vcs.start;
                painter.add(Shape::convex_polygon(
                    vec![egui::pos2(x0, y - 4.0), egui::pos2(x0 + 5.0, y), egui::pos2(x0, y + 4.0)],
                    theme::p().deleted_lines,
                    Stroke::NONE,
                ));
            }
        }
    }
}

/// Inlay hints in their layout gaps, the `…` of folded regions and template placeholders.
#[allow(clippy::too_many_arguments)]
fn paint_text_decorations(
    ui: &egui::Ui,
    tab: &Tab,
    env: &Env,
    galley: &egui::Galley,
    origin: egui::Pos2,
    hidden: &[(u32, u32)],
    hint_font: &FontId,
    hint_char_w: f32,
) -> Vec<(Rect, VisionClick)> {
    let painter = ui.painter();
    let clip = ui.clip_rect();
    let at = |idx: usize| galley.pos_from_ccursor(CCursor::new(idx)).translate(origin.to_vec2());
    let is_hidden = |line: u32| hidden.iter().any(|&(s, e)| s <= line && line <= e);
    if env.show_hints {
        let len = tab.text.chars().count();
        for (idx, label) in tab.hints.iter().filter(|(idx, _)| *idx <= len) {
            let r = at(*idx);
            if !clip.intersects(r) || is_hidden(tab.line_of(*idx)) {
                continue;
            }
            let w = hint_width(label, hint_char_w);
            let rect = Rect::from_min_max(egui::pos2(r.left() - w + 1.0, r.top() + 2.0), egui::pos2(r.left() - 2.0, r.bottom() - 2.0));
            painter.rect_filled(rect, 3.0, theme::p().hint_bg);
            painter.text(rect.center(), Align2::CENTER_CENTER, label.trim(), hint_font.clone(), theme::p().hint_fg);
        }
    }
    for &(start, _) in tab.folds.iter().filter(|f| tab.folded.contains(&f.0) && !is_hidden(f.0)) {
        if let Some(row) = galley.rows.get(start as usize) {
            let y = origin.y + row.rect.center().y;
            let x = origin.x + row.rect.max.x + 8.0;
            let rect = Rect::from_center_size(egui::pos2(x + 12.0, y), vec2(26.0, row.rect.height() - 4.0));
            if clip.intersects(rect) {
                painter.rect_filled(rect, 4.0, theme::p().hint_bg);
                painter.text(rect.center(), Align2::CENTER_CENTER, "…", hint_font.clone(), theme::p().hint_fg);
            }
        }
    }
    // Code Vision after a declaration's first line, like GoLand:
    // "3 usages   1 implementation   👤 Hari Sandy +4".
    let mut author_rects: Vec<(Rect, VisionClick)> = Vec::new();
    let mut lines: Vec<u32> = Vec::new();
    if env.show_usages {
        lines.extend(tab.vision.iter().filter(|v| v.usages.is_some() || v.implementations.is_some()).map(|v| v.line));
    }
    if env.show_authors {
        lines.extend(tab.authors.iter().map(|a| a.0));
    }
    lines.sort_unstable();
    lines.dedup();
    let color = theme::p().hint_fg.gamma_multiply(0.85);
    for line in lines {
        let Some(row) = galley.rows.get(line as usize).filter(|_| !is_hidden(line)) else {
            continue;
        };
        let folded = if tab.folded.contains(&line) { 40.0 } else { 0.0 };
        let mut pos = egui::pos2(origin.x + row.rect.max.x + 28.0 + folded, origin.y + row.rect.center().y);
        if !clip.contains(pos) {
            continue;
        }
        let mut item = |text: String, click: VisionClick| {
            let r = painter.text(pos, Align2::LEFT_CENTER, text, hint_font.clone(), color);
            author_rects.push((r.expand(2.0), click));
            pos.x = r.right() + 16.0;
        };
        if env.show_usages {
            if let Some(v) = tab.vision.iter().find(|v| v.line == line) {
                if let Some(n) = v.usages {
                    let text = match n {
                        0 => "no usages".to_owned(),
                        1 => "1 usage".to_owned(),
                        n => format!("{n} usages"),
                    };
                    item(text, VisionClick::Usages(v.idx));
                }
                if let Some(n) = v.implementations.filter(|&n| n > 0) {
                    item(if n == 1 { "1 implementation".to_owned() } else { format!("{n} implementations") }, VisionClick::Implementations(v.idx));
                }
            }
        }
        if env.show_authors {
            if let Some((_, label)) = tab.authors.iter().find(|a| a.0 == line) {
                item(format!("👤 {label}"), VisionClick::Author);
            }
        }
    }
    for &(_, b) in &tab.carets {
        let r = at(b);
        painter.line_segment([r.left_top(), r.left_bottom()], Stroke::new(2.0_f32, theme::p().text));
    }
    if let Some(sn) = &tab.snippet {
        for (i, &(a, b)) in sn.stops.iter().enumerate().take(sn.stops.len() - 1) {
            let rect = at(a).union(at(b)).expand2(vec2(1.0, 0.0));
            let color = if i == sn.current { SNIPPET_STOP } else { SNIPPET_STOP.gamma_multiply(0.45) };
            painter.rect_stroke(rect, 2.0, Stroke::new(1.0_f32, color), egui::StrokeKind::Outside);
        }
    }
    author_rects
}

/// Wavy underlines for errors and warnings, like GoLand.
#[allow(clippy::too_many_arguments)]
fn paint_diagnostics(ui: &egui::Ui, tab: &Tab, env: &Env, galley: &egui::Galley, origin: egui::Pos2, hidden: &[(u32, u32)], char_width: f32) {
    let painter = ui.painter();
    let clip = ui.clip_rect();
    let len = tab.text.chars().count();
    for &(a, b, severity) in env.diagnostics {
        let color = match severity {
            Severity::Error => theme::p().error,
            Severity::Warning => theme::p().warning,
            _ => continue,
        };
        let (a, b) = (a.min(len), b.min(len));
        if hidden.iter().any(|&(s, e)| (s..=e).contains(&tab.line_of(a))) {
            continue;
        }
        let rect = range_rect(galley, origin, a, b, char_width);
        if !clip.intersects(rect) {
            continue;
        }
        let y = rect.bottom() - 1.5;
        let mut points = Vec::new();
        let mut x = rect.left();
        let mut up = true;
        while x <= rect.right() {
            points.push(egui::pos2(x, if up { y - 1.5 } else { y + 0.5 }));
            x += 2.0;
            up = !up;
        }
        painter.add(Shape::line(points, Stroke::new(1.0_f32, color)));
    }
}

/// The smallest syntax node strictly containing the char range `sel` (⌥↑).
pub fn expand_selection(text: &str, sel: (usize, usize)) -> Option<(usize, usize)> {
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&tree_sitter_go::LANGUAGE.into()).ok()?;
    let tree = parser.parse(text, None)?;
    let (a, b) = (textpos::char_to_byte(text, sel.0), textpos::char_to_byte(text, sel.1));
    let mut node = tree.root_node().descendant_for_byte_range(a, b)?;
    loop {
        let (s, e) = (node.start_byte(), node.end_byte());
        if s <= a && e >= b && (s < a || e > b) {
            return Some((text[..s].chars().count(), text[..e].chars().count()));
        }
        node = node.parent()?;
    }
}

/// The function a gutter ▶ runs: `main`, or a Test/Benchmark/Fuzz/Example function.
pub fn run_marker(line: &str) -> Option<&str> {
    let rest = line.strip_prefix("func ")?;
    let name_len = rest.chars().take_while(|c| textpos::is_ident(*c)).count();
    let (name, after) = rest.split_at(name_len);
    if !after.starts_with('(') {
        return None;
    }
    let runnable = name == "main" && after.starts_with("()")
        || ["Test", "Benchmark", "Fuzz", "Example"].iter().any(|p| name.strip_prefix(p).is_some_and(|s| s.chars().next().is_none_or(|c| !c.is_lowercase())));
    runnable.then_some(name)
}

/// Auto-closing pairs, smart Enter and Tab-expanded templates. Text events
/// handled here are removed so the TextEdit does not insert them again.
fn handle_typing(ui: &egui::Ui, tab: &mut Tab, actions: &mut Vec<Action>) {
    let events = ui.input(|i| i.events.clone());
    let mut handled = vec![false; events.len()];
    for (n, event) in events.iter().enumerate() {
        if !tab.carets.is_empty() {
            // Multi-caret: edits go to every caret; moving the cursor drops the extra ones.
            let op = match event {
                Event::Text(t) => Some(MultiOp::Insert(t.clone())),
                Event::Paste(t) => Some(MultiOp::Insert(t.clone())),
                Event::Key { key: Key::Enter, pressed: true, .. } => Some(MultiOp::Insert("\n".to_owned())),
                Event::Key { key: Key::Backspace, pressed: true, modifiers, .. } if modifiers.is_none() => Some(MultiOp::Backspace),
                Event::Key { key: Key::Delete, pressed: true, modifiers, .. } if modifiers.is_none() => Some(MultiOp::Delete),
                Event::Key { key: Key::Escape, pressed: true, .. } => {
                    tab.carets.clear();
                    handled[n] = true;
                    continue;
                }
                Event::Key { key: Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown, pressed: true, .. } => {
                    tab.carets.clear();
                    None
                }
                _ => None,
            };
            if let Some(op) = op {
                tab.multi_edit(&op);
                handled[n] = true;
                continue;
            }
        }
        let done = match event {
            Event::Text(t) => type_text(tab, t, actions),
            Event::Key { key: Key::Enter, pressed: true, modifiers, .. } if modifiers.is_none() => {
                smart_enter(tab);
                true
            }
            Event::Key { key: Key::Tab, pressed: true, modifiers, .. } if modifiers.is_none() => {
                if tab.snippet.is_some() {
                    tab.next_stop();
                    true
                } else {
                    tab.is_go() && expand_template(tab, actions)
                }
            }
            _ => false,
        };
        if done {
            handled[n] = true;
            tab.track_snippet();
        } else if matches!(
            event,
            Event::Text(_) | Event::Paste(_) | Event::Key { key: Key::Enter | Key::Tab | Key::Backspace | Key::Delete, pressed: true, .. }
        ) {
            // Keep event order: let the TextEdit handle everything from here on.
            break;
        }
    }
    if handled.iter().any(|h| *h) {
        actions.push(Action::Changed);
        tab.dirty = true;
        ui.ctx().input_mut(|i| {
            let mut n = 0;
            i.events.retain(|_| {
                let keep = !handled.get(n).copied().unwrap_or(false);
                n += 1;
                keep
            });
        });
    }
}

fn type_text(tab: &mut Tab, text: &str, actions: &mut Vec<Action>) -> bool {
    let mut chars = text.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else {
        return false;
    };
    let (sel_a, sel_b) = tab.selection;
    let cursor = tab.cursor;
    let next = tab.char_at(cursor);
    let prev = cursor.checked_sub(1).and_then(|i| tab.char_at(i));
    match c {
        '(' | '[' | '{' | '"' | '`' | '\'' => {
            let close = match c {
                '(' => ')',
                '[' => ']',
                '{' => '}',
                quote => quote,
            };
            if sel_a != sel_b && tab.snippet.is_none() {
                // Surround the selection.
                let inner: String = tab.text.chars().skip(sel_a).take(sel_b - sel_a).collect();
                tab.replace(sel_a, sel_b, &format!("{c}{inner}{close}"));
                tab.select(sel_a + 1, sel_b + 1);
                return true;
            }
            if sel_a != sel_b {
                return false;
            }
            let quote = c == close;
            if quote && next == Some(c) {
                tab.jump(cursor + 1);
                return true;
            }
            let next_ok = next.is_none_or(|n| n.is_whitespace() || ")]},;:".contains(n));
            let prev_ok = !quote || prev.is_none_or(|p| !textpos::is_ident(p) && p != c);
            if !(next_ok && prev_ok) {
                return false;
            }
            tab.replace(cursor, cursor, &format!("{c}{close}"));
            tab.jump(cursor + 1);
            if c == '(' && tab.is_go() {
                actions.push(Action::SignatureHelp(cursor + 1));
            }
            true
        }
        ')' | ']' | '}' => {
            if next == Some(c) && sel_a == sel_b {
                tab.jump(cursor + 1);
                return true;
            }
            // Outdent a closing brace typed on an otherwise blank line.
            let line_start = tab.line_start(tab.line_of(cursor));
            let before: String = tab.text.chars().skip(line_start).take(cursor - line_start).collect();
            if c == '}' && sel_a == sel_b && before.ends_with('\t') && before.trim().is_empty() {
                tab.replace(cursor - 1, cursor, "}");
                tab.jump(cursor);
                return true;
            }
            false
        }
        _ => false,
    }
}

/// Enter keeps the line's indentation, indents after an opening bracket, and
/// splits `{}` onto separate lines.
fn smart_enter(tab: &mut Tab) {
    let (sel_a, sel_b) = tab.selection;
    let cursor = if sel_a != sel_b {
        tab.replace(sel_a, sel_b, "");
        sel_a
    } else {
        tab.cursor
    };
    let line_start = tab.line_start(tab.line_of(cursor));
    let before: String = tab.text.chars().skip(line_start).take(cursor - line_start).collect();
    let indent: String = before.chars().take_while(|c| *c == '\t' || *c == ' ').collect();
    let opener = before.trim_end().chars().last();
    let next = tab.char_at(cursor);
    let closes = matches!((opener, next), (Some('{'), Some('}')) | (Some('('), Some(')')) | (Some('['), Some(']')));
    if closes {
        let first = format!("\n{indent}\t");
        tab.replace(cursor, cursor, &format!("{first}\n{indent}"));
        tab.jump(cursor + first.chars().count());
    } else {
        let extra = if matches!(opener, Some('{' | '(' | '[')) { "\t" } else { "" };
        let insert = format!("\n{indent}{extra}");
        tab.replace(cursor, cursor, &insert);
        tab.jump(cursor + insert.chars().count());
    }
}

fn expand_template(tab: &mut Tab, actions: &mut Vec<Action>) -> bool {
    if tab.selection.0 != tab.selection.1 {
        return false;
    }
    let Some(expansion) = templates::expand_at(&tab.text, tab.cursor) else {
        return false;
    };
    if expansion.needs_import {
        actions.push(Action::OrganizeImports);
    }
    tab.start_snippet(expansion);
    true
}

fn request_completion(tab: &Tab, completion: &mut Option<CompletionPopup>, actions: &mut Vec<Action>) {
    let anchor = textpos::word_start(&tab.text, tab.cursor);
    // Keep showing the previous list for the same word until the new one arrives.
    let items = match completion.take() {
        Some(p) if p.path == tab.path && p.anchor == anchor => p.items,
        _ => Vec::new(),
    };
    *completion = Some(CompletionPopup { path: tab.path.clone(), anchor, cursor: tab.cursor, request_id: None, items, selected: 0 });
    actions.push(Action::Completion(tab.cursor));
}

fn apply_completion(tab: &mut Tab, anchor: usize, item: &CompletionItem, actions: &mut Vec<Action>) {
    let cursor = tab.cursor.max(anchor);
    if item.snippet {
        tab.replace(anchor, cursor, &item.insert);
        tab.jump(anchor + item.insert.chars().count());
        expand_template(tab, actions);
        return;
    }
    // The main replacement and e.g. an added import are applied together.
    let main = TextEdit { start: textpos::char_to_lsp(&tab.text, anchor), end: textpos::char_to_lsp(&tab.text, cursor), new_text: item.insert.clone() };
    let shift: isize = item
        .additional_edits
        .iter()
        .filter(|e| e.end <= main.start)
        .map(|e| {
            let removed = textpos::lsp_to_char(&tab.text, e.end.0, e.end.1) - textpos::lsp_to_char(&tab.text, e.start.0, e.start.1);
            e.new_text.chars().count() as isize - removed as isize
        })
        .sum();
    let mut edits = item.additional_edits.clone();
    edits.push(main);
    tab.set_text(lsp::apply_edits(&tab.text, &edits));
    tab.jump((anchor as isize + shift) as usize + item.insert.chars().count());
}

#[allow(clippy::too_many_arguments)]
fn completion_popup(
    ui: &egui::Ui,
    tab: &mut Tab,
    env: &mut Env,
    galley: &egui::Galley,
    origin: egui::Pos2,
    focused: bool,
    scroll_to_selected: bool,
    actions: &mut Vec<Action>,
) {
    let Some(popup) = env.completion.as_mut() else {
        return;
    };
    if popup.path != tab.path || popup.items.is_empty() || !focused {
        return;
    }
    let anchor = galley.pos_from_ccursor(CCursor::new(popup.anchor));
    let pos = origin + anchor.left_bottom().to_vec2() + vec2(-4.0, 2.0);
    let mut clicked = None;
    egui::Area::new(Id::new("sleepgo-completion")).order(egui::Order::Foreground).fixed_pos(pos).show(ui.ctx(), |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.set_min_width(360.0);
            egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                for (i, item) in popup.items.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let (icon, color) = kind_icon(item.kind);
                        ui.label(RichText::new(icon).monospace().color(color));
                        let response = ui.selectable_label(i == popup.selected, RichText::new(&item.label).monospace());
                        if scroll_to_selected && i == popup.selected {
                            response.scroll_to_me(None);
                        }
                        if response.clicked() {
                            clicked = Some(i);
                        }
                        let detail: String = item.detail.chars().take(48).collect();
                        ui.label(RichText::new(detail).monospace().weak());
                    });
                }
            });
        });
    });
    if let Some(i) = clicked {
        let (anchor, item) = (popup.anchor, popup.items[i].clone());
        *env.completion = None;
        apply_completion(tab, anchor, &item, actions);
        actions.push(Action::Changed);
        ui.ctx().request_repaint();
    }
}

fn signature_popup(ui: &egui::Ui, tab: &Tab, env: &Env, focused: bool) {
    let (Some(sig), Some(cursor)) = (env.signature.as_ref(), tab.cursor_rect) else {
        return;
    };
    if sig.path != tab.path || !focused {
        return;
    }
    let font = FontId::monospace(env.font_size - 1.0);
    let normal = TextFormat::simple(font.clone(), ui.visuals().text_color());
    let active = TextFormat::simple(font, ACTIVE_PARAM_COLOR);
    let mut job = LayoutJob::default();
    let chars: Vec<char> = sig.label.chars().collect();
    let (a, b) = sig.active.unwrap_or((chars.len(), chars.len()));
    let part = |r: std::ops::Range<usize>| chars[r.start.min(chars.len())..r.end.min(chars.len())].iter().collect::<String>();
    job.append(&part(0..a), 0.0, normal.clone());
    job.append(&part(a..b), 0.0, active);
    job.append(&part(b..chars.len()), 0.0, normal);
    egui::Area::new(Id::new("sleepgo-signature"))
        .order(egui::Order::Foreground)
        .pivot(Align2::LEFT_BOTTOM)
        .fixed_pos(cursor.left_top() - vec2(4.0, 4.0))
        .interactable(false)
        .show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.label(job);
            });
        });
}

fn hover(ui: &egui::Ui, tab: &Tab, env: &mut Env, output: &egui::text_edit::TextEditOutput, id: Id, text_left: f32, actions: &mut Vec<Action>) {
    // Text scrolled under the sticky gutter has no hover.
    let pointer = ui.input(|i| (!i.pointer.any_down()).then(|| i.pointer.hover_pos()).flatten()).filter(|p| p.x > text_left);
    let idx = pointer.filter(|_| output.response.hovered() && tab.is_go()).map(|p| output.galley.cursor_from_pos(p - output.galley_pos).ccursor.index);
    let Some(idx) = idx else {
        *env.hover = None;
        return;
    };
    // Moving within the same identifier keeps the tooltip.
    let word = textpos::word_start(&tab.text, idx + 1);
    let same = env.hover.as_ref().is_some_and(|h| h.path == tab.path && h.word == word);
    if !same {
        *env.hover = Some(Hover { path: tab.path.clone(), idx, word, since: Instant::now(), request_id: None, text: None });
    }
    let Some(h) = env.hover.as_mut() else {
        return;
    };
    if h.request_id.is_none() {
        if h.since.elapsed() >= HOVER_DELAY {
            actions.push(Action::Hover(h.idx));
        } else {
            ui.ctx().request_repaint_after(HOVER_DELAY);
        }
    }
    if let Some(text) = &h.text {
        egui::show_tooltip_at_pointer(ui.ctx(), ui.layer_id(), id.with("hover"), |ui| {
            ui.set_max_width(640.0);
            doc_ui(ui, text);
        });
    }
}

thread_local! {
    static DOC_HL: std::cell::RefCell<Option<Highlighter>> = const { std::cell::RefCell::new(None) };
}

/// gopls hover markdown shown like GoLand's documentation popup: the declaration as
/// highlighted Go code, the doc comment as text with `code` spans.
pub fn doc_ui(ui: &mut egui::Ui, markdown: &str) {
    let mono = ui.style().text_styles.get(&egui::TextStyle::Monospace).cloned().unwrap_or(FontId::monospace(13.0));
    let c = theme::p();
    ui.spacing_mut().item_spacing.y = 6.0;
    for (i, block) in markdown.split("```").enumerate() {
        if i % 2 == 1 {
            let code = block.strip_prefix("go").unwrap_or(block).trim_matches('\n');
            let job = DOC_HL.with(|hl| crate::langs::layout_any(Path::new("doc.go"), code, mono.clone(), &Decor::default(), &mut hl.borrow_mut()));
            ui.label(job);
            continue;
        }
        for para in block.split("\n\n").map(str::trim).filter(|p| !p.is_empty()) {
            // The pkg.go.dev link line: GoLand links to the docs from its toolbar instead.
            if para.starts_with('[') && para.contains("pkg.go.dev") {
                continue;
            }
            if para == "---" {
                ui.separator();
                continue;
            }
            ui.label(prose_job(para, &mono, c.text, c.editor_text));
        }
    }
}

/// One markdown paragraph: soft line breaks joined, links reduced to their text,
/// `code` in the editor font.
fn prose_job(para: &str, mono: &FontId, text: Color32, code: Color32) -> LayoutJob {
    let mut plain = String::new();
    let mut rest = para;
    // [text](url) → text
    while let Some(open) = rest.find('[') {
        let Some(mid) = rest[open..].find("](").map(|m| open + m) else { break };
        let Some(close) = rest[mid..].find(')').map(|c| mid + c) else { break };
        plain.push_str(&rest[..open]);
        plain.push_str(&rest[open + 1..mid]);
        rest = &rest[close + 1..];
    }
    plain.push_str(rest);
    let joined: String = plain.lines().map(str::trim_end).collect::<Vec<_>>().join(" ");
    let mut job = LayoutJob::default();
    let body = FontId::proportional(mono.size);
    // An escaped backtick is a literal one, not a code span.
    let joined = joined.replace("\\`", "\u{0}");
    for (i, part) in joined.split('`').enumerate() {
        let (font, color) = if i % 2 == 1 { (mono.clone(), code) } else { (body.clone(), text) };
        // Markdown escapes (gopls writes \_ and \*).
        let part = part.replace('\u{0}', "`").replace("\\_", "_").replace("\\*", "*").replace("\\[", "[").replace("\\]", "]");
        job.append(&part, 0.0, egui::TextFormat { font_id: font, color, ..Default::default() });
    }
    job.wrap.max_width = 640.0;
    job
}

fn kind_icon(kind: u64) -> (&'static str, Color32) {
    let (fun, var, ty, other) =
        (Color32::from_rgb(255, 198, 109), Color32::from_rgb(152, 118, 170), Color32::from_rgb(78, 201, 176), Color32::from_rgb(140, 150, 160));
    match kind {
        2 => ("m", fun),
        3 | 4 => ("f", fun),
        5 | 10 => ("F", var),
        6 => ("v", var),
        21 => ("c", var),
        7 | 22 => ("s", ty),
        8 => ("i", ty),
        25 => ("T", ty),
        9 => ("p", other),
        14 => ("k", other),
        15 => ("t", Color32::from_rgb(98, 181, 67)),
        _ => ("·", other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(text: &str, cursor: usize) -> Tab {
        let mut t = Tab::new(PathBuf::from("/x/a.go"), text.to_owned());
        t.cursor = cursor;
        t.selection = (cursor, cursor);
        t
    }

    fn selected(t: &Tab) -> String {
        t.text.chars().skip(t.selection.0).take(t.selection.1 - t.selection.0).collect()
    }

    #[test]
    fn auto_close_and_step_over() {
        let mut t = tab("f", 1);
        assert!(type_text(&mut t, "(", &mut Vec::new()));
        assert_eq!((t.text.as_str(), t.cursor), ("f()", 2));
        assert!(type_text(&mut t, ")", &mut Vec::new()));
        assert_eq!((t.text.as_str(), t.cursor), ("f()", 3));
        // No pairing right before a word, and not for a quote after a letter.
        let mut t = tab("x", 0);
        assert!(!type_text(&mut t, "(", &mut Vec::new()));
        let mut t = tab("ab", 2);
        assert!(!type_text(&mut t, "\"", &mut Vec::new()));
    }

    #[test]
    fn smart_enter_indents() {
        let mut t = tab("func f() {}", 10);
        smart_enter(&mut t);
        assert_eq!(t.text, "func f() {\n\t\n}");
        assert_eq!(t.cursor, 12);
        let mut t = tab("\tx := 1", 7);
        smart_enter(&mut t);
        assert_eq!(t.text, "\tx := 1\n\t");
    }

    #[test]
    fn line_operations() {
        let mut t = tab("a\n\tb\nc", 3);
        t.toggle_comment();
        assert_eq!(t.text, "a\n\t// b\nc");
        t.cursor = 3;
        t.selection = (3, 3);
        t.toggle_comment();
        assert_eq!(t.text, "a\n\tb\nc");

        let mut t = tab("a\nb", 0);
        t.duplicate();
        assert_eq!(t.text, "a\na\nb");
        let mut t = tab("a\nb\nc", 2);
        t.delete_lines();
        assert_eq!(t.text, "a\nc");
        let mut t = tab("a\nb", 2);
        t.delete_lines();
        assert_eq!(t.text, "a");
    }

    #[test]
    fn template_placeholders_and_mirrors() {
        let src = "func f() {\n\tfori";
        let mut t = tab(src, src.chars().count());
        assert!(expand_template(&mut t, &mut Vec::new()));
        assert_eq!(selected(&t), "i");
        // Type "j" over the first placeholder, as the TextEdit would.
        let (a, b) = t.selection;
        t.replace(a, b, "idx");
        t.cursor = a + 3;
        t.track_snippet();
        t.next_stop();
        assert_eq!(t.text, "func f() {\n\tfor idx := 0; idx < n; idx++ {\n\t\t\n\t}");
        assert_eq!(selected(&t), "n");
        t.next_stop();
        assert!(t.snippet.is_none());
        assert_eq!(t.cursor, t.text.find("\n\t\t").unwrap() + 3);

        // Editing outside the placeholder ends the session.
        let mut t = tab(src, src.chars().count());
        expand_template(&mut t, &mut Vec::new());
        t.replace(0, 0, "x");
        t.cursor = 1;
        t.track_snippet();
        assert!(t.snippet.is_none());
    }

    #[test]
    fn folding() {
        let mut t = tab("func a() {\n\tx\n\ty\n}\nfunc b() {\n\tz\n}", 14);
        t.folds = vec![(0, 2), (4, 5)];
        t.collapse_at_cursor();
        assert_eq!(t.hidden_lines(), [(1, 2)]);
        assert_eq!(t.cursor, 0);
        t.collapse_all();
        assert_eq!(t.hidden_lines(), [(1, 2), (5, 5)]);
        t.reveal(5);
        assert_eq!(t.hidden_lines(), [(1, 2)]);
        t.expand_all();
        assert!(t.hidden_lines().is_empty());
        let d = decor(&t, &[(1, 2)], false, 7.0);
        assert_eq!(d.hidden, [(11, 17)]);
    }

    #[test]
    fn moves_lines_and_expands_selection() {
        let mut t = tab("a\nb\nc", 2);
        t.move_lines(true);
        assert_eq!((t.text.as_str(), t.cursor), ("b\na\nc", 0));
        t.move_lines(false);
        assert_eq!(t.text, "a\nb\nc");
        let src = "package p\n\nfunc f() { g(x, y) }\n";
        let at = src.find('x').unwrap();
        let s1 = expand_selection(src, (at, at)).unwrap();
        assert_eq!(&src[s1.0..s1.1], "x");
        let s2 = expand_selection(src, s1).unwrap();
        assert_eq!(&src[s2.0..s2.1], "(x, y)");
        assert_eq!(matching_brace(src, src.find('(').unwrap()), Some((src.find('(').unwrap(), src.find(')').unwrap())));
        assert_eq!(indent_levels("a\n\tb\n\n\t\tc\n"), [0, 1, 2, 2, 0]);
    }

    #[test]
    fn multi_caret_editing() {
        let mut t = tab("x := x + f(x)", 0);
        t.select_next_occurrence();
        assert_eq!(selected(&t), "x");
        t.select_next_occurrence();
        t.select_next_occurrence();
        assert_eq!(t.carets.len(), 2);
        t.multi_edit(&MultiOp::Insert("val".into()));
        assert_eq!(t.text, "val := val + f(val)");
        t.multi_edit(&MultiOp::Backspace);
        assert_eq!(t.text, "va := va + f(va)");
        let mut t = tab("a b a b a", 0);
        t.select_all_occurrences();
        assert_eq!(t.carets.len(), 2);
        t.unselect_occurrence();
        assert_eq!(t.carets.len(), 1);
    }

    #[test]
    fn run_markers() {
        assert_eq!(run_marker("func main() {"), Some("main"));
        assert_eq!(run_marker("func TestAdd(t *testing.T) {"), Some("TestAdd"));
        assert_eq!(run_marker("func Test(t *testing.T) {"), Some("Test"));
        assert_eq!(run_marker("func Testing() {"), None);
        assert_eq!(run_marker("func main(x int) {"), None);
        assert_eq!(run_marker("\tfunc main() {"), None);
    }
}
