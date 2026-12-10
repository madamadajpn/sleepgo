//! Find in Files / Replace in Files popup (⇧⌘F / ⇧⌘R), as in GoLand:
//! live results as you type, a code preview of the selected match, scopes
//! (project, module, directory, named scope), file mask, context filter,
//! search/replace history, and Replace / Replace All.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use eframe::egui::text::{CCursor, CCursorRange, LayoutJob};
use eframe::egui::{self, pos2, vec2, Align, Align2, Color32, Event, FontId, Id, Key, Layout, Modifiers, Rect, RichText, Sense, Stroke, TextFormat};

use super::*;
use crate::highlight::{Decor, Highlighter};
use crate::icons::{self, Icon};
use crate::search::{Context, LineHit, Query, Results};
use crate::theme;

const HISTORY: usize = 20;
const DEBOUNCE: Duration = Duration::from_millis(120);
const ROW: f32 = 26.0;
const MASKS: [&str; 6] = ["*.go", "!*_test.go", "*_test.go", "*.mod", "*.yaml, *.yml", "*.json"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Hash)]
pub enum ScopeTab {
    #[default]
    Project,
    Module,
    Directory,
    Scope,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Hash)]
pub enum NamedScope {
    #[default]
    ProjectFiles,
    OpenFiles,
    CurrentFile,
    ChangedFiles,
}

impl NamedScope {
    const ALL: [NamedScope; 4] = [NamedScope::ProjectFiles, NamedScope::OpenFiles, NamedScope::CurrentFile, NamedScope::ChangedFiles];

    fn title(self) -> &'static str {
        match self {
            NamedScope::ProjectFiles => "Project Files",
            NamedScope::OpenFiles => "Open Files",
            NamedScope::CurrentFile => "Current File",
            NamedScope::ChangedFiles => "Changed Files (Git)",
        }
    }
}

/// What the popup asks the project to do after drawing.
enum Act {
    Open(LineHit),
    FindWindow,
    Replace(LineHit),
    ReplaceAll,
}

#[derive(Default)]
pub struct FindPopup {
    pub open: bool,
    replace: bool,
    query: String,
    replacement: String,
    opts: search::Options,
    context: Context,
    multiline: bool,
    preserve_case: bool,
    mask_on: bool,
    mask: String,
    tab: ScopeTab,
    module: Option<PathBuf>,
    directory: String,
    recursive: bool,
    named: NamedScope,
    pinned: bool,
    new_tab: bool,
    results: Results,
    error: Option<String>,
    selected: usize,
    scroll_to_selected: bool,
    rx: Option<Receiver<(u64, Result<Results, String>)>>,
    generation: u64,
    /// Hash of everything that affects results; a change schedules a search.
    key: u64,
    due: Option<Instant>,
    history: Vec<String>,
    replace_history: Vec<String>,
    mask_history: Vec<String>,
    focus: bool,
    confirm_all: bool,
    /// Where the popup is and how big, once placed (moved by its header, resized by its edges).
    rect: Option<Rect>,
    /// Text of the previewed file (path, text) and its highlighter.
    preview: Option<(PathBuf, String)>,
    hl: Option<Highlighter>,
}

fn remember(list: &mut Vec<String>, value: &str) {
    if value.is_empty() {
        return;
    }
    list.retain(|v| v != value);
    list.insert(0, value.to_owned());
    list.truncate(HISTORY);
}

/// `text` with the char at `mnemonic` underlined (Alt+letter shortcut).
fn mnemonic(text: &str, mnemonic: Option<usize>, color: Color32, size: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    for (i, c) in text.chars().enumerate() {
        let underline = if Some(i) == mnemonic { Stroke::new(1.0_f32, color) } else { Stroke::NONE };
        job.append(&c.to_string(), 0.0, TextFormat { font_id: FontId::proportional(size), color, underline, ..Default::default() });
    }
    job
}

fn toggle(ui: &mut egui::Ui, on: &mut bool, label: &str, hint: &str) {
    let text = RichText::new(label).size(14.0).color(if *on { Color32::WHITE } else { theme::p().text_muted });
    let r = ui.add(egui::Button::new(text).fill(if *on { theme::p().accent } else { Color32::TRANSPARENT }).stroke(Stroke::NONE).min_size(vec2(26.0, 24.0)));
    if r.on_hover_text(hint).clicked() {
        *on = !*on;
    }
}

fn icon_toggle(ui: &mut egui::Ui, on: &mut bool, icon: Icon, hint: &str) {
    if icons::button(ui, icon, theme::p().text_muted, 24.0, *on).on_hover_text(hint).clicked() {
        *on = !*on;
    }
}

impl FindPopup {
    fn query(&self) -> Query {
        Query {
            text: self.query.clone(),
            opts: self.opts,
            context: self.context,
            mask: (self.mask_on && !self.mask.trim().is_empty()).then(|| self.mask.clone()),
        }
    }

    fn current_key(&self) -> u64 {
        let mut h = DefaultHasher::new();
        (&self.query, self.opts.case_sensitive, self.opts.whole_word, self.opts.regex).hash(&mut h);
        (self.context as u8, self.mask_on, &self.mask, self.tab, &self.module, &self.directory, self.recursive, self.named).hash(&mut h);
        h.finish()
    }

