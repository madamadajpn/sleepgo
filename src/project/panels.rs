//! Tool window contents.

use eframe::egui::{self, vec2, Color32, RichText, ScrollArea, Sense, TextStyle};

use super::*;
use crate::debugger::Debugger;
use crate::git::FileStatus;
use crate::icons::{self, Icon};
use crate::profiler::ProfilerAction;
use crate::runconfig::TestStatus;
use crate::theme;

const ROW_HEIGHT: f32 = 24.0;

impl Project {
    pub(super) fn tool_window_actions(&mut self, ui: &mut egui::Ui, tw: ToolWindow) {
        let ctx = ui.ctx().clone();
        let small = |ui: &mut egui::Ui, icon: Icon, hint: &str| icons::button(ui, icon, theme::p().text_muted, 22.0, false).on_hover_text(hint).clicked();
        match tw {
            ToolWindow::Project => {
                if small(ui, Icon::CollapseAll, "Collapse All") {
                    self.expanded.clear();
                }
                if small(ui, Icon::Locate, "Select Opened File") {
                    if let Some(path) = self.active.map(|i| self.tabs[i].path.clone()) {
                        let mut dir = path.parent();
                        while let Some(d) = dir.filter(|d| d.starts_with(&self.root) && *d != self.root) {
                            self.expanded.insert(d.to_path_buf());
                            dir = d.parent();
                        }
                    }
                }
                if small(ui, Icon::Refresh, "Refresh") {
                    self.rescan();
                    self.git.refresh(&ctx);
                }
                // View options, like GoLand's ⋮ menu in the Project view.
                let mut toggle = false;
                let r = icons::button(ui, Icon::Settings, theme::p().text_muted, 22.0, false).on_hover_text("View Options");
                let id = egui::Id::new("project-view-options");
                if r.clicked() {
                    ui.memory_mut(|m| m.toggle_popup(id));
                }
                egui::popup::popup_below_widget(ui, id, &r, egui::PopupCloseBehavior::CloseOnClick, |ui| {
                    ui.set_min_width(180.0);
                    let mut on = self.settings.show_file_size;
                    if ui.checkbox(&mut on, "Show File Size").clicked() {
                        toggle = true;
                    }
                    let mut created = self.settings.show_created_time;
                    if ui.checkbox(&mut created, "Show Creation Time").clicked() {
                        self.requests.push(Command::ViewOption("created".to_owned()));
                    }
                    let mut modified = self.settings.show_modified_time;
                    if ui.checkbox(&mut modified, "Show Modification Time").clicked() {
                        self.requests.push(Command::ViewOption("modified".to_owned()));
                    }
                });
                if toggle {
                    self.requests.push(Command::ToggleFileSize);
                }
            }
            ToolWindow::Commit | ToolWindow::Git => {
                if small(ui, Icon::Rerun, "Refresh") {
                    self.git.refresh(&ctx);
                    self.git.load_log(&ctx);
                }
            }
            ToolWindow::Todo => {
                let refresh = small(ui, Icon::Rerun, "Refresh");
                if refresh && !self.todo.running() {
                    self.todo.start(self.files.clone(), &ctx);
                }
            }
            _ => {}
        }
    }

