//! Show Usages popup (⌘⌥F7, or ⌘-click on a declaration), as in GoLand:
//! "Type UserRequest in module/path/file.go — 24 usages", a toolbar with
//! filters, scope and preview, and rows of file, folder, line and code.

use std::hash::{DefaultHasher, Hash, Hasher};

use eframe::egui::text::LayoutJob;
use eframe::egui::{self, pos2, vec2, Align, Align2, Color32, FontId, Id, Key, Layout, Modifiers, Rect, RichText, Sense, Stroke, TextFormat};

use super::*;
use crate::highlight::{Decor, Highlighter};
use crate::icons;
use crate::theme;

const ROW: f32 = 24.0;

#[derive(Clone, Copy, PartialEq)]
enum Scope {
    ProjectFiles,
    OpenFiles,
    CurrentFile,
    ProductionFiles,
    TestFiles,
}

impl Scope {
    const ALL: [Scope; 5] = [Scope::ProjectFiles, Scope::ProductionFiles, Scope::TestFiles, Scope::OpenFiles, Scope::CurrentFile];

    fn title(self) -> &'static str {
        match self {
            Scope::ProjectFiles => "Project Files",
            Scope::ProductionFiles => "Project Production Files",
            Scope::TestFiles => "Project Test Files",
            Scope::OpenFiles => "Open Files",
            Scope::CurrentFile => "Current File",
        }
    }
}

struct Row {
    location: Location,
    /// The whole source line (leading whitespace removed) and how much was removed.
    text: String,
    trim: usize,
    declaration: bool,
}

pub struct UsagesPopup {
    /// "Type", "Function", "Method", "Field", "Variable", …
    kind: String,
    name: String,
    /// Where it is declared, like GoLand: import path / file.
    declared_in: String,
    rows: Vec<Row>,
    selected: usize,
    filter: String,
    scope: Scope,
    include_declaration: bool,
    merge_lines: bool,
    preview: bool,
    /// Rows' code, syntax highlighted once.
    highlighter: Highlighter,
    jobs: HashMap<u64, LayoutJob>,
    anchor: egui::Pos2,
    scroll_to_selected: bool,
    focus_filter: bool,
}

/// GoLand's word for the declaration on `line` named `name`.
fn kind_of(line: &str, name: &str) -> &'static str {
    let l = line.trim_start();
    if l.starts_with("func (") {
        "Method"
    } else if l.starts_with("func ") {
        "Function"
    } else if l.starts_with("type ") || l.contains(&format!("type {name}")) {
        if l.contains("interface") {
            "Interface"
        } else {
            "Type"
        }
    } else if l.starts_with("const ") {
        "Constant"
    } else if l.starts_with("var ") {
        "Variable"
    } else if l.starts_with("package ") {
        "Package"
    } else if let Some(rest) = l.strip_prefix(name) {
        // `Name string` inside a struct, or a method in an interface.
        if rest.trim_start().starts_with('(') {
            "Method"
        } else {
            "Field"
        }
    } else {
        "Variable"
    }
}

/// The Go module containing `file`: (module directory, module path from go.mod).
fn module_of(file: &Path) -> Option<(PathBuf, String)> {
    file.ancestors().skip(1).find_map(|dir| {
        let text = fs::read_to_string(dir.join("go.mod")).ok()?;
        let module = text.lines().find_map(|l| l.strip_prefix("module ").map(|s| s.trim().to_owned()))?;
        Some((dir.to_path_buf(), module))
    })
}

/// `module/dir/file.go`, like GoLand's "in …" header.
fn import_path(file: &Path) -> String {
    match module_of(file) {
        Some((dir, module)) => format!("{module}/{}", rel(&dir, file)),
        None => short_path(file),
    }
}

/// A folder relative to its Go module (or ~/… when outside one).
fn module_dir(dir: &Path) -> String {
    match module_of(&dir.join("x")) {
        Some((root, _)) if dir != root => rel(&root, dir),
        Some(_) => String::new(),
        None => short_path(dir),
    }
}

pub(super) fn short_path(p: &Path) -> String {
    p.display().to_string().replacen(&std::env::var("HOME").unwrap_or_default(), "~", 1)
}

