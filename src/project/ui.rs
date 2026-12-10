//! Window layout in GoLand's New UI style: tool window stripes, rounded
//! "islands" for the editor and tool windows, editor tabs and the status bar.

use eframe::egui::{self, vec2, Align, Color32, FontId, Id, Key, Layout, Margin, Modifiers, Rect, RichText, Sense, Stroke};

use super::*;
use crate::icons::{self, Icon};
use crate::theme;
use crate::toolwindow::{LEFT_BOTTOM, LEFT_TOP, RIGHT};

const STRIPE_WIDTH: f32 = 44.0;
const GAP: i8 = 6;

fn island(margin: Margin) -> egui::Frame {
    theme::island().outer_margin(margin)
}

impl Project {
    /// Draws the project window. Returns commands for the app to run.
    pub fn ui(&mut self, ctx: &egui::Context, settings: &Settings) -> Vec<Command> {
        self.settings = settings.clone();
        self.poll(ctx);
        // Popups and dialogs take their keys before the editor does.
        self.code_action_menu_ui(ctx);
        self.picker_ui(ctx);
        self.rename_ui(ctx);
        self.new_item_ui(ctx);
        self.goto_line_ui(ctx);
        self.new_branch_ui(ctx);
        self.config_editor_ui(ctx);
        self.find_popup_ui(ctx);
        self.usages_popup_ui(ctx);
        self.switcher_ui(ctx);
        self.diff_ui(ctx);
        self.history_ui(ctx);
        self.conflict_ui(ctx);
        self.merge_ui(ctx);
        if self.diagram.open {
            if let Some(file) = self.diagram.ui(ctx) {
                self.open_file(file);
            }
        }

        self.status_bar(ctx);
        self.stripes(ctx);

        if let Some(tw) = self.left {
            egui::SidePanel::left(self.ui_id().with("tool-left"))
                .show_separator_line(false)
                .resizable(true)
                .default_width(300.0)
                .min_width(180.0)
                .frame(island(Margin { left: 0, right: GAP, top: 0, bottom: GAP }))
                .show(ctx, |ui| self.tool_window_ui(ui, tw));
        }
        if let Some(tw) = self.right {
            egui::SidePanel::right(self.ui_id().with("tool-right"))
                .show_separator_line(false)
                .resizable(true)
                .default_width(460.0)
                .min_width(240.0)
                .frame(island(Margin { left: GAP, right: 0, top: 0, bottom: GAP }))
                .show(ctx, |ui| self.tool_window_ui(ui, tw));
        }
        if let Some(tw) = self.bottom {
            egui::TopBottomPanel::bottom(self.ui_id().with("tool-bottom"))
                .show_separator_line(false)
                .resizable(true)
                .default_height(280.0)
                .min_height(120.0)
                .frame(island(Margin { left: 0, right: 0, top: GAP, bottom: GAP }))
                .show(ctx, |ui| self.tool_window_ui(ui, tw));
        }
        egui::CentralPanel::default().frame(island(Margin { left: 0, right: 0, top: 0, bottom: 0 }).inner_margin(Margin::symmetric(0, 4))).show(ctx, |ui| {
            // Own ids per project, so two project windows don't share scroll or tab state.
            ui.push_id(self.ui_id(), |ui| {
                if self.go_missing() {
                    self.goroot_banner(ui);
                }
                self.editor_area(ui)
            })
        });

        std::mem::take(&mut self.requests)
    }

    /// Branch and run widgets for the main toolbar.
    pub fn toolbar_left(&mut self, ui: &mut egui::Ui) {
        if !self.git.is_repo {
            return;
        }
        let branch = self.git.branch.clone().unwrap_or_else(|| "HEAD".to_owned());
        // With several repositories the widget names the current one (the active file's).
        let label = if self.git.repos().len() > 1 { format!("{} / {branch}", self.git.repo_name()) } else { branch.clone() };
        let mut run = None;
        let response = egui::menu::menu_custom_button(ui, toolbar_button(&label), |ui| {
            ui.set_min_width(240.0);
            for command in [Command::UpdateProject, Command::Commit, Command::Push, Command::NewBranch] {
                if menu_entry(ui, &command) {
                    run = Some(command);
                }
            }
            ui.separator();
            ui.label(RichText::new("Local Branches").small().color(theme::p().text_muted));
            for b in self.git.branches.clone() {
                let current = Some(&b) == self.git.branch.as_ref();
                let label = if current { format!("✓  {b}") } else { format!("     {b}") };
                let r = ui.button(label).on_hover_text("Click to check out · right-click to copy the name");
                if r.clicked() && !current {
                    self.save_all();
                    self.git.run(vec!["checkout".into(), b.clone()], ui.ctx());
                    self.status = format!("Checking out {b}…");
                    ui.close_menu();
                }
                if r.secondary_clicked() {
                    ui.ctx().copy_text(b.clone());
                    self.status = format!("Copied branch name {b}");
                    ui.close_menu();
                }
            }
        });
        response.response.context_menu(|ui| {
            if ui.button("Copy Branch Name").clicked() {
                ui.ctx().copy_text(branch.clone());
                ui.close_menu();
            }
        });
        paint_button_icon(ui, &response.response, Icon::Branch);
        // GoLand's Merge/Rebase widget while a merge is in progress.
        if self.git.merge().is_some() {
            let resolve = self.merge_has_conflicts();
            let hint = if resolve { "Resolve Conflicts…" } else { "Commit merge" };
            if conflicts::widget_button(ui, Icon::ApplyNonConflictsLeft, conflicts::WIDGET_GREEN, hint).clicked() {
                run = Some(if resolve { Command::ResolveConflicts } else { Command::CommitMerge });
            }
            if conflicts::widget_button(ui, Icon::Abort, conflicts::WIDGET_RED, "Abort Merge").clicked() {
                run = Some(Command::AbortMerge);
            }
        }
        if let Some(command) = run {
            self.execute(command, ui.ctx());
        }
    }