    pub(super) fn project_tree_ui(&mut self, ui: &mut egui::Ui) {
        let mut action = None;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let root_label = RichText::new(self.name()).family(theme::semibold()).color(theme::p().text);
            let sizes = Some(&self.sizes);
            let view = Tree { statuses: &self.git.statuses, active: None, sizes, settings: &self.settings };
            let info = view.detail(&self.root);
            let root_detail = if info.is_empty() { rel(&dirs_home(), &self.root) } else { format!("{info}  {}", rel(&dirs_home(), &self.root)) };
            let r = tree_row(ui, 0.0, Some(!self.root_collapsed), Some(Icon::Folder), root_label, &root_detail, false);
            let r = view.tooltip(r, &self.root);
            if r.clicked() {
                self.root_collapsed = !self.root_collapsed;
            }
            r.context_menu(|ui| dir_menu(ui, &self.root, &mut action));
            if !self.root_collapsed {
                let active = self.active.map(|i| self.tabs[i].path.clone());
                let ctx = Tree { statuses: &self.git.statuses, active: active.as_deref(), sizes, settings: &self.settings };
                tree_entries(ui, &self.tree, 1, &mut self.expanded, &ctx, &mut action);
            }
        });
        match action {
            Some(TreeAction::Open(path)) => {
                self.open_file(path);
            }
            Some(TreeAction::NewFile(dir)) => self.new_item_dialog(Some(dir), NewKind::GoFile),
            Some(TreeAction::NewDirectory(dir)) => self.new_item_dialog(Some(dir), NewKind::Directory),
            Some(TreeAction::Reveal(path)) => {
                let _ = std::process::Command::new("open").arg("-R").arg(path).spawn();
            }
            None => {}
        }
    }

    pub(super) fn commit_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if !self.git.is_repo {
            ui.label(RichText::new("This project is not under Git.").color(theme::p().text_muted));
            if ui.button("Create Git Repository").clicked() {
                self.git.run(vec!["init".into()], &ctx);
                self.git.is_repo = true;
            }
            return;
        }
        let mut changes: Vec<(PathBuf, FileStatus)> = self.git.statuses.iter().map(|(p, s)| (p.clone(), *s)).collect();
        changes.sort_by(|a, b| a.0.cmp(&b.0));
        let mut open_diff = None;
        let message_height = 110.0;
        let (name, email) = &self.git_user;
        let author = if name.is_empty() { "Author: not set (click the 👤 in the status bar)".to_owned() } else { format!("Author: {name} <{email}>") };
        ui.label(RichText::new(author).small().color(theme::p().text_muted));
        ui.horizontal(|ui| {
            let all = changes.iter().all(|(p, _)| !self.commit.excluded.contains(p));
            let mut checked = all;
            if ui.checkbox(&mut checked, "").changed() {
                if checked {
                    self.commit.excluded.clear();
                } else {
                    self.commit.excluded.extend(changes.iter().map(|(p, _)| p.clone()));
                }
            }
            ui.label(RichText::new(format!("Changes  {} files", changes.len())).color(theme::p().text_muted));
        });
        // GoLand's "Merge Conflicts" node with its Resolve link.
        let conflicts = changes.iter().filter(|(_, s)| *s == FileStatus::Conflict).count();
        if conflicts > 0 {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Merge Conflicts").color(theme::p().error));
                ui.label(RichText::new(format!("{conflicts} files")).color(theme::p().text_disabled));
                if self.git.merge().is_some() && ui.link("Resolve").clicked() {
                    self.open_conflicts(&ctx);
                }
            });
        }
        ScrollArea::vertical()
            .id_salt("commit-changes")
            .max_height((ui.available_height() - message_height - 50.0).max(60.0))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (path, status) in &changes {
                    ui.horizontal(|ui| {
                        let mut included = !self.commit.excluded.contains(path);
                        if ui.checkbox(&mut included, "").changed() {
                            if included {
                                self.commit.excluded.remove(path);
                            } else {
                                self.commit.excluded.insert(path.clone());
                            }
                        }
                        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        let dir = path.parent().map(|d| rel(&self.root, d)).unwrap_or_default();
                        let r = tree_row(ui, 0.0, None, Some(icons::file_icon(&name)), RichText::new(&name).color(status.color()), &dir, false);
                        if r.on_hover_text(format!("{} — click for diff", status.letter())).clicked() {
                            open_diff = Some(path.clone());
                        }
                    });
                }
            });
        ui.add_space(4.0);
        ui.add(
            egui::TextEdit::multiline(&mut self.commit.message)
                .hint_text("Commit Message")
                .desired_rows(4)
                .desired_width(f32::INFINITY)
                .min_size(vec2(0.0, message_height - 30.0)),
        );
        let (mut commit, mut push) = (false, false);
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.commit.amend, "Amend");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                push = ui.button("Commit and Push…").clicked();
                commit = ui.add(egui::Button::new(RichText::new("Commit").color(Color32::WHITE)).fill(theme::p().accent)).clicked();
            });
        });
        if commit || push {
            let paths: Vec<&PathBuf> = changes.iter().filter(|(p, _)| !self.commit.excluded.contains(p)).map(|(p, _)| p).collect();
            if paths.iter().any(|p| self.git.status(p) == Some(FileStatus::Conflict)) {
                self.status = "Resolve conflicts in order to commit".to_owned();
            } else if self.commit.message.trim().is_empty() && !self.commit.amend {
                self.status = "Enter a commit message".to_owned();
            } else if paths.is_empty() && !self.commit.amend {
                self.status = "No changes selected".to_owned();
            } else {
                self.save_all();
                // One commit per repository, as GoLand does for several VCS roots.
                let mut by_repo: std::collections::BTreeMap<PathBuf, Vec<String>> = std::collections::BTreeMap::new();
                for path in paths {
                    let repo = self.git.repo_of(path).unwrap_or_else(|| self.git.top());
                    by_repo.entry(repo).or_default().push(path.to_string_lossy().into_owned());
                }
                if by_repo.is_empty() {
                    by_repo.insert(self.git.top(), Vec::new());
                }
                for (repo, paths) in by_repo {
                    let mut steps = Vec::new();
                    if !paths.is_empty() {
                        steps.push([vec!["add".into(), "-A".into(), "--".into()], paths].concat());
                    }
                    let mut c = vec!["commit".to_owned(), "-m".to_owned(), self.commit.message.clone()];
                    if self.commit.amend {
                        c.push("--amend".into());
                        if self.commit.message.trim().is_empty() {
                            c = vec!["commit".into(), "--amend".into(), "--no-edit".into()];
                        }
                    }
                    steps.push(c);
                    if push {
                        steps.push(vec!["push".into()]);
                    }
                    self.git.run_in(repo, steps, &ctx);
                }
                self.commit = CommitState::default();
                self.status = if push { "Committing and pushing…" } else { "Committing…" }.to_owned();
            }
        }
        if let Some(path) = open_diff {
            let current = self.tabs.iter().find(|t| t.path == path).map(|t| t.text.clone()).or_else(|| fs::read_to_string(&path).ok()).unwrap_or_default();
            let head = self.git.head_text(&path).unwrap_or_default().to_owned();
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let rows = diff::rows(&head, &current);
            self.diff = Some(DiffView { path, titles: (format!("{name} (HEAD)"), format!("{name} (Your version)")), rows });
        }
    }

    pub(super) fn structure_ui(&mut self, ui: &mut egui::Ui) {
        let active = self.active.map(|i| self.tabs[i].path.clone());
        if active.as_ref() != Some(&self.structure.0) {
            ui.label(RichText::new("Open a Go file to see its structure.").color(theme::p().text_muted));
            return;
        }
        let mut target = None;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for s in &self.structure.1 {
                let (icon, color) = symbol_icon(s.kind);
                let text = RichText::new(&s.name).color(theme::p().text);
                if symbol_row(ui, s.depth as f32 * 16.0, icon, color, text, &s.detail).clicked() {
                    target = Some(s.location.clone());
                }
            }
        });
        if let Some(location) = target {
            self.goto_lsp(location);
        }
    }

    pub(super) fn bookmarks_ui(&mut self, ui: &mut egui::Ui) {
        if self.bookmarks.values().all(BTreeSet::is_empty) {
            ui.label(RichText::new("No bookmarks. Press F3 on a line to add one.").color(theme::p().text_muted));
            return;
        }
        let mut target = None;
        let mut entries: Vec<(PathBuf, u32)> = self.bookmarks.iter().flat_map(|(p, lines)| lines.iter().map(move |l| (p.clone(), *l))).collect();
        entries.sort();
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (path, line) in entries {
                let location = Location { path: path.clone(), line, col: 0 };
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let label = RichText::new(format!("{name}:{}", line + 1)).color(theme::p().text);
                if tree_row(ui, 0.0, None, Some(Icon::Bookmarks), label, &self.line_text(&location), false).clicked() {
                    target = Some(location);
                }
            }
        });
        if let Some(location) = target {
            self.goto_lsp(location);
        }
    }

    pub(super) fn run_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let mut rerun = None;
        let running = self.runner.is_running();
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(28.0);
                if icons::button(ui, Icon::Rerun, theme::p().green, 26.0, false).on_hover_text("Rerun  ⌃R").clicked() {
                    rerun = self.runner.last_config.clone();
                }
                let failed = self.runner.test_run.as_ref().and_then(|t| t.failed_pattern());
                if let Some(pattern) = failed {
                    if icons::button(ui, Icon::RerunFailed, theme::p().error, 26.0, false).on_hover_text("Rerun Failed Tests").clicked() {
                        if let Some(mut config) = self.runner.last_config.clone() {
                            config.kind = crate::runconfig::Kind::Test { pattern };
                            config.name = format!("{} (failed)", config.name);
                            rerun = Some(config);
                        }
                    }
                }
                let stop_color = if running { theme::p().red } else { theme::p().text_disabled };
                if icons::button(ui, Icon::Stop, stop_color, 26.0, false).on_hover_text("Stop  ⌘F2").clicked() {
                    self.runner.stop();
                }
            });
            match &self.runner.test_run {
                Some(run) => {
                    let (passed, failed, skipped) = run.counts();
                    let tests = run.tests.clone();
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            let (icon, color) = if failed > 0 { (Icon::Cross, theme::p().error) } else { (Icon::Check, theme::p().green) };
                            let (rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                            if !running {
                                icons::paint(ui.painter(), rect, icon, color);
                            }
                            let summary = if running {
                                format!("Running… {passed} passed, {failed} failed")
                            } else if failed > 0 {
                                format!("Tests failed: {failed}, passed: {passed}, skipped: {skipped}")
                            } else {
                                format!("Tests passed: {passed} of {}", passed + skipped)
                            };
                            ui.label(RichText::new(summary).color(theme::p().text));
                        });
                        ui.columns(2, |cols| {
                            ScrollArea::vertical().id_salt("test-tree").auto_shrink(false).show(&mut cols[0], |ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                for (i, t) in tests.iter().enumerate() {
                                    let depth = t.name.matches('/').count() as f32;
                                    let short = t.name.rsplit('/').next().unwrap_or(&t.name);
                                    let (icon, color) = match t.status {
                                        TestStatus::Passed => (Icon::Check, theme::p().green),
                                        TestStatus::Failed => (Icon::Cross, theme::p().error),
                                        TestStatus::Skipped => (Icon::Skip, theme::p().text_muted),
                                        TestStatus::Running => (Icon::Run, theme::p().text_muted),
                                    };
                                    let time = t.elapsed.map(|e| format!("{} ms", (e * 1000.0).round())).unwrap_or_default();
                                    let text = RichText::new(short).color(theme::p().text);
                                    if symbol_row(ui, depth * 16.0, icon, color, text, &time).on_hover_text(&t.package).clicked() {
                                        self.selected_test = Some(i);
                                    }
                                }
                            });
                            let lines: Vec<String> = match self.selected_test.and_then(|i| tests.get(i)) {
                                Some(t) => t.output.clone(),
                                None => self.runner.output.clone(),
                            };
                            lines_ui(&mut cols[1], "test-output", &lines);
                        });
                    });
                }
                None => {
                    ui.vertical(|ui| lines_ui(ui, "run-output", &self.runner.output));
                }
            }
        });
        if let Some(config) = rerun {
            let index = self.upsert_config(config);
            self.run_config(index, &ctx);
        }
    }

    pub(super) fn debug_ui(&mut self, ui: &mut egui::Ui) {
        let Some(dbg) = self.debugger.as_mut() else {
            ui.label(RichText::new("Not debugging. Click the gutter to add breakpoints, then press Debug (⌃D).").color(theme::p().text_muted));
            return;
        };
        ui.horizontal(|ui| {
            let paused = dbg.state == State::Paused;
            let enabled = if paused { theme::p().text } else { theme::p().text_disabled };
            let step = |ui: &mut egui::Ui, icon: Icon, hint: &str| icons::button(ui, icon, enabled, 26.0, false).on_hover_text(hint).clicked() && paused;
            if step(ui, Icon::Resume, "Resume Program  F9") {
                dbg.resume();
            }
            if step(ui, Icon::StepOver, "Step Over  F8") {
                dbg.step_over();
            }
            if step(ui, Icon::StepInto, "Step Into  F7") {
                dbg.step_into();
            }
            if step(ui, Icon::StepOut, "Step Out  ⇧F8") {
                dbg.step_out();
            }
            let active = dbg.is_active();
            if icons::button(ui, Icon::Stop, if active { theme::p().red } else { theme::p().text_disabled }, 26.0, false).on_hover_text("Stop  ⌘F2").clicked()
                && active
            {
                dbg.stop();
            }
            ui.label(RichText::new(format!("{:?}", dbg.state)).color(theme::p().text_muted));
        });
        ui.separator();
        let mut select = None;
        let mut want = Vec::new();
        ui.columns(3, |cols| {
            cols[0].label(RichText::new("Frames").color(theme::p().text_muted));
            ScrollArea::vertical().id_salt("frames").auto_shrink(false).show(&mut cols[0], |ui| {
                for (i, f) in dbg.frames.iter().enumerate() {
                    let file = f.path.as_deref().and_then(Path::file_name).map(|n| n.to_string_lossy()).unwrap_or_default();
                    let label = RichText::new(format!("{}  {}:{}", f.name, file, f.line)).monospace();
                    if ui.selectable_label(i == dbg.selected_frame, label).clicked() {
                        select = Some(i);
                    }
                }
            });
            cols[1].label(RichText::new("Variables").color(theme::p().text_muted));
            ScrollArea::vertical().id_salt("variables").auto_shrink(false).show(&mut cols[1], |ui| {
                for scope in &dbg.scopes {
                    egui::CollapsingHeader::new(&scope.name)
                        .id_salt(("scope", scope.reference))
                        .default_open(scope.name.starts_with("Local") || scope.name.starts_with("Argument"))
                        .show(ui, |ui| variables_ui(ui, dbg, scope.reference, &mut want));
                }
            });
            cols[2].label(RichText::new("Console").color(theme::p().text_muted));
            lines_ui(&mut cols[2], "debug-console", &dbg.console);
        });
        for reference in want {
            dbg.ensure_variables(reference);
        }
        if let Some((path, line)) = select.and_then(|i| dbg.select_frame(i)) {
            self.goto_line(path, line);
        }
    }

    pub(super) fn problems_ui(&mut self, ui: &mut egui::Ui) {
        if self.diagnostics.is_empty() {
            ui.label(RichText::new("No problems found").color(theme::p().text_muted));
            return;
        }
        let mut target = None;
        let mut paths: Vec<&PathBuf> = self.diagnostics.keys().collect();
        paths.sort();
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for path in paths {
                let items = &self.diagnostics[path];
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let header = RichText::new(&name).color(theme::p().text);
                let detail = format!("{}  {} problems", path.parent().map(|d| rel(&self.root, d)).unwrap_or_default(), items.len());
                tree_row(ui, 0.0, Some(true), Some(icons::file_icon(&name)), header, &detail, false);
                for d in items {
                    let (icon, color) = match d.severity {
                        Severity::Error => (Icon::Cross, theme::p().error),
                        Severity::Warning => (Icon::Warning, theme::p().warning),
                        _ => (Icon::Problems, theme::p().text_muted),
                    };
                    let text = RichText::new(&d.message).color(theme::p().text);
                    if symbol_row(ui, 28.0, icon, color, text, &format!(":{}", d.line + 1)).clicked() {
                        target = Some(Location { path: path.clone(), line: d.line, col: d.col });
                    }
                }
            }
        });
        if let Some(location) = target {
            self.goto_lsp(location);
        }
    }

    /// Runs a command in the Terminal tool window (Markdown ▶, like GoLand's command runner).
    pub(super) fn run_in_terminal(&mut self, cmd: &str, ctx: &egui::Context) {
        if let Err(e) = self.terminal.send(format!("{cmd}\r").as_bytes(), ctx) {
            self.status = format!("Cannot start a shell: {e}");
            return;
        }
        self.show_tool_window(ToolWindow::Terminal);
    }

    pub(super) fn terminal_ui(&mut self, ui: &mut egui::Ui) {
        // The last session ended (exit, ⌃D, ⌘W): the tool window hides, as in GoLand.
        if !self.terminal.ui(ui) && self.bottom == Some(ToolWindow::Terminal) {
            self.bottom = None;
        }
    }

    pub(super) fn git_ui(&mut self, ui: &mut egui::Ui) {
        if !self.git.is_repo {
            ui.label(RichText::new("This project is not under Git.").color(theme::p().text_muted));
            return;
        }
        let mut select = None;
        ui.columns(2, |cols| {
            ScrollArea::vertical().id_salt("git-log").auto_shrink(false).show(&mut cols[0], |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                egui::Grid::new("git-log-grid").striped(false).num_columns(3).show(ui, |ui| {
                    for c in &self.git.log {
                        let selected = self.selected_commit.as_ref().is_some_and(|(h, _)| *h == c.hash);
                        let subject = RichText::new(&c.subject).color(theme::p().text);
                        let r = ui.selectable_label(selected, subject).on_hover_text(&c.hash);
                        if r.clicked() {
                            select = Some(c.hash.clone());
                        }
                        r.context_menu(|ui| {
                            for (label, text) in [("Copy Revision Number", &c.hash), ("Copy Commit Subject", &c.subject), ("Copy Author", &c.author)] {
                                if ui.button(label).clicked() {
                                    ui.ctx().copy_text(text.clone());
                                    ui.close_menu();
                                }
                            }
                        });
                        ui.label(RichText::new(&c.author).color(theme::p().text_muted));
                        ui.label(RichText::new(&c.date).color(theme::p().text_muted));
                        ui.end_row();
                    }
                });
            });
            let details = match &self.selected_commit {
                Some((_, details)) => details.lines().map(str::to_owned).collect::<Vec<_>>(),
                None => self.git.output.clone(),
            };
            lines_ui(&mut cols[1], "git-details", &details);
        });
        if let Some(hash) = select {
            let details = self.git.show_commit(&hash);
            self.selected_commit = Some((hash, details));
        }
    }

    pub(super) fn find_ui(&mut self, ui: &mut egui::Ui) {
        if self.usages.is_empty() {
            ui.label(RichText::new("Use Find Usages (⌥F7) or Find in Files (⇧⌘F).").color(theme::p().text_muted));
            return;
        }
        if !self.find_saved.is_empty() {
            // Results kept by "Open results in new tab": click one to show it.
            let mut show = None;
            let mut close = None;
            ui.horizontal_wrapped(|ui| {
                let _ = ui.selectable_label(true, RichText::new(&self.find_title).small());
                for (i, (title, _)) in self.find_saved.iter().enumerate() {
                    let r = ui.selectable_label(false, RichText::new(title).small());
                    if r.clicked() {
                        show = Some(i);
                    }
                    if r.middle_clicked() {
                        close = Some(i);
                    }
                    r.on_hover_text("Click to show · middle-click to close");
                }
            });
            if let Some(i) = show {
                let (title, usages) = self.find_saved.remove(i);
                let current = (std::mem::replace(&mut self.find_title, title), std::mem::replace(&mut self.usages, usages));
                self.find_saved.insert(i, current);
            }
            if let Some(i) = close {
                self.find_saved.remove(i);
            }
        } else {
            ui.label(RichText::new(&self.find_title).color(theme::p().text_muted));
        }
        let mut target = None;
        let row_height = ui.text_style_height(&TextStyle::Body) + 6.0;
        ScrollArea::vertical().auto_shrink(false).show_rows(ui, row_height, self.usages.len(), |ui, range| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for usage in &self.usages[range] {
                let l = &usage.location;
                let name = l.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let text = RichText::new(&usage.preview).monospace().color(theme::p().text);
                if symbol_row(ui, 0.0, icons::file_icon(&name), Color32::WHITE, text, &format!("{name}:{}", l.line + 1)).clicked() {
                    target = Some(l.clone());
                }
            }
        });
        if let Some(location) = target {
            self.goto_lsp(location);
        }
    }

    pub(super) fn todo_ui(&mut self, ui: &mut egui::Ui) {
        if self.todo.running() {
            ui.spinner();
            return;
        }
        if self.todo.hits.is_empty() {
            ui.label(RichText::new("No TODO items found").color(theme::p().text_muted));
            return;
        }
        let mut target = None;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let mut last: Option<&Path> = None;
            for hit in &self.todo.hits {
                if last != Some(hit.path.as_path()) {
                    let name = hit.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    let dir = hit.path.parent().map(|d| rel(&self.root, d)).unwrap_or_default();
                    tree_row(ui, 0.0, Some(true), Some(icons::file_icon(&name)), RichText::new(name).color(theme::p().text), &dir, false);
                    last = Some(&hit.path);
                }
                let text = RichText::new(&hit.preview).color(theme::p().link);
                if symbol_row(ui, 28.0, Icon::Todo, theme::p().text_muted, text, &format!(":{}", hit.line + 1)).clicked() {
                    target = Some(Location { path: hit.path.clone(), line: hit.line, col: hit.col });
                }
            }
        });
        if let Some(location) = target {
            self.goto_lsp(location);
        }
    }

    pub(super) fn profiler_ui(&mut self, ui: &mut egui::Ui) {
        let package = self.active_package();
        match self.profiler.ui(ui, &package) {
            Some(ProfilerAction::Start(kind)) => {
                self.save_all();
                self.profiler.start(&self.root, &package, kind, ui.ctx());
            }
            Some(ProfilerAction::FindSymbol(name)) => {
                self.open_everywhere(EverywhereTab::Symbols);
                if let Some(p) = &mut self.picker {
                    p.query = name;
                }
            }
            None => {}
        }
    }
}