impl Project {
    /// Opens the popup for the symbol declared at `declaration` with these references.
    pub(super) fn open_usages_popup(&mut self, declaration: Location, refs: Vec<Location>, anchor: egui::Pos2) {
        let source = |l: &Location| -> String {
            let text = self.tabs.iter().find(|t| t.path == l.path).map(|t| t.text.clone()).or_else(|| fs::read_to_string(&l.path).ok()).unwrap_or_default();
            text.split('\n').nth(l.line as usize).unwrap_or_default().to_owned()
        };
        let name = self.word_at(&declaration);
        let decl_line = source(&declaration);
        let mut rows: Vec<Row> = refs
            .into_iter()
            .map(|l| {
                let full = source(&l);
                let trim = full.chars().take_while(|c| c.is_whitespace()).count();
                let declaration = l.path == declaration.path && l.line == declaration.line;
                Row { text: full.chars().skip(trim).collect(), trim, location: l, declaration }
            })
            .collect();
        // Declaration first, then by file and line, like GoLand's list.
        rows.sort_by(|a, b| b.declaration.cmp(&a.declaration).then_with(|| a.location.path.cmp(&b.location.path)).then(a.location.line.cmp(&b.location.line)));
        rows.dedup_by(|a, b| a.location.path == b.location.path && a.location.line == b.location.line && a.location.col == b.location.col);
        self.usages_popup = Some(UsagesPopup {
            kind: kind_of(&decl_line, &name).to_owned(),
            declared_in: import_path(&declaration.path),
            name,
            rows,
            selected: 0,
            filter: String::new(),
            scope: Scope::ProjectFiles,
            include_declaration: true,
            merge_lines: false,
            preview: false,
            highlighter: Highlighter::new(),
            jobs: HashMap::new(),
            anchor,
            scroll_to_selected: true,
            focus_filter: true,
        });
    }