    fn options_used(&self) -> Vec<&'static str> {
        let mut used = Vec::new();
        if self.opts.case_sensitive {
            used.push("Match Case");
        }
        if self.opts.whole_word {
            used.push("Words");
        }
        if self.opts.regex {
            used.push("Regex");
        }
        if self.mask_on && !self.mask.is_empty() {
            used.push("File mask");
        }
        if self.context != Context::Anywhere {
            used.push(self.context.title());
        }
        used
    }

    fn clear_options(&mut self) {
        self.opts = search::Options::default();
        self.mask_on = false;
        self.context = Context::Anywhere;
    }

    fn summary(&self) -> String {
        if self.rx.is_some() && self.results.matches == 0 {
            return "Searching…".to_owned();
        }
        let r = &self.results;
        if self.query.is_empty() {
            return String::new();
        }
        let plus = if r.truncated { "+" } else { "" };
        let s = |n: usize, one: &str, many: &str| if n == 1 { one.to_owned() } else { many.to_owned() };
        format!("{}{plus} {} in {}{plus} {}", r.matches, s(r.matches, "match", "matches"), r.files, s(r.files, "file", "files"))
    }
}

impl Project {
    /// ⇧⌘F / ⇧⌘R: opens the popup, seeded with the editor selection.
    pub(super) fn open_find_popup(&mut self, replace: bool) {
        let selected = self.active.map(|i| &self.tabs[i]).and_then(|t| {
            let (a, b) = t.selection;
            (a != b).then(|| t.text.chars().skip(a).take(b - a).collect::<String>()).filter(|s| !s.contains('\n'))
        });
        let current = self.active.map(|i| self.tabs[i].path.clone());
        let module = current.as_ref().and_then(|f| self.module_of(f));
        let p = &mut self.find_popup;
        if let Some(text) = selected {
            p.query = text;
        }
        p.open = true;
        p.replace = replace;
        p.focus = true;
        p.confirm_all = false;
        if p.directory.is_empty() {
            p.directory = current.as_ref().and_then(|f| f.parent()).unwrap_or(&self.root).display().to_string();
            p.recursive = true;
        }
        if p.module.is_none() {
            p.module = module;
        }
        p.key = 0;
    }

    /// Go modules (folders with go.mod) in the project.
    fn go_modules(&self) -> Vec<PathBuf> {
        let mut mods: Vec<PathBuf> =
            self.files.iter().filter(|f| f.file_name().is_some_and(|n| n == "go.mod")).filter_map(|f| f.parent().map(Path::to_path_buf)).collect();
        mods.sort();
        if mods.is_empty() {
            mods.push(self.root.clone());
        }
        mods
    }

    fn module_of(&self, file: &Path) -> Option<PathBuf> {
        self.go_modules().into_iter().filter(|m| file.starts_with(m)).max_by_key(|m| m.components().count())
    }

    /// The files the popup's scope covers.
    fn find_scope_files(&self) -> Vec<PathBuf> {
        let p = &self.find_popup;
        match p.tab {
            ScopeTab::Project => self.files.clone(),
            ScopeTab::Module => {
                let module = p.module.clone().unwrap_or_else(|| self.root.clone());
                self.files.iter().filter(|f| f.starts_with(&module)).cloned().collect()
            }
            ScopeTab::Directory => {
                let dir = PathBuf::from(p.directory.trim());
                if dir.starts_with(&self.root) {
                    self.files.iter().filter(|f| if p.recursive { f.starts_with(&dir) } else { f.parent() == Some(dir.as_path()) }).cloned().collect()
                } else {
                    walk(&dir, p.recursive)
                }
            }
            ScopeTab::Scope => match p.named {
                NamedScope::ProjectFiles => self.files.clone(),
                NamedScope::OpenFiles => self.tabs.iter().map(|t| t.path.clone()).collect(),
                NamedScope::CurrentFile => self.active.map(|i| vec![self.tabs[i].path.clone()]).unwrap_or_default(),
                NamedScope::ChangedFiles => {
                    let mut files: Vec<PathBuf> = self.git.statuses.keys().filter(|p| p.is_file()).cloned().collect();
                    files.sort();
                    files
                }
            },
        }
    }