struct Tree<'a> {
    statuses: &'a HashMap<PathBuf, FileStatus>,
    active: Option<&'a Path>,
    /// Size and times of files and folders.
    sizes: Option<&'a HashMap<PathBuf, workspace::FileInfo>>,
    settings: &'a Settings,
}

impl Tree<'_> {
    /// "353 B  2026-10-21 14:05": the parts chosen in View Options.
    fn detail(&self, path: &Path) -> String {
        let Some(info) = self.sizes.and_then(|s| s.get(path)) else {
            return String::new();
        };
        let mut parts = Vec::new();
        if self.settings.show_file_size {
            parts.push(workspace::format_size(info.size));
        }
        if self.settings.show_created_time && info.created > 0 {
            parts.push(workspace::format_time(info.created));
        }
        if self.settings.show_modified_time && info.modified > 0 {
            parts.push(format!("modified {}", workspace::format_time(info.modified)));
        }
        parts.join("  ")
    }

    /// All of a row's details on hover.
    fn tooltip(&self, r: egui::Response, path: &Path) -> egui::Response {
        match self.sizes.and_then(|s| s.get(path)).copied() {
            Some(info) => r.on_hover_text(format!(
                "{}\nSize: {}\nCreated: {}\nModified: {}",
                path.display(),
                workspace::format_size(info.size),
                workspace::format_time(info.created),
                workspace::format_time(info.modified)
            )),
            None => r,
        }
    }
}

