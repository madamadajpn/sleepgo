//! Markdown preview and tools, modeled on GoLand's Markdown plugin (studied via
//! its shipped resources: default.css, ScrollSync.js, processLinks.js,
//! commandRunner.js and MarkdownBundle strings — no code was decompiled).
//!
//! Preview: GitHub-style layout from default.css (14px, line-height 1.6, h1 2.2em,
//! h2 1.8em, h3 1.3em, 16px block spacing, 2px quote border, bordered table rows,
//! JetBrains Mono code), scroll sync both ways, `#anchor` links, local files open
//! in the editor, copy buttons on code fences, run icons on shell fences, clickable
//! task lists, GitHub alerts, footnotes, front matter, local images and simple HTML.
//! Editor: bold/italic/strikethrough/code/link, header level, table and table of
//! contents, File Structure, and Export to HTML.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use eframe::egui::text::LayoutJob;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Id, Rect, RichText, Sense, Stroke, TextFormat, TextureHandle};

use crate::highlight::{Decor, Highlighter};
use crate::theme;

/// How a Markdown file is shown (GoLand's "Markdown Editor Layout Actions").
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Layout {
    Editor,
    Split,
    Preview,
}

/// What the preview asks the editor/project to do.
#[derive(Clone, Debug, PartialEq)]
pub enum MdAction {
    /// A relative link to a file (and optional line from `#L12`).
    OpenFile(PathBuf, Option<u32>),
    /// A ▶ on a shell code fence: run in the terminal.
    Run(String),
    /// The preview was scrolled: move the editor to this line.
    ScrollEditor(u32),
    /// A task list checkbox was clicked on this line.
    ToggleTask(usize),
}

/// Per-tab preview state.
pub struct MdState {
    pub layout: Layout,
    /// "Sync scroll in the editor and preview".
    pub sync: bool,
    /// Split horizontally (preview below) instead of vertically.
    pub horizontal: bool,
    /// Preview font size (14 = default.css).
    pub font: f32,
    hl: Option<Highlighter>,
    /// Images by source (local path or URL), decoded off the UI thread.
    images: HashMap<String, Img>,
    image_tx: std::sync::mpsc::Sender<(String, Option<(egui::ColorImage, egui::Vec2)>)>,
    image_rx: std::sync::mpsc::Receiver<(String, Option<(egui::ColorImage, egui::Vec2)>)>,
    /// (source line, y in the content) of each block, from the last frame.
    tops: Vec<(usize, f32)>,
    anchors: HashMap<String, f32>,
    pending_offset: Option<f32>,
    last_offset: f32,
    last_editor_line: Option<u32>,
    /// Until then, editor moves are the editor following a preview scroll, not a new position.
    echo_until: f64,
    copied: Option<(usize, std::time::Instant)>,
}

/// An image in the preview: being fetched/decoded, shown, or failed.
pub enum Img {
    Loading,
    Ready(TextureHandle, egui::Vec2),
    Failed,
}

impl Default for MdState {
    fn default() -> Self {
        let (image_tx, image_rx) = std::sync::mpsc::channel();
        Self {
            image_tx,
            image_rx,
            layout: Layout::Split,
            sync: true,
            horizontal: false,
            font: 14.0,
            hl: None,
            images: HashMap::new(),
            tops: Vec::new(),
            anchors: HashMap::new(),
            pending_offset: None,
            last_offset: 0.0,
            last_editor_line: None,
            echo_until: 0.0,
            copied: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AlertKind {
    Note,
    Tip,
    Important,
    Warning,
    Caution,
}

impl AlertKind {
    fn parse(s: &str) -> Option<AlertKind> {
        Some(match s.trim().to_uppercase().as_str() {
            "[!NOTE]" => AlertKind::Note,
            "[!TIP]" => AlertKind::Tip,
            "[!IMPORTANT]" => AlertKind::Important,
            "[!WARNING]" => AlertKind::Warning,
            "[!CAUTION]" => AlertKind::Caution,
            _ => return None,
        })
    }

    fn title(self) -> &'static str {
        match self {
            AlertKind::Note => "Note",
            AlertKind::Tip => "Tip",
            AlertKind::Important => "Important",
            AlertKind::Warning => "Warning",
            AlertKind::Caution => "Caution",
        }
    }

    fn color(self) -> Color32 {
        match self {
            AlertKind::Note => Color32::from_rgb(84, 138, 247),
            AlertKind::Tip => Color32::from_rgb(95, 184, 101),
            AlertKind::Important => Color32::from_rgb(168, 123, 230),
            AlertKind::Warning => Color32::from_rgb(214, 174, 88),
            AlertKind::Caution => Color32::from_rgb(232, 98, 98),
        }
    }
}

/// Preview colors as solid blends of the background and the text, measured from GoLand's
/// preview (alpha overlays stack and come out far brighter than intended).
fn tint(t: f32) -> Color32 {
    let c = theme::p();
    lerp(c.panel_bg, c.editor_text, t)
}

fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// Code, inline code, blockquote and alert background.
fn block_bg() -> Color32 {
    tint(if theme::is_light() { 0.05 } else { 0.13 })
}

/// Table grid, horizontal rule and footnote separator.
fn border() -> Color32 {
    tint(if theme::is_light() { 0.14 } else { 0.17 })
}

/// Blockquote left border: a muted blue-gray.
fn quote_border() -> Color32 {
    lerp(tint(0.35), theme::p().link, 0.35)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub level: usize,
    /// "•" or "1.".
    pub marker: String,
    pub task: Option<bool>,
    pub text: String,
    pub line: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Heading(usize, String),
    Paragraph(String),
    Items(Vec<Item>),
    Quote(Vec<Block>),
    Alert(AlertKind, Vec<Block>),
    Code(String, String),
    Rule,
    Table(Vec<String>, Vec<Align>, Vec<Vec<String>>),
    FrontMatter(String),
    /// A paragraph made only of images (badges, logos), each with an optional link.
    Images(Vec<ImageRef>),
    Footnotes(Vec<(String, String)>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImageRef {
    pub alt: String,
    pub src: String,
    pub link: Option<String>,
    /// Width/height attributes of an HTML <img>.
    pub width: Option<f32>,
}

/// `attr="value"` or `attr='value'` from an HTML tag.
fn attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_lowercase();
    let at = lower.find(&format!("{name}="))? + name.len() + 1;
    let rest = &tag[at..];
    let quote = rest.chars().next()?;
    if quote == '"' || quote == '\'' {
        Some(rest[1..].split(quote).next()?.to_owned())
    } else {
        Some(rest.split(|c: char| c.is_whitespace() || c == '>').next()?.to_owned())
    }
}

/// A paragraph that holds only images: `![a](s)`, `[![a](s)](link)`, `<img src>`,
/// `<a href><img src></a>` (READMEs' badges). None when there is other text.
fn image_row(text: &str) -> Option<Vec<ImageRef>> {
    let mut out = Vec::new();
    let mut rest = text.trim();
    while !rest.is_empty() {
        rest = rest.trim_start();
        let lower = rest.to_lowercase();
        if lower.starts_with("<br")
            || lower.starts_with("<p")
            || lower.starts_with("</p")
            || lower.starts_with("</a")
            || lower.starts_with("<div")
            || lower.starts_with("</div")
        {
            rest = &rest[rest.find('>')? + 1..];
        } else if lower.starts_with("<a ") {
            let end = rest.find('>')?;
            let href = attr(&rest[..end], "href");
            rest = &rest[end + 1..];
            let close = rest.to_lowercase().find("</a>")?;
            let mut inner = image_row(&rest[..close])?;
            for img in &mut inner {
                img.link = href.clone();
            }
            out.extend(inner);
            rest = &rest[close + 4..];
        } else if lower.starts_with("<img") {
            let end = rest.find('>')?;
            let tag = &rest[..end];
            out.push(ImageRef {
                alt: attr(tag, "alt").unwrap_or_default(),
                src: attr(tag, "src")?,
                link: None,
                width: attr(tag, "width").and_then(|w| w.trim_end_matches("px").parse().ok()),
            });
            rest = &rest[end + 1..];
        } else if rest.starts_with("[![") {
            let (alt, src) = image_parts(&rest[1..rest.find("](")?.max(1) + rest[rest.find("](")?..].find(')')? + 1])?;
            let after_img = rest.find(")]")? + 2;
            let link_end = rest[after_img..].find(')')? + after_img;
            let link = rest.get(after_img + 1..link_end)?.to_owned();
            out.push(ImageRef { alt, src, link: Some(link), width: None });
            rest = &rest[link_end + 1..];
        } else if rest.starts_with("![") {
            let end = rest.find(')')? + 1;
            let (alt, src) = image_parts(&rest[..end])?;
            out.push(ImageRef { alt, src, link: None, width: None });
            rest = &rest[end..];
        } else {
            return None;
        }
    }
    (!out.is_empty()).then_some(out)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub kind: Kind,
    /// First source line (0-based) — for scroll sync.
    pub line: usize,
}

/// GitHub-style heading anchor: "Hello, World!" → "hello-world".
pub fn slug(title: &str) -> String {
    let mut s = String::new();
    for c in strip_inline(title).to_lowercase().chars() {
        if c.is_alphanumeric() || c == '-' || c == '_' {
            s.push(c);
        } else if c == ' ' {
            s.push('-');
        }
    }
    s
}

/// Inline markup removed: "**a** `b` [c](d)" → "a b c".
fn strip_inline(t: &str) -> String {
    let (job, _) = inline(t, 14.0, Color32::WHITE, false, &HashMap::new());
    job.text.replace('\u{2009}', "")
}

fn is_rule(t: &str) -> bool {
    let c: String = t.chars().filter(|c| !c.is_whitespace()).collect();
    c.len() >= 3 && (c.chars().all(|x| x == '-') || c.chars().all(|x| x == '*') || c.chars().all(|x| x == '_'))
}

fn cells(line: &str) -> Vec<String> {
    let t = line.trim().trim_start_matches('|').trim_end_matches('|');
    t.split('|').map(|c| c.trim().to_owned()).collect()
}

fn is_table_separator(line: &str) -> bool {
    let t = line.trim();
    t.contains('-') && t.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))
}

fn list_item(t: &str) -> Option<(String, Option<bool>, String)> {
    for bullet in ["- ", "* ", "+ "] {
        if let Some(rest) = t.strip_prefix(bullet) {
            return Some(match rest {
                r if r.starts_with("[ ] ") || r == "[ ]" => ("•".to_owned(), Some(false), r.get(4..).unwrap_or_default().to_owned()),
                r if r.starts_with("[x] ") || r.starts_with("[X] ") => ("•".to_owned(), Some(true), r[4..].to_owned()),
                r => ("•".to_owned(), None, r.to_owned()),
            });
        }
    }
    let digits: String = t.chars().take_while(char::is_ascii_digit).collect();
    if !digits.is_empty() && digits.len() < 10 {
        let rest = &t[digits.len()..];
        if let Some(text) = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") ")) {
            return Some((format!("{digits}."), None, text.to_owned()));
        }
    }
    None
}

