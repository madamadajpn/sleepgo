//! Integrated terminal: the user's shell on a PTY, emulated with vt100 and drawn with egui.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::OnceLock;
use std::thread;

use eframe::egui::{self, pos2, vec2, Color32, Event, EventFilter, FontId, Id, Key, Modifiers, Rect, Sense};
use portable_pty::{native_pty_system, CommandBuilder, MasterPty, PtySize};

const FONT_SIZE: f32 = 13.0;
const SCROLLBACK: usize = 5000;
const PADDING: f32 = 6.0;

/// The 16 ANSI colors of GoLand's color schemes (Console Colors › ANSI Colors:
/// CONSOLE_BLACK … CONSOLE_GRAY, CONSOLE_DARKGRAY … CONSOLE_WHITE_OUTPUT) — Darcula,
/// which Islands Dark inherits, and Default for Light.
const ANSI_DARK: [u32; 16] = [
    0x000000, 0xF0524F, 0x5C962C, 0xA68A0D, 0x3993D4, 0xA771BF, 0x00A3A3, 0x808080, 0x595959, 0xFF4050, 0x4FC414, 0xE5BF00, 0x1FB0FF, 0xED7EED, 0x00E5E5,
    0xFFFFFF,
];
const ANSI_LIGHT: [u32; 16] = [
    0x000000, 0xCE0505, 0x067D17, 0xB28C00, 0x063FDB, 0xB309B3, 0x028E8E, 0x929292, 0x656565, 0xFF1616, 0x16B42C, 0xECC32C, 0x2D61F0, 0xE617E6, 0x15C1C1,
    0xC9C9C9,
];