/// A tree row: indent, optional chevron (`Some(expanded)`), icon, label and a muted detail.
fn tree_row(ui: &mut egui::Ui, indent: f32, chevron: Option<bool>, icon: Option<Icon>, label: RichText, detail: &str, selected: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width().max(100.0), ROW_HEIGHT), Sense::click());
    let painter = ui.painter();
    if selected {
        painter.rect_filled(rect, 5.0, theme::p().selection);
    } else if response.hovered() {
        painter.rect_filled(rect, 5.0, theme::overlay(10));
    }
    let mut x = rect.left() + 4.0 + indent;
    if let Some(expanded) = chevron {
        let icon = if expanded { Icon::ChevronDown } else { Icon::ChevronRight };
        icons::paint(painter, egui::Rect::from_center_size(egui::pos2(x + 7.0, rect.center().y), vec2(13.0, 13.0)), icon, theme::p().text_muted);
    }
    x += 16.0;
    if let Some(icon) = icon {
        icons::paint(painter, egui::Rect::from_center_size(egui::pos2(x + 8.0, rect.center().y), vec2(15.0, 15.0)), icon, Color32::WHITE);
        x += 22.0;
    }
    let text = egui::WidgetText::from(label).into_galley(ui, Some(egui::TextWrapMode::Truncate), rect.right() - x, TextStyle::Body);
    let text_width = text.size().x;
    painter.galley(egui::pos2(x, rect.center().y - text.size().y / 2.0), text, theme::p().text);
    if !detail.is_empty() {
        // Smaller and dimmer than the name, like GoLand's size/date column.
        let small = ui.style().text_styles.get(&TextStyle::Body).map_or(13.0, |f| f.size) - 2.0;
        let d = egui::WidgetText::from(RichText::new(detail).size(small).color(theme::p().text_muted.gamma_multiply(0.85))).into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            (rect.right() - x - text_width - 10.0).max(0.0),
            TextStyle::Body,
        );
        painter.galley(egui::pos2(x + text_width + 10.0, rect.center().y - d.size().y / 2.0 + 0.5), d, theme::p().text_muted);
    }
    response
}