    fn start_find(&mut self, ctx: &egui::Context) {
        let files = self.find_scope_files();
        let unsaved: HashMap<PathBuf, String> = self.tabs.iter().filter(|t| t.dirty).map(|t| (t.path.clone(), t.text.clone())).collect();
        let p = &mut self.find_popup;
        p.generation += 1;
        let (gen, query, ctx) = (p.generation, p.query(), ctx.clone());
        let (tx, rx) = mpsc::channel();
        p.rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send((gen, search::search(&files, &query, &unsaved)));
            ctx.request_repaint();
        });
    }

    fn poll_find(&mut self, ctx: &egui::Context) {
        let p = &mut self.find_popup;
        let key = p.current_key();
        if key != p.key {
            p.key = key;
            p.due = Some(Instant::now() + DEBOUNCE);
        }
        if let Some(due) = p.due {
            let now = Instant::now();
            if now >= due {
                p.due = None;
                self.start_find(ctx);
            } else {
                ctx.request_repaint_after(due - now);
            }
        }
        let p = &mut self.find_popup;
        if let Some((gen, result)) = p.rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            if gen == p.generation {
                p.rx = None;
                match result {
                    Ok(r) => {
                        p.results = r;
                        p.error = None;
                    }
                    Err(e) => {
                        p.results = Results::default();
                        p.error = Some(e);
                    }
                }
                p.selected = 0;
                p.scroll_to_selected = true;
            }
        }
    }

    pub(super) fn find_popup_ui(&mut self, ctx: &egui::Context) {
        if !self.find_popup.open {
            return;
        }
        self.poll_find(ctx);
        let mut p = std::mem::take(&mut self.find_popup);
        let modules = self.go_modules();
        let font_size = self.settings.editor_font_size;
        let act = popup(ctx, &mut p, &modules, &self.root, font_size, &self.tabs);
        self.find_popup = p;
        match act {
            Some(Act::Open(hit)) => {
                let p = &mut self.find_popup;
                remember(&mut p.history, &p.query.clone());
                if !p.pinned {
                    p.open = false;
                }
                self.open_hit(&hit);
            }
            Some(Act::FindWindow) => self.find_to_window(),
            Some(Act::Replace(hit)) => self.find_replace(Some(hit)),
            Some(Act::ReplaceAll) => self.find_replace(None),
            None => {}
        }
    }

    fn open_hit(&mut self, hit: &LineHit) {
        self.push_nav();
        let location = Location { path: hit.path.clone(), line: hit.line, col: 0 };
        let Some(i) = self.open_file(location.path) else {
            return;
        };
        let tab = &mut self.tabs[i];
        let line_start = textpos::lsp_to_char(&tab.text, hit.line, 0);
        let (a, b) = hit.ranges.first().copied().unwrap_or((0, 0));
        tab.select(line_start + hit.trim + a, line_start + hit.trim + b);
        tab.pending_jump = Some((line_start + hit.trim + a, line_start + hit.trim + b));
    }

    /// ⌘↩ "Open in Find Window": the results go to the Find tool window.
    fn find_to_window(&mut self) {
        let p = &mut self.find_popup;
        remember(&mut p.history, &p.query.clone());
        p.open = false;
        let usages: Vec<Usage> = p
            .results
            .hits
            .iter()
            .map(|h| Usage { location: Location { path: h.path.clone(), line: h.line, col: h.col }, preview: h.preview.clone() })
            .collect();
        let title = format!("'{}' — {}", p.query, p.summary());
        if p.new_tab && !self.usages.is_empty() {
            self.find_saved.push((std::mem::take(&mut self.find_title), std::mem::take(&mut self.usages)));
        }
        self.usages = usages;
        self.find_title = title;
        self.show_tool_window(ToolWindow::Find);
    }

    /// Replace (one result row) or Replace All, in open tabs or on disk.
    fn find_replace(&mut self, only: Option<LineHit>) {
        let q = self.find_popup.query();
        let (with, keep_case) = (self.find_popup.replacement.clone(), self.find_popup.preserve_case);
        remember(&mut self.find_popup.replace_history, &with);
        remember(&mut self.find_popup.history, &q.text);
        // Replace All covers the whole scope, also past the result limit.
        let paths: Vec<PathBuf> = match &only {
            Some(hit) => vec![hit.path.clone()],
            None => {
                let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                self.find_scope_files().into_iter().filter(|p| q.mask.as_deref().is_none_or(|m| search::mask_matches(m, &name(p)))).collect()
            }
        };
        let line = only.as_ref().map(|h| h.line);
        let label = format!("Replace '{}' with '{}'", q.text, with);
        let (mut total, mut files, mut on_disk) = (0, 0, Vec::new());
        for path in paths {
            let open = self.tabs.iter().position(|t| t.path == path);
            let text = match open {
                Some(i) => self.tabs[i].text.clone(),
                None => match fs::read_to_string(&path) {
                    Ok(t) => t,
                    Err(_) => continue,
                },
            };
            let (new_text, n) = match search::replace_in(&text, &path, &q, &with, keep_case, line) {
                Ok(r) => r,
                Err(e) => {
                    self.find_popup.error = Some(e);
                    return;
                }
            };
            if n == 0 {
                continue;
            }
            localhistory::record(&path, &text, "");
            localhistory::record(&path, &new_text, &label);
            match open {
                Some(i) => {
                    self.tabs[i].set_text(new_text);
                    self.notify_change(i);
                }
                None => {
                    if let Err(e) = fs::write(&path, &new_text) {
                        self.status = format!("Cannot write {}: {e}", path.display());
                        continue;
                    }
                    on_disk.push(path);
                }
            }
            total += n;
            files += 1;
        }
        if let (false, Some(lsp)) = (on_disk.is_empty(), &self.lsp) {
            lsp.did_change_watched_files(&on_disk);
        }
        self.status = format!("Replaced {total} occurrence{} in {files} file{}", if total == 1 { "" } else { "s" }, if files == 1 { "" } else { "s" });
        // Search again so the list shows what is left.
        self.find_popup.key = 0;
    }
}

/// Files under `dir` outside the project (hidden folders skipped).
fn walk(dir: &Path, recursive: bool) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            let path = e.path();
            let hidden = path.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'));
            if path.is_dir() {
                if recursive && !hidden {
                    stack.push(path);
                }
            } else if !hidden {
                out.push(path);
            }
            if out.len() > 50_000 {
                return out;
            }
        }
    }
    out.sort();
    out
}