fn ansi(i: u8) -> Color32 {
    let table = if crate::theme::is_light() { &ANSI_LIGHT } else { &ANSI_DARK };
    let v = table[usize::from(i) & 15];
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// GoLand's "Enforce minimum contrast ratio" default (TerminalBundle: 1 = off … 21).
const MIN_CONTRAST: f32 = 4.5;

pub fn terminal_id() -> Id {
    Id::new("sleepgo-terminal")
}

fn find_field_id() -> Id {
    Id::new("sleepgo-terminal-find")
}

/// Whether the terminal or its find field has keyboard focus.
pub fn has_focus(ctx: &egui::Context) -> bool {
    ctx.memory(|m| m.has_focus(terminal_id()) || m.has_focus(find_field_id()))
}

const FIND_BAR_H: f32 = 30.0;
/// How often matches are recomputed while output keeps arriving.
const FIND_REFRESH: f64 = 0.2;

/// GoLand's caret blink period (Editor › Caret blinking, 500 ms).
const BLINK: f64 = 0.5;

static OPTION_AS_META: AtomicBool = AtomicBool::new(false);
static COPY_ON_SELECTION: AtomicBool = AtomicBool::new(false);
static MOUSE_REPORTING: AtomicBool = AtomicBool::new(true);
static HIGHLIGHT_LINKS: AtomicBool = AtomicBool::new(true);

/// Applies Settings › Tools › Terminal to every terminal.
pub fn set_options(s: &crate::settings::Settings) {
    OPTION_AS_META.store(s.terminal_option_as_meta, Ordering::Relaxed);
    COPY_ON_SELECTION.store(s.terminal_copy_on_selection, Ordering::Relaxed);
    MOUSE_REPORTING.store(s.terminal_mouse_reporting, Ordering::Relaxed);
    HIGHLIGHT_LINKS.store(s.terminal_highlight_hyperlinks, Ordering::Relaxed);
}

/// Shortcuts the focused terminal keeps from the IDE, as in GoLand's terminal keymap:
/// ⌘K Clear Buffer, ⌘A Select All, ⌘F Find, ⌘G / ⇧⌘G next/previous occurrence,
/// ⌘T New Tab, ⌘W Close Tab.
pub fn owns_shortcut(s: &egui::KeyboardShortcut) -> bool {
    s.modifiers.command && !s.modifiers.alt && matches!((s.logical_key, s.modifiers.shift), (Key::K | Key::A | Key::F | Key::T | Key::W, false) | (Key::G, _))
}

/// A tab action asked for from the focused terminal.
#[derive(Clone, Copy, PartialEq)]
enum TabAction {
    New,
    Close,
}

/// ⌘F in the terminal: GoLand's search bar over the screen and the history.
#[derive(Default)]
struct Find {
    query: String,
    case_sensitive: bool,
    /// Matches as (line, start column, end column), oldest first.
    matches: Vec<(i64, u16, u16)>,
    current: Option<usize>,
    /// (query, match case, output generation) the matches were computed for, and when.
    key: Option<(String, bool, u64)>,
    computed_at: f64,
    focus: bool,
    /// ⌘G / ⇧⌘G from the terminal: next (1) or previous (-1) occurrence.
    step: i8,
}

pub struct Terminal {
    parser: vt100::Parser,
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    child: Box<dyn portable_pty::Child + Send + Sync>,
    rx: Receiver<Vec<u8>>,
    size: (u16, u16),
    exited: bool,
    /// Mouse selection (anchor, head) as (line, column); a line is the screen row
    /// minus the scrollback offset, so the selection stays put while scrolling.
    selection: Option<((i64, u16), (i64, u16))>,
    /// Pixel part of the scroll position (0..row height) for smooth scrolling.
    scroll_px: f32,
    /// Wheel movement not yet sent as arrow keys / mouse reports (full-screen programs).
    wheel_px: f32,
    /// When output or input last happened: the cursor stays solid right after.
    last_activity: f64,
    /// Bumped whenever the screen or history changes (find results go stale).
    generation: u64,
    find: Option<Find>,
    tab_action: Option<TabAction>,
    /// URL under the pointer when the context menu opened.
    menu_link: Option<String>,
}

impl Terminal {
    /// Starts the user's login shell in `cwd`.
    pub fn start(cwd: &Path, ctx: &egui::Context) -> Result<Self, String> {
        let err = |e: &dyn std::fmt::Display| e.to_string();
        let size = PtySize { rows: 24, cols: 80, pixel_width: 0, pixel_height: 0 };
        let pair = native_pty_system().openpty(size).map_err(|e| err(&e))?;
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".to_owned());
        let mut cmd = CommandBuilder::new(&shell);
        cmd.arg("-l");
        cmd.cwd(cwd);
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        let child = pair.slave.spawn_command(cmd).map_err(|e| err(&e))?;
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader().map_err(|e| err(&e))?;
        let writer = pair.master.take_writer().map_err(|e| err(&e))?;

        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let mut buf = [0u8; 16 * 1024];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if tx.send(buf[..n].to_vec()).is_err() {
                            break;
                        }
                        ctx.request_repaint();
                    }
                }
            }
            ctx.request_repaint();
        });

        Ok(Self {
            parser: vt100::Parser::new(size.rows, size.cols, SCROLLBACK),
            master: pair.master,
            writer,
            child,
            rx,
            size: (size.rows, size.cols),
            exited: false,
            selection: None,
            scroll_px: 0.0,
            wheel_px: 0.0,
            last_activity: 0.0,
            generation: 0,
            find: None,
            tab_action: None,
            menu_link: None,
        })
    }

    fn poll(&mut self, now: f64) {
        while let Ok(bytes) = self.rx.try_recv() {
            self.parser.process(&bytes);
            self.last_activity = now;
            self.generation += 1;
        }
        if !self.exited && matches!(self.child.try_wait(), Ok(Some(_))) {
            self.exited = true;
        }
    }

    fn resize(&mut self, rows: u16, cols: u16) {
        if (rows, cols) != self.size {
            self.size = (rows, cols);
            self.parser.screen_mut().set_size(rows, cols);
            self.generation += 1;
            let _ = self.master.resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 });
        }
    }

    pub fn send(&mut self, bytes: &[u8]) {
        let _ = self.writer.write_all(bytes);
        let _ = self.writer.flush();
        self.parser.screen_mut().set_scrollback(0);
        self.scroll_px = 0.0;
        self.selection = None;
    }

    /// Lines of history above the screen.
    fn history_len(&mut self) -> usize {
        let screen = self.parser.screen_mut();
        let saved = screen.scrollback();
        screen.set_scrollback(usize::MAX);
        let len = screen.scrollback();
        screen.set_scrollback(saved);
        len
    }

    /// Scrolls the history by `dy` pixels (positive = back in time), keeping the pixel remainder.
    fn scroll_by(&mut self, dy: f32, row_h: f32) {
        let max = self.history_len() as f32 * row_h;
        let screen = self.parser.screen_mut();
        let total = (screen.scrollback() as f32 * row_h + self.scroll_px + dy).clamp(0.0, max);
        let lines = (total / row_h).floor();
        screen.set_scrollback(lines as usize);
        self.scroll_px = total - lines * row_h;
    }

    /// ⌘K: GoLand's Clear Buffer — history and screen; the shell redraws its prompt.
    fn clear_buffer(&mut self) {
        let (rows, cols) = self.size;
        self.parser = vt100::Parser::new(rows, cols, SCROLLBACK);
        self.selection = None;
        self.generation += 1;
        self.send(b"\x0c");
    }

    /// The selection ordered start..end, or None when empty.
    fn selection_range(&self) -> Option<((i64, u16), (i64, u16))> {
        let (a, b) = self.selection?;
        let (start, end) = if a <= b { (a, b) } else { (b, a) };
        (start != end).then_some((start, end))
    }

    /// The selected text, including lines scrolled out of view.
    fn selected_text(&mut self) -> Option<String> {
        let ((l0, c0), (l1, c1)) = self.selection_range()?;
        let screen = self.parser.screen_mut();
        let saved = screen.scrollback();
        let cols = self.size.1;
        let mut out = String::new();
        for line in l0..=l1 {
            // Scroll just enough for `line` to be on screen, then read that row.
            let offset = (-line).max(0) as usize;
            screen.set_scrollback(offset);
            let row = (line + screen.scrollback() as i64).clamp(0, i64::from(self.size.0) - 1) as u16;
            let from = if line == l0 { c0 } else { 0 };
            let to = if line == l1 { c1 } else { cols };
            out.push_str(screen.contents_between(row, from, row, to).trim_end());
            if line != l1 && !screen.row_wrapped(row) {
                out.push('\n');
            }
        }
        screen.set_scrollback(saved);
        Some(out)
    }

    /// Selects the word (run of non-blank characters) or, with `line`, the whole row.
    fn select_at(&mut self, row: u16, col: u16, line: bool) {
        let screen = self.parser.screen();
        let cols = self.size.1;
        let blank = |c: u16| screen.cell(row, c).is_none_or(|cell| cell.contents().trim().is_empty());
        let (mut a, mut b) = (col, col + 1);
        if line {
            a = 0;
            b = (0..cols).rev().find(|&c| !blank(c)).map_or(0, |c| c + 1);
        } else if !blank(col) {
            while a > 0 && !blank(a - 1) {
                a -= 1;
            }
            while b < cols && !blank(b) {
                b += 1;
            }
        }
        let l = i64::from(row) - screen.scrollback() as i64;
        self.selection = Some(((l, a), (l, b)));
    }

    /// Selects the whole scrollback and screen.
    fn select_all(&mut self) {
        let screen = self.parser.screen_mut();
        let saved = screen.scrollback();
        screen.set_scrollback(usize::MAX);
        let history = screen.scrollback() as i64;
        screen.set_scrollback(saved);
        self.selection = Some(((-history, 0), (i64::from(self.size.0) - 1, self.size.1)));
    }

    /// Every occurrence of `query` in the history and on the screen (within one row).
    fn find_matches(&mut self, query: &str, case_sensitive: bool) -> Vec<(i64, u16, u16)> {
        let fold = |c: char| if case_sensitive { c } else { c.to_lowercase().next().unwrap_or(c) };
        let needle: Vec<char> = query.chars().map(fold).collect();
        if needle.is_empty() {
            return Vec::new();
        }
        let history = self.history_len() as i64;
        let (rows, cols) = self.size;
        let screen = self.parser.screen_mut();
        let saved = screen.scrollback();
        let mut out = Vec::new();
        for line in -history..i64::from(rows) {
            screen.set_scrollback((-line).max(0) as usize);
            let row = (line + screen.scrollback() as i64).clamp(0, i64::from(rows) - 1) as u16;
            // (character, first column, columns) for every character of the row.
            let mut chars: Vec<(char, u16, u16)> = Vec::new();
            for col in 0..cols {
                let Some(cell) = screen.cell(row, col) else { continue };
                if cell.is_wide_continuation() {
                    continue;
                }
                let width = if cell.is_wide() { 2 } else { 1 };
                match cell.contents() {
                    "" => chars.push((' ', col, width)),
                    s => chars.extend(s.chars().map(|c| (fold(c), col, width))),
                }
            }
            let n = needle.len();
            let mut i = 0;
            while i + n <= chars.len() {
                if chars[i..i + n].iter().map(|c| c.0).eq(needle.iter().copied()) {
                    let last = chars[i + n - 1];
                    out.push((line, chars[i].1, last.1 + last.2));
                    i += n;
                } else {
                    i += 1;
                }
            }
        }
        screen.set_scrollback(saved);
        out
    }

    /// Scrolls so `line` is on the screen (centered when it was outside).
    fn reveal(&mut self, line: i64) {
        let rows = i64::from(self.size.0);
        let sb = self.parser.screen().scrollback() as i64;
        if !(0..rows).contains(&(line + sb)) {
            self.parser.screen_mut().set_scrollback((rows / 2 - line).max(0) as usize);
            self.scroll_px = 0.0;
        }
    }

    /// Opens the find bar (with the selected text, like GoLand) and focuses its field.
    fn open_find(&mut self) {
        let selected = self.selected_text().filter(|t| !t.contains('\n'));
        let find = self.find.get_or_insert_with(Find::default);
        if let Some(text) = selected {
            find.query = text;
        }
        find.focus = true;
    }

    /// The find bar: field, Match Case, N/M, ↑ ↓, close. Enter / ⇧Enter (and ⌘G / ⇧⌘G)
    /// go to the next / previous occurrence, Esc closes it.
    fn find_bar_ui(&mut self, ui: &mut egui::Ui, bar: Rect, now: f64) {
        let Some(mut find) = self.find.take() else { return };
        let key = (find.query.clone(), find.case_sensitive, self.generation);
        let stale = find.key.as_ref().is_none_or(|k| k.0 != key.0 || k.1 != key.1);
        if stale || (find.key.as_ref() != Some(&key) && now - find.computed_at >= FIND_REFRESH) {
            find.matches = self.find_matches(&find.query, find.case_sensitive);
            // A new query starts at the newest occurrence (the output's end, where the prompt is).
            if stale || find.current.is_none_or(|c| c >= find.matches.len()) {
                find.current = find.matches.len().checked_sub(1);
                if let Some(&(line, ..)) = find.current.map(|c| &find.matches[c]) {
                    self.reveal(line);
                }
            }
            find.key = Some(key);
            find.computed_at = now;
        } else if find.key.as_ref() != Some(&key) {
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(FIND_REFRESH));
        }
        let c = crate::theme::p();
        let (mut step, mut close) = (std::mem::take(&mut find.step), false);
        ui.painter().rect_filled(bar, 0.0, c.main_bg);
        ui.painter().hline(bar.x_range(), bar.bottom() - 0.5, (1.0, c.control_border));
        ui.scope_builder(egui::UiBuilder::new().max_rect(bar.shrink2(vec2(8.0, 3.0))), |ui| {
            ui.horizontal_centered(|ui| {
                let id = find_field_id();
                // Taken before the field sees them, so it keeps the focus (an Enter would end editing).
                if ui.memory(|m| m.has_focus(id)) {
                    ui.input_mut(|i| {
                        if i.consume_key(Modifiers::SHIFT, Key::Enter) || i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::G) {
                            step = -1;
                        }
                        if i.consume_key(Modifiers::NONE, Key::Enter) || i.consume_key(Modifiers::COMMAND, Key::G) {
                            step = 1;
                        }
                        close |= i.consume_key(Modifiers::NONE, Key::Escape);
                    });
                }
                // Esc must not just drop the focus (egui's default): it closes the bar.
                let filter = EventFilter { escape: true, horizontal_arrows: true, vertical_arrows: true, tab: false };
                let field = ui.add(egui::TextEdit::singleline(&mut find.query).id(id).hint_text("Find").desired_width(240.0));
                if field.has_focus() {
                    ui.memory_mut(|m| m.set_focus_lock_filter(id, filter));
                }
                if std::mem::take(&mut find.focus) {
                    field.request_focus();
                }
                if ui.selectable_label(find.case_sensitive, egui::RichText::new("Cc").monospace()).on_hover_text("Match Case").clicked() {
                    find.case_sensitive = !find.case_sensitive;
                }
                let count = match find.current {
                    _ if find.query.is_empty() => egui::RichText::new(""),
                    Some(i) => egui::RichText::new(format!("{}/{}", i + 1, find.matches.len())).color(c.text_muted),
                    None => egui::RichText::new("0 results").color(c.red),
                };
                ui.label(count);
                if ui.small_button("↑").on_hover_text("Previous Occurrence  ⇧↩").clicked() {
                    step = -1;
                }
                if ui.small_button("↓").on_hover_text("Next Occurrence  ↩").clicked() {
                    step = 1;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    close |= crate::icons::close_button(ui, "Close  Esc").clicked();
                });
            });
        });
        let total = find.matches.len();
        if step != 0 && total > 0 {
            let i = find.current.map_or(0, |i| if step > 0 { (i + 1) % total } else { (i + total - 1) % total });
            find.current = Some(i);
            let (line, a, b) = find.matches[i];
            self.reveal(line);
            // The current occurrence is selected, so ⌘C copies it.
            self.selection = Some(((line, a), (line, b)));
        }
        if close {
            ui.memory_mut(|m| m.request_focus(terminal_id()));
        } else {
            self.find = Some(find);
        }
    }

    fn copy_selection(&mut self, ctx: &egui::Context) -> bool {
        match self.selected_text() {
            Some(text) => {
                ctx.copy_text(text);
                true
            }
            None => false,
        }
    }

    /// Draws the terminal and, while it has focus, forwards keyboard input to the shell.
    fn ui(&mut self, ui: &mut egui::Ui) {
        let now = ui.input(|i| i.time);
        self.poll(now);
        let font = FontId::monospace(FONT_SIZE);
        // The cell grid sits on whole pixels (as in Ghostty): cell size and origin are
        // rounded to the display's pixels and the glyph advance is stretched to the cell.
        let ppp = ui.ctx().pixels_per_point();
        let snap = |v: f32| (v * ppp).round() / ppp;
        let (advance, font_h) = ui.fonts(|f| (f.layout_no_wrap("M".repeat(64), font.clone(), Color32::WHITE).size().x / 64.0, f.row_height(&font)));
        let cell_w = snap(advance).max(1.0 / ppp);
        let row_h = snap(font_h).max(1.0 / ppp);
        let spacing = cell_w - advance;
        let mut rect = ui.available_rect_before_wrap();
        rect.set_height(rect.height().max(200.0));
        ui.allocate_rect(rect, Sense::hover());
        if self.find.is_some() {
            let bar = Rect::from_min_size(rect.min, vec2(rect.width(), FIND_BAR_H));
            rect.min.y += FIND_BAR_H;
            self.find_bar_ui(ui, bar, now);
        }
        let response = ui.interact(rect, terminal_id(), Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::Text);
        let cols = ((rect.width() - 2.0 * PADDING) / cell_w).floor().max(10.0) as u16;
        let rows = ((rect.height() - 2.0 * PADDING) / row_h).floor().max(2.0) as u16;
        self.resize(rows, cols);
        let origin = pos2(snap(rect.min.x + PADDING), snap(rect.min.y + PADDING));

        // Wheel / trackpad: pixel-smooth through the history, like GoLand's editor-based
        // terminal; full-screen programs (less, vim, git log) get mouse reports or arrows.
        if response.hovered() {
            let dy = ui.input(|i| i.smooth_scroll_delta.y);
            if dy != 0.0 {
                let screen = self.parser.screen();
                if screen.alternate_screen() || screen.mouse_protocol_mode() != vt100::MouseProtocolMode::None {
                    self.wheel(dy, row_h, response.hover_pos(), origin, cell_w);
                } else {
                    self.scroll_by(dy, row_h);
                }
            }
        }
        let frac = self.scroll_px;
        // Screen cell under a point (clamped), with the column rounded to the nearer edge.
        let cell_at = |p: egui::Pos2| {
            let row = ((p.y - origin.y - frac) / row_h).floor().clamp(0.0, f32::from(rows - 1)) as u16;
            let col = ((p.x - origin.x) / cell_w).round().clamp(0.0, f32::from(cols)) as u16;
            (row, col)
        };
        let scrollback = self.parser.screen().scrollback() as i64;
        // URLs on the screen: highlighted, opened in the browser on click (GoLand's URL filter).
        let links = screen_links(self.parser.screen(), rows, cols);
        let link_at = |p: egui::Pos2| {
            let row = ((p.y - origin.y - frac) / row_h).floor();
            let col = ((p.x - origin.x) / cell_w).floor();
            if row < 0.0 || col < 0.0 {
                return None;
            }
            links.iter().position(|l| l.contains(row as u16, col as u16))
        };
        let hovered_link = response.hover_pos().filter(|_| !response.dragged()).and_then(link_at);
        if hovered_link.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if response.drag_started_by(egui::PointerButton::Primary) {
            // Anchor where the button went down: egui reports a drag only after the
            // pointer has moved a few pixels, which would skip the first character.
            if let Some(p) = ui.input(|i| i.pointer.press_origin()).or_else(|| response.interact_pointer_pos()) {
                let (row, col) = cell_at(p);
                let at = (i64::from(row) - scrollback, col);
                self.selection = Some((at, at));
            }
            response.request_focus();
        } else if response.dragged_by(egui::PointerButton::Primary) {
            if let (Some(p), Some((anchor, _))) = (response.interact_pointer_pos(), self.selection) {
                // Dragging past the top/bottom edge scrolls the history, faster further out.
                if p.y < rect.top() {
                    self.scroll_by((rect.top() - p.y).min(4.0 * row_h), row_h);
                } else if p.y > rect.bottom() {
                    self.scroll_by(-(p.y - rect.bottom()).min(4.0 * row_h), row_h);
                }
                let sb = self.parser.screen().scrollback() as i64;
                let (row, col) = cell_at(p);
                self.selection = Some((anchor, (i64::from(row) - sb, col)));
            }
        }
        if response.drag_stopped() && COPY_ON_SELECTION.load(Ordering::Relaxed) {
            self.copy_selection(ui.ctx());
        }
        if response.triple_clicked() || response.double_clicked() {
            if let Some(p) = response.interact_pointer_pos() {
                let (row, col) = cell_at(p);
                self.select_at(row, col.min(cols - 1), response.triple_clicked());
                if COPY_ON_SELECTION.load(Ordering::Relaxed) {
                    self.copy_selection(ui.ctx());
                }
            }
        } else if response.clicked() {
            self.selection = None;
            response.request_focus();
            if let Some(i) = response.interact_pointer_pos().and_then(link_at) {
                open_url(&links[i].url);
            }
        }
        if response.middle_clicked() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            response.request_focus();
        }
        if response.secondary_clicked() {
            self.menu_link = response.interact_pointer_pos().and_then(link_at).map(|i| links[i].url.clone());
        }
        response.context_menu(|ui| {
            if let Some(url) = self.menu_link.clone() {
                if ui.button("Open Link in Browser").clicked() {
                    open_url(&url);
                    ui.close_menu();
                }
                if ui.button("Copy Link Address").clicked() {
                    ui.ctx().copy_text(url);
                    ui.close_menu();
                }
                ui.separator();
            }
            if ui.add_enabled(self.selection_range().is_some(), egui::Button::new("Copy").shortcut_text("⌘C")).clicked() {
                self.copy_selection(ui.ctx());
                ui.close_menu();
            }
            if ui.add(egui::Button::new("Paste").shortcut_text("⌘V")).clicked() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                ui.memory_mut(|m| m.request_focus(terminal_id()));
                ui.close_menu();
            }
            if ui.add(egui::Button::new("Select All").shortcut_text("⌘A")).clicked() {
                self.select_all();
                ui.close_menu();
            }
            ui.separator();
            if ui.add(egui::Button::new("Clear Buffer").shortcut_text("⌘K")).clicked() {
                self.clear_buffer();
                ui.close_menu();
            }
        });
        let focused = response.has_focus();
        if focused {
            let filter = EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true };
            ui.memory_mut(|m| m.set_focus_lock_filter(terminal_id(), filter));
            if self.handle_input(ui) {
                self.last_activity = now;
            }
        }

        let painter = ui.painter_at(rect);
        let term_bg = crate::theme::p().panel_bg;
        painter.rect_filled(rect, 0.0, term_bg);
        let sb = self.parser.screen().scrollback();
        // With a pixel offset, the line above the screen peeks in at the top.
        let above = if frac > 0.0 {
            let screen = self.parser.screen_mut();
            screen.set_scrollback(sb + 1);
            let runs = (screen.scrollback() == sb + 1).then(|| row_runs(screen, 0, cols));
            screen.set_scrollback(sb);
            runs
        } else {
            None
        };
        let screen = self.parser.screen();
        let row_y = |row: i32| origin.y + row as f32 * row_h + snap(frac);
        let rows_drawn: Vec<(i32, Vec<Run>)> =
            above.into_iter().map(|r| (-1, r)).chain((0..rows).map(|row| (i32::from(row), row_runs(screen, row, cols)))).collect();
        let cell_rect =
            |row: i32, col: u16, cells: u16| Rect::from_min_size(pos2(origin.x + f32::from(col) * cell_w, row_y(row)), vec2(f32::from(cells) * cell_w, row_h));
        // 1. Cell backgrounds.
        for (row, runs) in &rows_drawn {
            for run in runs.iter().filter(|r| r.bg != Color32::TRANSPARENT) {
                painter.rect_filled(cell_rect(*row, run.col, run.cells), 0.0, run.bg);
            }
        }
        // 2. Selection and search matches, over the backgrounds and under the text.
        if let Some(((l0, c0), (l1, c1))) = self.selection_range() {
            let fill = crate::theme::p().selection;
            for row in -1..i32::from(rows) {
                let line = i64::from(row) - sb as i64;
                if line < l0 || line > l1 {
                    continue;
                }
                let from = if line == l0 { c0 } else { 0 };
                let to = if line == l1 { c1 } else { cols };
                painter.rect_filled(cell_rect(row, from, to.saturating_sub(from)), 0.0, fill);
            }
        }
        if let Some(find) = &self.find {
            let sb = sb as i64;
            for (i, &(line, a, b)) in find.matches.iter().enumerate() {
                let row = line + sb;
                if !(-1..i64::from(rows)).contains(&row) {
                    continue;
                }
                let color = if find.current == Some(i) { crate::theme::p().search_match_current } else { crate::theme::p().search_match };
                painter.rect_filled(cell_rect(row as i32, a, b - a), 0.0, color);
            }
        }
        // 3. Text. Every run starts at its own cell, so glyphs from fallback fonts (icons)
        // can't shift the rest of the row away from the cursor.
        let draw_text = |run: &Run, row: i32, fg: Color32| {
            let r = cell_rect(row, run.col, run.cells);
            let mut chars = run.text.chars();
            if let (Some(ch), None) = (chars.next(), chars.next()) {
                if crate::termglyphs::draw(&painter, ch, r, fg, ppp) {
                    return;
                }
            }
            if run.text.trim().is_empty() {
                return;
            }
            let mut job = egui::text::LayoutJob::single_section(
                run.text.clone(),
                egui::TextFormat {
                    font_id: font.clone(),
                    color: fg,
                    // Glyph advances snapped to whole pixels, like Ghostty's cell grid.
                    extra_letter_spacing: if run.text.is_ascii() { spacing } else { 0.0 },
                    italics: run.italic,
                    underline: if run.underline { egui::Stroke::new(1.0 / ppp, fg) } else { egui::Stroke::NONE },
                    ..Default::default()
                },
            );
            job.wrap.max_width = f32::INFINITY;
            let galley = ui.fonts(|f| f.layout_job(job));
            painter.galley(r.min, galley.clone(), fg);
            if run.bold {
                // Synthetic bold (the terminal font has no bold face), as Java renders it.
                painter.galley(r.min + vec2(1.0 / ppp, 0.0), galley, fg);
            }
        };
        let highlight = HIGHLIGHT_LINKS.load(Ordering::Relaxed);
        let link_color = crate::theme::p().link;
        for (row, runs) in &rows_drawn {
            // Link cells on this row: every link, or only the hovered one when highlighting is off.
            let segs: Vec<(u16, u16)> = links
                .iter()
                .enumerate()
                .filter(|&(i, _)| highlight || hovered_link == Some(i))
                .flat_map(|(_, l)| l.cells.iter().filter(|c| i32::from(c.0) == *row).map(|c| (c.1, c.2)))
                .collect();
            for run in runs {
                let bg = if run.bg == Color32::TRANSPARENT { term_bg } else { run.bg };
                let graphic = run.text.chars().next().is_some_and(crate::termglyphs::is_sprite);
                let fg = if graphic { run.fg } else { crate::termglyphs::ensure_contrast(run.fg, bg, MIN_CONTRAST) };
                let overlaps = segs.iter().any(|&(a, b)| a < run.col + run.cells && run.col < b);
                if !overlaps {
                    draw_text(run, *row, fg);
                    continue;
                }
                for (piece, in_link) in split_at_links(run, &segs) {
                    if in_link {
                        let piece = Run { underline: true, ..piece };
                        draw_text(&piece, *row, crate::termglyphs::ensure_contrast(link_color, bg, MIN_CONTRAST));
                    } else {
                        draw_text(&piece, *row, fg);
                    }
                }
            }
        }
        if !screen.hide_cursor() && sb == 0 && !self.exited {
            let (r, c) = screen.cursor_position();
            let cell = cell_rect(i32::from(r), c, 1);
            let cursor = crate::theme::p().editor_text;
            if focused {
                // Blinks like GoLand's caret, solid while typing or while output arrives.
                let since = now - self.last_activity;
                let on = since < BLINK || ((since / BLINK) as u64).is_multiple_of(2);
                if on {
                    // Block cursor with the character drawn over it in the background
                    // color (Ghostty's cursor-text, GoLand's block caret).
                    painter.rect_filled(cell, 0.0, cursor);
                    if let Some(run) = row_runs(screen, r, cols).into_iter().find(|run| run.col == c) {
                        let under = if run.bg == Color32::TRANSPARENT { term_bg } else { run.bg };
                        let first = run.text.chars().next().map(String::from).unwrap_or_default();
                        draw_text(&Run { cells: 1, text: first, ..run }, i32::from(r), under);
                    }
                }
                ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(BLINK - since.rem_euclid(BLINK) + 0.01));
            } else {
                painter.rect_stroke(cell, 0.0, (1.0, cursor.gamma_multiply(0.7)), egui::StrokeKind::Inside);
            }
        }
    }

    /// Wheel in a full-screen program: mouse wheel reports when it asked for the mouse
    /// (and Mouse reporting is on), otherwise arrow keys (xterm's alternate scroll).
    fn wheel(&mut self, dy: f32, row_h: f32, pos: Option<egui::Pos2>, origin: egui::Pos2, cell_w: f32) {
        self.wheel_px += dy;
        let steps = (self.wheel_px / row_h).trunc();
        if steps == 0.0 {
            return;
        }
        self.wheel_px -= steps * row_h;
        let screen = self.parser.screen();
        let up = steps > 0.0;
        let mouse = MOUSE_REPORTING.load(Ordering::Relaxed) && screen.mouse_protocol_mode() != vt100::MouseProtocolMode::None;
        let (col, row) = pos.map_or((1, 1), |p| (((p.x - origin.x) / cell_w).max(0.0) as u32 + 1, ((p.y - origin.y) / row_h).max(0.0) as u32 + 1));
        let one: Vec<u8> = if mouse {
            let button = if up { 64 } else { 65 };
            match screen.mouse_protocol_encoding() {
                vt100::MouseProtocolEncoding::Sgr => format!("\x1b[<{button};{col};{row}M").into_bytes(),
                _ => vec![0x1b, b'[', b'M', 32 + button as u8, (32 + col.min(223)) as u8, (32 + row.min(223)) as u8],
            }
        } else if screen.application_cursor() {
            (if up { "\x1bOA" } else { "\x1bOB" }).as_bytes().to_vec()
        } else {
            (if up { "\x1b[A" } else { "\x1b[B" }).as_bytes().to_vec()
        };
        let bytes = one.repeat(steps.abs() as usize);
        let _ = self.writer.write_all(&bytes);
        let _ = self.writer.flush();
    }

    /// Forwards keys to the shell; returns true when something was typed or pasted.
    fn handle_input(&mut self, ui: &egui::Ui) -> bool {
        let (app_cursor, bracketed) = {
            let s = self.parser.screen();
            (s.application_cursor(), s.bracketed_paste())
        };
        let meta = OPTION_AS_META.load(Ordering::Relaxed);
        let events = ui.input(|i| i.events.clone());
        let mut typed = false;
        // With Option as Meta, ⌥-letters are sent as ESC+letter, so the composed
        // character (⌥B → "∫") that follows must not be typed too.
        let mut skip_text = false;
        for event in events {
            match event {
                // ⌘C copies the selection (⌃C still interrupts the shell).
                Event::Copy | Event::Cut => {
                    self.copy_selection(ui.ctx());
                }
                Event::Text(text) => {
                    if !std::mem::take(&mut skip_text) {
                        self.send(text.as_bytes());
                        typed = true;
                    }
                }
                Event::Paste(text) => {
                    if bracketed {
                        self.send(format!("\x1b[200~{text}\x1b[201~").as_bytes());
                    } else {
                        self.send(text.as_bytes());
                    }
                    typed = true;
                }
                Event::Key { key, pressed: true, modifiers, .. } => {
                    if modifiers.command && !modifiers.shift && !modifiers.alt {
                        match key {
                            Key::K => {
                                self.clear_buffer();
                                continue;
                            }
                            Key::A => {
                                self.select_all();
                                continue;
                            }
                            Key::F => {
                                self.open_find();
                                continue;
                            }
                            Key::T => {
                                self.tab_action = Some(TabAction::New);
                                continue;
                            }
                            Key::W => {
                                self.tab_action = Some(TabAction::Close);
                                continue;
                            }
                            _ => {}
                        }
                    }
                    if modifiers.command && !modifiers.alt && key == Key::G {
                        if self.find.is_none() {
                            self.open_find();
                        }
                        if let Some(find) = &mut self.find {
                            find.step = if modifiers.shift { -1 } else { 1 };
                        }
                        continue;
                    }
                    // Esc closes the search first (GoLand's CloseSearch), then goes to the shell.
                    if key == Key::Escape && modifiers.is_none() && self.find.take().is_some() {
                        continue;
                    }
                    if meta && modifiers.alt && !modifiers.command && !modifiers.ctrl {
                        if let Some(c) = meta_char(key, modifiers.shift) {
                            self.send(&[0x1b, c]);
                            skip_text = true;
                            typed = true;
                            continue;
                        }
                    }
                    if let Some(bytes) = key_bytes(key, modifiers, app_cursor) {
                        self.send(&bytes);
                        typed = true;
                    }
                }
                _ => {}
            }
        }
        typed
    }
}