fn indent_of(line: &str) -> usize {
    line.chars().take_while(|c| c.is_whitespace()).map(|c| if c == '\t' { 4 } else { 1 }).sum()
}

/// Link reference definitions `[id]: url` (used by `[text][id]`).
fn references(text: &str) -> HashMap<String, String> {
    text.lines()
        .filter_map(|l| {
            let t = l.trim();
            let rest = t.strip_prefix('[')?;
            let (id, url) = rest.split_once("]:")?;
            (!id.starts_with('^')).then(|| (id.to_lowercase(), url.split_whitespace().next().unwrap_or_default().to_owned()))
        })
        .collect()
}

/// Parses Markdown into blocks with their source lines.
pub fn parse(text: &str) -> Vec<Block> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = parse_lines(&lines, 0, true);
    // Footnote definitions are collected at the end, like GitHub/GoLand.
    let notes: Vec<(String, String)> = lines
        .iter()
        .filter_map(|l| {
            let rest = l.trim_start().strip_prefix("[^")?;
            let (id, body) = rest.split_once("]:")?;
            Some((id.to_owned(), body.trim().to_owned()))
        })
        .collect();
    if !notes.is_empty() {
        out.push(Block { kind: Kind::Footnotes(notes), line: lines.len() });
    }
    out
}

fn parse_lines(lines: &[&str], offset: usize, top: bool) -> Vec<Block> {
    let mut out = Vec::new();
    let mut i = 0;
    let mut para: Vec<String> = Vec::new();
    let mut para_line = 0;
    let mut items: Vec<Item> = Vec::new();
    let mut items_line = 0;
    // Marker columns of the open list items: an item indented past a parent's
    // marker nests under it (`1. a` then `   - b`, or a tab).
    let mut item_cols: Vec<usize> = Vec::new();
    macro_rules! flush {
        () => {
            if !para.is_empty() {
                let text = para.join("\n");
                let kind = match image_row(&text) {
                    Some(images) => Kind::Images(images),
                    None => Kind::Paragraph(text.clone()),
                };
                out.push(Block { kind, line: offset + para_line });
                para.clear();
            }
            if !items.is_empty() {
                out.push(Block { kind: Kind::Items(std::mem::take(&mut items)), line: offset + items_line });
            }
        };
    }
    // Front matter (--- yaml --- / +++ toml +++) at the very top.
    if top && matches!(lines.first().map(|l| l.trim()), Some("---") | Some("+++")) {
        let fence = lines[0].trim();
        if let Some(end) = lines.iter().skip(1).position(|l| l.trim() == fence) {
            out.push(Block { kind: Kind::FrontMatter(lines[1..=end].join("\n")), line: 0 });
            i = end + 2;
        }
    }
    while i < lines.len() {
        let line = lines[i];
        let t = line.trim_start();
        let indent = indent_of(line);
        if t.is_empty() {
            if !para.is_empty() {
                flush!();
            }
            // A blank line inside a list keeps the list going.
            if !items.is_empty() && !lines.get(i + 1).is_some_and(|n| list_item(n.trim_start()).is_some() || indent_of(n) >= 2) {
                flush!();
            }
            i += 1;
            continue;
        }
        if t.starts_with("[^") && t.contains("]:") || top && t.starts_with('[') && t.contains("]:") && !t.contains("](") {
            // Footnote / link reference definitions are not shown in place.
            i += 1;
            continue;
        }
        if t.starts_with("```") || t.starts_with("~~~") {
            flush!();
            let fence: String = t.chars().take_while(|c| *c == '`' || *c == '~').collect();
            let lang = t[fence.len()..].split_whitespace().next().unwrap_or_default().to_lowercase();
            let start = i;
            let mut code = Vec::new();
            i += 1;
            while i < lines.len() && !lines[i].trim_start().starts_with(&fence) {
                code.push(lines[i].get(indent.min(indent_of(lines[i]))..).unwrap_or(lines[i]));
                i += 1;
            }
            out.push(Block { kind: Kind::Code(lang, code.join("\n")), line: offset + start });
            i += 1;
            continue;
        }
        if indent >= 4 && para.is_empty() && items.is_empty() {
            let start = i;
            let mut code = Vec::new();
            while i < lines.len() && (indent_of(lines[i]) >= 4 || lines[i].trim().is_empty()) {
                code.push(lines[i].get(4..).unwrap_or(""));
                i += 1;
            }
            while code.last().is_some_and(|l| l.trim().is_empty()) {
                code.pop();
            }
            out.push(Block { kind: Kind::Code(String::new(), code.join("\n")), line: offset + start });
            continue;
        }
        let hashes = t.chars().take_while(|c| *c == '#').count();
        if (1..=6).contains(&hashes) && (t[hashes..].starts_with(' ') || t.len() == hashes) {
            flush!();
            let title = t[hashes..].trim().trim_end_matches('#').trim().to_owned();
            out.push(Block { kind: Kind::Heading(hashes, title), line: offset + i });
            i += 1;
            continue;
        }
        if !para.is_empty() && is_setext(lines[i]) {
            // "Title\n=====" / "Title\n-----".
            let level = if t.starts_with('=') { 1 } else { 2 };
            let title = para.join(" ");
            para.clear();
            out.push(Block { kind: Kind::Heading(level, title), line: offset + para_line });
            i += 1;
            continue;
        }
        if is_rule(t) && para.is_empty() {
            flush!();
            out.push(Block { kind: Kind::Rule, line: offset + i });
            i += 1;
            continue;
        }
        if t.starts_with('>') {
            flush!();
            let start = i;
            let mut inner: Vec<&str> = Vec::new();
            while i < lines.len() && lines[i].trim_start().starts_with('>') {
                let l = lines[i].trim_start();
                inner.push(l[1..].strip_prefix(' ').unwrap_or(&l[1..]));
                i += 1;
            }
            let kind = match inner.first().and_then(|f| AlertKind::parse(f)) {
                Some(alert) => Kind::Alert(alert, parse_lines(&inner[1..], offset + start + 1, false)),
                None => Kind::Quote(parse_lines(&inner, offset + start, false)),
            };
            out.push(Block { kind, line: offset + start });
            continue;
        }
        if let Some((marker, task, text)) = list_item(t) {
            if !para.is_empty() {
                flush!();
            }
            let ordered = marker != "•";
            let top_level = item_cols.iter().all(|&c| c + 1 >= indent);
            if top_level && items.iter().rev().find(|it| it.level == 0).is_some_and(|it| (it.marker != "•") != ordered) {
                flush!();
            }
            if items.is_empty() {
                items_line = i;
                item_cols.clear();
            }
            while item_cols.last().is_some_and(|&c| c + 1 >= indent) {
                item_cols.pop();
            }
            let level = item_cols.len();
            item_cols.push(indent);
            items.push(Item { level, marker, task, text, line: offset + i });
            i += 1;
            continue;
        }
        if !items.is_empty() && indent >= 2 {
            // Continuation of the last list item.
            if let Some(last) = items.last_mut() {
                last.text.push(' ');
                last.text.push_str(t.trim_end());
            }
            i += 1;
            continue;
        }
        if t.contains('|') && lines.get(i + 1).is_some_and(|n| is_table_separator(n)) {
            flush!();
            let start = i;
            let header = cells(t);
            let aligns = cells(lines[i + 1])
                .iter()
                .map(|c| match (c.starts_with(':'), c.ends_with(':')) {
                    (true, true) => Align::Center,
                    (false, true) => Align::Right,
                    _ => Align::Left,
                })
                .collect();
            i += 2;
            let mut rows = Vec::new();
            while i < lines.len() && lines[i].contains('|') && !lines[i].trim().is_empty() {
                rows.push(cells(lines[i]));
                i += 1;
            }
            out.push(Block { kind: Kind::Table(header, aligns, rows), line: offset + start });
            continue;
        }
        if !items.is_empty() {
            flush!();
        }
        if para.is_empty() {
            para_line = i;
        }
        // Two trailing spaces or a backslash = hard line break.
        let hard = line.ends_with("  ") || line.ends_with('\\');
        let mut text = t.trim_end().trim_end_matches('\\').to_owned();
        if hard {
            text.push_str("<br>");
        }
        para.push(text);
        i += 1;
    }
    flush!();
    out
}