    pub fn toolbar_right(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let running = self.runner.is_running() || self.debugger.as_ref().is_some_and(Debugger::is_active);
        let stop = icons::button(ui, Icon::Stop, if running { theme::p().red } else { theme::p().text_disabled }, 28.0, false).on_hover_text("Stop  ⌘F2");
        if stop.clicked() && running {
            self.execute(Command::Stop, &ctx);
        }
        if icons::button(ui, Icon::Debug, theme::p().green, 28.0, false).on_hover_text("Debug  ⌃D").clicked() {
            self.execute(Command::Debug, &ctx);
        }
        if icons::button(ui, Icon::Run, theme::p().green, 28.0, false).on_hover_text("Run  ⌃R").clicked() {
            self.execute(Command::Run, &ctx);
        }
        let name = self.configs.get(self.selected_config).map(|c| c.name.clone()).unwrap_or_default();
        let mut chosen = None;
        let mut edit = false;
        let response = egui::menu::menu_custom_button(ui, toolbar_button(&name), |ui| {
            ui.set_min_width(260.0);
            for (i, c) in self.configs.iter().enumerate() {
                if ui.selectable_label(i == self.selected_config, &c.name).clicked() {
                    chosen = Some(i);
                    ui.close_menu();
                }
            }
            ui.separator();
            if ui.button("Edit Configurations…").clicked() {
                edit = true;
                ui.close_menu();
            }
        });
        let icon = if self.configs.get(self.selected_config).is_some_and(RunConfig::is_test) { Icon::Check } else { Icon::Run };
        paint_button_icon(ui, &response.response, icon);
        if let Some(i) = chosen {
            self.selected_config = i;
        }
        if edit {
            self.execute(Command::EditConfigurations, &ctx);
        }
    }