struct Session {
    name: String,
    term: Terminal,
}

/// The Terminal tool window's sessions as tabs — "Local", "Local (2)", … — like GoLand's:
/// ⌘T New Tab, ⌘W Close Tab, double-click to rename, and a session closes when its shell ends.
pub struct Sessions {
    cwd: PathBuf,
    tabs: Vec<Session>,
    active: usize,
    renaming: Option<(usize, String)>,
    error: Option<String>,
}

impl Sessions {
    pub fn new(cwd: &Path) -> Self {
        Self { cwd: cwd.to_path_buf(), tabs: Vec::new(), active: 0, renaming: None, error: None }
    }

    /// GoLand's next free tab name: "Local", then "Local (2)", "Local (3)", …
    fn next_name(&self) -> String {
        (1..)
            .map(|n| if n == 1 { "Local".to_owned() } else { format!("Local ({n})") })
            .find(|name| self.tabs.iter().all(|s| s.name != *name))
            .unwrap_or_default()
    }

    /// Opens a new session after the current one and selects it.
    fn new_tab(&mut self, ctx: &egui::Context) -> bool {
        match Terminal::start(&self.cwd, ctx) {
            Ok(term) => {
                let at = if self.tabs.is_empty() { 0 } else { self.active + 1 };
                let name = self.next_name();
                self.tabs.insert(at, Session { name, term });
                self.active = at;
                self.error = None;
                ctx.memory_mut(|m| m.request_focus(terminal_id()));
                true
            }
            Err(e) => {
                self.error = Some(e);
                false
            }
        }
    }