fn is_setext(line: &str) -> bool {
    let t = line.trim();
    t.len() >= 2 && (t.chars().all(|c| c == '=') || t.chars().all(|c| c == '-'))
}

/// `![alt](src "title")` → (alt, src).
fn image_parts(t: &str) -> Option<(String, String)> {
    let rest = t.strip_prefix("![")?;
    let (alt, rest) = rest.split_once("](")?;
    let src = rest.strip_suffix(')')?.split_whitespace().next()?.to_owned();
    Some((alt.to_owned(), src))
}

/// Inline Markdown → a layout job and the link char ranges with their targets.
fn inline(text: &str, size: f32, color: Color32, bold_all: bool, refs: &HashMap<String, String>) -> (LayoutJob, Vec<(usize, usize, String)>) {
    let c = theme::p();
    let chars: Vec<char> = text.chars().collect();
    let mut job = LayoutJob::default();
    let mut links = Vec::new();
    let mut count = 0;
    let (mut bold, mut italic, mut strike) = (bold_all, false, false);
    let mut buf = String::new();
    let line_height = Some(size * 1.6);
    let fmt = |bold: bool, italic: bool, strike: bool| TextFormat {
        font_id: if bold { FontId::new(size, theme::semibold()) } else { FontId::proportional(size) },
        color,
        italics: italic,
        strikethrough: if strike { Stroke::new(1.0_f32, color) } else { Stroke::NONE },
        line_height,
        ..Default::default()
    };
    let flush = |buf: &mut String, job: &mut LayoutJob, count: &mut usize, f: TextFormat| {
        if !buf.is_empty() {
            *count += buf.chars().count();
            job.append(buf, 0.0, f);
            buf.clear();
        }
    };
    let link_format = |f: TextFormat| TextFormat { color: c.link, ..f };
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        let next = chars.get(i + 1).copied();
        let rest: String = chars[i..chars.len().min(i + 8)].iter().collect();
        let lower = rest.to_lowercase();
        if ch == '\\' && next.is_some_and(|n| n.is_ascii_punctuation()) {
            buf.push(chars[i + 1]);
            i += 2;
        } else if lower.starts_with("<br>") || lower.starts_with("<br/>") || lower.starts_with("<br />") {
            buf.push('\n');
            i = (i..chars.len()).find(|&k| chars[k] == '>').map_or(chars.len(), |k| k + 1);
        } else if ch == '\n' {
            buf.push(' ');
            i += 1;
        } else if ch == '`' {
            let ticks = chars[i..].iter().take_while(|c| **c == '`').count();
            let close = (i + ticks..=chars.len().saturating_sub(ticks)).find(|&k| chars[k..k + ticks].iter().all(|c| *c == '`'));
            match close {
                Some(end) => {
                    flush(&mut buf, &mut job, &mut count, fmt(bold, italic, strike));
                    let code: String = chars[i + ticks..end].iter().collect::<String>().trim().to_owned();
                    count += code.chars().count() + 2;
                    // default.css: JetBrains Mono 0.9em with padding — thin spaces stand in for it.
                    job.append(
                        &format!("\u{2009}{code}\u{2009}"),
                        0.0,
                        TextFormat { font_id: FontId::monospace(size * 0.9), color: c.editor_text, background: block_bg(), line_height, ..Default::default() },
                    );
                    i = end + ticks;
                }
                None => {
                    buf.push_str(&"`".repeat(ticks));
                    i += ticks;
                }
            }
        } else if (ch == '*' || ch == '_') && next == Some(ch) {
            flush(&mut buf, &mut job, &mut count, fmt(bold, italic, strike));
            bold = !bold;
            i += 2;
        } else if (ch == '*' || ch == '_')
            && (if italic { i > 0 && !chars[i - 1].is_whitespace() } else { next.is_some_and(|n| !n.is_whitespace()) })
            && (ch == '*' || if italic { next.is_none_or(|n| !n.is_alphanumeric()) } else { i == 0 || !chars[i - 1].is_alphanumeric() })
        {
            flush(&mut buf, &mut job, &mut count, fmt(bold, italic, strike));
            italic = !italic;
            i += 1;
        } else if ch == '~' && next == Some('~') {
            flush(&mut buf, &mut job, &mut count, fmt(bold, italic, strike));
            strike = !strike;
            i += 2;
        } else if ch == '[' && next == Some('^') && chars[i..].contains(&']') {
            // Footnote reference → a small "[1]" linking to the footnote.
            let end = (i..chars.len()).find(|&k| chars[k] == ']').unwrap_or(chars.len() - 1);
            let id: String = chars[i + 2..end].iter().collect();
            flush(&mut buf, &mut job, &mut count, fmt(bold, italic, strike));
            let shown = format!("[{id}]");
            let start = count;
            count += shown.chars().count();
            job.append(
                &shown,
                0.0,
                TextFormat { font_id: FontId::proportional(size * 0.75), valign: egui::Align::TOP, ..link_format(fmt(bold, italic, strike)) },
            );
            links.push((start, count, format!("#fn-{}", id.to_lowercase())));
            i = end + 1;
        } else if ch == '[' || ch == '!' && next == Some('[') {
            let image = ch == '!';
            let open = if image { i + 1 } else { i };
            let close = (open + 1..chars.len()).find(|&k| chars[k] == ']');
            let target = close.and_then(|close| match chars.get(close + 1) {
                Some('(') => {
                    let end = (close + 2..chars.len()).find(|&k| chars[k] == ')')?;
                    let url: String = chars[close + 2..end].iter().collect::<String>().split_whitespace().next().unwrap_or_default().to_owned();
                    Some((close, end, url))
                }
                Some('[') => {
                    let end = (close + 2..chars.len()).find(|&k| chars[k] == ']')?;
                    let mut id: String = chars[close + 2..end].iter().collect();
                    if id.is_empty() {
                        id = chars[open + 1..close].iter().collect();
                    }
                    refs.get(&id.to_lowercase()).map(|u| (close, end, u.clone()))
                }
                _ => {
                    let id: String = chars[open + 1..close].iter().collect();
                    refs.get(&id.to_lowercase()).map(|u| (close, close, u.clone()))
                }
            });
            match target {
                Some((close, end, url)) => {
                    let label: String = chars[open + 1..close].iter().collect();
                    flush(&mut buf, &mut job, &mut count, fmt(bold, italic, strike));
                    let shown = if image { format!("🖼 {}", if label.is_empty() { url.clone() } else { label }) } else { strip_inline(&label) };
                    let start = count;
                    count += shown.chars().count();
                    job.append(&shown, 0.0, link_format(fmt(bold, italic, strike)));
                    links.push((start, count, url));
                    i = end + 1;
                }
                None => {
                    buf.push(ch);
                    i += 1;
                }
            }
        } else if ch == '<' && (rest.starts_with("<http") || rest.starts_with("<mailto")) {
            let end = (i..chars.len()).find(|&k| chars[k] == '>').unwrap_or(chars.len());
            let url: String = chars[i + 1..end].iter().collect();
            flush(&mut buf, &mut job, &mut count, fmt(bold, italic, strike));
            let start = count;
            count += url.chars().count();
            job.append(&url, 0.0, link_format(fmt(bold, italic, strike)));
            links.push((start, count, url));
            i = end + 1;
        } else if ch == '<' && next.is_some_and(|n| n.is_ascii_alphabetic() || n == '/') && chars[i..].contains(&'>') {
            // Inline HTML: <b>/<i>/<s> style the text, other tags are dropped.
            let end = (i..chars.len()).find(|&k| chars[k] == '>').unwrap_or(chars.len() - 1);
            let tag: String = chars[i + 1..end].iter().collect::<String>().to_lowercase();
            flush(&mut buf, &mut job, &mut count, fmt(bold, italic, strike));
            let open = !tag.starts_with('/');
            match tag.trim_start_matches('/').split_whitespace().next().unwrap_or_default() {
                "b" | "strong" => bold = open,
                "i" | "em" => italic = open,
                "s" | "del" | "strike" => strike = open,
                _ => {}
            }
            i = end + 1;
        } else if ch == 'h' && (rest.starts_with("https://") || rest.starts_with("http://")) && (i == 0 || chars[i - 1].is_whitespace() || chars[i - 1] == '(')
        {
            // Bare URLs are links (GFM autolinks).
            let end = (i..chars.len()).find(|&k| chars[k].is_whitespace() || chars[k] == ')' || chars[k] == '>').unwrap_or(chars.len());
            let url: String = chars[i..end].iter().collect::<String>().trim_end_matches(['.', ',', ';']).to_owned();
            flush(&mut buf, &mut job, &mut count, fmt(bold, italic, strike));
            let start = count;
            count += url.chars().count();
            job.append(&url, 0.0, link_format(fmt(bold, italic, strike)));
            links.push((start, count, url.clone()));
            i += url.chars().count();
        } else if ch == '&' {
            let end = (i..chars.len().min(i + 10)).find(|&k| chars[k] == ';');
            let entity: String = end.map(|e| chars[i..=e].iter().collect()).unwrap_or_default();
            let decoded = match entity.as_str() {
                "&amp;" => Some('&'),
                "&lt;" => Some('<'),
                "&gt;" => Some('>'),
                "&quot;" => Some('"'),
                "&nbsp;" => Some('\u{a0}'),
                "&copy;" => Some('©'),
                _ => None,
            };
            match (decoded, end) {
                (Some(d), Some(e)) => {
                    buf.push(d);
                    i = e + 1;
                }
                _ => {
                    buf.push('&');
                    i += 1;
                }
            }
        } else {
            buf.push(ch);
            i += 1;
        }
    }
    flush(&mut buf, &mut job, &mut count, fmt(bold, italic, strike));
    (job, links)
}