    fn stripes(&mut self, ctx: &egui::Context) {
        let frame = egui::Frame::new().fill(theme::p().main_bg).inner_margin(Margin { left: 6, right: 6, top: 2, bottom: GAP });
        let mut clicked = None;
        let button = |ui: &mut egui::Ui, tw: ToolWindow, active: bool, clicked: &mut Option<ToolWindow>| {
            let shortcut = crate::commands::shortcut_for(&Command::Activate(tw)).map(|s| format!("  {}", ui.ctx().format_shortcut(&s))).unwrap_or_default();
            let r = icons::button(ui, tw.icon(), theme::p().text_muted, 32.0, active).on_hover_text(format!("{}{shortcut}", tw.title()));
            if r.clicked() {
                *clicked = Some(tw);
            }
        };
        egui::SidePanel::left(self.ui_id().with("stripe-left")).show_separator_line(false).exact_width(STRIPE_WIDTH).resizable(false).frame(frame).show(
            ctx,
            |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                for tw in LEFT_TOP {
                    button(ui, tw, self.left == Some(tw), &mut clicked);
                }
                ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                    for tw in LEFT_BOTTOM.iter().rev() {
                        button(ui, *tw, self.bottom == Some(*tw), &mut clicked);
                    }
                });
            },
        );
        egui::SidePanel::right(self.ui_id().with("stripe-right")).show_separator_line(false).exact_width(STRIPE_WIDTH).resizable(false).frame(frame).show(
            ctx,
            |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                for tw in RIGHT {
                    button(ui, tw, self.right == Some(tw), &mut clicked);
                }
            },
        );
        if let Some(tw) = clicked {
            self.activate_tool_window(tw, ctx, true);
        }
    }

    fn tool_window_ui(&mut self, ui: &mut egui::Ui, tw: ToolWindow) {
        let hide = ui
            .horizontal(|ui| {
                ui.add_space(6.0);
                ui.label(RichText::new(tw.title()).family(theme::semibold()).color(theme::p().text));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let r = icons::button(ui, Icon::Hide, theme::p().text_muted, 24.0, false);
                    self.tool_window_actions(ui, tw);
                    r.on_hover_text("Hide").clicked()
                })
                .inner
            })
            .inner;
        ui.add_space(2.0);
        if hide {
            match tw.side() {
                Side::Left => self.left = None,
                Side::Bottom => self.bottom = None,
                Side::Right => self.right = None,
            }
            return;
        }
        match tw {
            ToolWindow::Project => self.project_tree_ui(ui),
            ToolWindow::Commit => self.commit_ui(ui),
            ToolWindow::Structure => self.structure_ui(ui),
            ToolWindow::Bookmarks => self.bookmarks_ui(ui),
            ToolWindow::Run => self.run_ui(ui),
            ToolWindow::Debug => self.debug_ui(ui),
            ToolWindow::Problems => self.problems_ui(ui),
            ToolWindow::Terminal => self.terminal_ui(ui),
            ToolWindow::Git => self.git_ui(ui),
            ToolWindow::Find => self.find_ui(ui),
            ToolWindow::Todo => self.todo_ui(ui),
            ToolWindow::Database => self.database.ui(ui, &self.root),
            ToolWindow::Docker => self.docker.ui(ui, &self.root),
            ToolWindow::Kubernetes => self.kube.ui(ui),
            ToolWindow::HttpClient => self.http.ui(ui),
            ToolWindow::AiChat => {
                let file = self.active.map(|i| self.tabs[i].path.clone());
                if let Some(command) = self.ai.ui(ui, Some(&self.root), file.as_deref()) {
                    self.requests.push(command);
                }
            }
            ToolWindow::Profiler => self.profiler_ui(ui),
        }
    }

    /// GoLand's "GOROOT is not defined" editor banner.
    fn goroot_banner(&mut self, ui: &mut egui::Ui) {
        let fill = if theme::is_light() { Color32::from_rgb(255, 244, 214) } else { Color32::from_rgb(68, 58, 34) };
        egui::Frame::new().fill(fill).corner_radius(6).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("GOROOT is not defined").color(theme::p().text));
                ui.add_space(12.0);
                if ui.link("Setup GOROOT").clicked() {
                    self.requests.push(Command::SetupGoroot);
                }
                if ui.link("Download Go SDK…").clicked() {
                    self.requests.push(Command::SetupGoroot);
                }
            });
        });
    }

    /// Git author in the status bar; click to change it.
    fn git_user_widget(&mut self, ui: &mut egui::Ui) {
        if !self.git.is_repo {
            return;
        }
        let (name, email) = self.git_user.clone();
        let shown = if name.is_empty() { "No Git author".to_owned() } else { name.clone() };
        let r = ui.add(egui::Label::new(RichText::new(format!("👤 {shown}")).color(theme::p().text_muted).size(12.0)).sense(Sense::click()));
        let r = r.on_hover_text(format!("Git author for commits in this project\n{name} <{email}>\nClick to change"));
        let id = Id::new(("git-user", &self.root));
        if r.clicked() {
            self.git_user_edit = Some((name, email));
            ui.memory_mut(|m| m.open_popup(id));
        }
        let mut save: Option<bool> = None;
        egui::popup::popup_above_or_below_widget(ui, id, &r, egui::AboveOrBelow::Above, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
            ui.set_min_width(320.0);
            if let Some((name, email)) = &mut self.git_user_edit {
                ui.label(RichText::new("Git Author").family(theme::semibold()));
                egui::Grid::new("git-user-grid").num_columns(2).show(ui, |ui| {
                    ui.label("Name:");
                    ui.text_edit_singleline(name);
                    ui.end_row();
                    ui.label("Email:");
                    ui.text_edit_singleline(email);
                    ui.end_row();
                });
                ui.horizontal(|ui| {
                    if ui.button("Save for This Repository").clicked() {
                        save = Some(false);
                    }
                    if ui.button("Save Globally").clicked() {
                        save = Some(true);
                    }
                });
            }
        });
        if let (Some(global), Some((name, email))) = (save, self.git_user_edit.take()) {
            match git::set_user(&self.root, global, name.trim(), email.trim()) {
                Ok(()) => self.status = format!("Git author set to {} <{}>", name.trim(), email.trim()),
                Err(e) => self.status = format!("Cannot set Git author: {}", e.trim()),
            }
            self.git_user = git::user(&self.root);
            ui.memory_mut(|m| m.close_popup());
        }
    }

    fn status_bar(&mut self, ctx: &egui::Context) {
        let frame = egui::Frame::new().fill(theme::p().main_bg).inner_margin(Margin { left: 12, right: 12, top: 0, bottom: 2 });
        egui::TopBottomPanel::bottom(self.ui_id().with("status")).show_separator_line(false).exact_height(24.0).frame(frame).show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let muted = |s: &str| RichText::new(s).color(theme::p().text_muted).size(12.0);
                // Navigation bar: project › dirs › file › symbol.
                let mut crumbs = vec![self.name()];
                if let Some(tab) = self.active.map(|i| &self.tabs[i]) {
                    crumbs.extend(rel(&self.root, &tab.path).split('/').map(str::to_owned));
                    if tab.is_go() {
                        let byte = textpos::char_to_byte(&tab.text, tab.cursor);
                        crumbs.extend(highlight::scope_path(&tab.text, byte));
                    }
                }
                for (i, c) in crumbs.iter().enumerate() {
                    if i > 0 {
                        ui.label(muted("›"));
                    }
                    ui.label(muted(c));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    self.git_user_widget(ui);
                    if !self.go_version.is_empty() {
                        ui.label(muted(&self.go_version));
                    } else {
                        let r = ui.add(egui::Label::new(RichText::new("⚠ GOROOT is not defined").color(theme::p().yellow).size(12.0)).sense(Sense::click()));
                        if r.on_hover_text("Setup GOROOT").clicked() {
                            self.requests.push(Command::SetupGoroot);
                        }
                    }
                    if let Some(tab) = self.active.map(|i| &self.tabs[i]) {
                        ui.label(muted("Tab"));
                        ui.label(muted("UTF-8"));
                        ui.label(muted("LF"));
                        let (line, col) = textpos::char_to_lsp(&tab.text, tab.cursor);
                        ui.label(muted(&format!("{}:{}", line + 1, col + 1)));
                    }
                    let busy = self.runner.is_running() || self.git.busy > 0 || self.lsp_status.ends_with('…');
                    if busy {
                        ui.add(egui::Spinner::new().size(12.0));
                    }
                    if !self.status.is_empty() {
                        ui.label(muted(&self.status));
                    } else {
                        ui.label(muted(&self.lsp_status));
                    }
                });
            });
        });
    }

    fn editor_area(&mut self, ui: &mut egui::Ui) {
        if self.panes.len() == 1 {
            self.editor_pane(ui, 0);
            return;
        }
        // Panes side by side with draggable dividers between them.
        const DIVIDER: f32 = 6.0;
        let rect = ui.available_rect_before_wrap();
        ui.allocate_rect(rect, Sense::hover());
        let n = self.panes.len();
        let usable = (rect.width() - DIVIDER * (n - 1) as f32).max(100.0);
        let total: f32 = self.panes.iter().map(|p| p.weight).sum();
        let mut x = rect.left();
        for p in 0..n {
            let w = usable * self.panes[p].weight / total;
            let pane_rect = Rect::from_min_size(egui::pos2(x, rect.top()), vec2(w, rect.height()));
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(pane_rect).layout(Layout::top_down(Align::Min)));
            child.set_clip_rect(pane_rect.intersect(ui.clip_rect()));
            self.editor_pane(&mut child, p);
            x += w;
            if p + 1 < n {
                let divider = Rect::from_min_size(egui::pos2(x, rect.top()), vec2(DIVIDER, rect.height()));
                let r = ui.interact(divider, Id::new(("pane-divider", p)), Sense::drag()).on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
                let color = if r.hovered() || r.dragged() { theme::p().accent } else { theme::p().main_bg };
                ui.painter().vline(divider.center().x, divider.y_range(), Stroke::new(if r.hovered() { 2.0_f32 } else { 1.0 }, color));
                if r.dragged() {
                    // Move width between the two neighbors, keeping a minimum size.
                    let dw = r.drag_delta().x / usable * total;
                    let min = total * 0.08;
                    let (a, b) = (self.panes[p].weight, self.panes[p + 1].weight);
                    let dw = dw.clamp(min - a, b - min);
                    self.panes[p].weight = a + dw;
                    self.panes[p + 1].weight = b - dw;
                }
                x += DIVIDER;
            }
        }
    }

    /// The tab shown in `pane`.
    fn pane_tab(&self, pane: usize) -> Option<usize> {
        if pane == self.focus_pane {
            self.active
        } else {
            self.panes.get(pane).and_then(|p| p.tab)
        }
    }

    fn pane_focused(&self, pane: usize) -> bool {
        pane == self.focus_pane
    }

    fn set_pane_tab(&mut self, pane: usize, i: usize) {
        if self.pane_focused(pane) {
            self.active = Some(i);
        } else if let Some(p) = self.panes.get_mut(pane) {
            p.tab = Some(i);
        }
    }

    fn editor_pane(&mut self, ui: &mut egui::Ui, pane: usize) {
        self.tab_bar(ui, pane);
        let Some(i) = self.pane_tab(pane) else {
            empty_editor(ui);
            return;
        };
        let focused = self.pane_focused(pane);
        if focused && self.find_bar.is_some() {
            self.find_bar_ui(ui, i);
        }
        self.update_line_changes(i);
        let path = self.tabs[i].path.clone();
        let exec_line = self.debugger.as_ref().and_then(Debugger::current_location).filter(|(p, _)| *p == path).map(|(_, line)| line);
        let tab = &self.tabs[i];
        let diagnostics: Vec<(usize, usize, Severity)> = self
            .diagnostics
            .get(&path)
            .into_iter()
            .flatten()
            .map(|d| (textpos::lsp_to_char(&tab.text, d.line, d.col), textpos::lsp_to_char(&tab.text, d.end.0, d.end.1), d.severity))
            .collect();
        let highlights: &[(usize, usize)] = if self.highlights.0 == path { &self.highlights.1 } else { &[] };
        let (search, search_current) = match &self.find_bar {
            Some(bar) => (bar.matches.as_slice(), bar.current),
            None => (&[][..], None),
        };
        let editor_rect = ui.available_rect_before_wrap();
        let annotate = self.settings.annotate_style();
        let env = editor::Env {
            pane,
            font_size: self.settings.editor_font_size,
            show_indent_guides: self.settings.show_indent_guides,
            breakpoints: self.breakpoints.get(&path),
            bookmarks: self.bookmarks.get(&path),
            diagnostics: &diagnostics,
            highlights,
            search,
            search_current,
            exec_line,
            annotate: &annotate,
            show_hints: self.settings.show_inlay_hints,
            show_authors: self.settings.show_code_authors,
            show_usages: self.settings.show_code_usages,
            completion: &mut self.completion,
            signature: &mut self.signature,
            hover: &mut self.hover,
        };
        let ctx = ui.ctx().clone();
        let (actions, md_actions) =
            if self.tabs[i].md.is_some() { markdown_layout(ui, &mut self.tabs[i], pane, env) } else { (editor::show(ui, &mut self.tabs[i], env), Vec::new()) };
        self.apply_markdown_actions(i, md_actions, &ctx);
        for action in actions {
            self.handle_editor_action(i, action, &ctx);
        }
        if self.tabs[i].md.is_some() && ui.memory(|m| m.has_focus(editor::editor_id(&path, pane))) {
            self.markdown_floating_toolbar(ui, i, pane, editor_rect);
        }
        if !focused && ui.memory(|m| m.has_focus(editor::editor_id(&path, pane))) {
            // Clicking into another pane makes it the focused one.
            self.focus_pane(pane);
        }
        if focused {
            self.inspection_widget(ui, editor_rect, &path);
            self.quick_doc_ui(ui);
        }
    }

    fn tab_bar(&mut self, ui: &mut egui::Ui, pane: usize) {
        const TAB_TEXT_MAX: f32 = 200.0;
        if self.tabs.is_empty() {
            return;
        }
        let current = self.pane_tab(pane);
        let mut split_request = None;
        let mut activate = None;
        let mut close = None;
        let mut close_others = None;
        let mut close_all = false;
        let mut close_side: Option<(usize, bool)> = None;
        let tab_count = self.tabs.len();
        let font = FontId::proportional(self.settings.ui_font_size);
        // A Markdown tab keeps GoLand's layout buttons and ⋮ menu at the right end of the tab row.
        let md_tab = current.filter(|&i| self.tabs[i].md.is_some());
        let reserve = if md_tab.is_some() { 104.0 } else { 0.0 };
        let bar = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), 30.0));
        egui::ScrollArea::horizontal()
            .id_salt(("tab-bar", pane))
            .max_width(ui.available_width() - reserve)
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (i, tab) in self.tabs.iter().enumerate() {
                        let selected = current == Some(i);
                        let status = self.git.status(&tab.path);
                        let color = match status {
                            Some(s) => s.color(),
                            None if selected => theme::p().text,
                            None => theme::p().text_muted,
                        };
                        let name = tab.name();
                        let mark = if tab.dirty && self.settings.mark_modified_tabs { "*" } else { "" };
                        // Long file names end in "…" so one tab cannot take the whole row; the tooltip has the path.
                        let galley = theme::truncated(ui.painter(), format!("{mark}{name}"), font.clone(), color, TAB_TEXT_MAX);
                        let width = 10.0 + 16.0 + 6.0 + galley.size().x + 6.0 + 16.0 + 8.0;
                        let (rect, response) = ui.allocate_exact_size(vec2(width, 30.0), Sense::click());
                        let close_rect = Rect::from_center_size(rect.right_center() - vec2(16.0, 0.0), vec2(16.0, 16.0));
                        let painter = ui.painter();
                        if selected {
                            painter.rect(
                                rect.shrink2(vec2(0.0, 2.0)),
                                7.0,
                                theme::p().tab_selected,
                                Stroke::new(1.0_f32, theme::p().tab_selected_border),
                                egui::StrokeKind::Inside,
                            );
                        } else if response.hovered() {
                            painter.rect_filled(rect.shrink2(vec2(0.0, 2.0)), 7.0, theme::overlay(14));
                        }
                        let icon_rect = Rect::from_center_size(rect.left_center() + vec2(18.0, 0.0), vec2(15.0, 15.0));
                        icons::paint(painter, icon_rect, icons::file_icon(&name), Color32::WHITE);
                        painter.galley(egui::pos2(icon_rect.right() + 6.0, rect.center().y - galley.size().y / 2.0), galley, color);
                        let pointer_on_close = response.hover_pos().is_some_and(|p| close_rect.expand(2.0).contains(p));
                        if selected || response.hovered() {
                            let c = if pointer_on_close { theme::p().text } else { theme::p().text_muted };
                            icons::paint(painter, close_rect, Icon::Close, c);
                        }
                        let response = response.on_hover_text(rel(&self.root, &tab.path));
                        if response.clicked() {
                            if pointer_on_close {
                                close = Some(i);
                            } else {
                                activate = Some(i);
                            }
                        }
                        if response.middle_clicked() {
                            close = Some(i);
                        }
                        response.context_menu(|ui| {
                            if ui.button("Close").clicked() {
                                close = Some(i);
                                ui.close_menu();
                            }
                            if ui.button("Close Other Tabs").clicked() {
                                close_others = Some(i);
                                ui.close_menu();
                            }
                            if ui.button("Close All Tabs").clicked() {
                                close_all = true;
                                ui.close_menu();
                            }
                            // GoLand's CloseAllToTheLeft / CloseAllToTheRight (disabled when there are none).
                            if ui.add_enabled(i > 0, egui::Button::new("Close Tabs to the Left")).clicked() {
                                close_side = Some((i, false));
                                ui.close_menu();
                            }
                            if ui.add_enabled(i + 1 < tab_count, egui::Button::new("Close Tabs to the Right")).clicked() {
                                close_side = Some((i, true));
                                ui.close_menu();
                            }
                            ui.separator();
                            if ui.button("Split Right").clicked() {
                                split_request = Some(Command::SplitRight);
                                ui.close_menu();
                            }
                            if ui.button("Unsplit").clicked() {
                                split_request = Some(Command::Unsplit);
                                ui.close_menu();
                            }
                            ui.separator();
                            if ui.button("Copy Path").clicked() {
                                ui.ctx().copy_text(tab.path.display().to_string());
                                ui.close_menu();
                            }
                            if ui.button("Reveal in Finder").clicked() {
                                let _ = std::process::Command::new("open").arg("-R").arg(&tab.path).spawn();
                                ui.close_menu();
                            }
                        });
                    }
                });
            });
        if let Some(i) = md_tab {
            let controls = Rect::from_min_max(egui::pos2(bar.right() - reserve, bar.top()), bar.max);
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(controls).layout(Layout::right_to_left(Align::Center)));
            self.markdown_tab_controls(&mut child, i, pane);
        }
        if let Some(i) = activate {
            self.set_pane_tab(pane, i);
        }
        if let Some(command) = split_request {
            self.requests.push(command);
        }
        if close_all {
            while !self.tabs.is_empty() {
                self.close_tab(self.tabs.len() - 1);
            }
        } else if let Some((at, right)) = close_side {
            // From the far end inward, so the indexes still to close stay valid.
            let doomed: Vec<usize> = if right { (at + 1..self.tabs.len()).rev().collect() } else { (0..at).rev().collect() };
            for j in doomed {
                self.close_tab(j);
            }
        } else if let Some(keep) = close_others {
            let path = self.tabs[keep].path.clone();
            while let Some(j) = self.tabs.iter().position(|t| t.path != path) {
                self.close_tab(j);
            }
        } else if let Some(i) = close {
            self.close_tab(i);
        }
        let y = ui.cursor().top();
        ui.painter().hline(ui.max_rect().x_range(), y, Stroke::new(1.0_f32, theme::p().main_bg));
        ui.add_space(2.0);
    }

    /// Errors/warnings summary in the editor's top-right corner; opens Problems.
    fn inspection_widget(&mut self, ui: &egui::Ui, editor_rect: Rect, path: &Path) {
        let (errors, warnings) = self.diagnostics.get(path).into_iter().flatten().fold((0, 0), |(e, w), d| match d.severity {
            Severity::Error => (e + 1, w),
            Severity::Warning => (e, w + 1),
            _ => (e, w),
        });
        let mut open = false;
        egui::Area::new(Id::new("inspection-widget"))
            .order(egui::Order::Middle)
            .pivot(egui::Align2::RIGHT_TOP)
            .fixed_pos(editor_rect.right_top() + vec2(-22.0, 6.0))
            .show(ui.ctx(), |ui| {
                let r = ui
                    .horizontal(|ui| {
                        if errors == 0 && warnings == 0 {
                            let (rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                            icons::paint(ui.painter(), rect, Icon::Check, theme::p().green);
                        }
                        if errors > 0 {
                            let (rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                            icons::paint(ui.painter(), rect, Icon::Cross, theme::p().error);
                            ui.label(RichText::new(errors.to_string()).color(theme::p().text_muted).size(12.0));
                        }
                        if warnings > 0 {
                            let (rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                            icons::paint(ui.painter(), rect, Icon::Warning, theme::p().warning);
                            ui.label(RichText::new(warnings.to_string()).color(theme::p().text_muted).size(12.0));
                        }
                    })
                    .response
                    .interact(Sense::click());
                open = r.on_hover_text("Problems  ⌘6").clicked();
            });
        if open {
            self.show_tool_window(ToolWindow::Problems);
        }
    }

    fn find_bar_ui(&mut self, ui: &mut egui::Ui, i: usize) {
        let Some(bar) = self.find_bar.as_mut() else {
            return;
        };
        let tab = &self.tabs[i];
        let key = (tab.path.clone(), tab.version, bar.query.clone(), bar.opts);
        if bar.key.as_ref() != Some(&key) {
            match search::find_all(&tab.text, &bar.query, bar.opts) {
                Ok(m) => {
                    bar.current = m.iter().position(|&(a, _)| a >= tab.cursor).or((!m.is_empty()).then_some(0));
                    bar.matches = m;
                    bar.error = None;
                }
                Err(e) => {
                    bar.matches.clear();
                    bar.error = Some(e);
                }
            }
            bar.key = Some(key);
        }
        let (mut next, mut prev, mut close, mut replace_one, mut replace_all) = (bar.step > 0, bar.step < 0, false, false, false);
        bar.step = 0;
        egui::Frame::new().fill(theme::p().main_bg).inner_margin(Margin::symmetric(8, 4)).corner_radius(6).outer_margin(Margin::symmetric(6, 2)).show(
            ui,
            |ui| {
                ui.horizontal(|ui| {
                    // Enter / ⇧Enter / Esc are taken before the field sees them: a single-line
                    // field ends editing on Enter, which used to swallow GoLand's next/previous.
                    let id = egui::Id::new("editor-find-field");
                    if ui.memory(|m| m.has_focus(id)) {
                        ui.input_mut(|inp| {
                            prev |= inp.consume_key(Modifiers::SHIFT, Key::Enter);
                            next |= inp.consume_key(Modifiers::NONE, Key::Enter);
                            close |= inp.consume_key(Modifiers::NONE, Key::Escape);
                        });
                    }
                    // Esc must not just drop the focus (egui's default): it closes the bar.
                    let filter = egui::EventFilter { escape: true, horizontal_arrows: true, vertical_arrows: true, tab: false };
                    let field = ui.add(egui::TextEdit::singleline(&mut bar.query).id(id).hint_text("Find").desired_width(260.0));
                    if field.has_focus() {
                        ui.memory_mut(|m| m.set_focus_lock_filter(id, filter));
                    }
                    if bar.focus {
                        field.request_focus();
                        bar.focus = false;
                    }
                    let toggle = |ui: &mut egui::Ui, on: &mut bool, label: &str, hint: &str| {
                        if ui.selectable_label(*on, RichText::new(label).monospace()).on_hover_text(hint).clicked() {
                            *on = !*on;
                        }
                    };
                    toggle(ui, &mut bar.opts.case_sensitive, "Cc", "Match Case");
                    toggle(ui, &mut bar.opts.whole_word, "W", "Words");
                    toggle(ui, &mut bar.opts.regex, ".*", "Regex");
                    let count = match (&bar.error, bar.current) {
                        (Some(_), _) => RichText::new("Bad regex").color(theme::p().red),
                        (None, _) if bar.query.is_empty() => RichText::new(""),
                        (None, Some(c)) => RichText::new(format!("{}/{}", c + 1, bar.matches.len())).color(theme::p().text_muted),
                        (None, None) => RichText::new("0 results").color(theme::p().red),
                    };
                    ui.label(count);
                    prev |= ui.small_button("↑").on_hover_text("Previous Occurrence  ⇧↩").clicked();
                    next |= ui.small_button("↓").on_hover_text("Next Occurrence  ↩").clicked();
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        close |= crate::icons::close_button(ui, "Close  Esc").clicked();
                        if !bar.show_replace && ui.small_button("Replace").clicked() {
                            bar.show_replace = true;
                        }
                    });
                });
                if bar.show_replace {
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut bar.replace).hint_text("Replace").desired_width(260.0));
                        replace_one = ui.button("Replace").clicked();
                        replace_all = ui.button("Replace All").clicked();
                    });
                }
            },
        );
        let total = bar.matches.len();
        if total > 0 && (next || prev) {
            let c = bar.current.unwrap_or(0);
            let c = if next { (c + 1) % total } else { (c + total - 1) % total };
            bar.current = Some(c);
            let (a, b) = bar.matches[c];
            self.tabs[i].select(a, b);
            // Keep typing in the find field.
            bar.focus = true;
        }
        if replace_one {
            if let Some((a, b)) = bar.current.and_then(|c| bar.matches.get(c).copied()) {
                let replacement = if bar.opts.regex {
                    let re = search::build(&bar.query, bar.opts).ok();
                    let found: String = self.tabs[i].text.chars().skip(a).take(b - a).collect();
                    re.map(|re| re.replace(&found, bar.replace.as_str()).into_owned()).unwrap_or_else(|| bar.replace.clone())
                } else {
                    bar.replace.clone()
                };
                self.tabs[i].replace(a, b, &replacement);
                self.tabs[i].jump(a + replacement.chars().count());
                self.notify_change(i);
            }
        }
        if replace_all {
            if let Some(bar) = &self.find_bar {
                if let Ok(new_text) = search::replace_all(&self.tabs[i].text, &bar.query, &bar.replace, bar.opts) {
                    let count = bar.matches.len();
                    self.tabs[i].set_text(new_text);
                    self.notify_change(i);
                    self.status = format!("Replaced {count} occurrences");
                }
            }
        }
        if close {
            self.find_bar = None;
            let cursor = self.tabs[i].cursor;
            self.tabs[i].jump(cursor);
        }
    }
}