    fn close_tab(&mut self, i: usize) {
        self.tabs.remove(i);
        if self.active > i || self.active >= self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
        self.renaming = None;
    }

    /// Types into the selected session (starting one if needed), e.g. a Markdown ▶ command.
    pub fn send(&mut self, bytes: &[u8], ctx: &egui::Context) -> Result<(), String> {
        if self.tabs.is_empty() && !self.new_tab(ctx) {
            return Err(self.error.clone().unwrap_or_default());
        }
        self.tabs[self.active].term.send(bytes);
        Ok(())
    }

    /// Draws the tabs and the selected session. Returns false once the last session has
    /// ended, so the tool window hides like GoLand's.
    pub fn ui(&mut self, ui: &mut egui::Ui) -> bool {
        if self.tabs.is_empty() && !self.new_tab(ui.ctx()) {
            ui.colored_label(crate::theme::p().red, format!("Cannot start a shell: {}", self.error.as_deref().unwrap_or_default()));
            return true;
        }
        // Sessions in the background keep reading their output and may end too.
        let now = ui.input(|i| i.time);
        for s in &mut self.tabs {
            s.term.poll(now);
        }
        if let Some(i) = self.tabs.iter().position(|s| s.term.exited) {
            self.close_tab(i);
            if self.tabs.is_empty() {
                return false;
            }
        }
        self.tab_strip(ui);
        if self.tabs.is_empty() {
            return false;
        }
        let term = &mut self.tabs[self.active].term;
        term.ui(ui);
        match term.tab_action.take() {
            Some(TabAction::New) => {
                self.new_tab(ui.ctx());
            }
            Some(TabAction::Close) => {
                self.close_tab(self.active);
                if self.tabs.is_empty() {
                    return false;
                }
                ui.memory_mut(|m| m.request_focus(terminal_id()));
            }
            None => {}
        }
        true
    }