/// Alt+letter shortcuts of the popup (underlined letters).
fn mnemonics(ctx: &egui::Context, p: &mut FindPopup) {
    let keys = [Key::P, Key::M, Key::D, Key::S, Key::C, Key::W, Key::X, Key::K, Key::B, Key::A, Key::E, Key::Y];
    let pressed: Vec<Key> = ctx.input_mut(|i| keys.into_iter().filter(|k| i.consume_key(Modifiers::ALT, *k)).collect());
    if pressed.is_empty() {
        return;
    }
    // ⌥C etc. also type a character (ç); drop it.
    ctx.input_mut(|i| i.events.retain(|e| !matches!(e, Event::Text(_))));
    for k in pressed {
        match k {
            Key::P => p.tab = ScopeTab::Project,
            Key::M => p.tab = ScopeTab::Module,
            Key::D => p.tab = ScopeTab::Directory,
            Key::S => p.tab = ScopeTab::Scope,
            Key::C => p.opts.case_sensitive ^= true,
            Key::W => p.opts.whole_word ^= true,
            Key::X => p.opts.regex ^= true,
            Key::K => p.mask_on ^= true,
            Key::B => p.new_tab ^= true,
            Key::A if p.replace => p.confirm_all = !p.results.hits.is_empty(),
            Key::E if p.replace => p.preserve_case ^= true,
            Key::Y if p.tab == ScopeTab::Directory => p.recursive ^= true,
            _ => {}
        }
    }
}

/// Draws the popup; returns what to do with the results.
fn popup(ctx: &egui::Context, p: &mut FindPopup, modules: &[PathBuf], root: &Path, font_size: f32, tabs: &[Tab]) -> Option<Act> {
    let c = theme::p();
    let mut act = None;
    let n = p.results.hits.len();
    let (up, down, page_up, page_down, enter, cmd_enter, escape) = ctx.input_mut(|i| {
        (
            i.consume_key(Modifiers::NONE, Key::ArrowUp),
            i.consume_key(Modifiers::NONE, Key::ArrowDown),
            i.consume_key(Modifiers::NONE, Key::PageUp),
            i.consume_key(Modifiers::NONE, Key::PageDown),
            !p.multiline && i.consume_key(Modifiers::NONE, Key::Enter),
            i.consume_key(Modifiers::COMMAND, Key::Enter),
            i.consume_key(Modifiers::NONE, Key::Escape),
        )
    });
    mnemonics(ctx, p);
    if n > 0 {
        let step = |d: isize| ((p.selected as isize + d).clamp(0, n as isize - 1)) as usize;
        let before = p.selected;
        p.selected = if up {
            step(-1)
        } else if down {
            step(1)
        } else if page_up {
            step(-10)
        } else if page_down {
            step(10)
        } else {
            p.selected
        };
        p.scroll_to_selected |= before != p.selected;
    }
    if escape {
        if p.confirm_all {
            p.confirm_all = false;
        } else {
            p.open = false;
            remember(&mut p.history, &p.query.clone());
            return None;
        }
    }
    if cmd_enter {
        return Some(Act::FindWindow);
    }
    if enter {
        if let Some(hit) = p.results.hits.get(p.selected) {
            return Some(Act::Open(hit.clone()));
        }
    }

    let screen = ctx.screen_rect();
    let rect = *p.rect.get_or_insert_with(|| {
        let width = (screen.width() - 80.0).clamp(MIN_SIZE.x, 900.0);
        let height = (screen.height() - 140.0).clamp(MIN_SIZE.y, 820.0);
        // Below the toolbar, centered, like GoLand.
        Rect::from_min_size(pos2(screen.center().x - width / 2.0, screen.top() + 60.0), vec2(width, height))
    });
    let frame = egui::Frame::popup(&ctx.style()).fill(c.popup_bg).stroke(Stroke::new(1.0_f32, c.popup_border)).corner_radius(10).inner_margin(0);
    let shown = egui::Area::new(Id::new("find-in-files-popup")).fixed_pos(rect.min).order(egui::Order::Middle).show(ctx, |ui| {
        frame.show(ui, |ui| {
            ui.set_min_size(rect.size());
            ui.set_max_size(rect.size());
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            // The header strip moves the popup (widgets drawn later on it still get their clicks).
            let handle = ui.interact(Rect::from_min_size(rect.min, vec2(rect.width(), 40.0)), Id::new("find-popup-move"), Sense::drag());
            if handle.dragged() && !handle.drag_started() {
                p.rect = Some(rect.translate(handle.drag_delta()));
            }
            let margin = egui::Frame::new().inner_margin(egui::Margin { left: 14, right: 12, top: 10, bottom: 4 });
            margin.show(ui, |ui| {
                header(ui, p);
                search_field(ui, p);
                if p.replace {
                    replace_field(ui, p);
                }
                scope_row(ui, p, modules, root);
            });
            results_list(ui, p, &mut act);
            ui.separator();
            let footer = 52.0;
            let preview_h = (ui.available_height() - footer).max(80.0);
            if let Some(hit) = p.results.hits.get(p.selected).cloned() {
                preview(ui, p, &hit, root, font_size, tabs, preview_h, &mut act);
            } else {
                ui.allocate_space(vec2(ui.available_width(), preview_h));
            }
            footer_row(ui, p, &mut act);
        });
        resize_handles(ui, p, rect);
    });

    // Like GoLand, the popup closes when you click elsewhere, unless pinned.
    let popup_rect = shown.response.rect.expand(EDGE);
    let outside = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|pos| !popup_rect.contains(pos)));
    if outside && !p.pinned && !p.confirm_all && !ctx.memory(|m| m.any_popup_open()) {
        p.open = false;
        remember(&mut p.history, &p.query.clone());
    }
    if p.confirm_all {
        confirm_replace_all(ctx, p, &mut act);
    }
    act
}