/// GoLand's empty editor: shortcuts to get started.
impl Project {
    /// GoLand's Markdown editor controls at the right of the tab row: Editor / Editor and
    /// Preview / Preview, and the ⋮ menu with the rest of the toolbar's actions.
    fn markdown_tab_controls(&mut self, ui: &mut egui::Ui, i: usize, pane: usize) {
        use crate::markdown::Layout as MdLayout;
        let c = theme::p();
        ui.spacing_mut().item_spacing.x = 2.0;
        ui.add_space(6.0);
        let mut styling: Option<&'static str> = None;
        let more = {
            let (rect, r) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
            if r.hovered() {
                ui.painter().rect_filled(rect, 5.0, theme::overlay(20));
            }
            icons::paint(ui.painter(), Rect::from_center_size(rect.center(), vec2(16.0, 16.0)), Icon::FileType("sleepgo_more"), c.text_muted);
            r.on_hover_text("More Actions")
        };
        let menu = Id::new(("md-more", pane));
        if more.clicked() {
            ui.memory_mut(|m| m.toggle_popup(menu));
        }
        let Some(md) = self.tabs[i].md.as_mut() else { return };
        egui::popup::popup_below_widget(ui, menu, &more, egui::PopupCloseBehavior::CloseOnClick, |ui| {
            ui.set_min_width(230.0);
            ui.checkbox(&mut md.sync, "Sync Scroll");
            let split = if md.horizontal { "Split Vertically" } else { "Split Horizontally" };
            if ui.add(egui::Button::new(split).frame(false)).clicked() {
                md.horizontal = !md.horizontal;
            }
            ui.separator();
            if ui.add(egui::Button::new("Increase Preview Font Size").frame(false)).clicked() {
                md.font = (md.font + 1.0).min(28.0);
            }
            if ui.add(egui::Button::new("Decrease Preview Font Size").frame(false)).clicked() {
                md.font = (md.font - 1.0).max(9.0);
            }
            if ui.add(egui::Button::new("Reset Preview Font Size").frame(false)).clicked() {
                md.font = crate::markdown::MdState::default().font;
            }
            ui.separator();
            for (action, label) in [
                ("bold", "Bold"),
                ("italic", "Italic"),
                ("strike", "Strikethrough"),
                ("code", "Code"),
                ("link", "Create Link"),
                ("h-up", "Increase Header Level"),
                ("h-down", "Decrease Header Level"),
            ] {
                if ui.add(egui::Button::new(label).frame(false)).clicked() {
                    styling = Some(action);
                }
            }
            ui.separator();
            for (action, label) in [("table", "Insert Table"), ("toc", "Generate Table Of Contents"), ("export", "Export Markdown File To HTML")] {
                if ui.add(egui::Button::new(label).frame(false)).clicked() {
                    styling = Some(action);
                }
            }
        });
        ui.add_space(4.0);
        for (m, icon, hint) in [
            (MdLayout::Preview, "sleepgo_md_preview", "Preview Only"),
            (MdLayout::Split, "sleepgo_md_split", "Editor and Preview"),
            (MdLayout::Editor, "sleepgo_md_editor", "Editor Only"),
        ] {
            let (rect, r) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
            let selected = md.layout == m;
            if selected {
                ui.painter().rect_filled(rect, 5.0, theme::overlay(30));
            } else if r.hovered() {
                ui.painter().rect_filled(rect, 5.0, theme::overlay(18));
            }
            icons::paint(ui.painter(), Rect::from_center_size(rect.center(), vec2(16.0, 16.0)), Icon::FileType(icon), c.text_muted);
            if r.on_hover_text(hint).clicked() {
                md.layout = m;
            }
        }
        if let Some(action) = styling {
            self.markdown_styling(i, action);
        }
    }

