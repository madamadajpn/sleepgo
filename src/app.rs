use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{self, vec2, Color32, Event, Id, Margin, Modifiers, RichText, Sense, Stroke, ViewportCommand};

use crate::cli;
use crate::commands::{self, Command};
use crate::icons::{self, Icon};
use crate::macmenu::NativeMenu;
use crate::project::Project;
use crate::settings::Settings;
use crate::settings_ui::{Outcome, SettingsDialog};
use crate::welcome::{self, Welcome};
use crate::{recent, terminal, theme, tools};

const DOUBLE_SHIFT: Duration = Duration::from_millis(400);
/// Room for the macOS traffic lights at the left of the toolbar.
const TRAFFIC_LIGHTS: i8 = 78;

/// Detects a double tap of Shift (Search Everywhere).
#[derive(Default)]
struct ShiftTracker {
    down: bool,
    clean: bool,
    last_tap: Option<Instant>,
}

impl ShiftTracker {
    fn update(&mut self, ctx: &egui::Context) -> bool {
        let (mods, other) = ctx.input(|i| {
            let other = i.events.iter().any(|e| matches!(e, Event::Key { .. } | Event::Text(_) | Event::PointerButton { .. }));
            (i.modifiers, other)
        });
        let only_shift = mods.shift && !mods.alt && !mods.ctrl && !mods.command;
        let mut fired = false;
        if only_shift && !self.down {
            self.down = true;
            self.clean = !other;
        } else if self.down && (other || !only_shift && mods.shift) {
            self.clean = false;
        }
        if !mods.shift && self.down {
            self.down = false;
            if self.clean {
                if self.last_tap.is_some_and(|t| t.elapsed() < DOUBLE_SHIFT) {
                    fired = true;
                    self.last_tap = None;
                } else {
                    self.last_tap = Some(Instant::now());
                }
            }
        } else if other && !self.down {
            self.last_tap = None;
        }
        fired
    }
}

struct CloneDialog {
    url: String,
    /// Folder the repository is cloned into (as `<parent>/<repo name>`).
    parent: String,
    error: Option<String>,
    running: Option<std::sync::mpsc::Receiver<Result<PathBuf, String>>>,
}

/// "github.com/a/b.git" → "b".
fn repo_name(url: &str) -> String {
    let last = url.trim().trim_end_matches('/').rsplit(['/', ':']).next().unwrap_or_default();
    last.strip_suffix(".git").unwrap_or(last).to_owned()
}

struct NewProjectDialog {
    location: String,
    sample: bool,
    error: Option<String>,
}

/// `sleepgo diff a b`: a side-by-side comparison window.
struct DiffWindow {
    id: usize,
    titles: (String, String),
    rows: Vec<crate::diff::Row>,
}

pub struct SleepGoApp {
    /// Open projects, shown as project tabs (like GoLand's tabbed project windows).
    projects: Vec<Project>,
    active_project: usize,
    menu: Option<NativeMenu>,
    /// Last command and when, so a shortcut seen by both the menu bar and egui runs once.
    last_command: Option<(Command, Instant)>,
    recent: Vec<PathBuf>,
    message: Option<String>,
    logo: Option<egui::TextureHandle>,
    settings: Settings,
    settings_dialog: Option<SettingsDialog>,
    new_project: Option<NewProjectDialog>,
    clone: Option<CloneDialog>,
    welcome: Welcome,
    shift: ShiftTracker,
    /// Double-Shift in project windows (their keys arrive separately).
    shift_detached: ShiftTracker,
    /// When the main window last switched project tabs (the new project fades in).
    switched_at: Option<Instant>,
    /// Drawing a project window: the toolbar shows no project tabs.
    drawing_detached: bool,
    /// Menu bar commands for the focused project window.
    detached_pending: Vec<(PathBuf, Command)>,
    /// Requests from later `sleepgo` launches.
    incoming: std::sync::mpsc::Receiver<cli::Incoming>,
    /// `sleepgo --wait` callers, told "done" once their file or project closes.
    waiters: Vec<(PathBuf, std::os::unix::net::UnixStream)>,
    diffs: Vec<DiffWindow>,
    next_diff: usize,
    /// ⌘Q was chosen: let the window close (the close button only closes the projects).
    quitting: bool,
    /// Window / terminal focus in the last frame, for autosave and sync on switching.
    window_focused: bool,
    terminal_was_focused: bool,
    /// Last keyboard or mouse input, for "Save files if the IDE is idle".
    last_input: Instant,
}

impl SleepGoApp {
    pub fn new(cc: &eframe::CreationContext, request: cli::Request) -> Self {
        let settings = Settings::load();
        crate::gosetup::apply_env(&settings);
        theme::set_light(settings.light_theme);
        theme::install(&cc.egui_ctx, settings.ui_font_size, &settings.editor_font);
        let logo = eframe::icon_data::from_png_bytes(include_bytes!("../assets/sleepgo-256.png")).ok().map(|icon| {
            let image = egui::ColorImage::from_rgba_unmultiplied([icon.width as usize, icon.height as usize], &icon.rgba);
            cc.egui_ctx.load_texture("sleepgo-logo", image, egui::TextureOptions::LINEAR)
        });
        let (tx, incoming) = std::sync::mpsc::channel();
        cli::listen(tx, cc.egui_ctx.clone());
        let mut app = Self {
            projects: Vec::new(),
            active_project: 0,
            menu: None,
            last_command: None,
            recent: recent::load(),
            message: None,
            logo,
            settings,
            settings_dialog: None,
            new_project: None,
            clone: None,
            welcome: Welcome::default(),
            shift: ShiftTracker::default(),
            shift_detached: ShiftTracker::default(),
            drawing_detached: false,
            switched_at: None,
            detached_pending: Vec::new(),
            incoming,
            waiters: Vec::new(),
            diffs: Vec::new(),
            next_diff: 0,
            quitting: false,
            window_focused: true,
            terminal_was_focused: false,
            last_input: Instant::now(),
        };
        // "Reopen projects on startup": a plain launch (Dock, Finder, bare `sleepgo`) brings back
        // the project tabs that were open at the last quit; none means the Welcome screen.
        if app.settings.reopen_projects && request.paths.is_empty() && request.diff.is_none() {
            let (open, active) = recent::load_open();
            for p in open {
                app.open_path(p.root.clone(), &cc.egui_ctx);
                if let Some(project) = app.projects.last_mut() {
                    project.restore_tabs(&p.files, p.active_file);
                }
            }
            app.activate_project(active, &cc.egui_ctx);
        }
        app.handle_request(request, None, &cc.egui_ctx);
        app.menu = Some(NativeMenu::new(&app.recent, &cc.egui_ctx));
        app
    }

