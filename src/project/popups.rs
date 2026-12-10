//! Popups and dialogs: Search Everywhere and other pickers, intention menus,
//! rename, new file, go to line, branches, run configurations, find in files,
//! diffs and quick documentation.

use eframe::egui::{self, vec2, Color32, Id, Key, Modifiers, RichText, ScrollArea, TextStyle};

use super::panels::symbol_icon;
use super::*;
use crate::icons::{self, Icon};
use crate::runconfig::Kind as ConfigKind;
use crate::theme;

/// Arrow/Enter/Escape for popup lists, consumed before the editor sees them.
fn list_keys(ctx: &egui::Context) -> (bool, bool, bool, bool) {
    ctx.input_mut(|i| {
        (
            i.consume_key(Modifiers::NONE, Key::ArrowUp),
            i.consume_key(Modifiers::NONE, Key::ArrowDown),
            i.consume_key(Modifiers::NONE, Key::Enter),
            i.consume_key(Modifiers::NONE, Key::Escape),
        )
    })
}

fn dialog(title: &str) -> egui::Window<'_> {
    egui::Window::new(title).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_TOP, [0.0, 120.0])
}

impl Project {
    fn picker_items(&self, picker: &Picker, ctx: &egui::Context) -> Vec<PickItem> {
        let query = picker.query.to_lowercase();
        let matches = |s: &str| query.is_empty() || is_subsequence(&query, &s.to_lowercase());
        let files = || filter_files(&self.root, &self.files, &picker.query).into_iter().map(|p| PickItem::file(&self.root, p));
        let actions = || {
            crate::commands::all().into_iter().filter(|c| !query.is_empty() && c.title().to_lowercase().contains(&query)).map(|c| PickItem {
                label: c.title(),
                detail: crate::commands::shortcut_for(&c).map(|s| ctx.format_shortcut(&s)).unwrap_or_default(),
                kind: 0,
                depth: 0,
                location: Location { path: PathBuf::new(), line: 0, col: 0 },
                action: Some(c),
                config: None,
            })
        };
        match picker.kind {
            PickerKind::Structure | PickerKind::Recent | PickerKind::Choices | PickerKind::RunConfigs => {
                picker.items.iter().filter(|i| matches(&i.label)).cloned().collect()
            }
            PickerKind::Everywhere { tab, .. } => match tab {
                EverywhereTab::Files => files().collect(),
                EverywhereTab::Types | EverywhereTab::Symbols => picker.items.clone(),
                EverywhereTab::Actions => actions().collect(),
                EverywhereTab::All => {
                    let mut all: Vec<PickItem> = files().take(8).collect();
                    all.extend(picker.items.iter().take(12).cloned());
                    all.extend(actions().take(6));
                    all
                }
            },
        }
    }