/// Everything one frame of the preview needs.
struct Ctx<'a> {
    base: &'a Path,
    font: f32,
    refs: &'a HashMap<String, String>,
    hl: &'a mut Option<Highlighter>,
    images: &'a mut HashMap<String, Img>,
    image_tx: &'a std::sync::mpsc::Sender<(String, Option<(egui::ColorImage, egui::Vec2)>)>,
    actions: &'a mut Vec<MdAction>,
    /// Where each block/heading is, relative to the content top.
    tops: Vec<(usize, f32)>,
    anchors: HashMap<String, f32>,
    content_top: f32,
    anchor_jump: Option<String>,
    copied: &'a mut Option<(usize, std::time::Instant)>,
}

/// Text with clickable links: `#x` scrolls, local paths open in the editor, URLs in the browser.
fn rich(ui: &mut egui::Ui, cx: &mut Ctx, text: &str, size: f32, color: Color32, bold: bool) {
    let (mut job, links) = inline(text, size, color, bold, cx.refs);
    job.wrap.max_width = ui.available_width().max(40.0);
    let galley = ui.fonts(|f| f.layout_job(job));
    let (rect, r) = ui.allocate_exact_size(galley.size(), Sense::click());
    let link_at = |pos: egui::Pos2| {
        let idx = galley.cursor_from_pos(pos - rect.min).ccursor.index;
        links.iter().find(|(a, b, _)| idx >= *a && idx < *b).map(|l| l.2.clone())
    };
    if let Some(url) = r.hover_pos().and_then(link_at) {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        egui::show_tooltip_at_pointer(ui.ctx(), ui.layer_id(), Id::new("md-link"), |ui| ui.label(&url));
    }
    if let Some(url) = r.interact_pointer_pos().filter(|_| r.clicked()).and_then(link_at) {
        open_link(cx, &url, ui.ctx());
    }
    ui.painter().galley(rect.min, galley, color);
}

/// processLinks.js: `#anchor` scrolls the preview, other links open outside (files in the IDE).
fn open_link(cx: &mut Ctx, url: &str, ctx: &egui::Context) {
    if let Some(anchor) = url.strip_prefix('#') {
        cx.anchor_jump = Some(anchor.to_lowercase());
    } else if url.contains("://") || url.starts_with("mailto:") {
        ctx.open_url(egui::OpenUrl::new_tab(url));
    } else {
        let (path, frag) = url.split_once('#').unwrap_or((url, ""));
        let line = frag.strip_prefix('L').and_then(|n| n.parse::<u32>().ok());
        let target = cx.base.join(path);
        if target.is_file() {
            cx.actions.push(MdAction::OpenFile(target, line));
        } else {
            ctx.open_url(egui::OpenUrl::new_tab(format!("file://{}", target.display())));
        }
    }
}

/// System fonts for SVG text (README badges are SVG with text), loaded once.
fn svg_options() -> resvg::usvg::Options<'static> {
    static DB: std::sync::OnceLock<std::sync::Arc<resvg::usvg::fontdb::Database>> = std::sync::OnceLock::new();
    let db = DB.get_or_init(|| {
        let mut db = resvg::usvg::fontdb::Database::new();
        db.load_system_fonts();
        db.set_sans_serif_family("Helvetica");
        std::sync::Arc::new(db)
    });
    resvg::usvg::Options { fontdb: db.clone(), ..resvg::usvg::Options::default() }
}

/// Decodes image bytes: SVG with resvg (at 2× for sharpness, styled for the theme), PNG directly, others via `sips`.
/// Returns the pixels and the size to show them at (CSS pixels, like the browser).
fn decode_image(bytes: &[u8], hint: &str, dark: bool) -> Option<(egui::ColorImage, egui::Vec2)> {
    let is_svg =
        hint.to_lowercase().contains(".svg") || bytes.starts_with(b"<svg") || bytes.starts_with(b"<?xml") || bytes.windows(4).take(512).any(|w| w == b"<svg");
    if is_svg {
        let svg = apply_color_scheme(&String::from_utf8_lossy(bytes), dark);
        let tree = resvg::usvg::Tree::from_data(svg.as_bytes(), &svg_options()).ok()?;
        let size = tree.size();
        let scale = 2.0;
        let (w, h) = ((size.width() * scale).ceil() as u32, (size.height() * scale).ceil() as u32);
        let mut pixmap = resvg::tiny_skia::Pixmap::new(w.max(1), h.max(1))?;
        resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
        let img = egui::ColorImage::from_rgba_premultiplied([pixmap.width() as usize, pixmap.height() as usize], pixmap.data());
        return Some((img, vec2(size.width(), size.height())));
    }
    let png = if bytes.starts_with(b"\x89PNG") {
        bytes.to_vec()
    } else {
        let dir = std::env::temp_dir();
        let input = dir.join(format!("sleepgo-md-in-{}-{}", std::process::id(), bytes.len()));
        let out = dir.join(format!("sleepgo-md-out-{}-{}.png", std::process::id(), bytes.len()));
        std::fs::write(&input, bytes).ok()?;
        let ok = std::process::Command::new("sips").args(["-s", "format", "png"]).arg(&input).arg("--out").arg(&out).output().ok()?.status.success();
        let png = if ok { std::fs::read(&out).ok() } else { None };
        let _ = std::fs::remove_file(&input);
        let _ = std::fs::remove_file(&out);
        png?
    };
    let icon = eframe::icon_data::from_png_bytes(&png).ok()?;
    let img = egui::ColorImage::from_rgba_unmultiplied([icon.width as usize, icon.height as usize], &icon.rgba);
    Some((img, vec2(icon.width as f32, icon.height as f32)))
}

/// Where an image lives: a URL, or a path relative to the Markdown file.
fn image_path(cx: &Ctx, src: &str) -> String {
    if src.contains("://") {
        src.to_owned()
    } else {
        cx.base.join(src).display().to_string()
    }
}

/// Cache key of an image: SVGs are decoded per theme, as their color-scheme styles differ.
fn image_key(path: &str) -> String {
    if path.split(['?', '#']).next().is_some_and(|p| p.to_lowercase().ends_with(".svg")) {
        format!("{path}#{}", if theme::is_light() { "light" } else { "dark" })
    } else {
        path.to_owned()
    }
}