    /// Saves which project tabs are open, for "Reopen projects on startup".
    fn remember_open(&self) {
        let open: Vec<recent::OpenProject> = self.projects.iter().map(Project::open_state).collect();
        recent::save_open(&open, self.active_project);
    }

    /// The window's close button, like closing GoLand's last project window: the projects
    /// in its tabs close (saving their files) and the Welcome screen appears. Projects in
    /// their own windows stay open. On the Welcome screen it quits.
    fn close_all_projects(&mut self, ctx: &egui::Context) {
        let mut i = 0;
        while i < self.projects.len() {
            if self.projects[i].detached {
                i += 1;
            } else {
                self.projects.remove(i).shutdown();
            }
        }
        self.active_project = 0;
        self.after_close(ctx);
    }

    /// After a project closed: the main window shows a neighbouring tab, or Welcome.
    fn after_close(&mut self, ctx: &egui::Context) {
        let n = self.projects.len();
        let from = self.active_project.min(n);
        let near = (from..n).chain((0..from).rev()).find(|&i| !self.projects[i].detached);
        match near {
            Some(i) => self.activate_project(i, ctx),
            None => {
                // No tab left; `get` finds nothing, so the main window shows Welcome.
                self.active_project = usize::MAX;
                self.welcome.reset();
                ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, ViewportCommand::Title("SleepGo".to_owned()));
            }
        }
        self.remember_open();
    }

    /// Move Tab to New Window (macOS window tabs): the project gets its own window.
    fn detach(&mut self, index: usize, ctx: &egui::Context) {
        let tabs = self.projects.iter().filter(|p| !p.detached).count();
        if tabs < 2 || self.projects.get(index).is_none_or(|p| p.detached) {
            return;
        }
        self.projects[index].detached = true;
        if index == self.active_project {
            self.after_close(ctx);
        }
    }

    fn project(&self) -> Option<&Project> {
        self.projects.get(self.active_project)
    }

    fn activate_project(&mut self, index: usize, ctx: &egui::Context) {
        if let Some(p) = self.projects.get(index) {
            if p.detached {
                // In its own window: bring that window to the front instead.
                ctx.send_viewport_cmd_to(project_viewport(&p.root), ViewportCommand::Focus);
                return;
            }
            if self.active_project != index {
                self.switched_at = Some(Instant::now());
            }
            self.active_project = index;
            ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, ViewportCommand::Title(format!("SleepGo — {}", p.root.display())));
        }
    }

    /// Opens a folder as the project, or a file (inside the current project,
    /// or with its folder as a new project when none is open).
    fn open_path(&mut self, path: PathBuf, ctx: &egui::Context) {
        let path = match path.canonicalize() {
            Ok(p) => p,
            Err(_) => {
                self.message = Some(format!("Path not found: {}", path.display()));
                return;
            }
        };
        if path.is_file() {
            if let Some(project) = self.projects.get_mut(self.active_project) {
                project.open_file(path);
                return;
            }
        }
        let (root, file) = if path.is_dir() {
            (path, None)
        } else {
            match path.parent() {
                Some(parent) => (parent.to_path_buf(), Some(path)),
                None => return,
            }
        };
        // Already open: switch to its tab. Otherwise open it in a new project tab.
        let index = match self.projects.iter().position(|p| p.root == root) {
            Some(i) => i,
            None => {
                self.projects.push(Project::new(root.clone(), ctx));
                self.projects.len() - 1
            }
        };
        if let Some(file) = file {
            self.projects[index].open_file(file);
        }
        self.activate_project(index, ctx);
        self.remember_open();
        recent::push(&mut self.recent, root);
        if let Some(menu) = &mut self.menu {
            menu.rebuild(&self.recent);
        }
        self.message = None;
    }

    /// Opens what a `sleepgo` command line asked for, like GoLand's launcher.
    fn handle_request(&mut self, req: cli::Request, stream: Option<std::os::unix::net::UnixStream>, ctx: &egui::Context) {
        if let Some((left, right)) = &req.diff {
            let read = |p: &PathBuf| std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()));
            match (read(left), read(right)) {
                (Ok(a), Ok(b)) => {
                    let titles = (left.display().to_string(), right.display().to_string());
                    self.diffs.push(DiffWindow { id: self.next_diff, titles, rows: crate::diff::rows(&a, &b) });
                    self.next_diff += 1;
                }
                (Err(e), _) | (_, Err(e)) => self.message = Some(e),
            }
        }
        for path in &req.paths {
            self.open_path(path.clone(), ctx);
            if let (true, Some(line), Some(project)) = (path.is_file(), req.line, self.projects.get_mut(self.active_project)) {
                project.open_at(path.clone(), line, req.column.unwrap_or(1));
            }
        }
        if let Some(stream) = stream {
            match req.paths.last() {
                Some(path) => self.waiters.push((path.clone(), stream)),
                None => drop(stream),
            }
        }
        // Even a bare `sleepgo` brings the window to the front.
        ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
    }

    /// Answers `--wait` callers whose file or project is no longer open.
    fn update_waiters(&mut self) {
        let projects = &self.projects;
        self.waiters.retain_mut(|(path, stream)| {
            let open = projects.iter().any(|p| p.root == *path || p.has_open(path));
            if !open {
                use std::io::Write;
                let _ = stream.write_all(b"done\n");
            }
            open
        });
    }

    fn diffs_ui(&mut self, ctx: &egui::Context) {
        self.diffs.retain(|d| {
            let mut open = true;
            egui::Window::new(format!("Diff: {} ↔ {}", file_name(&d.titles.0), file_name(&d.titles.1)))
                .id(Id::new(("cli-diff", d.id)))
                .collapsible(false)
                .open(&mut open)
                .default_size([980.0, 600.0])
                .show(ctx, |ui| crate::diff::side_by_side(ui, &d.rows, &d.titles.0, &d.titles.1));
            open
        });
    }

    /// Settings › System Settings › "Default project directory:", when it exists.
    fn project_dir(&self) -> Option<PathBuf> {
        let dir = self.settings.default_project_dir.trim();
        let dir = match dir.strip_prefix("~/") {
            Some(rest) => std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default().join(rest),
            None => PathBuf::from(dir),
        };
        (!dir.as_os_str().is_empty() && dir.is_dir()).then_some(dir)
    }

    fn dialog_dir(&self) -> Option<PathBuf> {
        self.project().map(|p| p.root.clone()).or_else(|| std::env::var_os("HOME").map(PathBuf::from))
    }

    fn execute(&mut self, command: Command, ctx: &egui::Context) {
        match command {
            Command::NewProject => {
                let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
                let base = self.project_dir().unwrap_or_else(|| home.join("GolandProjects"));
                let mut location = base.join("untitled");
                let mut n = 1;
                while location.exists() {
                    location = base.join(format!("untitled{n}"));
                    n += 1;
                }
                self.new_project = Some(NewProjectDialog { location: location.display().to_string(), sample: true, error: None });
            }
            Command::OpenFolder => {
                let mut dialog = rfd::FileDialog::new().set_title("Open");
                if let Some(dir) = self.project_dir().or_else(|| self.dialog_dir()) {
                    dialog = dialog.set_directory(dir);
                }
                if let Some(dir) = dialog.pick_folder() {
                    self.open_path(dir, ctx);
                }
            }
            Command::OpenFile => {
                let mut dialog = rfd::FileDialog::new().set_title("Open File");
                if let Some(dir) = self.dialog_dir() {
                    dialog = dialog.set_directory(dir);
                }
                if let Some(file) = dialog.pick_file() {
                    self.open_path(file, ctx);
                }
            }
            Command::OpenRecent(path) => self.open_path(path, ctx),
            Command::CloneRepository => {
                let parent = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default().join("GolandProjects");
                self.clone = Some(CloneDialog { url: String::new(), parent: parent.display().to_string(), error: None, running: None });
            }
            Command::Activate(tw) if self.project().is_none() => self.welcome.activate(tw),
            Command::CloseProject => {
                if self.active_project < self.projects.len() {
                    let mut project = self.projects.remove(self.active_project);
                    project.shutdown();
                }
                self.after_close(ctx);
            }
            Command::MoveTabToNewWindow => self.detach(self.active_project, ctx),
            Command::MergeAllWindows => {
                for project in &mut self.projects {
                    project.detached = false;
                }
                if self.project().is_none() && !self.projects.is_empty() {
                    self.activate_project(0, ctx);
                }
            }
            Command::Exit => {
                self.quitting = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            Command::NextProjectWindow | Command::PreviousProjectWindow if !self.projects.is_empty() => {
                let n = self.projects.len();
                let current = self.active_project.min(n - 1);
                let next = if command == Command::NextProjectWindow { current + 1 } else { current + n - 1 };
                self.activate_project(next % n, ctx);
            }
            Command::Settings => self.settings_dialog = Some(SettingsDialog::new(&self.settings, None)),
            Command::SetupGoroot => self.settings_dialog = Some(SettingsDialog::new(&self.settings, Some(SettingsDialog::go_root_page()))),
            Command::ZoomInIde | Command::ZoomOutIde | Command::ResetIdeZoom => {
                let zoom = match command {
                    Command::ZoomInIde => ctx.zoom_factor() + 0.1,
                    Command::ZoomOutIde => ctx.zoom_factor() - 0.1,
                    _ => 1.0,
                };
                ctx.set_zoom_factor(zoom.clamp(0.6, 2.0));
            }
            Command::IncreaseFontSize | Command::DecreaseFontSize => {
                let delta = if command == Command::IncreaseFontSize { 1.0 } else { -1.0 };
                self.settings.editor_font_size = (self.settings.editor_font_size + delta).clamp(9.0, 28.0);
                self.settings.save();
            }
            Command::ToggleFullScreen => {
                let full = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!full));
            }
            Command::MinimizeWindow => ctx.send_viewport_cmd(ViewportCommand::Minimized(true)),
            Command::ViewOption(key) => {
                match key.as_str() {
                    "created" => self.settings.show_created_time ^= true,
                    "modified" => self.settings.show_modified_time ^= true,
                    _ => {}
                }
                self.settings.save();
            }
            Command::AnnotateOption(key) => {
                self.settings.set_annotate_option(&key);
                self.settings.save();
            }
            Command::ToggleFileSize => {
                self.settings.show_file_size = !self.settings.show_file_size;
                self.settings.save();
            }
            Command::ToggleInlayHints => {
                self.settings.show_inlay_hints = !self.settings.show_inlay_hints;
                self.settings.save();
            }
            Command::SwitchTheme => {
                self.settings.light_theme = !self.settings.light_theme;
                theme::set_light(self.settings.light_theme);
                theme::apply_style(ctx, self.settings.ui_font_size);
                self.settings.save();
            }
            other => {
                if let Some(project) = self.projects.get_mut(self.active_project) {
                    project.execute(other, ctx);
                }
            }
        }
    }

    /// Project tabs at the top of the window, like macOS tabbed project windows in GoLand:
    /// drag a tab sideways to reorder it, down out of the bar to move it to a new window.
    fn project_tabs(&mut self, ctx: &egui::Context, left: i8) {
        let frame = egui::Frame::new().fill(theme::p().main_bg).inner_margin(Margin { left, right: 10, top: 4, bottom: 0 });
        let mut activate = None;
        let mut close = None;
        let mut command = None;
        let mut close_others = None;
        let mut reorder = None;
        let tabs: Vec<usize> = (0..self.projects.len()).filter(|&i| !self.projects[i].detached).collect();
        let any_detached = tabs.len() < self.projects.len();
        egui::TopBottomPanel::top("project-tabs").show_separator_line(false).exact_height(32.0).frame(frame).show(ctx, |ui| {
            let bar = ui.max_rect();
            let drag = ui.interact(bar, Id::new("tabs-drag"), Sense::click_and_drag());
            if drag.drag_started() && pointer_on(ctx, ui.layer_id()) {
                ctx.send_viewport_cmd(ViewportCommand::StartDrag);
            }
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let width = ((ui.available_width() - 8.0) / tabs.len() as f32).min(260.0);
                let mut rects = Vec::new();
                let mut dragging = None;
                // The selected tab's background, painted under the tabs once its place is known.
                let pill = ui.painter().add(egui::Shape::Noop);
                let mut pill_target = None;
                for &i in &tabs {
                    let project = &self.projects[i];
                    let selected = i == self.active_project;
                    let (rect, _) = ui.allocate_exact_size(vec2(width, 26.0), Sense::hover());
                    let r = ui.interact(rect, project.ui_id().with("project-tab"), Sense::click_and_drag());
                    rects.push((i, rect));
                    let c = theme::p();
                    if selected {
                        pill_target = Some(rect);
                    } else if r.dragged() {
                        ui.painter().rect_filled(rect, 7.0, c.panel_bg);
                    } else if r.hovered() {
                        ui.painter().rect_filled(rect, 7.0, theme::overlay(14));
                    }
                    let name = project.name();
                    paint_badge(ui, rect.left_center() + vec2(18.0, 0.0), &name);
                    let color = if selected { c.text } else { c.text_muted };
                    let close_rect = egui::Rect::from_center_size(rect.right_center() - vec2(14.0, 0.0), vec2(16.0, 16.0));
                    // A long project name ends in "…" before the close button instead of running under it.
                    let text_x = rect.left() + 34.0;
                    let galley = theme::truncated(ui.painter(), name.clone(), egui::FontId::proportional(12.5), color, close_rect.left() - 6.0 - text_x);
                    ui.painter().galley(egui::pos2(text_x, rect.center().y - galley.size().y / 2.0), galley, color);
                    let on_close = r.hover_pos().is_some_and(|p| close_rect.contains(p));
                    if r.hovered() || selected {
                        icons::paint(ui.painter(), close_rect, Icon::Close, if on_close { c.text } else { c.text_muted });
                    }
                    if r.drag_started() {
                        activate = Some(i);
                    }
                    if r.dragged() {
                        dragging = r.interact_pointer_pos().map(|p| (i, p));
                    }
                    // Dropped well below the bar: Move Tab to New Window.
                    if r.drag_stopped() && tabs.len() > 1 && ctx.pointer_latest_pos().is_some_and(|p| p.y > bar.bottom() + 40.0) {
                        command = Some((i, Command::MoveTabToNewWindow));
                    }
                    let r = r.on_hover_text(project.root.display().to_string());
                    if r.clicked() {
                        if on_close {
                            close = Some(i)
                        } else {
                            activate = Some(i)
                        }
                    }
                    if r.middle_clicked() {
                        close = Some(i);
                    }
                    r.context_menu(|ui| {
                        if ui.button("Close Tab").clicked() {
                            close = Some(i);
                            ui.close_menu();
                        }
                        if ui.add_enabled(tabs.len() > 1, egui::Button::new("Close Other Tabs")).clicked() {
                            close_others = Some(i);
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.add_enabled(tabs.len() > 1, egui::Button::new("Move Tab to New Window")).clicked() {
                            command = Some((i, Command::MoveTabToNewWindow));
                            ui.close_menu();
                        }
                        if ui.add_enabled(any_detached, egui::Button::new("Merge All Project Windows")).clicked() {
                            command = Some((i, Command::MergeAllWindows));
                            ui.close_menu();
                        }
                    });
                }
                // Switching tabs slides the background to the new tab.
                if let Some(target) = pill_target {
                    let x = ctx.animate_value_with_time(Id::new("project-tab-pill"), target.left(), 0.18);
                    let rect = egui::Rect::from_min_size(egui::pos2(x, target.top()), target.size());
                    ui.painter().set(pill, egui::Shape::rect_filled(rect, 7.0, theme::p().panel_bg));
                }
                // Dragged over a neighbour: swap places with it.
                if let Some((i, p)) = dragging {
                    if p.y <= bar.bottom() + 40.0 {
                        if let Some(&(j, _)) = rects.iter().find(|(j, r)| *j != i && r.x_range().contains(p.x)) {
                            reorder = Some((i, j));
                        }
                    }
                }
            });
        });
        if let Some((i, j)) = reorder {
            self.projects.swap(i, j);
            if self.active_project == i {
                self.active_project = j;
            } else if self.active_project == j {
                self.active_project = i;
            }
            self.remember_open();
        }
        if let Some(i) = activate {
            self.activate_project(i, ctx);
        }
        if let Some(i) = close {
            self.active_project = i;
            self.execute(Command::CloseProject, ctx);
        }
        if let Some(i) = close_others {
            let keep = self.projects[i].root.clone();
            let mut k = 0;
            while k < self.projects.len() {
                if self.projects[k].root != keep && !self.projects[k].detached {
                    self.projects.remove(k).shutdown();
                } else {
                    k += 1;
                }
            }
            self.active_project = self.projects.iter().position(|p| p.root == keep).unwrap_or(0);
            self.after_close(ctx);
        }
        match command {
            Some((i, Command::MoveTabToNewWindow)) => self.detach(i, ctx),
            Some((_, c)) => self.execute(c, ctx),
            None => {}
        }
    }

    fn toolbar(&mut self, ctx: &egui::Context, pending: &mut Vec<Command>) {
        // Traffic lights take the top-left corner, except in full screen (where they hide)
        // or when the project tabs above the toolbar already leave room for them.
        let fullscreen = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
        let tabs = !self.drawing_detached && self.projects.iter().filter(|p| !p.detached).count() > 1;
        if tabs {
            self.project_tabs(ctx, if fullscreen { 10 } else { TRAFFIC_LIGHTS });
        }
        let left = if fullscreen || tabs { 10 } else { TRAFFIC_LIGHTS };
        let mut widget_activate = None;
        let frame = egui::Frame::new().fill(theme::p().main_bg).inner_margin(Margin { left, right: 10, top: 0, bottom: 0 });
        egui::TopBottomPanel::top("main-toolbar").show_separator_line(false).exact_height(40.0).frame(frame).show(ctx, |ui| {
            // Empty toolbar space moves the window, like a title bar.
            let drag = ui.interact(ui.max_rect(), Id::new("toolbar-drag"), Sense::click_and_drag());
            if drag.drag_started() && pointer_on(ctx, ui.layer_id()) {
                ctx.send_viewport_cmd(ViewportCommand::StartDrag);
            }
            if drag.double_clicked() {
                let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
            }
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let menu = egui::menu::menu_custom_button(ui, icon_button_base(), |ui| {
                    ui.set_min_width(200.0);
                    for (title, items) in commands::main_menu() {
                        ui.menu_button(title, |ui| {
                            ui.set_min_width(280.0);
                            for item in items {
                                match item {
                                    Some(command) => {
                                        if crate::project::menu_entry(ui, &command) {
                                            pending.push(command);
                                        }
                                    }
                                    None => {
                                        ui.separator();
                                    }
                                }
                            }
                        });
                    }
                    ui.menu_button("Window", |ui| {
                        for command in [Command::NextProjectWindow, Command::PreviousProjectWindow] {
                            if crate::project::menu_entry(ui, &command) {
                                pending.push(command);
                            }
                        }
                    });
                    ui.separator();
                    if ui.add(egui::Button::new("Quit SleepGo").shortcut_text("⌘Q")).clicked() {
                        pending.push(Command::Exit);
                    }
                });
                icons::paint(ui.painter(), menu.response.rect.shrink(6.0), Icon::Menu, theme::p().text_muted);

                let label = self.project().map(Project::name).unwrap_or_else(|| "SleepGo".to_owned());
                let open: Vec<(usize, PathBuf)> = self.projects.iter().enumerate().filter(|(_, p)| !p.detached).map(|(i, p)| (i, p.root.clone())).collect();
                let has_project = self.project().is_some();
                let project_dir = self.project_dir();
                let mut widget_actions = Vec::new();
                let widget = egui::menu::menu_custom_button(ui, project_button(&label), |ui| {
                    crate::projectwidget::popup(ui, &self.recent, &open, self.active_project, has_project, project_dir.as_deref(), &mut widget_actions);
                });
                if widget.response.clicked() {
                    crate::projectwidget::reset(ctx);
                }
                for action in widget_actions {
                    match action {
                        crate::projectwidget::Action::Run(command) => pending.push(command),
                        crate::projectwidget::Action::Activate(i) => widget_activate = Some(i),
                        crate::projectwidget::Action::RemoveRecent(path) => {
                            self.recent.retain(|p| *p != path);
                            recent::save(&self.recent);
                            if let Some(menu) = &mut self.menu {
                                menu.rebuild(&self.recent);
                            }
                        }
                    }
                }
                paint_badge(ui, widget.response.rect.left_center() + vec2(15.0, 0.0), &label);
                crate::project::paint_chevron(ui, &widget.response);

                if let Some(project) = self.projects.get_mut(self.active_project) {
                    project.toolbar_left(ui);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icons::button(ui, Icon::Settings, theme::p().text_muted, 28.0, false).on_hover_text("Settings  ⌘,").clicked() {
                        pending.push(Command::Settings);
                    }
                    if self.project().is_none() {
                        // Run widgets stay visible but disabled until a project is open, as in GoLand.
                        let off = theme::p().text_disabled;
                        icons::button(ui, Icon::Search, off, 28.0, false);
                        ui.add_space(8.0);
                        icons::button(ui, Icon::Debug, off, 28.0, false).on_hover_text("Open a project to debug");
                        icons::button(ui, Icon::Run, off, 28.0, false).on_hover_text("Open a project to run");
                        ui.add_enabled(false, crate::project::toolbar_button("Add Configuration"));
                    } else {
                        let search = icons::button(ui, Icon::Search, theme::p().text_muted, 28.0, false);
                        if search.on_hover_text("Search Everywhere  Double ⇧").clicked() {
                            pending.push(Command::SearchEverywhere);
                        }
                        ui.add_space(8.0);
                        if let Some(project) = self.projects.get_mut(self.active_project) {
                            project.toolbar_right(ui);
                        }
                    }
                });
            });
        });
        if let Some(i) = widget_activate {
            self.activate_project(i, ctx);
        }
    }

    fn settings_ui(&mut self, ctx: &egui::Context) {
        let Some(dialog) = self.settings_dialog.as_mut() else {
            return;
        };
        match dialog.ui(ctx) {
            Outcome::None => {}
            Outcome::Cancel => self.settings_dialog = None,
            Outcome::Apply { settings, close } => {
                self.apply_settings(*settings, ctx);
                if close {
                    self.settings_dialog = None;
                }
            }
        }
    }

    fn apply_settings(&mut self, new: Settings, ctx: &egui::Context) {
        let old = std::mem::replace(&mut self.settings, new);
        let s = &self.settings;
        if s.editor_font != old.editor_font {
            theme::set_light(s.light_theme);
            theme::install(ctx, s.ui_font_size, &s.editor_font);
        } else if s.ui_font_size != old.ui_font_size || s.light_theme != old.light_theme {
            theme::set_light(s.light_theme);
            theme::apply_style(ctx, s.ui_font_size);
        }
        let go_changed = (&s.goroot, &s.gopath, s.use_system_gopath, s.go_modules, &s.go_env, s.vendoring)
            != (&old.goroot, &old.gopath, old.use_system_gopath, old.go_modules, &old.go_env, old.vendoring)
            || (&s.build_os, &s.build_arch, &s.cgo, &s.build_tags, &s.go_experiments)
                != (&old.build_os, &old.build_arch, &old.cgo, &old.build_tags, &old.go_experiments)
            || s.complete_unimported != old.complete_unimported;
        if go_changed {
            crate::gosetup::apply_env(s);
            for project in &mut self.projects {
                project.go_settings_changed(ctx);
            }
        }
        self.settings.save();
    }

    fn new_project_ui(&mut self, ctx: &egui::Context) {
        let Some(d) = self.new_project.as_mut() else {
            return;
        };
        let mut create = false;
        let mut cancel = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, egui::Key::Escape));
        egui::Window::new("New Project").collapsible(false).resizable(false).fixed_size([560.0, 0.0]).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(
            ctx,
            |ui| {
                egui::Grid::new("new-project").num_columns(2).spacing([12.0, 10.0]).show(ui, |ui| {
                    ui.label("Location:");
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut d.location).desired_width(380.0));
                        if ui.button("…").clicked() {
                            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                let name = PathBuf::from(&d.location).file_name().map(|n| n.to_owned()).unwrap_or_default();
                                d.location = dir.join(name).display().to_string();
                            }
                        }
                    });
                    ui.end_row();
                    ui.label("Module:");
                    ui.label(RichText::new(module_name(&d.location)).monospace().color(theme::p().text_muted));
                    ui.end_row();
                    ui.label("");
                    ui.checkbox(&mut d.sample, "Add sample code (main.go)");
                    ui.end_row();
                });
                if let Some(e) = &d.error {
                    ui.colored_label(theme::p().red, e);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    create = ui.add(egui::Button::new(RichText::new("Create").color(Color32::WHITE)).fill(theme::p().accent)).clicked();
                    cancel |= ui.button("Cancel").clicked();
                });
            },
        );
        if create {
            match create_project(&d.location, d.sample) {
                Ok(path) => {
                    self.new_project = None;
                    self.open_path(path.clone(), ctx);
                    if let (true, Some(p)) = (path.join("main.go").exists(), self.projects.get_mut(self.active_project)) {
                        p.open_file(path.join("main.go"));
                    }
                }
                Err(e) => d.error = Some(e),
            }
        } else if cancel {
            self.new_project = None;
        }
    }

    fn clone_ui(&mut self, ctx: &egui::Context) {
        let Some(d) = self.clone.as_mut() else {
            return;
        };
        if let Some(result) = d.running.as_ref().and_then(|rx| rx.try_recv().ok()) {
            d.running = None;
            match result {
                Ok(path) => {
                    self.clone = None;
                    self.open_path(path, ctx);
                    return;
                }
                Err(e) => d.error = Some(e),
            }
        }
        let busy = d.running.is_some();
        let target = PathBuf::from(d.parent.trim()).join(repo_name(&d.url));
        let mut start = false;
        let mut cancel = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, egui::Key::Escape));
        egui::Window::new("Get from Version Control")
            .collapsible(false)
            .resizable(false)
            .fixed_size([600.0, 0.0])
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                egui::Grid::new("clone").num_columns(2).spacing([12.0, 10.0]).show(ui, |ui| {
                    ui.label("URL:");
                    let r = ui.add_enabled(!busy, egui::TextEdit::singleline(&mut d.url).hint_text("https://github.com/user/repo.git").desired_width(440.0));
                    start |= r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    ui.end_row();
                    ui.label("Directory:");
                    ui.horizontal(|ui| {
                        ui.add_enabled(!busy, egui::TextEdit::singleline(&mut d.parent).desired_width(400.0));
                        if ui.add_enabled(!busy, egui::Button::new("…")).clicked() {
                            if let Some(dir) = rfd::FileDialog::new().set_directory(&d.parent).pick_folder() {
                                d.parent = dir.display().to_string();
                            }
                        }
                    });
                    ui.end_row();
                    ui.label("");
                    ui.label(RichText::new(target.display().to_string()).monospace().color(theme::p().text_muted));
                    ui.end_row();
                });
                if let Some(e) = &d.error {
                    ui.colored_label(theme::p().red, e);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    let label = if busy { "Cloning…" } else { "Clone" };
                    let ok = !busy && !repo_name(&d.url).is_empty();
                    start |= ui.add_enabled(ok, egui::Button::new(RichText::new(label).color(Color32::WHITE)).fill(theme::p().accent)).clicked();
                    cancel |= ui.add_enabled(!busy, egui::Button::new("Cancel")).clicked();
                    if busy {
                        ui.spinner();
                    }
                });
            });
        if start && !busy && !repo_name(&d.url).is_empty() {
            if target.exists() {
                d.error = Some(format!("{} already exists", target.display()));
                return;
            }
            d.error = None;
            let (tx, rx) = std::sync::mpsc::channel();
            d.running = Some(rx);
            let (url, ctx) = (d.url.trim().to_owned(), ctx.clone());
            std::thread::spawn(move || {
                if let Some(parent) = target.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let mut cmd = std::process::Command::new("git");
                cmd.args(["clone", "--", &url]).arg(&target).env("GIT_TERMINAL_PROMPT", "0");
                let (ok, _, err) = tools::run_capture(&mut cmd);
                let _ = tx.send(if ok { Ok(target) } else { Err(err.trim().to_owned()) });
                ctx.request_repaint();
            });
        } else if cancel && !busy {
            self.clone = None;
        }
    }
}