const MIN_SIZE: egui::Vec2 = vec2(560.0, 420.0);
const EDGE: f32 = 6.0;

/// Drag the left, right or bottom edge (or a bottom corner) to resize.
fn resize_handles(ui: &mut egui::Ui, p: &mut FindPopup, rect: Rect) {
    use egui::CursorIcon as Cursor;
    let r = rect;
    let handles = [
        ("left", Rect::from_min_max(pos2(r.left() - EDGE, r.top() + 10.0), pos2(r.left() + EDGE, r.bottom() - 10.0)), Cursor::ResizeWest),
        ("right", Rect::from_min_max(pos2(r.right() - EDGE, r.top() + 10.0), pos2(r.right() + EDGE, r.bottom() - 10.0)), Cursor::ResizeEast),
        ("bottom", Rect::from_min_max(pos2(r.left() + 10.0, r.bottom() - EDGE), pos2(r.right() - 10.0, r.bottom() + EDGE)), Cursor::ResizeSouth),
        ("corner", Rect::from_center_size(r.right_bottom(), vec2(2.0 * EDGE + 8.0, 2.0 * EDGE + 8.0)), Cursor::ResizeSouthEast),
        ("corner-left", Rect::from_center_size(r.left_bottom(), vec2(2.0 * EDGE + 8.0, 2.0 * EDGE + 8.0)), Cursor::ResizeSouthWest),
    ];
    for (name, area, cursor) in handles {
        let h = ui.interact(area, Id::new(("find-popup-resize", name)), Sense::drag()).on_hover_cursor(cursor);
        // The press frame's delta can include a jump from before the press.
        if !h.dragged() || h.drag_started() {
            continue;
        }
        let d = h.drag_delta();
        let mut n = rect;
        match name {
            "left" => n.min.x += d.x,
            "right" => n.max.x += d.x,
            "bottom" => n.max.y += d.y,
            "corner" => n.max += d,
            _ => {
                n.min.x += d.x;
                n.max.y += d.y;
            }
        }
        // Keep the minimum size, growing back from the edge being dragged.
        if n.width() < MIN_SIZE.x {
            if name.contains("left") {
                n.min.x = n.max.x - MIN_SIZE.x
            } else {
                n.max.x = n.min.x + MIN_SIZE.x
            }
        }
        if n.height() < MIN_SIZE.y {
            n.max.y = n.min.y + MIN_SIZE.y;
        }
        p.rect = Some(n);
    }
}

fn header(ui: &mut egui::Ui, p: &mut FindPopup) {
    let c = theme::p();
    ui.horizontal(|ui| {
        let title = if p.replace { "Replace in Files" } else { "Find in Files" };
        ui.label(RichText::new(title).size(15.0).family(theme::semibold()).color(c.text));
        ui.add_space(8.0);
        ui.label(RichText::new(p.summary()).size(14.0).color(c.text_muted));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            icon_toggle(ui, &mut p.pinned, Icon::Pin, "Pin Window (keep it open when it loses focus)");
            let filtered = p.context != Context::Anywhere;
            let r = icons::button(ui, Icon::Filter, c.text_muted, 24.0, filtered).on_hover_text("Filter Search Results");
            egui::popup::popup_below_widget(ui, Id::new("find-context"), &r, egui::PopupCloseBehavior::CloseOnClick, |ui| {
                ui.set_min_width(280.0);
                for ctx in Context::ALL {
                    if ui.selectable_label(p.context == ctx, ctx.title()).clicked() {
                        p.context = ctx;
                    }
                }
            });
            if r.clicked() {
                ui.memory_mut(|m| m.toggle_popup(Id::new("find-context")));
            }
            ui.add_space(6.0);
            // File mask: editable, with recent and common masks.
            let mask_menu = ui.menu_button("⏷", |ui| {
                ui.set_min_width(180.0);
                for m in
                    p.mask_history.iter().map(String::as_str).chain(MASKS.into_iter().filter(|m| !p.mask_history.iter().any(|h| h == m))).collect::<Vec<_>>()
                {
                    if ui.button(m).clicked() {
                        p.mask = m.to_owned();
                        p.mask_on = true;
                        ui.close_menu();
                    }
                }
            });
            mask_menu.response.on_hover_text("Recent and common masks");
            let r = ui.add_enabled(p.mask_on, egui::TextEdit::singleline(&mut p.mask).desired_width(110.0).hint_text("*.go"));
            if r.lost_focus() {
                let m = p.mask.clone();
                remember(&mut p.mask_history, &m);
            }
            let job = mnemonic("File mask:", Some(8), c.text, 14.0);
            ui.checkbox(&mut p.mask_on, job);
        });
    });
}