/// Applies an SVG's `@media (prefers-color-scheme: …)` rules for the theme, which resvg doesn't
/// evaluate: blocks for this scheme are unwrapped, blocks for the other one are dropped.
fn apply_color_scheme(svg: &str, dark: bool) -> String {
    let mut out = String::with_capacity(svg.len());
    let mut rest = svg;
    while let Some(at) = rest.find("@media") {
        let Some(open) = rest[at..].find('{').map(|o| at + o) else { break };
        let query: String = rest[at + 6..open].chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase();
        let scheme = if query.contains("prefers-color-scheme:dark") {
            Some(true)
        } else if query.contains("prefers-color-scheme:light") {
            Some(false)
        } else {
            None
        };
        let mut depth = 0;
        let mut close = None;
        for (k, ch) in rest[open..].char_indices() {
            match ch {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        close = Some(open + k);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(close) = close else { break };
        out.push_str(&rest[..at]);
        match scheme {
            Some(s) if s == dark => out.push_str(&rest[open + 1..close]),
            Some(_) => {}
            None => out.push_str(&rest[at..=close]),
        }
        rest = &rest[close + 1..];
    }
    out.push_str(rest);
    out
}

/// The image for `src` (relative to the file, or a URL): starts loading it in the background.
fn image(ui: &egui::Ui, cx: &mut Ctx, src: &str) -> Option<(TextureHandle, egui::Vec2)> {
    let path = image_path(cx, src);
    let key = image_key(&path);
    match cx.images.get(&key) {
        Some(Img::Ready(t, size)) => return Some((t.clone(), *size)),
        Some(_) => return None,
        None => {}
    }
    cx.images.insert(key.clone(), Img::Loading);
    let (tx, ctx, dark) = (cx.image_tx.clone(), ui.ctx().clone(), !theme::is_light());
    std::thread::spawn(move || {
        let bytes = if path.contains("://") {
            std::process::Command::new("curl")
                .args(["-fsSL", "--max-time", "15", "-A", "SleepGo", &path])
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| o.stdout)
        } else {
            std::fs::read(&path).ok()
        };
        let _ = tx.send((key, bytes.and_then(|b| decode_image(&b, &path, dark))));
        ctx.request_repaint();
    });
    None
}

const SHELL: [&str; 6] = ["bash", "sh", "shell", "zsh", "console", "shell-session"];

fn code_fence(ui: &mut egui::Ui, cx: &mut Ctx, lang: &str, code: &str, id: usize) {
    let font = FontId::monospace(cx.font * 0.85);
    let file = match lang {
        "go" | "golang" => "x.go".to_owned(),
        "dockerfile" | "docker" => "Dockerfile".to_owned(),
        "make" | "makefile" => "Makefile".to_owned(),
        l if SHELL.contains(&l) => "x.sh".to_owned(),
        "yml" => "x.yaml".to_owned(),
        "js" | "javascript" => "x.js".to_owned(),
        "ts" | "typescript" => "x.ts".to_owned(),
        "env" | "dotenv" => ".env".to_owned(),
        "" | "text" | "txt" | "plain" => "x.txt".to_owned(),
        other => format!("x.{other}"),
    };
    let mut job = crate::langs::layout_any(Path::new(&file), code, font.clone(), &Decor::default(), cx.hl);
    let row = font.size * 1.45;
    for s in &mut job.sections {
        s.format.line_height = Some(row);
    }
    let shell = SHELL.contains(&lang);
    let c = theme::p();
    let frame =
        egui::Frame::new().fill(block_bg()).corner_radius(3).inner_margin(egui::Margin { left: if shell { 30 } else { 16 }, right: 16, top: 16, bottom: 16 });
    let shown = frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        egui::ScrollArea::horizontal().id_salt(("md-code", id)).show(ui, |ui| ui.add(egui::Label::new(job).extend().selectable(true)).rect).inner
    });
    let rect = shown.response.rect;
    // commandRunner.js: ▶ runs a line of a shell fence in the terminal.
    if shell {
        let text_top = shown.inner.top();
        for (n, line) in code.lines().enumerate() {
            let cmd = line.trim().trim_start_matches("$ ").trim();
            if cmd.is_empty() || cmd.starts_with('#') {
                continue;
            }
            let center = pos2(rect.left() + 15.0, text_top + row * (n as f32 + 0.5));
            let hit = Rect::from_center_size(center, vec2(16.0, 16.0));
            let r = ui.interact(hit, Id::new(("md-run", id, n)), Sense::click()).on_hover_text(format!("Run '{cmd}'"));
            let green = if r.hovered() { Color32::from_rgb(120, 210, 125) } else { Color32::from_rgb(95, 184, 101) };
            ui.painter().add(egui::Shape::convex_polygon(
                vec![pos2(center.x - 3.5, center.y - 5.0), pos2(center.x + 5.0, center.y), pos2(center.x - 3.5, center.y + 5.0)],
                green,
                Stroke::NONE,
            ));
            if r.clicked() {
                cx.actions.push(MdAction::Run(cmd.to_owned()));
            }
        }
    }
    // copy-button.css: a copy button when hovering the fence.
    if ui.rect_contains_pointer(rect) {
        let btn = Rect::from_min_size(pos2(rect.right() - 58.0, rect.top() + 6.0), vec2(52.0, 20.0));
        let r = ui.interact(btn, Id::new(("md-copy", id)), Sense::click());
        let recently = cx.copied.is_some_and(|(k, t)| k == id && t.elapsed().as_secs_f32() < 1.5);
        ui.painter().rect_filled(btn, 4.0, if r.hovered() { tint(0.3) } else { tint(0.22) });
        ui.painter().text(btn.center(), Align2::CENTER_CENTER, if recently { "Copied" } else { "Copy" }, FontId::proportional(11.0), c.text_muted);
        if r.clicked() {
            ui.ctx().copy_text(code.to_owned());
            *cx.copied = Some((id, std::time::Instant::now()));
        }
    }
}

fn blocks_ui(ui: &mut egui::Ui, cx: &mut Ctx, blocks: &[Block], text_color: Color32) {
    let c = theme::p();
    let base = cx.font;
    for (n, block) in blocks.iter().enumerate() {
        let top = ui.cursor().top() - cx.content_top;
        cx.tops.push((block.line, top));
        match &block.kind {
            Kind::Heading(level, title) => {
                // default.css: margin-top 1em (+ padding-top .6em for h1–h3), margin-bottom 16px.
                let em = [2.2, 1.8, 1.3, 1.0, 1.0, 1.0][level - 1];
                let size = base * em;
                if n > 0 {
                    ui.add_space(if *level <= 3 { size * 0.6 } else { base * 0.4 });
                }
                cx.anchors.insert(slug(title), ui.cursor().top() - cx.content_top);
                let color = if *level == 6 { c.text_muted } else { c.text };
                rich(ui, cx, title, size, color, true);
                ui.add_space(if *level <= 2 { 16.0 } else { 12.0 });
            }
            Kind::Paragraph(t) => {
                rich(ui, cx, t, base, text_color, false);
                ui.add_space(16.0);
            }
            Kind::Items(items) => {
                for item in items {
                    // ul, ol { padding-left: 2em } per level.
                    let x = 2.0 * base * item.level as f32 + base * 0.6;
                    ui.horizontal_top(|ui| {
                        ui.add_space(x);
                        ui.spacing_mut().item_spacing.x = 7.0;
                        match item.task {
                            Some(done) => {
                                // default.css checkbox: 14px, 1px border, 3px radius, a check when done.
                                // GoLand's preview: a rounded box, filled with the accent and a white check when done.
                                let side = (base * 1.15).round();
                                let (r, resp) = ui.allocate_exact_size(vec2(side, base * 1.6), Sense::click());
                                let b = Rect::from_center_size(r.center(), vec2(side, side));
                                if done {
                                    ui.painter().rect_filled(b, 3.0, c.accent);
                                    let s = side / 14.0;
                                    let (p1, p2, p3) = (b.min + vec2(3.2 * s, 7.2 * s), b.min + vec2(6.0 * s, 10.0 * s), b.min + vec2(11.0 * s, 4.0 * s));
                                    ui.painter().line_segment([p1, p2], Stroke::new(2.0_f32, Color32::WHITE));
                                    ui.painter().line_segment([p2, p3], Stroke::new(2.0_f32, Color32::WHITE));
                                } else {
                                    ui.painter().rect_stroke(b, 3.0, Stroke::new(1.2_f32, text_color.gamma_multiply(0.8)), egui::StrokeKind::Inside);
                                }
                                if resp.on_hover_text("Toggle task").clicked() {
                                    cx.actions.push(MdAction::ToggleTask(item.line));
                                }
                            }
                            None => {
                                let marker = if item.marker == "•" { ["•", "◦", "▪"][item.level.min(2)].to_owned() } else { item.marker.clone() };
                                ui.label(RichText::new(marker).size(base).color(text_color));
                            }
                        }
                        ui.vertical(|ui| rich(ui, cx, &item.text, base, text_color, false));
                    });
                    ui.add_space(3.0);
                }
                ui.add_space(13.0);
            }
            Kind::Quote(inner) | Kind::Alert(_, inner) => {
                let alert = if let Kind::Alert(a, _) = &block.kind { Some(*a) } else { None };
                let border = alert.map_or_else(quote_border, AlertKind::color);
                // blockquote: padding 10px 10px 10px 16px, 2px left border, 0 3px 3px 0 radius;
                // GoLand fills it with the code background.
                let corner = egui::CornerRadius { nw: 0, sw: 0, ne: 3, se: 3 };
                // The bottom margin absorbs the last block's 16px spacing (blockquote > :last-child).
                let frame = egui::Frame::new().fill(block_bg()).corner_radius(corner).inner_margin(egui::Margin { left: 16, right: 10, top: 10, bottom: -6 });
                let shown = frame.show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if let Some(a) = alert {
                        // .markdown-alert-title: icon (1.2em, 8px gap) and bold title, 8px below.
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            let (r, _) = ui.allocate_exact_size(vec2(base * 1.2, base * 1.2), Sense::hover());
                            alert_icon(ui.painter(), r, a);
                            ui.label(RichText::new(a.title()).family(theme::semibold()).size(base).color(a.color()));
                        });
                        ui.add_space(8.0);
                    }
                    blocks_ui(ui, cx, inner, text_color);
                });
                let r = shown.response.rect;
                ui.painter().vline(r.left() + 1.0, r.y_range(), Stroke::new(2.0_f32, border));
                ui.add_space(16.0);
            }
            Kind::Code(lang, code) => {
                code_fence(ui, cx, lang, code, block.line);
                ui.add_space(16.0);
            }
            Kind::FrontMatter(text) => {
                // pre.frontmatter-header: shown as YAML, no background.
                let job = crate::langs::layout_any(Path::new("x.yaml"), text, FontId::monospace(base * 0.85), &Decor::default(), cx.hl);
                ui.add(egui::Label::new(job));
                ui.add_space(16.0);
            }
            Kind::Rule => {
                ui.add_space(4.0);
                let r = ui.available_rect_before_wrap();
                ui.painter().hline(r.x_range(), r.top(), Stroke::new(1.0_f32, border()));
                ui.add_space(20.0);
            }
            Kind::Images(images) => {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    for img in images {
                        match image(ui, cx, &img.src) {
                            Some((tex, natural)) => {
                                // img { max-width: 100% }, or the HTML width attribute.
                                let w = img.width.unwrap_or(natural.x).min(ui.available_width().max(40.0));
                                let size = vec2(w, natural.y * w / natural.x.max(1.0));
                                let r = ui.add(egui::Image::new((tex.id(), size)).sense(Sense::click()));
                                let r = if img.link.is_some() { r.on_hover_cursor(egui::CursorIcon::PointingHand) } else { r };
                                if let Some(link) = &img.link {
                                    if r.on_hover_text(link.as_str()).clicked() {
                                        open_link(cx, link, ui.ctx());
                                    }
                                }
                            }
                            None => {
                                let failed = matches!(cx.images.get(&image_key(&image_path(cx, &img.src))), Some(Img::Failed));
                                let label = if failed { format!("🖼 {}", if img.alt.is_empty() { &img.src } else { &img.alt }) } else { "…".to_owned() };
                                ui.label(RichText::new(label).color(c.text_muted).size(base * 0.9));
                            }
                        }
                    }
                });
                ui.add_space(16.0);
            }
            Kind::Table(header, aligns, rows) => {
                table(ui, cx, header, aligns, rows, block.line);
                ui.add_space(16.0);
            }
            Kind::Footnotes(notes) => {
                // .footnotes { margin-top: 40px; padding-top: 20px; border-top: 1px }.
                ui.add_space(24.0);
                let r = ui.available_rect_before_wrap();
                ui.painter().hline(r.x_range(), r.top(), Stroke::new(1.0_f32, border()));
                ui.add_space(20.0);
                for (n, (id, body)) in notes.iter().enumerate() {
                    cx.anchors.insert(format!("fn-{}", id.to_lowercase()), ui.cursor().top() - cx.content_top);
                    ui.horizontal_top(|ui| {
                        ui.label(RichText::new(format!("{}.", n + 1)).size(base * 0.9).color(c.text_muted));
                        ui.vertical(|ui| rich(ui, cx, body, base * 0.9, text_color, false));
                    });
                }
            }
        }
    }
}