    fn tab_strip(&mut self, ui: &mut egui::Ui) {
        let c = crate::theme::p();
        let (mut select, mut close, mut new, mut rename) = (None, None, false, None);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (i, s) in self.tabs.iter().enumerate() {
                if let Some((at, name)) = &mut self.renaming {
                    if *at == i {
                        let r = ui.add(egui::TextEdit::singleline(name).desired_width(120.0));
                        r.request_focus();
                        if r.lost_focus() {
                            rename = Some(ui.input(|i| !i.key_pressed(Key::Escape)));
                        }
                        continue;
                    }
                }
                let selected = i == self.active;
                let text = egui::RichText::new(&s.name).color(if selected { c.text } else { c.text_muted });
                let r = ui.selectable_label(selected, text);
                if r.clicked() {
                    select = Some(i);
                }
                if r.double_clicked() {
                    self.renaming = Some((i, s.name.clone()));
                }
                r.context_menu(|ui| {
                    if ui.button("Rename Session").clicked() {
                        self.renaming = Some((i, s.name.clone()));
                        ui.close_menu();
                    }
                    if ui.add(egui::Button::new("Close Tab").shortcut_text("⌘W")).clicked() {
                        close = Some(i);
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.add(egui::Button::new("New Tab").shortcut_text("⌘T")).clicked() {
                        new = true;
                        ui.close_menu();
                    }
                });
                if crate::icons::close_button(ui, "Close Tab  ⌘W").clicked() {
                    close = Some(i);
                }
                ui.add_space(6.0);
            }
            let (rect, r) = ui.allocate_exact_size(vec2(22.0, 20.0), Sense::click());
            if r.hovered() {
                ui.painter().rect_filled(rect, 4.0, crate::theme::overlay(20));
            }
            crate::icons::paint(ui.painter(), Rect::from_center_size(rect.center(), vec2(16.0, 16.0)), crate::icons::Icon::Add, c.text_muted);
            new |= r.on_hover_text("New Tab  ⌘T").clicked();
        });
        if let Some(commit) = rename {
            if let Some((i, name)) = self.renaming.take() {
                if commit && !name.trim().is_empty() {
                    self.tabs[i].name = name.trim().to_owned();
                }
            }
            ui.memory_mut(|m| m.request_focus(terminal_id()));
        }
        if let Some(i) = select {
            self.active = i;
            ui.memory_mut(|m| m.request_focus(terminal_id()));
        }
        if let Some(i) = close {
            self.close_tab(i);
        }
        if new {
            self.new_tab(ui.ctx());
        }
    }
}