    pub(super) fn picker_ui(&mut self, ctx: &egui::Context) {
        let Some(picker) = self.picker.as_mut() else {
            return;
        };
        // Search Everywhere: Tab cycles the tabs, symbol searches go to gopls.
        if let PickerKind::Everywhere { tab, request, sent } = &mut picker.kind {
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Tab)) {
                *tab = match tab {
                    EverywhereTab::All => EverywhereTab::Types,
                    EverywhereTab::Types => EverywhereTab::Files,
                    EverywhereTab::Files => EverywhereTab::Symbols,
                    EverywhereTab::Symbols => EverywhereTab::Actions,
                    EverywhereTab::Actions => EverywhereTab::All,
                };
                sent.clear();
                picker.items.clear();
            }
            let wants_symbols = matches!(tab, EverywhereTab::All | EverywhereTab::Types | EverywhereTab::Symbols);
            if wants_symbols && picker.query != *sent && !picker.query.is_empty() {
                if let Some(lsp) = &self.lsp {
                    let id = lsp.workspace_symbols(&picker.query);
                    self.pending.insert(id, LspRequest::WorkspaceSymbols);
                    *request = Some(id);
                    sent.clone_from(&picker.query);
                }
            }
        }
        let picker = self.picker.as_ref().expect("picker");
        let visible = self.picker_items(picker, ctx);
        let picker = self.picker.as_mut().expect("picker");
        let (up, down, enter, escape) = list_keys(ctx);
        if up {
            picker.selected = picker.selected.saturating_sub(1);
        }
        if down {
            picker.selected = (picker.selected + 1).min(visible.len().saturating_sub(1));
        }
        let mut open = enter.then(|| visible.get(picker.selected).cloned()).flatten();
        let mut close = escape;
        let response = egui::Window::new(&picker.title)
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_TOP, [0.0, 90.0])
            .fixed_size([680.0, 440.0])
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if let PickerKind::Everywhere { tab, .. } = &mut picker.kind {
                        for (t, label) in [
                            (EverywhereTab::All, "All"),
                            (EverywhereTab::Types, "Types"),
                            (EverywhereTab::Files, "Files"),
                            (EverywhereTab::Symbols, "Symbols"),
                            (EverywhereTab::Actions, "Actions"),
                        ] {
                            if ui.selectable_label(*tab == t, label).clicked() {
                                *tab = t;
                                picker.items.clear();
                                picker.focus = true;
                            }
                        }
                    } else {
                        ui.label(RichText::new(&picker.title).family(theme::semibold()));
                    }
                });
                ui.add_space(4.0);
                let response =
                    ui.add(egui::TextEdit::singleline(&mut picker.query).hint_text("Type to search").desired_width(f32::INFINITY).margin(vec2(8.0, 6.0)));
                if picker.focus {
                    response.request_focus();
                    picker.focus = false;
                }
                if response.changed() {
                    picker.selected = 0;
                }
                ui.add_space(4.0);
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for (i, item) in visible.iter().enumerate() {
                        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), egui::Sense::click());
                        let painter = ui.painter();
                        if i == picker.selected {
                            painter.rect_filled(rect, 5.0, theme::p().selection);
                        } else if r.hovered() {
                            painter.rect_filled(rect, 5.0, theme::overlay(10));
                        }
                        let x = rect.left() + 8.0 + item.depth as f32 * 16.0;
                        let icon_rect = egui::Rect::from_center_size(egui::pos2(x + 8.0, rect.center().y), vec2(15.0, 15.0));
                        match (&item.action, item.config, item.kind) {
                            (Some(_), _, _) => icons::paint(painter, icon_rect, Icon::Settings, theme::p().text_muted),
                            (_, Some(_), _) => icons::paint(painter, icon_rect, Icon::Run, theme::p().green),
                            (_, _, 0) => icons::paint(painter, icon_rect, icons::file_icon(&item.label), Color32::WHITE),
                            (_, _, kind) => {
                                let (icon, color) = symbol_icon(kind);
                                icons::paint(painter, icon_rect, icon, color);
                            }
                        }
                        let label = egui::WidgetText::from(RichText::new(&item.label).color(theme::p().text)).into_galley(
                            ui,
                            Some(egui::TextWrapMode::Truncate),
                            rect.width() * 0.6,
                            TextStyle::Body,
                        );
                        let label_width = label.size().x;
                        painter.galley(egui::pos2(x + 24.0, rect.center().y - label.size().y / 2.0), label, theme::p().text);
                        let detail = egui::WidgetText::from(RichText::new(&item.detail).color(theme::p().text_muted)).into_galley(
                            ui,
                            Some(egui::TextWrapMode::Truncate),
                            (rect.right() - x - label_width - 40.0).max(0.0),
                            TextStyle::Body,
                        );
                        painter.galley(egui::pos2(x + 24.0 + label_width + 12.0, rect.center().y - detail.size().y / 2.0), detail, theme::p().text_muted);
                        if i == picker.selected && (up || down) {
                            r.scroll_to_me(None);
                        }
                        if r.clicked() {
                            open = Some(item.clone());
                        }
                    }
                });
            });
        if response.is_some_and(|r| r.response.clicked_elsewhere()) {
            close = true;
        }
        if close || open.is_some() {
            self.picker = None;
        }
        let Some(item) = open else {
            return;
        };
        if let Some(command) = item.action {
            self.requests.push(command);
        } else if let Some(config) = item.config {
            self.run_config(config, ctx);
        } else if item.kind == 0 && item.location.line == 0 && item.location.col == 0 {
            self.open_file(item.location.path);
        } else {
            self.push_nav();
            self.goto_lsp(item.location);
        }
    }

    pub(super) fn code_action_menu_ui(&mut self, ctx: &egui::Context) {
        let Some(menu) = self.code_actions.as_mut() else {
            return;
        };
        let (up, down, enter, escape) = list_keys(ctx);
        if up {
            menu.selected = menu.selected.saturating_sub(1);
        }
        if down {
            menu.selected = (menu.selected + 1).min(menu.items.len() - 1);
        }
        let mut chosen = enter.then_some(menu.selected);
        let area = egui::Area::new(Id::new("sleepgo-code-actions")).order(egui::Order::Foreground).fixed_pos(menu.pos).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_min_width(320.0);
                ui.label(RichText::new(menu.title).small().color(theme::p().text_muted));
                for (i, item) in menu.items.iter().enumerate() {
                    let title = match item {
                        MenuItem::Lsp(_) => RichText::new(item.title()),
                        MenuItem::Local(_) => RichText::new(item.title()).color(theme::p().function_call),
                    };
                    if ui.selectable_label(i == menu.selected, title).clicked() {
                        chosen = Some(i);
                    }
                }
            });
        });
        if let Some(i) = chosen {
            if let Some(mut menu) = self.code_actions.take() {
                let item = menu.items.swap_remove(i);
                self.run_menu_item(&menu.path, item);
            }
        } else if escape || area.response.clicked_elsewhere() {
            self.code_actions = None;
        }
    }

    pub(super) fn rename_ui(&mut self, ctx: &egui::Context) {
        let Some(d) = self.rename.as_mut() else {
            return;
        };
        let (enter, escape) = ctx.input_mut(|i| (i.consume_key(Modifiers::NONE, Key::Enter), i.consume_key(Modifiers::NONE, Key::Escape)));
        let (mut submit, mut cancel) = (enter, escape);
        dialog("Rename").show(ctx, |ui| {
            ui.label("Rename symbol and all its usages to:");
            let response = ui.add(egui::TextEdit::singleline(&mut d.name).desired_width(340.0));
            if d.focus {
                response.request_focus();
                d.focus = false;
            }
            ui.horizontal(|ui| {
                submit |= ui.add(egui::Button::new(RichText::new("Refactor").color(Color32::WHITE)).fill(theme::p().accent)).clicked();
                cancel |= ui.button("Cancel").clicked();
            });
        });
        if submit {
            let Some(d) = self.rename.take() else {
                return;
            };
            let valid = d.name.chars().next().is_some_and(|c| c == '_' || c.is_alphabetic()) && d.name.chars().all(textpos::is_ident);
            if !valid {
                self.status = format!("'{}' is not a valid Go identifier", d.name);
                return;
            }
            let i = self.tabs.iter().position(|t| t.path == d.path);
            if let (Some(i), Some(lsp)) = (i, &self.lsp) {
                let (line, col) = textpos::char_to_lsp(&self.tabs[i].text, d.idx);
                let id = lsp.rename(&d.path, line, col, &d.name);
                self.pending.insert(id, LspRequest::Rename);
            }
        } else if cancel {
            self.rename = None;
        }
    }

    pub(super) fn new_item_ui(&mut self, ctx: &egui::Context) {
        let Some(d) = self.new_item.as_mut() else {
            return;
        };
        let (enter, escape) = ctx.input_mut(|i| (i.consume_key(Modifiers::NONE, Key::Enter), i.consume_key(Modifiers::NONE, Key::Escape)));
        let (mut submit, mut cancel) = (enter, escape);
        let title = if d.kind == NewKind::Directory { "New Directory" } else { "New Go File" };
        let location = rel(&self.root, &d.dir);
        dialog(title).show(ctx, |ui| {
            ui.label(RichText::new(format!("in /{location}")).color(theme::p().text_muted));
            let response = ui.add(egui::TextEdit::singleline(&mut d.name).hint_text("Name").desired_width(340.0));
            if d.focus {
                response.request_focus();
                d.focus = false;
            }
            if d.kind != NewKind::Directory {
                ui.horizontal(|ui| {
                    ui.radio_value(&mut d.kind, NewKind::GoFile, "Empty file");
                    ui.radio_value(&mut d.kind, NewKind::GoApplication, "Simple application");
                    ui.radio_value(&mut d.kind, NewKind::GoTest, "Test");
                });
            }
            if let Some(error) = &d.error {
                ui.colored_label(theme::p().red, error);
            }
            ui.horizontal(|ui| {
                submit |= ui.add(egui::Button::new(RichText::new("Create").color(Color32::WHITE)).fill(theme::p().accent)).clicked();
                cancel |= ui.button("Cancel").clicked();
            });
        });
        if submit {
            match create_new_item(d) {
                Ok((path, cursor)) => {
                    self.new_item = None;
                    self.rescan();
                    self.git.refresh(ctx);
                    if let Some(cursor) = cursor {
                        if let Some(i) = self.open_file(path) {
                            self.tabs[i].jump(cursor);
                        }
                    }
                }
                Err(error) => d.error = Some(error),
            }
        } else if cancel {
            self.new_item = None;
        }
    }

    pub(super) fn goto_line_ui(&mut self, ctx: &egui::Context) {
        let Some(input) = self.goto_line.as_mut() else {
            return;
        };
        let (enter, escape) = ctx.input_mut(|i| (i.consume_key(Modifiers::NONE, Key::Enter), i.consume_key(Modifiers::NONE, Key::Escape)));
        dialog("Go to Line:Column").show(ctx, |ui| {
            let r = ui.add(egui::TextEdit::singleline(input).desired_width(220.0));
            r.request_focus();
        });
        if enter {
            let mut parts = input.split(':').map(|p| p.trim().parse::<u32>().ok());
            let line = parts.next().flatten().unwrap_or(1).max(1) - 1;
            let col = parts.next().flatten().unwrap_or(1).max(1) - 1;
            self.goto_line = None;
            if let Some(i) = self.active {
                let idx = textpos::lsp_to_char(&self.tabs[i].text, line, col);
                self.push_nav();
                self.tabs[i].jump(idx);
            }
        } else if escape {
            self.goto_line = None;
        }
    }

    pub(super) fn new_branch_ui(&mut self, ctx: &egui::Context) {
        let Some(name) = self.new_branch.as_mut() else {
            return;
        };
        let (enter, escape) = ctx.input_mut(|i| (i.consume_key(Modifiers::NONE, Key::Enter), i.consume_key(Modifiers::NONE, Key::Escape)));
        let (mut submit, mut cancel) = (enter, escape);
        dialog("Create New Branch").show(ctx, |ui| {
            ui.add(egui::TextEdit::singleline(name).hint_text("New branch name").desired_width(320.0)).request_focus();
            ui.horizontal(|ui| {
                submit |= ui.add(egui::Button::new(RichText::new("Create").color(Color32::WHITE)).fill(theme::p().accent)).clicked();
                cancel |= ui.button("Cancel").clicked();
            });
        });
        if submit {
            let name = name.trim().to_owned();
            self.new_branch = None;
            if !name.is_empty() {
                self.git.run(vec!["checkout".into(), "-b".into(), name], ctx);
            }
        } else if cancel {
            self.new_branch = None;
        }
    }

    pub(super) fn config_editor_ui(&mut self, ctx: &egui::Context) {
        let Some(editor) = self.config_editor.as_mut() else {
            return;
        };
        let (mut ok, mut cancel) = (false, ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)));
        egui::Window::new("Run/Debug Configurations")
            .collapsible(false)
            .resizable(false)
            .fixed_size([720.0, 380.0])
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(220.0);
                        ui.horizontal(|ui| {
                            if ui.small_button("+ Go Build").clicked() {
                                editor.configs.push(RunConfig::app("."));
                                editor.selected = editor.configs.len() - 1;
                            }
                            if ui.small_button("+ Go Test").clicked() {
                                editor.configs.push(RunConfig::tests("./..."));
                                editor.selected = editor.configs.len() - 1;
                            }
                            if ui.small_button("−").clicked() && editor.configs.len() > 1 {
                                editor.configs.remove(editor.selected);
                                editor.selected = editor.selected.min(editor.configs.len() - 1);
                            }
                        });
                        ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                            for (i, c) in editor.configs.iter().enumerate() {
                                if ui.selectable_label(i == editor.selected, &c.name).clicked() {
                                    editor.selected = i;
                                }
                            }
                        });
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        let Some(c) = editor.configs.get_mut(editor.selected) else {
                            return;
                        };
                        egui::Grid::new("config-grid").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                            ui.label("Name:");
                            ui.add(egui::TextEdit::singleline(&mut c.name).desired_width(380.0));
                            ui.end_row();
                            ui.label("Kind:");
                            let current = match &c.kind {
                                ConfigKind::Package => "Go Build",
                                ConfigKind::Test { .. } => "Go Test",
                                ConfigKind::Benchmark { .. } => "Go Benchmark",
                            };
                            egui::ComboBox::from_id_salt("config-kind").selected_text(current).show_ui(ui, |ui| {
                                let pattern = match &c.kind {
                                    ConfigKind::Test { pattern } | ConfigKind::Benchmark { pattern } => pattern.clone(),
                                    ConfigKind::Package => String::new(),
                                };
                                if ui.selectable_label(current == "Go Build", "Go Build").clicked() {
                                    c.kind = ConfigKind::Package;
                                }
                                if ui.selectable_label(current == "Go Test", "Go Test").clicked() {
                                    c.kind = ConfigKind::Test { pattern: pattern.clone() };
                                }
                                if ui.selectable_label(current == "Go Benchmark", "Go Benchmark").clicked() {
                                    c.kind = ConfigKind::Benchmark { pattern };
                                }
                            });
                            ui.end_row();
                            ui.label("Package:");
                            ui.add(egui::TextEdit::singleline(&mut c.package).desired_width(380.0));
                            ui.end_row();
                            if let ConfigKind::Test { pattern } | ConfigKind::Benchmark { pattern } = &mut c.kind {
                                ui.label("Pattern:");
                                ui.add(egui::TextEdit::singleline(pattern).hint_text("^TestName$").desired_width(380.0));
                                ui.end_row();
                            }
                            ui.label("Program arguments:");
                            ui.add(egui::TextEdit::singleline(&mut c.args).desired_width(380.0));
                            ui.end_row();
                            ui.label("Environment:");
                            ui.add(egui::TextEdit::singleline(&mut c.env).hint_text("KEY=value OTHER=1").desired_width(380.0));
                            ui.end_row();
                        });
                        ui.add_space(8.0);
                        ui.label(RichText::new(format!("go {}", c.go_args().join(" "))).monospace().color(theme::p().text_muted));
                    });
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    ok = ui.add(egui::Button::new(RichText::new("OK").color(Color32::WHITE)).fill(theme::p().accent)).clicked();
                    cancel |= ui.button("Cancel").clicked();
                });
            });
        if ok {
            if let Some(editor) = self.config_editor.take() {
                self.selected_config = editor.selected.min(editor.configs.len().saturating_sub(1));
                self.configs = editor.configs;
            }
        } else if cancel {
            self.config_editor = None;
        }
    }

    pub(super) fn diff_ui(&mut self, ctx: &egui::Context) {
        let Some(view) = &self.diff else {
            return;
        };
        let mut open = true;
        let name = view.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        egui::Window::new(format!("Diff: {name}"))
            .collapsible(false)
            .open(&mut open)
            .default_size([980.0, 600.0])
            .show(ctx, |ui| crate::diff::side_by_side(ui, &view.rows, &view.titles.0, &view.titles.1));
        if !open {
            self.diff = None;
        }
    }

    /// GoLand's File Cache Conflict: the file changed on disk while its tab has edits.
    pub(super) fn conflict_ui(&mut self, ctx: &egui::Context) {
        let Some(path) = self.conflict.clone() else {
            return;
        };
        let Some(i) = self.tabs.iter().position(|t| t.path == path) else {
            self.conflict = None;
            return;
        };
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let (mut load, mut keep, mut show) = (false, false, false);
        egui::Window::new(format!("File Cache Conflict {name}")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(
            ctx,
            |ui| {
                ui.label(format!("Changes have been made to '{name}' in memory and on disk."));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    load = ui.button("Load File System Changes").clicked();
                    keep = ui.button("Keep Memory Changes").clicked();
                    show = ui.button("Show Difference").clicked();
                });
            },
        );
        let disk = fs::read_to_string(&path);
        if load {
            match disk {
                Ok(disk) => self.load_from_disk(i, disk),
                Err(_) => self.conflict = None,
            }
        } else if keep {
            // The edits stay; the next save writes them over the file.
            self.conflict = None;
        } else if show {
            let disk = disk.unwrap_or_default();
            let rows = crate::diff::rows(&disk, &self.tabs[i].text);
            self.diff = Some(DiffView { path, titles: ("File system content".to_owned(), "Memory content".to_owned()), rows });
        }
    }

    pub(super) fn history_ui(&mut self, ctx: &egui::Context) {
        let Some(view) = self.history.as_mut() else {
            return;
        };
        let mut open = true;
        let mut revert = None;
        let name = view.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let current = self.tabs.iter().find(|t| t.path == view.path).map(|t| t.text.clone()).unwrap_or_default();
        egui::Window::new(format!("Local History: {name}")).collapsible(false).open(&mut open).default_size([1080.0, 620.0]).show(ctx, |ui| {
            if view.revisions.is_empty() {
                ui.label(RichText::new("No local history for this file yet. It is recorded when you open and save files.").color(theme::p().text_muted));
                return;
            }
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(230.0);
                    ScrollArea::vertical().id_salt("history-list").show(ui, |ui| {
                        for (i, rev) in view.revisions.iter().enumerate() {
                            let label = if rev.label.is_empty() { rev.age() } else { format!("{}  ·  {}", rev.age(), rev.label) };
                            if ui.selectable_label(i == view.selected, label).clicked() && i != view.selected {
                                view.selected = i;
                                view.rows = crate::diff::rows(&rev.text(), &current);
                            }
                        }
                    });
                    ui.add_space(8.0);
                    if ui.button("Revert").on_hover_text("Replace the file with this revision").clicked() {
                        revert = view.revisions.get(view.selected).map(Revision::text);
                    }
                });
                ui.separator();
                ui.vertical(|ui| crate::diff::side_by_side(ui, &view.rows, "Revision", "Current"));
            });
        });
        if let Some(text) = revert {
            let path = view.path.clone();
            if let Some(i) = self.tabs.iter().position(|t| t.path == path) {
                localhistory::record(&path, &self.tabs[i].text, "Before revert");
                self.tabs[i].snippet = None;
                self.tabs[i].set_text(text);
                self.notify_change(i);
                self.status = "Reverted from Local History".to_owned();
            }
            open = false;
        }
        if !open {
            self.history = None;
        }
    }

    pub(super) fn quick_doc_ui(&mut self, ui: &egui::Ui) {
        let Some(doc) = &self.quick_doc else {
            return;
        };
        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.quick_doc = None;
            return;
        }
        let Some(anchor) = self.tabs.iter().find(|t| t.path == doc.path).and_then(|t| t.cursor_rect) else {
            return;
        };
        egui::Area::new(Id::new("sleepgo-quick-doc")).order(egui::Order::Foreground).fixed_pos(anchor.left_bottom() + vec2(0.0, 4.0)).show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).fill(theme::p().popup_bg).show(ui, |ui| {
                ui.set_max_width(640.0);
                ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                    crate::editor::doc_ui(ui, &doc.text);
                });
            });
        });
    }
}