fn module_name(location: &str) -> String {
    PathBuf::from(location).file_name().map(|n| n.to_string_lossy().to_lowercase().replace(' ', "-")).unwrap_or_default()
}

/// Creates a folder with `go mod init` and, optionally, a hello-world main.go.
fn create_project(location: &str, sample: bool) -> Result<PathBuf, String> {
    let path = PathBuf::from(location.trim());
    if path.as_os_str().is_empty() {
        return Err("Choose a location".to_owned());
    }
    if path.join("go.mod").exists() {
        return Err("A Go module already exists there".to_owned());
    }
    std::fs::create_dir_all(&path).map_err(|e| e.to_string())?;
    let mut cmd = std::process::Command::new(tools::resolve("go"));
    cmd.current_dir(&path).args(["mod", "init", &module_name(location)]);
    let (ok, _, err) = tools::run_capture(&mut cmd);
    if !ok {
        return Err(err.trim().to_owned());
    }
    if sample {
        let main = "package main\n\nimport \"fmt\"\n\nfunc main() {\n\tfmt.Println(\"Hello, SleepGo!\")\n}\n";
        std::fs::write(path.join("main.go"), main).map_err(|e| e.to_string())?;
    }
    Ok(path)
}

fn icon_button_base() -> egui::Button<'static> {
    egui::Button::new("").fill(Color32::TRANSPARENT).stroke(Stroke::NONE).min_size(vec2(28.0, 28.0)).corner_radius(6)
}