/// The plain character of a key for Option-as-Meta (⌥B → ESC b).
fn meta_char(key: Key, shift: bool) -> Option<u8> {
    let name = key.name();
    let c = match key {
        Key::Backspace => return Some(0x7f),
        Key::Period => b'.',
        Key::Comma => b',',
        Key::Minus => b'-',
        Key::Slash => b'/',
        _ if name.len() == 1 && name.as_bytes()[0].is_ascii_alphanumeric() => name.as_bytes()[0],
        _ => return None,
    };
    Some(if shift { c.to_ascii_uppercase() } else { c.to_ascii_lowercase() })
}

impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

fn key_bytes(key: Key, m: Modifiers, app_cursor: bool) -> Option<Vec<u8>> {
    if m.mac_cmd || (m.command && !m.ctrl) {
        // ⌘⌫ clears the line and ⌘←/⌘→ go to its start/end, like the macOS terminals;
        // other ⌘ shortcuts belong to the app.
        return match key {
            Key::Backspace => Some(vec![0x15]),
            Key::ArrowLeft => Some(vec![0x01]),
            Key::ArrowRight => Some(vec![0x05]),
            _ => None,
        };
    }
    if m.ctrl {
        let name = key.name();
        if name.len() == 1 && name.as_bytes()[0].is_ascii_alphabetic() {
            return Some(vec![name.as_bytes()[0].to_ascii_lowercase() & 0x1f]);
        }
    }
    let arrow = |c: char| if app_cursor { format!("\x1bO{c}") } else { format!("\x1b[{c}") };
    let s = match key {
        Key::Enter => "\r".to_owned(),
        Key::Backspace if m.alt => "\x1b\x7f".to_owned(),
        Key::Backspace => "\x7f".to_owned(),
        Key::Tab if m.shift => "\x1b[Z".to_owned(),
        Key::Tab => "\t".to_owned(),
        Key::Escape => "\x1b".to_owned(),
        Key::ArrowUp => arrow('A'),
        Key::ArrowDown => arrow('B'),
        Key::ArrowRight if m.alt => "\x1bf".to_owned(),
        Key::ArrowLeft if m.alt => "\x1bb".to_owned(),
        Key::ArrowRight => arrow('C'),
        Key::ArrowLeft => arrow('D'),
        Key::Home => if app_cursor { "\x1bOH" } else { "\x1b[H" }.to_owned(),
        Key::End => if app_cursor { "\x1bOF" } else { "\x1b[F" }.to_owned(),
        Key::Delete => "\x1b[3~".to_owned(),
        Key::PageUp => "\x1b[5~".to_owned(),
        Key::PageDown => "\x1b[6~".to_owned(),
        Key::F1 => "\x1bOP".to_owned(),
        Key::F2 => "\x1bOQ".to_owned(),
        Key::F3 => "\x1bOR".to_owned(),
        Key::F4 => "\x1bOS".to_owned(),
        Key::F5 => "\x1b[15~".to_owned(),
        Key::F6 => "\x1b[17~".to_owned(),
        Key::F7 => "\x1b[18~".to_owned(),
        Key::F8 => "\x1b[19~".to_owned(),
        Key::F9 => "\x1b[20~".to_owned(),
        Key::F10 => "\x1b[21~".to_owned(),
        Key::F11 => "\x1b[23~".to_owned(),
        Key::F12 => "\x1b[24~".to_owned(),
        _ => return None,
    };
    Some(s.into_bytes())
}