/// The alert icon (GitHub's octicons, drawn as shapes): info, check, report, alert, stop.
fn alert_icon(painter: &egui::Painter, r: Rect, kind: AlertKind) {
    let color = kind.color();
    let (c, rad) = (r.center(), r.width() / 2.0);
    let glyph = match kind {
        AlertKind::Note => "i",
        AlertKind::Tip => "✓",
        _ => "!",
    };
    match kind {
        AlertKind::Note | AlertKind::Tip => {
            painter.circle_filled(c, rad, color);
        }
        AlertKind::Important => {
            painter.rect_filled(Rect::from_center_size(c, vec2(rad * 2.0, rad * 1.7)), 3.0, color);
        }
        AlertKind::Warning => {
            painter.add(egui::Shape::convex_polygon(
                vec![pos2(c.x, r.top()), pos2(r.right(), r.bottom() - 1.0), pos2(r.left(), r.bottom() - 1.0)],
                color,
                Stroke::NONE,
            ));
        }
        AlertKind::Caution => {
            let pts = (0..8).map(|k| c + egui::Vec2::angled(std::f32::consts::PI / 8.0 + k as f32 * std::f32::consts::PI / 4.0) * rad).collect();
            painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
        }
    }
    let at = if kind == AlertKind::Warning { c + vec2(0.0, rad * 0.2) } else { c };
    painter.text(at, Align2::CENTER_CENTER, glyph, FontId::proportional(rad * 1.3), theme::p().panel_bg);
}

/// default.css tables: bold header, 6px×13px cells, 1px borders around every cell.
fn table(ui: &mut egui::Ui, cx: &mut Ctx, header: &[String], aligns: &[Align], rows: &[Vec<String>], id: usize) {
    let c = theme::p();
    let base = cx.font;
    let cols = header.len();
    let measure = |ui: &egui::Ui, t: &str, bold: bool| {
        let (job, _) = inline(t, base, Color32::WHITE, bold, cx.refs);
        ui.fonts(|f| f.layout_job(job)).size().x
    };
    let mut widths = vec![0.0f32; cols];
    for (k, h) in header.iter().enumerate() {
        widths[k] = widths[k].max(measure(ui, h, true));
    }
    for row in rows {
        for (k, cell) in row.iter().enumerate().take(cols) {
            widths[k] = widths[k].max(measure(ui, cell, false));
        }
    }
    let row_h = base * 1.6 + 12.0;
    let total: f32 = widths.iter().map(|w| w + 26.0).sum();
    let mut clicked: Option<String> = None;
    egui::ScrollArea::horizontal().id_salt(("md-table", id)).show(ui, |ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(total, row_h * (rows.len() + 1) as f32), Sense::hover());
        let mut y = rect.top();
        for (r, cells) in std::iter::once(header).chain(rows.iter().map(Vec::as_slice)).enumerate() {
            ui.painter().hline(rect.left()..=rect.left() + total, y, Stroke::new(1.0_f32, border()));
            let mut x = rect.left();
            for (k, w) in widths.iter().enumerate() {
                let cell = cells.get(k).map(String::as_str).unwrap_or("");
                let (job, links) = inline(cell, base, if r == 0 { c.text } else { c.editor_text }, r == 0, cx.refs);
                let g = ui.fonts(|f| f.layout_job(job));
                let dx = match aligns.get(k) {
                    Some(Align::Center) => (w - g.size().x) / 2.0,
                    Some(Align::Right) => w - g.size().x,
                    _ => 0.0,
                };
                let at = pos2(x + 13.0 + dx, y + 6.0);
                if !links.is_empty() {
                    let resp = ui.interact(Rect::from_min_size(at, g.size()), Id::new(("md-cell", id, r, k)), Sense::click());
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        clicked = Some(links[0].2.clone());
                    }
                }
                ui.painter().galley(at, g, c.text);
                x += w + 26.0;
            }
            y += row_h;
        }
        ui.painter().hline(rect.left()..=rect.left() + total, y, Stroke::new(1.0_f32, border()));
        // Column lines, as GoLand draws a border around every cell.
        let mut x = rect.left();
        for w in std::iter::once(0.0).chain(widths.iter().map(|w| w + 26.0)) {
            x += w;
            ui.painter().vline(x, rect.top()..=y, Stroke::new(1.0_f32, border()));
        }
    });
    if let Some(url) = clicked {
        open_link(cx, &url, ui.ctx());
    }
}

/// Source lines `[from, to)` of the block at the top of the preview when scrolled to `offset`.
fn block_at(tops: &[(usize, f32)], offset: f32) -> Option<(usize, usize)> {
    let i = tops.iter().rposition(|(_, y)| *y <= offset + 4.0)?;
    Some((tops[i].0, tops.get(i + 1).map_or(usize::MAX, |t| t.0)))
}

/// Draws the preview of `text` (a Markdown file at `path`).
/// `editor_line` is the editor's first visible line for scroll sync; None when the editor is hidden.
pub fn preview(ui: &mut egui::Ui, text: &str, path: &Path, id: Id, state: &mut MdState, editor_line: Option<u32>) -> Vec<MdAction> {
    let now = ui.input(|i| i.time);
    let base = path.parent().map(Path::to_path_buf).unwrap_or_default();
    while let Ok((key, decoded)) = state.image_rx.try_recv() {
        let img = match decoded {
            Some((pixels, size)) => Img::Ready(ui.ctx().load_texture(key.clone(), pixels, egui::TextureOptions::LINEAR), size),
            None => Img::Failed,
        };
        state.images.insert(key, img);
    }
    let blocks = parse(text);
    let refs = references(text);
    let mut actions = Vec::new();
    // Editor → preview: follow the editor's first visible line (ScrollSync.js). As in its
    // scrollTo(), a line inside the block already at the top changes nothing, and neither does
    // the editor catching up with a preview scroll (it stops short at the end of the file).
    let editor_line = editor_line.filter(|_| state.sync);
    if let Some(line) = editor_line.filter(|l| state.last_editor_line != Some(*l) && state.pending_offset.is_none()) {
        state.last_editor_line = Some(line);
        let shown = block_at(&state.tops, state.last_offset).is_some_and(|(from, to)| (from..to).contains(&(line as usize)));
        if now >= state.echo_until && !shown {
            let target = state.tops.iter().rev().find(|(l, _)| *l as u32 <= line).map_or(0.0, |t| t.1);
            state.pending_offset = Some(target);
        }
    }
    let mut area = egui::ScrollArea::vertical().id_salt(id).auto_shrink(false);
    let forced = state.pending_offset.take();
    if let Some(y) = forced {
        area = area.vertical_scroll_offset(y);
    }
    let mut anchor_jump = None;
    let out = area.show(ui, |ui| {
        let content_top = ui.min_rect().top();
        let mut cx = Ctx {
            base: &base,
            font: state.font,
            refs: &refs,
            hl: &mut state.hl,
            images: &mut state.images,
            image_tx: &state.image_tx,
            actions: &mut actions,
            tops: Vec::new(),
            anchors: HashMap::new(),
            content_top,
            anchor_jump: None,
            copied: &mut state.copied,
        };
        // body { margin: 0 2em }.
        let side = (state.font * 2.0) as i8;
        egui::Frame::new().inner_margin(egui::Margin { left: side, right: side, top: 16, bottom: 48 }).show(ui, |ui| {
            ui.set_max_width(ui.available_width().min(980.0));
            ui.spacing_mut().item_spacing.y = 0.0;
            blocks_ui(ui, &mut cx, &blocks, theme::p().editor_text);
        });
        state.tops = std::mem::take(&mut cx.tops);
        state.anchors = std::mem::take(&mut cx.anchors);
        anchor_jump = cx.anchor_jump.take();
    });
    if let Some(y) = anchor_jump.and_then(|a| state.anchors.get(&a).copied()) {
        state.pending_offset = Some(y);
    }
    // Preview → editor: a user scroll moves the editor to the block at the top.
    let offset = out.state.offset.y;
    if forced.is_none() && editor_line.is_some() && (offset - state.last_offset).abs() > 1.0 && ui.rect_contains_pointer(out.inner_rect) {
        if let Some((line, _)) = block_at(&state.tops, offset) {
            actions.push(MdAction::ScrollEditor(line as u32));
            state.last_editor_line = Some(line as u32);
            state.echo_until = now + 0.5;
        }
    }
    state.last_offset = offset;
    actions
}