    pub(super) fn usages_popup_ui(&mut self, ctx: &egui::Context) {
        let Some(mut p) = self.usages_popup.take() else {
            return;
        };
        let active = self.active.map(|i| self.tabs[i].path.clone());
        let open: Vec<PathBuf> = self.tabs.iter().map(|t| t.path.clone()).collect();
        let filter = p.filter.to_lowercase();
        let mut seen_lines = HashSet::new();
        let visible: Vec<usize> = (0..p.rows.len())
            .filter(|&i| {
                let r = &p.rows[i];
                let path = &r.location.path;
                let test = path.to_string_lossy().ends_with("_test.go");
                let in_scope = match p.scope {
                    Scope::ProjectFiles => true,
                    Scope::ProductionFiles => !test,
                    Scope::TestFiles => test,
                    Scope::OpenFiles => open.contains(path),
                    Scope::CurrentFile => active.as_ref() == Some(path),
                };
                let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
                in_scope
                    && (p.include_declaration || !r.declaration)
                    && (filter.is_empty() || name.contains(&filter) || r.text.to_lowercase().contains(&filter))
                    && (!p.merge_lines || seen_lines.insert((path.clone(), r.location.line)))
            })
            .collect();
        p.selected = p.selected.min(visible.len().saturating_sub(1));

        let (up, down, enter, escape, find_window) = ctx.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::ArrowUp),
                i.consume_key(Modifiers::NONE, Key::ArrowDown),
                i.consume_key(Modifiers::NONE, Key::Enter),
                i.consume_key(Modifiers::NONE, Key::Escape),
                i.consume_key(Modifiers::COMMAND | Modifiers::ALT, Key::F7),
            )
        });
        if up && p.selected > 0 {
            p.selected -= 1;
            p.scroll_to_selected = true;
        }
        if down && p.selected + 1 < visible.len() {
            p.selected += 1;
            p.scroll_to_selected = true;
        }
        let mut open_row: Option<Location> = None;
        let mut to_find_window = find_window;
        if enter {
            open_row = visible.get(p.selected).map(|&i| p.rows[i].location.clone());
        }

        let c = theme::p();
        let screen = ctx.screen_rect();
        let width = (screen.width() - 60.0).min(if p.preview { 1100.0 } else { 900.0 });
        let list_h = (visible.len() as f32 * ROW).clamp(ROW * 3.0, 420.0);
        let height = 96.0 + list_h + 28.0 + if p.preview { 220.0 } else { 0.0 };
        let mut pos = p.anchor + vec2(0.0, 6.0);
        pos.x = pos.x.min(screen.right() - width - 10.0).max(screen.left() + 10.0);
        if pos.y + height > screen.bottom() - 10.0 {
            pos.y = (screen.bottom() - height - 10.0).max(screen.top() + 40.0);
        }
        let mut close = escape;
        let area = egui::Area::new(Id::new("usages-popup")).order(egui::Order::Foreground).fixed_pos(pos).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).fill(c.popup_bg).stroke(Stroke::new(1.0_f32, c.popup_border)).corner_radius(10).inner_margin(0).show(ui, |ui| {
                ui.set_width(width);
                // Header: "Type UserRequest in module/file.go          24 usages".
                egui::Frame::new().inner_margin(egui::Margin { left: 14, right: 14, top: 10, bottom: 6 }).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{} {}", p.kind, p.name)).family(theme::semibold()).size(14.0).color(c.text));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let n = visible.len();
                            ui.label(RichText::new(format!("{n} usage{}", if n == 1 { "" } else { "s" })).size(13.5).color(c.text_muted));
                            ui.add_space(12.0);
                            // "in <module path>", cut with … when long.
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                ui.add(egui::Label::new(RichText::new(format!("in {}", p.declared_in)).size(13.5).color(c.text_muted)).truncate());
                            });
                        });
                    });
                });
                ui.separator();
                // Toolbar.
                egui::Frame::new().inner_margin(egui::Margin::symmetric(10, 2)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let toggle = |ui: &mut egui::Ui, on: &mut bool, text: &str, hint: &str| {
                            let fill = if *on { c.accent.gamma_multiply(0.45) } else { theme::overlay(14) };
                            let b = egui::Button::new(RichText::new(text).size(13.0).color(c.text)).fill(fill).min_size(vec2(30.0, 26.0));
                            if ui.add(b).on_hover_text(hint).clicked() {
                                *on = !*on;
                            }
                        };
                        toggle(ui, &mut p.merge_lines, "Merge Lines", "Merge usages from the same line");
                        toggle(ui, &mut p.include_declaration, "Declaration", "Include the declaration");
                        toggle(ui, &mut p.preview, "Preview", "Preview source code");
                        if ui.add(egui::Button::new(RichText::new("Open in Find Window").size(12.5)).min_size(vec2(0.0, 26.0))).on_hover_text("⌘⌥F7").clicked()
                        {
                            to_find_window = true;
                        }
                        ui.add_space(8.0);
                        egui::ComboBox::from_id_salt("usages-scope").selected_text(p.scope.title()).width(190.0).show_ui(ui, |ui| {
                            for s in Scope::ALL {
                                ui.selectable_value(&mut p.scope, s, s.title());
                            }
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let r = ui.add(egui::TextEdit::singleline(&mut p.filter).hint_text("Filter usages").desired_width(180.0));
                            if p.focus_filter {
                                p.focus_filter = false;
                                r.request_focus();
                            }
                        });
                    });
                });
                ui.separator();
                // Rows: file icon, file, folder, line, code with the name in bold.
                let name_w = 300.0;
                let line_w = 44.0;
                egui::ScrollArea::vertical().id_salt("usages-rows").max_height(list_h).auto_shrink([false, true]).show_rows(
                    ui,
                    ROW,
                    visible.len(),
                    |ui, range| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        for vi in range {
                            let row = &p.rows[visible[vi]];
                            let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
                            if vi == p.selected {
                                ui.painter().rect_filled(rect.shrink2(vec2(4.0, 0.0)), 5.0, c.selection);
                                if p.scroll_to_selected {
                                    r.scroll_to_me(None);
                                }
                            } else if r.hovered() {
                                ui.painter().rect_filled(rect.shrink2(vec2(4.0, 0.0)), 5.0, theme::overlay(10));
                            }
                            let painter = ui.painter_at(rect);
                            let file = row.location.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                            let dir = row.location.path.parent().map(module_dir).unwrap_or_default();
                            icons::paint(
                                &painter,
                                Rect::from_center_size(pos2(rect.left() + 20.0, rect.center().y), vec2(15.0, 15.0)),
                                icons::file_icon(&file),
                                Color32::WHITE,
                            );
                            let mut job = LayoutJob::default();
                            job.append(&file, 0.0, TextFormat::simple(FontId::proportional(13.5), c.text));
                            job.append(&format!("  {dir}"), 0.0, TextFormat::simple(FontId::proportional(13.0), c.text_muted));
                            job.wrap =
                                egui::text::TextWrapping { max_width: name_w - 40.0, max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
                            let g = ui.fonts(|f| f.layout_job(job));
                            painter.galley(pos2(rect.left() + 34.0, rect.center().y - g.size().y / 2.0), g, c.text);
                            painter.text(
                                pos2(rect.left() + name_w + line_w - 6.0, rect.center().y),
                                Align2::RIGHT_CENTER,
                                (row.location.line + 1).to_string(),
                                FontId::proportional(13.0),
                                c.text_muted,
                            );
                            let key = {
                                let mut h = DefaultHasher::new();
                                (&row.text, row.location.col, theme::is_light()).hash(&mut h);
                                h.finish()
                            };
                            let code = p.jobs.entry(key).or_insert_with(|| code_job(&mut p.highlighter, row, &p.name)).clone();
                            let mut code = code;
                            code.wrap = egui::text::TextWrapping {
                                max_width: rect.right() - (rect.left() + name_w + line_w + 12.0) - 8.0,
                                max_rows: 1,
                                break_anywhere: true,
                                overflow_character: Some('…'),
                            };
                            let g = ui.fonts(|f| f.layout_job(code));
                            painter.galley(pos2(rect.left() + name_w + line_w + 12.0, rect.center().y - g.size().y / 2.0), g, c.text);
                            if r.clicked() {
                                p.selected = vi;
                            }
                            if r.double_clicked() {
                                open_row = Some(row.location.clone());
                            }
                        }
                    },
                );
                p.scroll_to_selected = false;
                if visible.is_empty() {
                    ui.add_space(10.0);
                    ui.vertical_centered(|ui| ui.label(RichText::new("No usages in this scope").color(c.text_muted)));
                    ui.add_space(10.0);
                }
                if let (true, Some(&i)) = (p.preview, visible.get(p.selected)) {
                    ui.separator();
                    usage_preview(ui, &mut p.highlighter, &p.rows[i], &self.tabs, &p.name, width);
                }
                // Footer: the selected usage's folder.
                ui.separator();
                let footer = visible.get(p.selected).and_then(|&i| p.rows[i].location.path.parent()).map(|d| d.display().to_string()).unwrap_or_default();
                egui::Frame::new().inner_margin(egui::Margin { left: 14, right: 14, top: 2, bottom: 8 }).show(ui, |ui| {
                    ui.label(RichText::new(short_path(Path::new(&footer))).size(12.0).color(c.text_muted));
                });
            });
        });
        // Clicking outside closes it, like GoLand's popup.
        let outside = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|pos| !area.response.rect.contains(pos)));
        if outside && !ctx.memory(|m| m.any_popup_open()) {
            close = true;
        }
        if to_find_window {
            self.find_title = format!("Usages of {} {}  ({} usages)", p.kind, p.name, visible.len());
            self.usages = visible.iter().map(|&i| Usage { location: p.rows[i].location.clone(), preview: p.rows[i].text.clone() }).collect();
            self.show_tool_window(ToolWindow::Find);
            return;
        }
        if let Some(location) = open_row {
            self.push_nav();
            self.goto_lsp(location);
            return;
        }
        if !close {
            self.usages_popup = Some(p);
        }
    }
}