fn project_button(name: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(format!("        {name}      ")).family(theme::semibold()).color(theme::p().text))
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .min_size(vec2(0.0, 28.0))
        .corner_radius(6)
}

/// GoLand's project badge: initials on a color derived from the name.
pub fn paint_badge(ui: &egui::Ui, center: egui::Pos2, name: &str) {
    let hue = name.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32)) % 360;
    let color: Color32 = egui::ecolor::Hsva::new(hue as f32 / 360.0, 0.55, 0.62, 1.0).into();
    let words: Vec<&str> = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let initials: String = if words.len() >= 2 {
        words.iter().take(2).filter_map(|w| w.chars().next()).collect()
    } else {
        name.chars().filter(|c| c.is_alphanumeric()).take(2).collect()
    };
    let rect = egui::Rect::from_center_size(center, vec2(22.0, 22.0));
    ui.painter().rect_filled(rect, 5.0, color);
    let font = egui::FontId::new(10.5, theme::semibold());
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, initials.to_uppercase(), font, Color32::WHITE);
}

impl eframe::App for SleepGoApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // While the terminal has focus, only ⌘ shortcuts reach the IDE; ⌃C/⌃D/⌃R etc. go to the shell.
        let terminal_focused = terminal::has_focus(ctx);
        terminal::set_options(&self.settings);
        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting && self.project().is_some() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.close_all_projects(ctx);
        }
        self.autosave_and_sync(ctx, terminal_focused);
        let mut pending = shortcut_commands(ctx, terminal_focused);
        if self.project().is_some() && self.shift.update(ctx) {
            pending.push(Command::SearchEverywhere);
        }
        // Menu bar commands go to the focused window: a project window, or this one.
        let focused_window = self
            .projects
            .iter()
            .find(|p| p.detached && ctx.input_for(project_viewport(&p.root), |i| i.viewport().focused).unwrap_or(false))
            .map(|p| p.root.clone());
        if let Some(menu) = &mut self.menu {
            menu.set_plain_shortcuts(!terminal_focused);
            let commands = menu.poll();
            match &focused_window {
                Some(root) => self.detached_pending.extend(commands.into_iter().map(|c| (root.clone(), c))),
                None => pending.extend(commands),
            }
        }
        self.toolbar(ctx, &mut pending);
        for command in pending.drain(..) {
            self.run(command, ctx);
        }

        match self.projects.get_mut(self.active_project) {
            Some(project) => pending = project.ui(ctx, &self.settings),
            None => {
                for action in self.welcome.ui(ctx, &self.recent, &mut self.settings, self.logo.as_ref(), self.message.as_deref()) {
                    match action {
                        welcome::Action::Run(command) => pending.push(command),
                        welcome::Action::RemoveRecent(path) => {
                            self.recent.retain(|p| *p != path);
                            recent::save(&self.recent);
                            if let Some(menu) = &mut self.menu {
                                menu.rebuild(&self.recent);
                            }
                        }
                        welcome::Action::SaveSettings => self.settings.save(),
                    }
                }
            }
        }
        self.fade_in(ctx);
        self.settings_ui(ctx);
        self.new_project_ui(ctx);
        self.clone_ui(ctx);
        self.diffs_ui(ctx);
        for command in pending {
            self.run(command, ctx);
        }
        while let Ok(incoming) = self.incoming.try_recv() {
            self.handle_request(incoming.request, incoming.stream, ctx);
        }
        if !self.waiters.is_empty() {
            self.update_waiters();
        }
        let windows: Vec<PathBuf> = self.projects.iter().filter(|p| p.detached).map(|p| p.root.clone()).collect();
        for root in windows {
            let builder = egui::ViewportBuilder::default()
                .with_title(format!("SleepGo — {}", root.display()))
                .with_inner_size([1280.0, 820.0])
                .with_min_inner_size([800.0, 500.0])
                .with_fullsize_content_view(true)
                .with_title_shown(false)
                .with_titlebar_shown(false);
            ctx.show_viewport_immediate(project_viewport(&root), builder, |ctx, _| self.project_window(&root, ctx));
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.remember_open();
        for project in &mut self.projects {
            project.shutdown();
        }
        cli::stop_listening();
    }
}

