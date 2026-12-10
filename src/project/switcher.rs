//! GoLand's Switcher (⌃Tab / ⌃⇧Tab) and the navigation shortcuts from its
//! macOS keymap that work across the project: next/previous usage under the
//! caret, method up/down, code block start/end, numbered bookmarks, Go to
//! Related (file ↔ test), scratch files, Navigation Bar, VCS operations.

use eframe::egui::{self, pos2, vec2, Align2, FontId, Id, Key, Modifiers, Rect, RichText, Sense, Stroke};

use super::*;
use crate::icons;
use crate::theme;
use crate::toolwindow::{LEFT_BOTTOM, LEFT_TOP, RIGHT};

/// The open Switcher: recent files on the right, tool windows on the left.
pub struct Switcher {
    files: Vec<PathBuf>,
    /// (column, row): column 0 = tool windows, 1 = files.
    selected: (usize, usize),
}

impl Project {
    /// ⌃Tab (forward) / ⌃⇧Tab: opens the Switcher, or moves its selection while ⌃ is held.
    pub(super) fn switcher(&mut self, forward: bool) {
        let tool_windows = LEFT_TOP.len() + LEFT_BOTTOM.len() + RIGHT.len();
        match &mut self.switcher {
            Some(s) => {
                let n = if s.selected.0 == 1 { s.files.len() } else { tool_windows };
                if n > 0 {
                    s.selected.1 = if forward { (s.selected.1 + 1) % n } else { (s.selected.1 + n - 1) % n };
                }
            }
            None => {
                let mut files: Vec<PathBuf> = self.recent_files.clone();
                for t in &self.tabs {
                    if !files.contains(&t.path) {
                        files.push(t.path.clone());
                    }
                }
                // Like GoLand, ⌃Tab starts on the previous file, so a quick ⌃Tab flips between two.
                let row = match files.len() {
                    0 => 0,
                    1 => 0,
                    n => {
                        if forward {
                            1
                        } else {
                            n - 1
                        }
                    }
                };
                let column = if files.is_empty() { 0 } else { 1 };
                self.switcher = Some(Switcher { files, selected: (column, row) });
            }
        }
    }