    /// GoLand's floating Markdown toolbar above a selection in the editor.
    fn markdown_floating_toolbar(&mut self, ui: &egui::Ui, i: usize, pane: usize, editor_rect: Rect) {
        let tab = &self.tabs[i];
        let (a, b) = tab.selection;
        let (Some(caret), true) = (tab.cursor_rect, a != b) else { return };
        if tab.md.as_ref().is_some_and(|m| m.layout == crate::markdown::Layout::Preview) || ui.input(|inp| inp.pointer.primary_down()) {
            return;
        }
        let c = theme::p();
        let pos = egui::pos2(
            caret.left().clamp(editor_rect.left() + 8.0, (editor_rect.right() - 250.0).max(editor_rect.left())),
            (caret.top() - 36.0).max(editor_rect.top() + 4.0),
        );
        let mut styling = None;
        egui::Area::new(Id::new(("md-float", pane))).order(egui::Order::Foreground).fixed_pos(pos).show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).inner_margin(egui::Margin::symmetric(4, 3)).corner_radius(7.0).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 1.0;
                    let t = |s: &str| RichText::new(s).size(13.0).color(c.text);
                    for (label, action, hint) in [
                        (t("B").strong(), "bold", "Bold"),
                        (t("I").italics(), "italic", "Italic"),
                        (t("S").strikethrough(), "strike", "Strikethrough"),
                        (t("</>").monospace(), "code", "Code"),
                        (t("Link"), "link", "Create Link"),
                        (t("H+"), "h-up", "Increase Header Level"),
                        (t("H−"), "h-down", "Decrease Header Level"),
                    ] {
                        let button = egui::Button::new(label).fill(Color32::TRANSPARENT).stroke(Stroke::NONE).min_size(vec2(26.0, 24.0));
                        if ui.add(button).on_hover_text(hint).clicked() {
                            styling = Some(action);
                        }
                    }
                });
            });
        });
        if let Some(action) = styling {
            self.markdown_styling(i, action);
            ui.memory_mut(|m| m.request_focus(editor::editor_id(&self.tabs[i].path, pane)));
        }
    }

    fn apply_markdown_actions(&mut self, i: usize, actions: Vec<crate::markdown::MdAction>, ctx: &egui::Context) {
        use crate::markdown::{self, MdAction};
        for a in actions {
            match a {
                MdAction::OpenFile(file, line) => match line {
                    Some(l) => self.goto_line(file, l),
                    None => {
                        self.open_file(file);
                    }
                },
                MdAction::Run(cmd) => self.run_in_terminal(&cmd, ctx),
                MdAction::ScrollEditor(line) => self.tabs[i].scroll_to_line = Some(line),
                MdAction::ToggleTask(line) => {
                    let text = markdown::toggle_task(&self.tabs[i].text, line);
                    let cursor = self.tabs[i].cursor;
                    self.tabs[i].set_text(text);
                    self.tabs[i].jump(cursor);
                    self.notify_change(i);
                }
            }
        }
    }

    /// GoLand's Markdown styling actions on the selection / caret line.
    fn markdown_styling(&mut self, i: usize, action: &str) {
        use crate::markdown;
        let tab = &mut self.tabs[i];
        let sel = tab.selection;
        let marker = match action {
            "bold" => Some("**"),
            "italic" => Some("_"),
            "strike" => Some("~~"),
            "code" => Some("`"),
            _ => None,
        };
        if let Some(m) = marker {
            let (text, (a, b)) = markdown::toggle_wrap(&tab.text, sel, m);
            tab.set_text(text);
            tab.select(a, b);
        } else {
            match action {
                "link" => {
                    let (a, b) = sel;
                    let label: String = tab.text.chars().skip(a).take(b - a).collect();
                    let insert = format!("[{label}]()");
                    tab.replace(a, b, &insert);
                    // Caret inside the (), ready for the URL.
                    let at = a + insert.chars().count() - 1;
                    tab.jump(at);
                }
                "h-up" | "h-down" => {
                    let cursor = tab.cursor;
                    let text = markdown::change_header(&tab.text, cursor, action == "h-up");
                    tab.set_text(text);
                    tab.jump(cursor.min(tab.text.chars().count()));
                }
                "table" => {
                    let at = tab.cursor;
                    let table = "\n| Column 1 | Column 2 |\n|----------|----------|\n|          |          |\n";
                    tab.replace(at, at, table);
                    tab.jump(at + 3);
                }
                "toc" => {
                    let cursor = tab.cursor;
                    let text = markdown::upsert_toc(&tab.text, cursor);
                    tab.set_text(text);
                    tab.jump(cursor.min(tab.text.chars().count()));
                }
                "export" => {
                    let title = tab.path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                    let out = tab.path.with_extension("html");
                    match std::fs::write(&out, markdown::to_html(&tab.text, &title)) {
                        Ok(()) => self.status = format!("Exported {}", rel(&self.root, &out)),
                        Err(e) => self.status = format!("Export failed: {e}"),
                    }
                    self.rescan();
                    return;
                }
                _ => {}
            }
        }
        self.notify_change(i);
    }
}