/// The query box: history ▾, text, clear, New Line, Cc, W, .*
fn search_field(ui: &mut egui::Ui, p: &mut FindPopup) {
    let c = theme::p();
    egui::Frame::new().stroke(Stroke::new(1.5_f32, c.accent)).corner_radius(7).inner_margin(egui::Margin::symmetric(6, 4)).show(ui, |ui| {
        ui.horizontal(|ui| {
            history_button(ui, "find-history", &p.history.clone(), &mut p.query, "Search History");
            let id = Id::new("find-in-files-query");
            let edit = if p.multiline { egui::TextEdit::multiline(&mut p.query).desired_rows(2) } else { egui::TextEdit::singleline(&mut p.query) };
            let out = edit.id(id).frame(false).hint_text("Search").font(egui::TextStyle::Body).desired_width(ui.available_width() - 150.0).show(ui);
            if p.focus {
                p.focus = false;
                out.response.request_focus();
                let mut state = out.state;
                state.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(0), CCursor::new(p.query.chars().count()))));
                state.store(ui.ctx(), id);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                toggle(ui, &mut p.opts.regex, ".*", "Regex  ⌥X");
                toggle(ui, &mut p.opts.whole_word, "W", "Words  ⌥W");
                toggle(ui, &mut p.opts.case_sensitive, "Cc", "Match Case  ⌥C");
                icon_toggle(ui, &mut p.multiline, Icon::NewLine, "New Line (multiline search)");
                if !p.query.is_empty() && icons::button(ui, Icon::Close, c.text_muted, 22.0, false).on_hover_text("Clear").clicked() {
                    p.query.clear();
                }
            });
        });
    });
}

fn replace_field(ui: &mut egui::Ui, p: &mut FindPopup) {
    let c = theme::p();
    egui::Frame::new().stroke(Stroke::new(1.0_f32, c.control_border)).corner_radius(7).inner_margin(egui::Margin::symmetric(6, 4)).show(ui, |ui| {
        ui.horizontal(|ui| {
            history_button(ui, "replace-history", &p.replace_history.clone(), &mut p.replacement, "Replace History");
            let edit = if p.multiline { egui::TextEdit::multiline(&mut p.replacement).desired_rows(2) } else { egui::TextEdit::singleline(&mut p.replacement) };
            ui.add(edit.frame(false).hint_text("Replace").desired_width(ui.available_width() - 70.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                icon_toggle(ui, &mut p.preserve_case, Icon::PreserveCase, "Preserve case  ⌥E");
                icon_toggle(ui, &mut p.multiline, Icon::NewLine, "New Line (multiline)");
            });
        });
    });
}

fn history_button(ui: &mut egui::Ui, id: &str, history: &[String], target: &mut String, title: &str) {
    let r = icons::button(ui, Icon::SearchHistory, theme::p().text_muted, 24.0, false).on_hover_text(title);
    let popup_id = Id::new(id);
    if r.clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup_id));
    }
    egui::popup::popup_below_widget(ui, popup_id, &r, egui::PopupCloseBehavior::CloseOnClick, |ui| {
        ui.set_min_width(260.0);
        ui.label(RichText::new(title).small().color(theme::p().text_muted));
        if history.is_empty() {
            ui.label(RichText::new("Empty").color(theme::p().text_disabled));
        }
        for h in history {
            let shown: String = h.chars().take(60).collect();
            if ui.button(shown).clicked() {
                *target = h.clone();
            }
        }
    });
}

/// In Project · Module · Directory · Scope, and the selected scope's settings.
fn scope_row(ui: &mut egui::Ui, p: &mut FindPopup, modules: &[PathBuf], root: &Path) {
    let c = theme::p();
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        for (tab, label, m) in
            [(ScopeTab::Project, "In Project", 3), (ScopeTab::Module, "Module", 0), (ScopeTab::Directory, "Directory", 0), (ScopeTab::Scope, "Scope", 0)]
        {
            let job = mnemonic(label, Some(m), c.text, 14.0);
            let galley = ui.fonts(|f| f.layout_job(job));
            let (rect, r) = ui.allocate_exact_size(galley.size() + vec2(18.0, 12.0), Sense::click());
            if p.tab == tab {
                ui.painter().rect_filled(rect, 6.0, theme::overlay(26));
            } else if r.hovered() {
                ui.painter().rect_filled(rect, 6.0, theme::overlay(12));
            }
            ui.painter().galley(rect.min + vec2(9.0, 6.0), galley, c.text);
            if r.clicked() {
                p.tab = tab;
            }
        }
        ui.add_space(10.0);
        let rel = |m: &Path| {
            m.strip_prefix(root)
                .ok()
                .filter(|r| !r.as_os_str().is_empty())
                .map_or_else(|| root.file_name().unwrap_or_default().to_string_lossy().into_owned(), |r| r.display().to_string())
        };
        match p.tab {
            ScopeTab::Project => {}
            ScopeTab::Module => {
                let current = p.module.clone().unwrap_or_else(|| modules[0].clone());
                egui::ComboBox::from_id_salt("find-module").selected_text(rel(&current)).width(220.0).show_ui(ui, |ui| {
                    for m in modules {
                        if ui.selectable_label(*m == current, rel(m)).clicked() {
                            p.module = Some(m.clone());
                        }
                    }
                });
            }
            ScopeTab::Directory => {
                ui.add(egui::TextEdit::singleline(&mut p.directory).desired_width((ui.available_width() - 150.0).max(120.0)));
                if ui.button("…").on_hover_text("Choose directory").clicked() {
                    if let Some(dir) = rfd::FileDialog::new().set_directory(&p.directory).pick_folder() {
                        p.directory = dir.display().to_string();
                    }
                }
                ui.checkbox(&mut p.recursive, mnemonic("Recursively", Some(10), c.text, 13.0)).on_hover_text("Search recursively in subdirectories  ⌥Y");
            }
            ScopeTab::Scope => {
                egui::ComboBox::from_id_salt("find-scope").selected_text(p.named.title()).width(220.0).show_ui(ui, |ui| {
                    for s in NamedScope::ALL {
                        ui.selectable_value(&mut p.named, s, s.title());
                    }
                });
            }
        }
    });
    ui.add_space(2.0);
}