    pub(super) fn switcher_ui(&mut self, ctx: &egui::Context) {
        let Some(s) = &mut self.switcher else {
            return;
        };
        let tools: Vec<ToolWindow> = LEFT_TOP.iter().chain(LEFT_BOTTOM.iter()).chain(RIGHT.iter()).copied().collect();
        let (up, down, left, right, enter, escape, ctrl_down) = ctx.input_mut(|i| {
            (
                i.consume_key(Modifiers::CTRL, Key::ArrowUp) || i.consume_key(Modifiers::NONE, Key::ArrowUp),
                i.consume_key(Modifiers::CTRL, Key::ArrowDown) || i.consume_key(Modifiers::NONE, Key::ArrowDown),
                i.consume_key(Modifiers::CTRL, Key::ArrowLeft) || i.consume_key(Modifiers::NONE, Key::ArrowLeft),
                i.consume_key(Modifiers::CTRL, Key::ArrowRight) || i.consume_key(Modifiers::NONE, Key::ArrowRight),
                i.consume_key(Modifiers::NONE, Key::Enter) || i.consume_key(Modifiers::CTRL, Key::Enter),
                i.consume_key(Modifiers::NONE, Key::Escape) || i.consume_key(Modifiers::CTRL, Key::Escape),
                i.modifiers.ctrl,
            )
        });
        let len = |col: usize| if col == 1 { s.files.len() } else { tools.len() };
        if up {
            let n = len(s.selected.0).max(1);
            s.selected.1 = (s.selected.1 + n - 1) % n;
        }
        if down {
            let n = len(s.selected.0).max(1);
            s.selected.1 = (s.selected.1 + 1) % n;
        }
        if left && s.selected.0 == 1 {
            s.selected = (0, s.selected.1.min(tools.len() - 1));
        }
        if right && s.selected.0 == 0 && !s.files.is_empty() {
            s.selected = (1, s.selected.1.min(s.files.len() - 1));
        }
        let mut pick: Option<(usize, usize)> = None;

        let c = theme::p();
        let screen = ctx.screen_rect();
        let rows = tools.len().max(s.files.len()) as f32;
        let size = vec2(720.0, 70.0 + rows * 26.0);
        let pos = screen.center() - size / 2.0;
        let root = self.root.clone();
        egui::Area::new(Id::new("switcher")).order(egui::Order::Foreground).fixed_pos(pos).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).fill(c.popup_bg).stroke(Stroke::new(1.0_f32, c.popup_border)).corner_radius(10).inner_margin(12).show(ui, |ui| {
                ui.set_width(size.x);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Switcher").family(theme::semibold()).size(14.0).color(c.text));
                    ui.label(RichText::new("Hold ⌃ and press Tab, release ⌃ to switch").small().color(c.text_muted));
                });
                ui.add_space(6.0);
                ui.columns(2, |cols| {
                    cols[0].label(RichText::new("Tool Windows").small().color(c.text_muted));
                    for (row, tw) in tools.iter().enumerate() {
                        let selected = s.selected == (0, row);
                        if switcher_row(&mut cols[0], tw.icon(), tw.title(), "", selected) {
                            pick = Some((0, row));
                        }
                    }
                    cols[1].label(RichText::new("Recent Files").small().color(c.text_muted));
                    for (row, path) in s.files.iter().enumerate() {
                        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        let dir = path.parent().map(|d| if d.starts_with(&root) { rel(&root, d) } else { super::usages::short_path(d) }).unwrap_or_default();
                        let selected = s.selected == (1, row);
                        if switcher_row(&mut cols[1], icons::file_icon(&name), &name, &dir, selected) {
                            pick = Some((1, row));
                        }
                    }
                });
            });
        });
        // Releasing ⌃ (or Enter) switches; Escape cancels.
        if escape {
            self.switcher = None;
            return;
        }
        let chosen = pick.or_else(|| (!ctrl_down || enter).then_some(s.selected));
        if let Some((col, row)) = chosen {
            let files = std::mem::take(&mut s.files);
            self.switcher = None;
            if col == 1 {
                if let Some(path) = files.get(row) {
                    self.open_file(path.clone());
                }
            } else if let Some(tw) = tools.get(row) {
                self.activate_tool_window(*tw, ctx, false);
            }
        }
    }

    /// ⌃⌥↓ / ⌃⌥↑: the next/previous highlighted usage of the identifier under the caret.
    pub(super) fn next_usage_under_caret(&mut self, forward: bool) {
        let Some(i) = self.active else {
            return;
        };
        if self.highlights.0 != self.tabs[i].path || self.highlights.1.is_empty() {
            self.status = "No usages under the caret".to_owned();
            return;
        }
        let cursor = self.tabs[i].cursor;
        let mut starts: Vec<(usize, usize)> = self.highlights.1.clone();
        starts.sort();
        let target = if forward {
            starts.iter().find(|r| r.0 > cursor).or(starts.first())
        } else {
            starts.iter().rev().find(|r| r.1 < cursor && r.0 < cursor).or(starts.last())
        };
        if let Some(&(a, _)) = target {
            self.tabs[i].jump(a);
        }
    }

    /// ⌃⇧↓ / ⌃⇧↑: the next/previous top-level declaration.
    pub(super) fn method_up_down(&mut self, down: bool) {
        let Some(i) = self.active_go_tab() else {
            return;
        };
        let tab = &self.tabs[i];
        let line = tab.line_of_cursor();
        let decls = highlight::declarations(&tab.text);
        let target = if down { decls.iter().map(|d| d.0).find(|&l| l > line) } else { decls.iter().map(|d| d.0).rfind(|&l| l < line) };
        if let Some(l) = target {
            let idx = textpos::lsp_to_char(&self.tabs[i].text, l, 0);
            self.tabs[i].jump(idx);
        }
    }

    /// ⌥⌘[ / ⌥⌘]: the start or end of the enclosing { } block.
    pub(super) fn code_block_edge(&mut self, end: bool) {
        let Some(i) = self.active else {
            return;
        };
        let chars: Vec<char> = self.tabs[i].text.chars().collect();
        let cursor = self.tabs[i].cursor;
        let mut depth = 0i32;
        let target = if end {
            (cursor..chars.len()).find(|&k| {
                match chars[k] {
                    '{' => depth += 1,
                    '}' if depth == 0 => return true,
                    '}' => depth -= 1,
                    _ => {}
                }
                false
            })
        } else {
            (0..cursor).rev().find(|&k| {
                match chars[k] {
                    '}' => depth += 1,
                    '{' if depth == 0 => return true,
                    '{' => depth -= 1,
                    _ => {}
                }
                false
            })
        };
        if let Some(k) = target {
            self.tabs[i].jump(if end { k } else { k + 1 });
        }
    }

    /// ⌃⇧0…9 toggles a numbered bookmark on the caret line; ⌃0…9 goes to it.
    pub(super) fn numbered_bookmark(&mut self, n: u8, toggle: bool) {
        if toggle {
            let Some(i) = self.active else {
                return;
            };
            let here = (self.tabs[i].path.clone(), self.tabs[i].line_of_cursor());
            if self.numbered_bookmarks.get(&n) == Some(&here) {
                self.numbered_bookmarks.remove(&n);
                self.status = format!("Bookmark {n} removed");
            } else {
                self.bookmarks.entry(here.0.clone()).or_default().insert(here.1);
                self.numbered_bookmarks.insert(n, here);
                self.status = format!("Bookmark {n} set");
            }
        } else if let Some((path, line)) = self.numbered_bookmarks.get(&n).cloned() {
            self.push_nav();
            self.goto_line(path, line + 1);
        } else {
            self.status = format!("Bookmark {n} is not set");
        }
    }

    /// ⌃⌘↑ Go to Related: `x.go` ↔ `x_test.go`.
    pub(super) fn goto_related(&mut self) {
        let Some(i) = self.active else {
            return;
        };
        let path = self.tabs[i].path.clone();
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let related = match name.strip_suffix("_test.go") {
            Some(base) => path.with_file_name(format!("{base}.go")),
            None => match name.strip_suffix(".go") {
                Some(base) => path.with_file_name(format!("{base}_test.go")),
                None => {
                    self.status = "No related file".to_owned();
                    return;
                }
            },
        };
        if related.is_file() {
            self.push_nav();
            self.open_file(related);
        } else {
            self.status = format!("No related file ({} not found)", related.file_name().unwrap_or_default().to_string_lossy());
        }
    }

    /// ⌘⇧N: a new Go scratch file outside the project.
    pub(super) fn new_scratch_file(&mut self) {
        let Some(dir) = crate::recent::config_dir().map(|d| d.join("scratches")) else {
            return;
        };
        let _ = fs::create_dir_all(&dir);
        let mut n = 1;
        let path = loop {
            let p = dir.join(format!("scratch_{n}.go"));
            if !p.exists() {
                break p;
            }
            n += 1;
        };
        let body = "package main\n\nimport \"fmt\"\n\nfunc main() {\n\tfmt.Println(\"scratch\")\n}\n";
        match fs::write(&path, body) {
            Ok(()) => {
                self.open_file(path);
            }
            Err(e) => self.status = format!("Cannot create scratch file: {e}"),
        }
    }

    /// ⌘↑ Navigation Bar: the files next to the current one.
    pub(super) fn show_nav_bar(&mut self) {
        let dir = self.active.and_then(|i| self.tabs[i].path.parent().map(Path::to_path_buf)).unwrap_or_else(|| self.root.clone());
        let mut entries: Vec<PathBuf> = fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
        entries.sort();
        let items = entries.into_iter().map(|p| PickItem::file(&self.root, p)).collect();
        self.picker = Some(Picker::new(&format!("Navigation Bar  {}", rel(&self.root, &dir)), PickerKind::Recent, items));
    }

    /// ⌃V: GoLand's VCS Operations popup.
    pub(super) fn vcs_quick_list(&mut self) {
        let items = [
            Command::Commit,
            Command::Push,
            Command::UpdateProject,
            Command::NewBranch,
            Command::Annotate,
            Command::ShowLocalHistory,
            Command::Activate(ToolWindow::Git),
        ]
        .into_iter()
        .map(PickItem::action)
        .collect();
        self.picker = Some(Picker::new("VCS Operations", PickerKind::Choices, items));
    }

    /// ⌥Tab / ⌥⇧Tab: focus the next/previous split pane.
    pub(super) fn next_splitter(&mut self, forward: bool) {
        let n = self.panes.len();
        if n > 1 {
            let p = if forward { (self.focus_pane + 1) % n } else { (self.focus_pane + n - 1) % n };
            self.focus_pane(p);
        }
    }
}