/// The editor, the preview, or both (side by side or stacked) for a Markdown tab.
fn markdown_layout(ui: &mut egui::Ui, tab: &mut editor::Tab, pane: usize, env: editor::Env) -> (Vec<editor::Action>, Vec<crate::markdown::MdAction>) {
    use crate::markdown::{self, Layout as MdLayout};
    let (layout, horizontal) = tab.md.as_ref().map_or((MdLayout::Editor, false), |m| (m.layout, m.horizontal));
    let id = Id::new(("md-preview", &tab.path, pane));
    // Scroll sync only while the editor is visible next to the preview.
    let show_preview = |ui: &mut egui::Ui, tab: &mut editor::Tab| {
        let line = (layout == MdLayout::Split).then_some(tab.first_visible_line);
        match tab.md.as_mut() {
            Some(md) => markdown::preview(ui, &tab.text, &tab.path, id, md, line),
            None => Vec::new(),
        }
    };
    match layout {
        MdLayout::Editor => (editor::show(ui, tab, env), Vec::new()),
        MdLayout::Preview => (Vec::new(), show_preview(ui, tab)),
        MdLayout::Split => {
            let rect = ui.available_rect_before_wrap();
            let (first, second) = if horizontal {
                let half = (rect.height() / 2.0).floor();
                ui.painter().hline(rect.x_range(), rect.top() + half, Stroke::new(1.0_f32, theme::overlay(24)));
                (Rect::from_min_size(rect.min, vec2(rect.width(), half - 3.0)), Rect::from_min_max(egui::pos2(rect.left(), rect.top() + half + 3.0), rect.max))
            } else {
                let half = (rect.width() / 2.0).floor();
                ui.painter().vline(rect.left() + half, rect.y_range(), Stroke::new(1.0_f32, theme::overlay(24)));
                (Rect::from_min_size(rect.min, vec2(half - 3.0, rect.height())), Rect::from_min_max(egui::pos2(rect.left() + half + 3.0, rect.top()), rect.max))
            };
            let mut left_ui = ui.new_child(egui::UiBuilder::new().max_rect(first).layout(Layout::top_down(Align::Min)));
            left_ui.set_clip_rect(first.intersect(ui.clip_rect()));
            let actions = editor::show(&mut left_ui, tab, env);
            let mut right_ui = ui.new_child(egui::UiBuilder::new().max_rect(second).layout(Layout::top_down(Align::Min)));
            right_ui.set_clip_rect(second.intersect(ui.clip_rect()));
            let md_actions = show_preview(&mut right_ui, tab);
            ui.allocate_rect(rect, Sense::hover());
            (actions, md_actions)
        }
    }
}