fn symbol_row(ui: &mut egui::Ui, indent: f32, icon: Icon, color: Color32, label: RichText, detail: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width().max(100.0), ROW_HEIGHT), Sense::click());
    let painter = ui.painter();
    if response.hovered() {
        painter.rect_filled(rect, 5.0, theme::overlay(10));
    }
    let x = rect.left() + 6.0 + indent;
    icons::paint(painter, egui::Rect::from_center_size(egui::pos2(x + 7.0, rect.center().y), vec2(14.0, 14.0)), icon, color);
    let tx = x + 20.0;
    let text = egui::WidgetText::from(label).into_galley(ui, Some(egui::TextWrapMode::Truncate), (rect.right() - tx).max(0.0), TextStyle::Body);
    let w = text.size().x;
    painter.galley(egui::pos2(tx, rect.center().y - text.size().y / 2.0), text, theme::p().text);
    if !detail.is_empty() {
        let d = egui::WidgetText::from(RichText::new(detail).color(theme::p().text_muted)).into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            (rect.right() - tx - w - 10.0).max(0.0),
            TextStyle::Body,
        );
        painter.galley(egui::pos2(tx + w + 10.0, rect.center().y - d.size().y / 2.0), d, theme::p().text_muted);
    }
    response
}

fn tree_entries(ui: &mut egui::Ui, entries: &[Entry], depth: usize, expanded: &mut HashSet<PathBuf>, ctx: &Tree, out: &mut Option<TreeAction>) {
    let indent = depth as f32 * 16.0;
    for entry in entries {
        match &entry.children {
            Some(children) => {
                let open = expanded.contains(&entry.path);
                let dirty = ctx.statuses.keys().any(|p| p.starts_with(&entry.path));
                let color = if dirty { theme::p().file_modified } else { theme::p().text };
                let r = tree_row(ui, indent, Some(open), Some(Icon::Folder), RichText::new(&entry.name).color(color), &ctx.detail(&entry.path), false);
                let r = ctx.tooltip(r, &entry.path);
                if r.clicked() {
                    if open {
                        expanded.remove(&entry.path);
                    } else {
                        expanded.insert(entry.path.clone());
                    }
                }
                r.context_menu(|ui| dir_menu(ui, &entry.path, out));
                if open {
                    tree_entries(ui, children, depth + 1, expanded, ctx, out);
                }
            }
            None => {
                let color = ctx.statuses.get(&entry.path).map_or(theme::p().text, |s| s.color());
                let selected = ctx.active == Some(entry.path.as_path());
                let r = tree_row(
                    ui,
                    indent,
                    None,
                    Some(icons::file_icon(&entry.name)),
                    RichText::new(&entry.name).color(color),
                    &ctx.detail(&entry.path),
                    selected,
                );
                let r = ctx.tooltip(r, &entry.path);
                if r.clicked() {
                    *out = Some(TreeAction::Open(entry.path.clone()));
                }
                r.context_menu(|ui| {
                    if let Some(dir) = entry.path.parent() {
                        dir_menu(ui, dir, out);
                    }
                });
            }
        }
    }
}