/// A run of cells drawn together: same colors, and either all ASCII (exactly one cell
/// per character in the monospace font) or a single other character.
#[derive(Clone)]
struct Run {
    col: u16,
    cells: u16,
    text: String,
    fg: Color32,
    bg: Color32,
    bold: bool,
    italic: bool,
    underline: bool,
}

/// A URL on the screen and the cells it covers as (row, first column, end column).
#[derive(Debug, PartialEq)]
struct Link {
    url: String,
    cells: Vec<(u16, u16, u16)>,
}

impl Link {
    fn contains(&self, row: u16, col: u16) -> bool {
        self.cells.iter().any(|&(r, a, b)| r == row && (a..b).contains(&col))
    }
}

/// Opens a URL in the default browser.
fn open_url(url: &str) {
    let _ = std::process::Command::new("open").arg(url).spawn();
}

/// Byte ranges of the URLs in `text` (scheme://…, trailing punctuation excluded).
fn find_urls(text: &str) -> Vec<std::ops::Range<usize>> {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    let re = RE.get_or_init(|| regex::Regex::new(r#"\b(?:https?|ftp|file)://[^\s<>"'`]+"#).expect("valid URL pattern"));
    re.find_iter(text)
        .filter_map(|m| {
            let url = trim_url(m.as_str());
            url.split_once("://").is_some_and(|(_, rest)| !rest.is_empty()).then(|| m.start()..m.start() + url.len())
        })
        .collect()
}

/// Drops sentence punctuation after a URL; closing brackets stay when they are balanced.
fn trim_url(url: &str) -> &str {
    let mut end = url.len();
    while let Some(c) = url[..end].chars().next_back() {
        let head = &url[..end];
        let keep = match c {
            ')' => head.matches('(').count() >= head.matches(')').count(),
            ']' => head.matches('[').count() >= head.matches(']').count(),
            '.' | ',' | ';' | ':' | '!' | '?' | '\'' | '"' | '}' | '>' => false,
            _ => true,
        };
        if keep {
            break;
        }
        end -= c.len_utf8();
    }
    &url[..end]
}

/// URLs on the visible screen; a URL may continue on wrapped rows.
fn screen_links(screen: &vt100::Screen, rows: u16, cols: u16) -> Vec<Link> {
    let mut links = Vec::new();
    let mut row = 0;
    while row < rows {
        let mut end = row;
        while end + 1 < rows && screen.row_wrapped(end) {
            end += 1;
        }
        // The logical line's text and, per cell, (byte offset, row, column, width).
        let mut text = String::new();
        let mut cells: Vec<(usize, u16, u16, u16)> = Vec::new();
        for r in row..=end {
            for col in 0..cols {
                let Some(cell) = screen.cell(r, col) else { continue };
                if cell.is_wide_continuation() {
                    continue;
                }
                cells.push((text.len(), r, col, if cell.is_wide() { 2 } else { 1 }));
                text.push_str(if cell.has_contents() { cell.contents() } else { " " });
            }
        }
        if text.contains("://") {
            for range in find_urls(&text) {
                let mut link = Link { url: text[range.clone()].to_owned(), cells: Vec::new() };
                for &(_, r, col, w) in cells.iter().filter(|c| range.contains(&c.0)) {
                    match link.cells.last_mut() {
                        Some(seg) if seg.0 == r && seg.2 == col => seg.2 = col + w,
                        _ => link.cells.push((r, col, col + w)),
                    }
                }
                links.push(link);
            }
        }
        row = end + 1;
    }
    links
}

/// Splits a run at link boundaries into (piece, inside a link). Only ASCII runs span
/// several cells; any other run is a single character.
fn split_at_links(run: &Run, segs: &[(u16, u16)]) -> Vec<(Run, bool)> {
    let inside = |col: u16| segs.iter().any(|&(a, b)| (a..b).contains(&col));
    if !run.text.is_ascii() || run.text.len() != usize::from(run.cells) {
        return vec![(run.clone(), inside(run.col))];
    }
    let mut out: Vec<(Run, bool)> = Vec::new();
    for (i, ch) in run.text.char_indices() {
        let col = run.col + i as u16;
        let link = inside(col);
        match out.last_mut() {
            Some((piece, l)) if *l == link => {
                piece.text.push(ch);
                piece.cells += 1;
            }
            _ => out.push((Run { col, cells: 1, text: ch.to_string(), ..run.clone() }, link)),
        }
    }
    out
}

/// One screen row split into cell-aligned runs.
fn row_runs(screen: &vt100::Screen, row: u16, cols: u16) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    let mut ascii_open = false;
    for col in 0..cols {
        let Some(cell) = screen.cell(row, col) else {
            continue;
        };
        if cell.is_wide_continuation() {
            continue;
        }
        let mut fg = color(cell.fgcolor(), crate::theme::p().editor_text);
        let mut bg = color(cell.bgcolor(), Color32::TRANSPARENT);
        if cell.dim() {
            fg = fg.gamma_multiply(0.6);
        }
        if cell.inverse() {
            (fg, bg) = (if bg == Color32::TRANSPARENT { crate::theme::p().panel_bg } else { bg }, fg);
        }
        let text = if cell.has_contents() { cell.contents() } else { " " };
        let width = if cell.is_wide() { 2 } else { 1 };
        let ascii = text.is_ascii();
        let (bold, italic, underline) = (cell.bold(), cell.italic(), cell.underline());
        match runs.last_mut() {
            Some(run)
                if ascii
                    && ascii_open
                    && run.fg == fg
                    && run.bg == bg
                    && (run.bold, run.italic, run.underline) == (bold, italic, underline)
                    && run.col + run.cells == col =>
            {
                run.text.push_str(text);
                run.cells += width;
            }
            _ => runs.push(Run { col, cells: width, text: text.to_owned(), fg, bg, bold, italic, underline }),
        }
        ascii_open = ascii;
    }
    runs
}

fn color(c: vt100::Color, default: Color32) -> Color32 {
    match c {
        vt100::Color::Default => default,
        vt100::Color::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
        vt100::Color::Idx(i) => match i {
            0..=15 => ansi(i),
            16..=231 => {
                let i = i - 16;
                let level = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
                Color32::from_rgb(level(i / 36), level((i / 6) % 6), level(i % 6))
            }
            _ => {
                let v = 8 + (i - 232) * 10;
                Color32::from_rgb(v, v, v)
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_map_to_terminal_sequences() {
        assert_eq!(key_bytes(Key::C, Modifiers::CTRL, false), Some(vec![3]));
        assert_eq!(key_bytes(Key::ArrowUp, Modifiers::NONE, false), Some(b"\x1b[A".to_vec()));
        assert_eq!(key_bytes(Key::ArrowUp, Modifiers::NONE, true), Some(b"\x1bOA".to_vec()));
        assert_eq!(key_bytes(Key::Enter, Modifiers::NONE, false), Some(b"\r".to_vec()));
        assert_eq!(key_bytes(Key::S, Modifiers::MAC_CMD, false), None);
        assert_eq!(color(vt100::Color::Idx(196), Color32::WHITE), Color32::from_rgb(255, 0, 0));
        assert_eq!(color(vt100::Color::Idx(232), Color32::WHITE), Color32::from_rgb(8, 8, 8));
        assert_eq!(key_bytes(Key::Backspace, Modifiers::ALT, false), Some(b"\x1b\x7f".to_vec()));
        assert_eq!(key_bytes(Key::ArrowLeft, Modifiers::MAC_CMD, false), Some(vec![1]));
        assert_eq!(key_bytes(Key::F5, Modifiers::NONE, false), Some(b"\x1b[15~".to_vec()));
        assert_eq!((meta_char(Key::B, false), meta_char(Key::F, true), meta_char(Key::ArrowUp, false)), (Some(b'b'), Some(b'F'), None));
        let k = |m, key| egui::KeyboardShortcut::new(m, key);
        assert!(owns_shortcut(&k(Modifiers::COMMAND, Key::K)) && !owns_shortcut(&k(Modifiers::COMMAND | Modifiers::SHIFT, Key::K)));
    }

    #[test]
    #[ignore]
    fn output_throughput() {
        let ctx = egui::Context::default();
        let mut term = Terminal::start(&std::env::temp_dir(), &ctx).unwrap();
        std::thread::sleep(std::time::Duration::from_secs(2));
        term.poll(0.0);
        let start = std::time::Instant::now();
        term.send(b"seq 1 3000; echo done-$((1+1))\r");
        let mut polls = 0;
        while !term.parser.screen().contents().contains("done-2") {
            term.poll(0.0);
            polls += 1;
            std::thread::sleep(std::time::Duration::from_millis(16));
            assert!(start.elapsed().as_secs() < 30);
        }
        eprintln!("THROUGHPUT {:?} polls={polls}", start.elapsed());
    }

    #[test]
    fn scrolls_history_by_pixels() {
        let ctx = egui::Context::default();
        let mut term = Terminal::start(&std::env::temp_dir(), &ctx).unwrap();
        term.resize(3, 20);
        for i in 0..10 {
            term.parser.process(format!("line {i}\r\n").as_bytes());
        }
        let row_h = 20.0;
        term.scroll_by(30.0, row_h);
        assert_eq!((term.parser.screen().scrollback(), term.scroll_px), (1, 10.0));
        term.scroll_by(5.0, row_h);
        assert_eq!((term.parser.screen().scrollback(), term.scroll_px), (1, 15.0));
        term.scroll_by(-100.0, row_h);
        assert_eq!((term.parser.screen().scrollback(), term.scroll_px), (0, 0.0));
        term.scroll_by(10_000.0, row_h);
        let top = term.history_len();
        assert_eq!((term.parser.screen().scrollback(), term.scroll_px), (top, 0.0));
        term.clear_buffer();
        assert_eq!((term.history_len(), term.parser.screen().contents().trim()), (0, ""));
    }

    #[test]
    fn finds_urls_without_trailing_punctuation() {
        let urls = |t: &str| find_urls(t).into_iter().map(|r| t[r].to_owned()).collect::<Vec<_>>();
        assert_eq!(urls("see https://go.dev/doc. and http://localhost:8080/x?a=1,"), ["https://go.dev/doc", "http://localhost:8080/x?a=1"]);
        assert_eq!(urls("(https://en.wikipedia.org/wiki/Go_(programming_language))"), ["https://en.wikipedia.org/wiki/Go_(programming_language)"]);
        assert_eq!(urls("<https://x.io/a> \"https://y.io/b\" [https://z.io]"), ["https://x.io/a", "https://y.io/b", "https://z.io"]);
        assert!(urls("https:// nothing, mailto:a@b.c, xhttps").is_empty());
    }

    #[test]
    fn links_span_wrapped_rows_and_split_runs() {
        let mut parser = vt100::Parser::new(3, 20, 0);
        parser.process(b"open https://example.com/abcdef now");
        let links = screen_links(parser.screen(), 3, 20);
        assert_eq!(links, [Link { url: "https://example.com/abcdef".into(), cells: vec![(0, 5, 20), (1, 0, 11)] }]);
        assert!(links[0].contains(1, 10) && !links[0].contains(1, 11) && !links[0].contains(0, 4));
        let run = row_runs(parser.screen(), 0, 20).remove(0);
        let pieces: Vec<(String, bool)> = split_at_links(&run, &[(5, 20)]).into_iter().map(|(r, l)| (r.text, l)).collect();
        assert_eq!(pieces, [("open ".to_owned(), false), ("https://example".to_owned(), true)]);
    }

    #[test]
    fn finds_in_history_and_screen() {
        let ctx = egui::Context::default();
        let mut term = Terminal::start(&std::env::temp_dir(), &ctx).unwrap();
        term.resize(3, 20);
        term.parser.process(b"\x1b[2J\x1b[H");
        for line in ["alpha Beta", "gamma", "beta beta", "delta", "x"] {
            term.parser.process(format!("{line}\r\n").as_bytes());
        }
        let h = term.history_len() as i64;
        let found = term.find_matches("beta", false);
        assert_eq!(found.iter().map(|m| (m.0 + h, m.1, m.2)).collect::<Vec<_>>(), [(0, 6, 10), (2, 0, 4), (2, 5, 9)]);
        assert_eq!(term.find_matches("beta", true).len(), 2);
        assert!(term.find_matches("", false).is_empty());
        // Revealing an occurrence in the history scrolls to it.
        term.reveal(found[0].0);
        let row = found[0].0 + term.parser.screen().scrollback() as i64;
        assert!((0..3).contains(&row));
    }

    #[test]
    fn selects_words_lines_and_scrollback() {
        let ctx = egui::Context::default();
        let mut term = Terminal::start(&std::env::temp_dir(), &ctx).unwrap();
        term.resize(3, 20);
        term.parser.process(b"\x1b[H\x1b[2J* main\r\n  feature/promo\r\n  fix-1\r\n  last");
        // 4 lines on a 3-row screen: "* main" is in the scrollback (line -1).
        term.select_at(0, 4, false);
        assert_eq!(term.selected_text().as_deref(), Some("feature/promo"));
        term.select_at(1, 0, true);
        assert_eq!(term.selected_text().as_deref(), Some("  fix-1"));
        term.selection = Some(((-1, 2), (1, 7)));
        assert_eq!(term.selected_text().as_deref(), Some("main\n  feature/promo\n  fix-1"));
        assert_eq!(term.parser.screen().scrollback(), 0);
        term.select_all();
        assert!(term.selected_text().unwrap().starts_with("* main"));
    }

    /// Runs a real shell on a PTY and checks the emulated screen.
    #[test]
    #[ignore]
    fn shell_round_trip() {
        let ctx = egui::Context::default();
        let mut term = Terminal::start(&std::env::temp_dir(), &ctx).unwrap();
        term.send(b"echo sleepgo-$((40+2))\r");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
        loop {
            term.poll(0.0);
            if term.parser.screen().contents().contains("sleepgo-42") {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "{}", term.parser.screen().contents());
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        term.send(b"exit\r");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !term.exited {
            term.poll(0.0);
            assert!(std::time::Instant::now() < deadline, "shell did not exit");
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
}