/// A result row's text with its matches highlighted.
/// A result row: the line syntax highlighted, its matches on GoLand's search-result
/// background (TEXT_SEARCH_RESULT_ATTRIBUTES).
fn row_job(hit: &LineHit, max_chars: usize, hl: &mut Option<crate::highlight::Highlighter>) -> LayoutJob {
    let text: String = hit.preview.chars().take(max_chars).collect();
    let job = crate::langs::layout_any(&hit.path, &text, FontId::proportional(14.0), &Decor::default(), hl);
    let mut job = mark_ranges(job, &hit.ranges, theme::p().search_match);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    job
}

/// `job` with the char `ranges` of its text on `background`, keeping their colors.
fn mark_ranges(mut job: LayoutJob, ranges: &[(usize, usize)], background: Color32) -> LayoutJob {
    let byte = |c: usize| job.text.char_indices().nth(c).map_or(job.text.len(), |(b, _)| b);
    let marks: Vec<(usize, usize)> = ranges.iter().map(|&(a, b)| (byte(a), byte(b))).filter(|(a, b)| a < b).collect();
    let mut sections = Vec::new();
    for section in job.sections.drain(..) {
        let (start, end) = (section.byte_range.start, section.byte_range.end);
        let mut cuts = vec![start, end];
        cuts.extend(marks.iter().flat_map(|&(a, b)| [a, b]).filter(|&x| x > start && x < end));
        cuts.sort_unstable();
        cuts.dedup();
        for (k, w) in cuts.windows(2).enumerate() {
            let mut part = section.clone();
            part.byte_range = w[0]..w[1];
            if k > 0 {
                part.leading_space = 0.0;
            }
            if marks.iter().any(|&(a, b)| w[0] >= a && w[1] <= b) {
                part.format.background = background;
            }
            sections.push(part);
        }
    }
    job.sections = sections;
    job
}

fn results_list(ui: &mut egui::Ui, p: &mut FindPopup, act: &mut Option<Act>) {
    let c = theme::p();
    let height = (ui.available_height() * 0.38).clamp(120.0, 360.0);
    if let Some(e) = &p.error {
        ui.allocate_ui(vec2(ui.available_width(), height), |ui| {
            ui.add_space(12.0);
            ui.vertical_centered(|ui| ui.colored_label(c.red, e));
        });
        return;
    }
    if p.results.hits.is_empty() {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        if p.query.is_empty() || p.rx.is_some() || p.due.is_some() {
            return;
        }
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(10.0)).layout(Layout::top_down(Align::Center)));
        child.add_space(height * 0.25);
        child.label(RichText::new("Nothing found").size(15.0).color(c.text_muted));
        let used = p.options_used();
        if used.is_empty() {
            child.label(RichText::new("Check search scope or try search options").color(c.text_muted));
        } else {
            child.label(RichText::new(format!("Search options used: {}", used.join(", "))).color(c.text_muted));
            if child.link("Clear all options").clicked() {
                p.clear_options();
            }
        }
        return;
    }
    let width = ui.available_width();
    egui::ScrollArea::vertical().id_salt("find-results").max_height(height).min_scrolled_height(height).auto_shrink(false).show_rows(
        ui,
        ROW,
        p.results.hits.len(),
        |ui, range| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for i in range {
                let hit = &p.results.hits[i].clone();
                let (rect, r) = ui.allocate_exact_size(vec2(width, ROW), Sense::click());
                let row = rect.shrink2(vec2(8.0, 1.0));
                if i == p.selected {
                    ui.painter().rect_filled(row, 6.0, c.selection);
                    if p.scroll_to_selected {
                        r.scroll_to_me(None);
                    }
                } else if r.hovered() {
                    ui.painter().rect_filled(row, 6.0, theme::overlay(10));
                }
                let name = hit.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let where_ = format!("{name} {}", hit.line + 1);
                let right = ui.fonts(|f| f.layout_no_wrap(where_, FontId::proportional(14.0), c.text_muted));
                ui.painter().galley(pos2(row.right() - right.size().x - 10.0, row.center().y - right.size().y / 2.0), right.clone(), c.text_muted);
                let mut job = row_job(hit, 400, &mut p.hl);
                job.wrap.max_width = (row.width() - right.size().x - 40.0).max(40.0);
                let galley = ui.fonts(|f| f.layout_job(job));
                ui.painter().galley(pos2(row.left() + 10.0, row.center().y - galley.size().y / 2.0), galley, c.text);
                if r.clicked() {
                    p.selected = i;
                }
                if r.double_clicked() {
                    *act = Some(Act::Open(hit.clone()));
                }
                let r = r.on_hover_text(hit.path.display().to_string());
                r.context_menu(|ui| {
                    if ui.button("Open").clicked() {
                        *act = Some(Act::Open(hit.clone()));
                        ui.close_menu();
                    }
                    if ui.button("Copy Path").clicked() {
                        ui.ctx().copy_text(hit.path.display().to_string());
                        ui.close_menu();
                    }
                });
            }
        },
    );
    p.scroll_to_selected = false;
}