/// The row's code, syntax highlighted, with the symbol's name in bold.
fn code_job(hl: &mut Highlighter, row: &Row, name: &str) -> LayoutJob {
    let font = FontId::proportional(13.5);
    let mut job = if row.location.path.extension().is_some_and(|e| e == "go") {
        hl.layout(&row.text, font.clone(), &Decor::default())
    } else {
        highlight::plain(&row.text, font.clone(), &Decor::default())
    };
    // Bold the usage itself: the name at the reference's column.
    let start_char = (row.location.col as usize).saturating_sub(row.trim);
    let start = row.text.char_indices().nth(start_char).map_or(row.text.len(), |(b, _)| b);
    let end = (start + name.len()).min(row.text.len());
    if row.text.get(start..end) == Some(name) {
        let mut sections = Vec::new();
        for s in job.sections.drain(..) {
            let r = s.byte_range.clone();
            if r.end <= start || r.start >= end {
                sections.push(s);
                continue;
            }
            for (a, b, bold) in [(r.start, r.start.max(start), false), (r.start.max(start), r.end.min(end), true), (r.end.min(end), r.end, false)] {
                if a < b {
                    let mut part = s.clone();
                    part.byte_range = a..b;
                    if bold {
                        part.format.font_id = FontId::new(13.5, theme::semibold());
                        part.format.color = theme::p().text;
                    }
                    sections.push(part);
                }
            }
        }
        job.sections = sections;
    }
    job
}