fn dir_menu(ui: &mut egui::Ui, dir: &Path, out: &mut Option<TreeAction>) {
    if ui.button("New Go File…").clicked() {
        *out = Some(TreeAction::NewFile(dir.to_path_buf()));
        ui.close_menu();
    }
    if ui.button("New Directory…").clicked() {
        *out = Some(TreeAction::NewDirectory(dir.to_path_buf()));
        ui.close_menu();
    }
    ui.separator();
    if ui.button("Copy Path").clicked() {
        ui.ctx().copy_text(dir.display().to_string());
        ui.close_menu();
    }
    if ui.button("Reveal in Finder").clicked() {
        *out = Some(TreeAction::Reveal(dir.to_path_buf()));
        ui.close_menu();
    }
}

fn dirs_home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

fn variables_ui(ui: &mut egui::Ui, dbg: &Debugger, reference: i64, want: &mut Vec<i64>) {
    match dbg.variables.get(&reference) {
        None => {
            ui.weak("loading…");
            want.push(reference);
        }
        Some(vars) if vars.is_empty() => {
            ui.weak("(empty)");
        }
        Some(vars) => {
            for v in vars {
                let text = RichText::new(format!("{} = {}", v.name, v.value)).monospace();
                if v.reference > 0 {
                    egui::CollapsingHeader::new(text)
                        .id_salt(("var", reference, &v.name))
                        .show(ui, |ui| variables_ui(ui, dbg, v.reference, want))
                        .header_response
                        .on_hover_text(&v.type_name);
                } else {
                    ui.label(text).on_hover_text(&v.type_name);
                }
            }
        }
    }
}