/// The native window of a project moved out of the tabs.
fn project_viewport(root: &Path) -> egui::ViewportId {
    egui::ViewportId::from_hash_of(("project-window", root))
}

/// Commands whose shortcut was pressed. While the terminal has focus only ⌘ shortcuts
/// (and the Switcher) reach the IDE; ⌃C/⌃D/⌃R etc. go to the shell.
fn shortcut_commands(ctx: &egui::Context, terminal_focused: bool) -> Vec<Command> {
    ctx.input_mut(|i| {
        commands::shortcuts()
            .into_iter()
            .filter(|(shortcut, command)| {
                let editing = matches!(command, Command::CommentLine | Command::DuplicateLine | Command::DeleteLine);
                // The Switcher (⌃Tab) works from the terminal too, as in GoLand.
                let switcher = matches!(command, Command::Switcher | Command::SwitcherBack);
                !terminal_focused || switcher || (shortcut.modifiers.command && !editing && !terminal::owns_shortcut(shortcut))
            })
            .filter(|(shortcut, _)| i.consume_shortcut(shortcut))
            .map(|(_, command)| command)
            .collect()
    })
}

/// Whether the pointer is over `layer` itself, not a popup or window drawn on top of it.
fn pointer_on(ctx: &egui::Context, layer: egui::LayerId) -> bool {
    ctx.pointer_interact_pos().is_some_and(|pos| ctx.layer_id_at(pos) == Some(layer))
}