/// The selected match in context, syntax highlighted, like GoLand's preview editor.
#[allow(clippy::too_many_arguments)]
fn preview(ui: &mut egui::Ui, p: &mut FindPopup, hit: &LineHit, root: &Path, font_size: f32, tabs: &[Tab], height: f32, act: &mut Option<Act>) {
    let c = theme::p();
    let name = hit.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let dir = hit.path.parent().and_then(|d| d.strip_prefix(root).ok()).map(|d| d.display().to_string()).unwrap_or_default();
    ui.horizontal(|ui| {
        ui.add_space(14.0);
        ui.label(RichText::new(&name).size(14.0).color(c.text));
        ui.label(RichText::new(dir).size(14.0).color(c.text_muted));
    });
    // The open tab's text wins, so unsaved edits show.
    let text = match tabs.iter().find(|t| t.path == hit.path) {
        Some(t) => t.text.clone(),
        None => {
            if p.preview.as_ref().is_none_or(|(path, _)| *path != hit.path) {
                p.preview = Some((hit.path.clone(), fs::read_to_string(&hit.path).unwrap_or_default()));
            }
            p.preview.as_ref().map(|(_, t)| t.clone()).unwrap_or_default()
        }
    };
    let lines: Vec<&str> = text.split('\n').collect();
    let font = FontId::monospace(font_size + 1.0);
    let row_h = ui.fonts(|f| f.row_height(&font)) + 3.0;
    let height = (height - 30.0).max(60.0);
    let visible = (height / row_h).ceil() as usize + 1;
    let line = hit.line as usize;
    let start = line.saturating_sub(visible / 2 - 1);
    let end = (start + visible).min(lines.len());
    let snippet = lines[start..end].join("\n");
    let mut job = crate::langs::layout_any(&hit.path, &snippet, font.clone(), &Decor::default(), &mut p.hl);
    for section in &mut job.sections {
        section.format.line_height = Some(row_h);
    }
    let galley = ui.fonts(|f| f.layout_job(job));

    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, c.panel_bg);
    let gutter = 64.0;
    let text_x = rect.left() + gutter + 12.0;
    let top = rect.top() + 4.0;
    let current_y = top + (line - start) as f32 * row_h;
    painter.rect_filled(Rect::from_min_size(pos2(rect.left(), current_y), vec2(rect.width(), row_h)), 0.0, c.caret_row);
    // Match highlight on the current line.
    let line_char = lines[start..line].iter().map(|l| l.chars().count() + 1).sum::<usize>();
    for &(a, b) in &hit.ranges {
        let ca = galley.pos_from_ccursor(CCursor::new(line_char + hit.trim + a));
        let cb = galley.pos_from_ccursor(CCursor::new(line_char + hit.trim + b));
        let r = Rect::from_min_max(pos2(text_x + ca.left(), current_y), pos2(text_x + cb.left(), current_y + row_h));
        painter.rect_filled(r, 2.0, c.search_match_current);
    }
    for (i, n) in (start..end).enumerate() {
        let y = top + i as f32 * row_h + row_h / 2.0;
        let color = if n == line { c.line_number_current } else { c.line_number };
        painter.text(pos2(rect.left() + gutter - 8.0, y), Align2::RIGHT_CENTER, (n + 1).to_string(), FontId::monospace(font_size), color);
    }
    painter.vline(rect.left() + gutter, rect.y_range(), Stroke::new(1.0_f32, theme::overlay(18)));
    painter.galley(pos2(text_x, top), galley, c.editor_text);
    if r.double_clicked() {
        *act = Some(Act::Open(hit.clone()));
    }
    r.on_hover_text("Double-click to open");
}

fn footer_row(ui: &mut egui::Ui, p: &mut FindPopup, act: &mut Option<Act>) {
    let c = theme::p();
    egui::Frame::new().inner_margin(egui::Margin { left: 14, right: 12, top: 6, bottom: 10 }).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.checkbox(&mut p.new_tab, mnemonic("Open results in new tab", Some(22), c.text, 14.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let has = !p.results.hits.is_empty();
                if p.replace {
                    let replace = egui::Button::new(RichText::new("Replace").color(Color32::WHITE)).fill(c.accent).min_size(vec2(96.0, 32.0));
                    if ui.add_enabled(has, replace).on_hover_text("Replace the selected line's matches").clicked() {
                        *act = p.results.hits.get(p.selected).cloned().map(Act::Replace);
                    }
                    if ui.add_enabled(has, egui::Button::new(mnemonic("Replace All", Some(8), c.text, 14.0)).min_size(vec2(110.0, 32.0))).clicked() {
                        p.confirm_all = true;
                    }
                }
                if ui.add_enabled(has, egui::Button::new(RichText::new("Open in Find Window").size(14.0)).min_size(vec2(170.0, 32.0))).clicked() {
                    *act = Some(Act::FindWindow);
                }
                ui.label(RichText::new("⌘↩").color(c.text_muted));
            });
        });
    });
}

fn confirm_replace_all(ctx: &egui::Context, p: &mut FindPopup, act: &mut Option<Act>) {
    let r = &p.results;
    egui::Window::new("Replace All").collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).order(egui::Order::Foreground).show(
        ctx,
        |ui| {
            ui.label(format!(
                "Replace {}{} occurrences of '{}' across {} files with '{}'?",
                r.matches,
                if r.truncated { "+" } else { "" },
                p.query,
                r.files,
                p.replacement
            ));
            ui.add_space(8.0);
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                if ui.add(egui::Button::new(RichText::new("Replace").color(Color32::WHITE)).fill(theme::p().accent)).clicked() {
                    *act = Some(Act::ReplaceAll);
                    p.confirm_all = false;
                }
                if ui.button("Cancel").clicked() {
                    p.confirm_all = false;
                }
            });
        },
    );
}