/// Code around the selected usage (the eye toggle).
fn usage_preview(ui: &mut egui::Ui, hl: &mut Highlighter, row: &Row, tabs: &[Tab], name: &str, width: f32) {
    let c = theme::p();
    let text =
        tabs.iter().find(|t| t.path == row.location.path).map(|t| t.text.clone()).or_else(|| fs::read_to_string(&row.location.path).ok()).unwrap_or_default();
    let lines: Vec<&str> = text.split('\n').collect();
    let line = row.location.line as usize;
    let start = line.saturating_sub(4);
    let end = (start + 10).min(lines.len());
    let snippet = lines[start..end].join("\n");
    let font = FontId::monospace(12.5);
    let job = if row.location.path.extension().is_some_and(|e| e == "go") {
        hl.layout(&snippet, font.clone(), &Decor::default())
    } else {
        highlight::plain(&snippet, font.clone(), &Decor::default())
    };
    let galley = ui.fonts(|f| f.layout_job(job));
    let row_h = ui.fonts(|f| f.row_height(&font));
    let (rect, _) = ui.allocate_exact_size(vec2(width, 210.0), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, c.panel_bg);
    let text_x = rect.left() + 56.0;
    let top = rect.top() + 6.0;
    let cur_y = top + (line - start) as f32 * row_h;
    painter.rect_filled(Rect::from_min_size(pos2(rect.left(), cur_y), vec2(rect.width(), row_h)), 0.0, c.caret_row);
    let line_char: usize = lines[start..line].iter().map(|l| l.chars().count() + 1).sum();
    let a = galley.pos_from_ccursor(egui::text::CCursor::new(line_char + row.location.col as usize));
    let b = galley.pos_from_ccursor(egui::text::CCursor::new(line_char + row.location.col as usize + name.chars().count()));
    painter.rect_filled(Rect::from_min_max(pos2(text_x + a.left(), cur_y), pos2(text_x + b.left(), cur_y + row_h)), 2.0, c.search_match_current);
    for (i, n) in (start..end).enumerate() {
        painter.text(pos2(rect.left() + 44.0, top + i as f32 * row_h + row_h / 2.0), Align2::RIGHT_CENTER, (n + 1).to_string(), font.clone(), c.line_number);
    }
    painter.galley(pos2(text_x, top), galley, c.editor_text);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_declaration_kind() {
        assert_eq!(kind_of("type UserRequest struct {", "UserRequest"), "Type");
        assert_eq!(kind_of("type Store interface {", "Store"), "Interface");
        assert_eq!(kind_of("func (u *U) Save() error {", "Save"), "Method");
        assert_eq!(kind_of("func Normalize(s string) string {", "Normalize"), "Function");
        assert_eq!(kind_of("\tSave(id string) error", "Save"), "Method");
        assert_eq!(kind_of("\tName string", "Name"), "Field");
        assert_eq!(kind_of("const Max = 3", "Max"), "Constant");
    }
}