/// One Switcher row; returns true when clicked.
fn switcher_row(ui: &mut egui::Ui, icon: icons::Icon, title: &str, detail: &str, selected: bool) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::click());
    let c = theme::p();
    if selected {
        ui.painter().rect_filled(rect, 5.0, c.selection);
    } else if r.hovered() {
        ui.painter().rect_filled(rect, 5.0, theme::overlay(10));
    }
    icons::paint(ui.painter(), Rect::from_center_size(pos2(rect.left() + 14.0, rect.center().y), vec2(16.0, 16.0)), icon, c.text_muted);
    let p = ui.painter_at(rect);
    let end = p.text(pos2(rect.left() + 30.0, rect.center().y), Align2::LEFT_CENTER, title, FontId::proportional(13.5), c.text);
    if !detail.is_empty() {
        let mut job = egui::text::LayoutJob::simple_singleline(detail.to_owned(), FontId::proportional(12.0), c.text_muted);
        job.wrap = egui::text::TextWrapping {
            max_width: (rect.right() - end.right() - 14.0).max(10.0),
            max_rows: 1,
            break_anywhere: true,
            overflow_character: Some('…'),
        };
        let g = ui.fonts(|f| f.layout_job(job));
        p.galley(pos2(end.right() + 8.0, rect.center().y - g.size().y / 2.0), g, c.text_muted);
    }
    r.clicked()
}