/// Headings for File Structure: (level, title, line).
pub fn headings(text: &str) -> Vec<(usize, String, usize)> {
    fn walk(blocks: &[Block], out: &mut Vec<(usize, String, usize)>) {
        for b in blocks {
            match &b.kind {
                Kind::Heading(l, t) => out.push((*l, strip_inline(t), b.line)),
                Kind::Quote(inner) | Kind::Alert(_, inner) => walk(inner, out),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(&parse(text), &mut out);
    out
}

const TOC_MARK: &str = "<!-- TOC -->";

/// "Generate Table Of Contents": a linked list of the headings between TOC markers.
pub fn table_of_contents(text: &str) -> String {
    let mut out = String::from(TOC_MARK);
    out.push('\n');
    let hs = headings(text);
    let min = hs.iter().map(|h| h.0).min().unwrap_or(1);
    for (level, title, _) in hs {
        out.push_str(&format!("{}* [{}](#{})\n", "  ".repeat(level - min), title, slug(&title)));
    }
    out.push_str(TOC_MARK);
    out
}

/// Replaces an existing TOC section, or inserts one at `at` (a char index).
pub fn upsert_toc(text: &str, at: usize) -> String {
    // Headings inside the old TOC don't exist, so build from the text without it.
    if let Some(start) = text.find(TOC_MARK) {
        if let Some(end) = text[start + TOC_MARK.len()..].find(TOC_MARK) {
            let end = start + TOC_MARK.len() + end + TOC_MARK.len();
            let toc = table_of_contents(&format!("{}{}", &text[..start], &text[end..]));
            return format!("{}{}{}", &text[..start], toc, &text[end..]);
        }
    }
    let byte = text.char_indices().nth(at).map_or(text.len(), |(b, _)| b);
    format!("{}{}\n{}", &text[..byte], table_of_contents(text), &text[byte..])
}

/// "Export Markdown File To… HTML", styled with GoLand's default.css.
pub fn to_html(text: &str, title: &str) -> String {
    fn esc(s: &str) -> String {
        s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
    }
    fn inline_html(t: &str, refs: &HashMap<String, String>) -> String {
        let (job, links) = inline(t, 14.0, Color32::WHITE, false, refs);
        let mut out = String::new();
        let mut pos = 0;
        for s in &job.sections {
            let seg = &job.text[s.byte_range.clone()];
            let n = seg.chars().count();
            let mut h = esc(seg);
            match &s.format.font_id.family {
                egui::FontFamily::Monospace => h = format!("<code>{}</code>", esc(seg.trim_matches('\u{2009}'))),
                egui::FontFamily::Name(_) => h = format!("<strong>{h}</strong>"),
                _ => {}
            }
            if s.format.italics {
                h = format!("<em>{h}</em>");
            }
            if s.format.strikethrough.width > 0.0 {
                h = format!("<del>{h}</del>");
            }
            if let Some((_, _, url)) = links.iter().find(|(a, b, _)| *a <= pos && pos + n <= *b) {
                h = format!("<a href=\"{}\">{h}</a>", esc(url));
            }
            out.push_str(&h.replace('\n', "<br>"));
            pos += n;
        }
        out
    }
    fn blocks_html(blocks: &[Block], refs: &HashMap<String, String>, out: &mut String) {
        for b in blocks {
            match &b.kind {
                Kind::Heading(l, t) => out.push_str(&format!("<h{l} id=\"{}\">{}</h{l}>\n", slug(t), inline_html(t, refs))),
                Kind::Paragraph(t) => out.push_str(&format!("<p>{}</p>\n", inline_html(t, refs))),
                Kind::Items(items) => {
                    let ordered = items.first().is_some_and(|i| i.marker != "•");
                    out.push_str(if ordered { "<ol>\n" } else { "<ul>\n" });
                    for i in items {
                        let (class, task) = match i.task {
                            Some(true) => (" class=\"task-list-item\"", "<input type=\"checkbox\" checked disabled> "),
                            Some(false) => (" class=\"task-list-item\"", "<input type=\"checkbox\" disabled> "),
                            None => ("", ""),
                        };
                        out.push_str(&format!("<li{class} style=\"margin-left:{}em\">{task}{}</li>\n", i.level * 2, inline_html(&i.text, refs)));
                    }
                    out.push_str(if ordered { "</ol>\n" } else { "</ul>\n" });
                }
                Kind::Quote(inner) => {
                    out.push_str("<blockquote>\n");
                    blocks_html(inner, refs, out);
                    out.push_str("</blockquote>\n");
                }
                Kind::Alert(a, inner) => {
                    out.push_str(&format!("<blockquote class=\"markdown-alert\"><p class=\"markdown-alert-title\">{}</p>\n", a.title()));
                    blocks_html(inner, refs, out);
                    out.push_str("</blockquote>\n");
                }
                Kind::Code(lang, code) => out.push_str(&format!("<pre><code class=\"language-{}\">{}</code></pre>\n", esc(lang), esc(code))),
                Kind::Rule => out.push_str("<hr>\n"),
                Kind::Table(h, aligns, rows) => {
                    let align = |k: usize| match aligns.get(k) {
                        Some(Align::Center) => " style=\"text-align:center\"",
                        Some(Align::Right) => " style=\"text-align:right\"",
                        _ => "",
                    };
                    out.push_str("<table>\n<tr>");
                    for (k, c) in h.iter().enumerate() {
                        out.push_str(&format!("<th{}>{}</th>", align(k), inline_html(c, refs)));
                    }
                    out.push_str("</tr>\n");
                    for r in rows {
                        out.push_str("<tr>");
                        for (k, c) in r.iter().enumerate() {
                            out.push_str(&format!("<td{}>{}</td>", align(k), inline_html(c, refs)));
                        }
                        out.push_str("</tr>\n");
                    }
                    out.push_str("</table>\n");
                }
                Kind::FrontMatter(t) => out.push_str(&format!("<pre class=\"frontmatter-header\"><code>{}</code></pre>\n", esc(t))),
                Kind::Images(images) => {
                    out.push_str("<p>");
                    for i in images {
                        let img = format!("<img src=\"{}\" alt=\"{}\">", esc(&i.src), esc(&i.alt));
                        match &i.link {
                            Some(l) => out.push_str(&format!("<a href=\"{}\">{img}</a> ", esc(l))),
                            None => out.push_str(&img),
                        }
                    }
                    out.push_str("</p>\n");
                }
                Kind::Footnotes(notes) => {
                    out.push_str("<section class=\"footnotes\"><ol>\n");
                    for (id, body) in notes {
                        out.push_str(&format!("<li id=\"fn-{}\">{}</li>\n", esc(&id.to_lowercase()), inline_html(body, refs)));
                    }
                    out.push_str("</ol></section>\n");
                }
            }
        }
    }
    let refs = references(text);
    let mut body = String::new();
    blocks_html(&parse(text), &refs, &mut body);
    let css = include_str!("../assets/markdown/default.css");
    let (fg, bg, link, code_bg, border) =
        if theme::is_light() { ("#1F1F1F", "#FFFFFF", "#2F65CA", "#F2F3F5", "#D3D5DB") } else { ("#DFE1E5", "#1E1F22", "#548AF7", "#2B2D30", "#393B40") };
    format!(
        "<!DOCTYPE html>\n<html><head><meta charset=\"utf-8\"><title>{}</title>\n<style>\n{css}\nbody{{color:{fg};background:{bg}}}a{{color:{link}}}code,pre{{background:{code_bg}}}table tr,blockquote,hr,.footnotes{{border-color:{border}}}hr{{background:{border}}}\n</style></head>\n<body class=\"markdown-body\">\n{body}</body></html>\n",
        esc(title)
    )
}

/// Bold/italic/strikethrough/code: wraps the selection in `marker`, or unwraps it.
pub fn toggle_wrap(text: &str, sel: (usize, usize), marker: &str) -> (String, (usize, usize)) {
    let chars: Vec<char> = text.chars().collect();
    let (a, b) = sel;
    let m = marker.chars().count();
    let before: String = chars[a.saturating_sub(m)..a].iter().collect();
    let after: String = chars[b..(b + m).min(chars.len())].iter().collect();
    let mid: String = chars[a..b].iter().collect();
    if a >= m && before == marker && after == marker {
        let out: String = chars[..a - m].iter().chain(chars[a..b].iter()).chain(chars[b + m..].iter()).collect();
        return (out, (a - m, b - m));
    }
    if mid.starts_with(marker) && mid.ends_with(marker) && mid.chars().count() >= 2 * m {
        let inner: String = mid.chars().skip(m).take(mid.chars().count() - 2 * m).collect();
        let out = chars[..a].iter().collect::<String>() + &inner + &chars[b..].iter().collect::<String>();
        return (out, (a, b - 2 * m));
    }
    let out = chars[..a].iter().collect::<String>() + marker + &mid + marker + &chars[b..].iter().collect::<String>();
    (out, (a + m, b + m))
}

/// Increase (`up`, fewer #) or decrease the header level of the line at `cursor`.
pub fn change_header(text: &str, cursor: usize, up: bool) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut count = 0;
    let mut idx = lines.len() - 1;
    for (k, l) in lines.iter().enumerate() {
        if cursor <= count + l.chars().count() {
            idx = k;
            break;
        }
        count += l.chars().count() + 1;
    }
    let line = lines[idx];
    let level = line.chars().take_while(|c| *c == '#').count();
    let rest = line[level..].trim_start();
    let new_level = match (up, level) {
        (true, 0) => 1,
        (true, 1) => 0,
        (true, l) => l - 1,
        (false, l) => (l + 1).min(6),
    };
    let new_line = if new_level == 0 { rest.to_owned() } else { format!("{} {rest}", "#".repeat(new_level)) };
    let mut out: Vec<String> = lines.iter().map(|s| s.to_string()).collect();
    out[idx] = new_line;
    out.join("\n")
}

/// Toggles `- [ ]` / `- [x]` on a 0-based line.
pub fn toggle_task(text: &str, line: usize) -> String {
    let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
    if let Some(l) = lines.get_mut(line) {
        if l.contains("[ ]") {
            *l = l.replacen("[ ]", "[x]", 1);
        } else if l.contains("[x]") || l.contains("[X]") {
            *l = l.replacen("[x]", "[ ]", 1).replacen("[X]", "[ ]", 1);
        }
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svg_color_scheme_media_rules_follow_the_theme() {
        let svg = "<style>.a{fill:#fff}@media (prefers-color-scheme: dark){.a{fill:#000}.b{x:1}}@media print{.c{y:2}}</style>";
        assert_eq!(apply_color_scheme(svg, true), "<style>.a{fill:#fff}.a{fill:#000}.b{x:1}@media print{.c{y:2}}</style>");
        assert_eq!(apply_color_scheme(svg, false), "<style>.a{fill:#fff}@media print{.c{y:2}}</style>");
    }

    #[test]
    fn a_new_list_type_starts_a_new_list() {
        let b = parse("- a\n  - nested\n1. one\n2. two\n\n- [x] done\n");
        let lists: Vec<usize> = b.iter().filter_map(|b| if let Kind::Items(items) = &b.kind { Some(items.len()) } else { None }).collect();
        assert_eq!(lists, [2, 2, 1]);
        // A nested ordered list stays inside its bullet list.
        assert_eq!(parse("- a\n  1. x\n- b\n").len(), 1);
    }

    #[test]
    fn block_at_returns_the_line_range_at_the_top() {
        let tops = [(0, 0.0), (4, 100.0), (9, 400.0)];
        assert_eq!(block_at(&tops, 0.0), Some((0, 4)));
        assert_eq!(block_at(&tops, 250.0), Some((4, 9)));
        assert_eq!(block_at(&tops, 900.0), Some((9, usize::MAX)));
    }

    #[test]
    fn parses_badge_rows() {
        let md = "<a href='https://github.com/jpoles1/gopherbadger'><img src='coverage_badge.png' alt='cov' width=\"120\"></a>\n[![CI](https://x/ci.svg)](https://x/ci) ![Go](go.svg)";
        match &parse(md)[0].kind {
            Kind::Images(imgs) => {
                assert_eq!(imgs.len(), 3);
                assert_eq!(
                    (imgs[0].src.as_str(), imgs[0].link.as_deref(), imgs[0].width),
                    ("coverage_badge.png", Some("https://github.com/jpoles1/gopherbadger"), Some(120.0))
                );
                assert_eq!((imgs[1].alt.as_str(), imgs[1].src.as_str(), imgs[1].link.as_deref()), ("CI", "https://x/ci.svg", Some("https://x/ci")));
                assert_eq!((imgs[2].src.as_str(), imgs[2].link.as_deref()), ("go.svg", None));
            }
            k => panic!("expected images, got {k:?}"),
        }
        assert!(matches!(parse("See ![x](y.png) here")[0].kind, Kind::Paragraph(_)));
    }

    #[test]
    fn parses_blocks_with_lines() {
        let md = "---\ntitle: x\n---\n# Title\n\nSome **bold** text\ncontinues.\n\n- one\n  - nested\n- [x] done\n\n> [!NOTE]\n> careful\n\n```go\nx := 1\n```\n\n| a | b |\n|:-:|--:|\n| 1 | 2 |\n\n---\nText[^1]\n\n[^1]: The note.";
        let b = parse(md);
        assert_eq!(b[0].kind, Kind::FrontMatter("title: x".into()));
        assert_eq!((b[1].kind.clone(), b[1].line), (Kind::Heading(1, "Title".into()), 3));
        assert_eq!(b[2].kind, Kind::Paragraph("Some **bold** text\ncontinues.".into()));
        match &b[3].kind {
            Kind::Items(items) => {
                assert_eq!(items.len(), 3);
                assert_eq!((items[1].level, items[2].task), (1, Some(true)));
            }
            _ => panic!("expected a list"),
        }
        match &parse("1. Clean\n\t- [x] tab\n10. Ten\n    - four\n        - eight\n")[0].kind {
            Kind::Items(items) => {
                assert_eq!(items.iter().map(|i| i.level).collect::<Vec<_>>(), [0, 1, 0, 1, 2]);
            }
            other => panic!("{other:?}"),
        }
        assert!(matches!(&b[4].kind, Kind::Alert(AlertKind::Note, inner) if inner.len() == 1));
        assert_eq!(b[5].kind, Kind::Code("go".into(), "x := 1".into()));
        assert!(matches!(&b[6].kind, Kind::Table(_, a, _) if a == &[Align::Center, Align::Right]));
        assert_eq!(b[7].kind, Kind::Rule);
        assert!(matches!(&b.last().unwrap().kind, Kind::Footnotes(n) if n[0].0 == "1"));
    }

    #[test]
    fn inline_links_refs_and_html() {
        let refs = HashMap::from([("gh".to_owned(), "https://github.com".to_owned())]);
        let (job, links) = inline("See [docs](https://x.io), [hub][gh] and `code`<br>next &amp; <b>bold</b>.", 14.0, Color32::WHITE, false, &refs);
        assert_eq!(job.text, "See docs, hub and \u{2009}code\u{2009}\nnext & bold.");
        assert_eq!(links, [(4, 8, "https://x.io".to_owned()), (10, 13, "https://github.com".to_owned())]);
    }

    #[test]
    fn slugs_toc_headers_and_tasks() {
        assert_eq!(slug("Hello, **World**!"), "hello-world");
        let md = "# A\n## B c\n";
        assert_eq!(table_of_contents(md), "<!-- TOC -->\n* [A](#a)\n  * [B c](#b-c)\n<!-- TOC -->");
        let with = upsert_toc(md, 0);
        assert!(with.starts_with("<!-- TOC -->"));
        assert_eq!(upsert_toc(&with, 0).matches("<!-- TOC -->").count(), 2);
        assert_eq!(change_header("Title", 0, false), "# Title");
        assert_eq!(change_header("## T", 1, true), "# T");
        assert_eq!(change_header("# T", 1, true), "T");
        assert_eq!(toggle_task("- [ ] a\n- [x] b", 0), "- [x] a\n- [x] b");
        assert_eq!(toggle_task("- [ ] a\n- [x] b", 1), "- [ ] a\n- [ ] b");
    }

    #[test]
    fn toggles_wrapping_markers_and_exports() {
        assert_eq!(toggle_wrap("a b c", (2, 3), "**"), ("a **b** c".into(), (4, 5)));
        assert_eq!(toggle_wrap("a **b** c", (4, 5), "**"), ("a b c".into(), (2, 3)));
        let html = to_html("# T\n\n**x** [l](u)", "t");
        assert!(html.contains("<h1 id=\"t\">T</h1>"));
        assert!(html.contains("<strong>x</strong>"));
        assert!(html.contains("<a href=\"u\">l</a>"));
    }
}