fn file_name(path: &str) -> String {
    std::path::Path::new(path).file_name().map_or_else(|| path.to_owned(), |n| n.to_string_lossy().into_owned())
}

impl SleepGoApp {
    /// After switching project tabs, the new project fades in under the tab bar.
    fn fade_in(&mut self, ctx: &egui::Context) {
        const FADE: f32 = 0.15;
        let Some(at) = self.switched_at else {
            return;
        };
        let t = at.elapsed().as_secs_f32() / FADE;
        if t >= 1.0 {
            self.switched_at = None;
            return;
        }
        let mut rect = ctx.screen_rect();
        rect.min.y += 36.0;
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::new("project-fade")));
        painter.rect_filled(rect, 0.0, theme::p().main_bg.gamma_multiply(1.0 - t));
        ctx.request_repaint();
    }

    /// A project in its own window: toolbar and project UI, with commands run against it.
    fn project_window(&mut self, root: &Path, ctx: &egui::Context) {
        let Some(index) = self.projects.iter().position(|p| p.root == root && p.detached) else {
            return;
        };
        if ctx.input(|i| i.viewport().close_requested()) {
            // Closing the window closes its project, like a GoLand project window.
            self.projects.remove(index).shutdown();
            if self.active_project != usize::MAX && self.active_project > index {
                self.active_project -= 1;
            }
            self.remember_open();
            return;
        }
        let main = self.projects.get(self.active_project).map(|p| p.root.clone());
        let count = self.projects.len();
        let terminal_focused = terminal::has_focus(ctx);
        let mut pending = shortcut_commands(ctx, terminal_focused);
        if self.shift_detached.update(ctx) {
            pending.push(Command::SearchEverywhere);
        }
        let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.detached_pending).into_iter().partition(|(r, _)| r == root);
        self.detached_pending = rest;
        pending.extend(mine.into_iter().map(|(_, c)| c));
        self.active_project = index;
        self.drawing_detached = true;
        self.toolbar(ctx, &mut pending);
        for command in pending.drain(..) {
            self.run(command, ctx);
        }
        if let Some(project) = self.projects.get_mut(self.active_project).filter(|p| p.root == root) {
            pending = project.ui(ctx, &self.settings);
        }
        for command in pending {
            self.run(command, ctx);
        }
        self.drawing_detached = false;
        // Back to the main window's tab (a project opened from here becomes its tab).
        let opened = (self.projects.len() > count).then(|| self.projects.len() - 1);
        self.active_project = opened
            .or_else(|| main.and_then(|m| self.projects.iter().position(|p| p.root == m && !p.detached)))
            .or_else(|| self.projects.iter().position(|p| !p.detached))
            .unwrap_or(usize::MAX);
    }

    /// GoLand's System Settings › Autosave and Sync external changes: save when switching to
    /// another app or to the built-in terminal and after the idle time; re-read the disk when
    /// the window is activated again.
    fn autosave_and_sync(&mut self, ctx: &egui::Context, terminal_focused: bool) {
        let s = &self.settings;
        let focused = ctx.input(|i| i.viewport().focused).unwrap_or(true);
        let to_terminal = terminal_focused && !self.terminal_was_focused;
        self.terminal_was_focused = terminal_focused;
        let deactivated = !focused && self.window_focused;
        let activated = focused && !self.window_focused;
        self.window_focused = focused;
        if s.save_on_deactivation && (deactivated || to_terminal) {
            for project in &mut self.projects {
                project.autosave(ctx);
            }
        }
        if activated && s.sync_on_activation {
            for project in &mut self.projects {
                project.sync_external(ctx);
            }
        }
        if ctx.input(|i| {
            i.events.iter().any(|e| {
                matches!(
                    e,
                    egui::Event::Key { .. } | egui::Event::Text(_) | egui::Event::PointerButton { .. } | egui::Event::MouseWheel { .. } | egui::Event::Paste(_)
                )
            })
        }) {
            self.last_input = Instant::now();
        }
        if s.autosave_idle && self.projects.iter().any(Project::has_unsaved) {
            let idle = Duration::from_secs(u64::from(s.autosave_idle_secs));
            match idle.checked_sub(self.last_input.elapsed()) {
                Some(left) if !left.is_zero() => ctx.request_repaint_after(left),
                _ => {
                    for project in &mut self.projects {
                        project.autosave(ctx);
                    }
                }
            }
        }
    }

    /// Runs a command once even when both the menu bar and egui saw its shortcut.
    fn run(&mut self, command: Command, ctx: &egui::Context) {
        let repeat = self.last_command.as_ref().is_some_and(|(c, t)| *c == command && t.elapsed() < Duration::from_millis(150));
        if repeat {
            return;
        }
        self.last_command = Some((command.clone(), Instant::now()));
        self.execute(command, ctx);
    }
}