fn empty_editor(ui: &mut egui::Ui) {
    ui.centered_and_justified(|ui| {
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() / 2.0 - 70.0);
            let rows = [
                ("Search Everywhere", "Double ⇧"),
                ("Go to File", "⇧⌘O"),
                ("Recent Files", "⌘E"),
                ("Navigation Bar", "⌘↑"),
                ("Drop files here to open them", ""),
            ];
            for (what, key) in rows {
                ui.horizontal(|ui| {
                    ui.add_space(ui.available_width() / 2.0 - 140.0);
                    ui.add_sized([180.0, 22.0], egui::Label::new(RichText::new(what).color(theme::p().text_muted)));
                    ui.label(RichText::new(key).color(theme::p().link));
                });
            }
        });
    });
}

/// A toolbar dropdown button with room for an icon on the left.
pub fn toolbar_button(text: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(format!("       {text}      ")).color(theme::p().text))
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .min_size(vec2(0.0, 28.0))
        .corner_radius(6)
}

/// Paints `icon` at the left of a toolbar dropdown and a chevron at its right.
pub fn paint_button_icon(ui: &egui::Ui, response: &egui::Response, icon: Icon) {
    let rect = Rect::from_center_size(response.rect.left_center() + vec2(15.0, 0.0), vec2(16.0, 16.0));
    icons::paint(ui.painter(), rect, icon, theme::p().text_muted);
    paint_chevron(ui, response);
}

pub fn paint_chevron(ui: &egui::Ui, response: &egui::Response) {
    let rect = Rect::from_center_size(response.rect.right_center() - vec2(13.0, 0.0), vec2(13.0, 13.0));
    icons::paint(ui.painter(), rect, Icon::ChevronDown, theme::p().text_muted);
}

/// A menu entry with the command's shortcut; returns true when clicked.
pub fn menu_entry(ui: &mut egui::Ui, command: &Command) -> bool {
    let mut button = egui::Button::new(command.title());
    if let Some(s) = crate::commands::shortcut_for(command) {
        button = button.shortcut_text(ui.ctx().format_shortcut(&s));
    }
    let clicked = ui.add(button).clicked();
    if clicked {
        ui.close_menu();
    }
    clicked
}