pub(super) fn lines_ui(ui: &mut egui::Ui, id: &str, lines: &[String]) {
    let row_height = ui.text_style_height(&TextStyle::Monospace);
    ScrollArea::both().id_salt(id).auto_shrink(false).stick_to_bottom(true).show_rows(ui, row_height, lines.len(), |ui, range| {
        for line in &lines[range] {
            let color = if line.starts_with("--- FAIL") || line.contains("[failed]") {
                theme::p().error
            } else if line.starts_with("--- PASS") || line.starts_with("ok ") {
                theme::p().green
            } else {
                theme::p().editor_text
            };
            ui.add(egui::Label::new(RichText::new(line).monospace().color(color)).extend());
        }
    });
}

/// Icon and color for an LSP `SymbolKind`.
pub(super) fn symbol_icon(kind: u64) -> (Icon, Color32) {
    match kind {
        6 => (Icon::Method, theme::p().function_declaration),
        12 => (Icon::Function, theme::p().function_declaration),
        8 => (Icon::Field, theme::p().field),
        13 => (Icon::Variable, theme::p().field),
        14 => (Icon::Constant, theme::p().field),
        4 => (Icon::Package, theme::p().package),
        5 | 23 | 26 => (Icon::Struct, theme::p().type_reference),
        11 => (Icon::Interface, theme::p().green),
        _ => (Icon::File, theme::p().text_muted),
    }
}
