//! The window shown when no project is open, modeled on GoLand's welcome
//! workspace: a "Projects and Files" panel, a Welcome editor tab with tool
//! tiles, and the terminal/Docker/Kubernetes/HTTP/Database tool windows,
//! which work without a project.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use eframe::egui::{self, pos2, vec2, Align, Align2, Color32, FontId, Layout, Margin, Rect, RichText, Sense, Stroke};

use crate::aichat::AiChat;
use crate::commands::Command;
use crate::database::Database;
use crate::docker::Docker;
use crate::gotools::GoTools;
use crate::httpclient::HttpClient;
use crate::icons::{self, Icon};
use crate::kube::Kube;
use crate::settings::Settings;
use crate::terminal;
use crate::theme;
use crate::toolwindow::ToolWindow;

const STRIPE_WIDTH: f32 = 44.0;
const GAP: i8 = 6;

/// What the welcome window asks the app to do.
pub enum Action {
    Run(Command),
    RemoveRecent(PathBuf),
    /// Settings changed (e.g. the terminal banner was dismissed); save them.
    SaveSettings,
}

pub struct Welcome {
    filter: String,
    projects_panel: bool,
    welcome_tab: bool,
    bottom: Option<ToolWindow>,
    right: Option<ToolWindow>,
    terminal: Option<terminal::Sessions>,
    docker: Docker,
    kube: Kube,
    http: HttpClient,
    ai: AiChat,
    database: Database,
    go_tools: Option<GoTools>,
    /// Current Git branch of each recent project, read once.
    branches: HashMap<PathBuf, Option<String>>,
    /// Repositories found below each recent project (its services), listed under it.
    nested: HashMap<PathBuf, Vec<PathBuf>>,
    nested_tx: mpsc::Sender<(PathBuf, Vec<PathBuf>)>,
    nested_rx: Receiver<(PathBuf, Vec<PathBuf>)>,
    /// Recent projects shown unfolded in the list.
    expanded: HashSet<PathBuf>,
    cli_message: Option<Result<String, String>>,
    /// A command from a tool window (the AI chat's Open project… link).
    pending: Option<Command>,
    memory: Memory,
}

impl Default for Welcome {
    fn default() -> Self {
        let (nested_tx, nested_rx) = mpsc::channel();
        Self {
            filter: String::new(),
            projects_panel: true,
            welcome_tab: true,
            bottom: None,
            // GoLand shows the AI chat on the welcome screen.
            right: Some(ToolWindow::AiChat),
            terminal: None,
            docker: Docker::default(),
            kube: Kube::default(),
            http: HttpClient::default(),
            ai: AiChat::default(),
            database: Database::default(),
            go_tools: None,
            branches: HashMap::new(),
            nested: HashMap::new(),
            nested_tx,
            nested_rx,
            expanded: HashSet::new(),
            cli_message: None,
            pending: None,
            memory: Memory::default(),
        }
    }
}

/// Fill of the action buttons and tool tiles (GoLand's subtle raised cards).
fn card(hovered: bool) -> Color32 {
    match (theme::is_light(), hovered) {
        (false, false) => Color32::from_rgb(43, 45, 49),
        (false, true) => Color32::from_rgb(53, 55, 60),
        (true, false) => Color32::from_rgb(238, 239, 242),
        (true, true) => Color32::from_rgb(226, 228, 233),
    }
}

/// `text` on one line, cut with "…" to fit `width`.
fn elided(ui: &egui::Ui, text: &str, font: FontId, color: Color32, width: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping { max_width: width, max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    ui.fonts(|f| f.layout_job(job))
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
}

/// The checked-out branch from `.git/HEAD` (short hash when detached).
pub fn git_branch(root: &Path) -> Option<String> {
    let head = std::fs::read_to_string(root.join(".git/HEAD")).ok()?;
    let head = head.trim();
    match head.strip_prefix("ref: refs/heads/") {
        Some(branch) => Some(branch.to_owned()),
        None => head.get(..8).map(str::to_owned),
    }
}

/// Recent projects as a tree: a project inside another recent project (a service
/// in `backend`) is listed under it, in recent order.
fn group_recent(recent: &[PathBuf]) -> Vec<(PathBuf, Vec<PathBuf>)> {
    let inside = |p: &PathBuf| recent.iter().any(|q| q != p && p.starts_with(q));
    let mut groups: Vec<(PathBuf, Vec<PathBuf>)> = recent.iter().filter(|p| !inside(p)).map(|p| (p.clone(), Vec::new())).collect();
    for p in recent.iter().filter(|p| inside(p)) {
        if let Some((_, children)) = groups.iter_mut().find(|(top, _)| p.starts_with(top)) {
            children.push(p.clone());
        }
    }
    groups
}

impl Welcome {
    /// Forgets cached branches (they may have changed while a project was open).
    pub fn reset(&mut self) {
        self.branches.clear();
        self.nested.clear();
    }

    pub fn ui(
        &mut self,
        ctx: &egui::Context,
        recent: &[PathBuf],
        settings: &mut Settings,
        logo: Option<&egui::TextureHandle>,
        message: Option<&str>,
    ) -> Vec<Action> {
        let mut out = Vec::new();
        self.status_bar(ctx);
        self.stripes(ctx);
        if self.projects_panel {
            egui::SidePanel::left("welcome-projects")
                .show_separator_line(false)
                .resizable(true)
                .default_width(340.0)
                .min_width(240.0)
                .frame(theme::island().outer_margin(Margin { left: 0, right: GAP, top: 0, bottom: GAP }))
                .show(ctx, |ui| self.projects_ui(ui, recent, message, &mut out));
        }
        if let Some(tw) = self.right {
            egui::SidePanel::right("welcome-right")
                .show_separator_line(false)
                .resizable(true)
                .default_width(480.0)
                .min_width(260.0)
                .frame(theme::island().outer_margin(Margin { left: GAP, right: 0, top: 0, bottom: GAP }))
                .show(ctx, |ui| self.tool_window_ui(ui, tw));
        }
        if let Some(tw) = self.bottom {
            egui::TopBottomPanel::bottom("welcome-bottom")
                .show_separator_line(false)
                .resizable(true)
                .default_height(260.0)
                .min_height(120.0)
                .frame(theme::island().outer_margin(Margin { left: 0, right: 0, top: GAP, bottom: GAP }))
                .show(ctx, |ui| self.tool_window_ui(ui, tw));
        }
        egui::CentralPanel::default().frame(theme::island().inner_margin(Margin::same(0))).show(ctx, |ui| self.welcome_tab_ui(ui, settings, logo, &mut out));

        if let Some(command) = self.pending.take() {
            out.push(Action::Run(command));
        }
        if let Some(tools) = &mut self.go_tools {
            let mut open = true;
            egui::Window::new("Go Tools")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| tools.ui(ui));
            if !open {
                self.go_tools = None;
            }
        }
        out
    }

    fn stripes(&mut self, ctx: &egui::Context) {
        let frame = egui::Frame::new().fill(theme::p().main_bg).inner_margin(Margin { left: 6, right: 6, top: 2, bottom: GAP });
        let muted = theme::p().text_muted;
        let disabled = theme::p().text_disabled;
        egui::SidePanel::left("welcome-stripe-left").show_separator_line(false).exact_width(STRIPE_WIDTH).resizable(false).frame(frame).show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            if icons::button(ui, Icon::Project, muted, 32.0, self.projects_panel).on_hover_text("Projects and Files").clicked() {
                self.projects_panel = !self.projects_panel;
            }
            icons::button(ui, Icon::Structure, disabled, 32.0, false).on_hover_text("Structure (open a project first)");
            ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                icons::button(ui, Icon::Problems, disabled, 32.0, false).on_hover_text("Problems (open a project first)");
                let open = self.bottom == Some(ToolWindow::Terminal);
                if icons::button(ui, Icon::Terminal, muted, 32.0, open).on_hover_text("Terminal  ⌥F12").clicked() {
                    self.toggle(ToolWindow::Terminal);
                }
                icons::button(ui, Icon::ToolRun, disabled, 32.0, false).on_hover_text("Run (open a project first)");
            });
        });
        egui::SidePanel::right("welcome-stripe-right").show_separator_line(false).exact_width(STRIPE_WIDTH).resizable(false).frame(frame).show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            for tw in [ToolWindow::AiChat, ToolWindow::Database, ToolWindow::Docker, ToolWindow::Kubernetes, ToolWindow::HttpClient] {
                if icons::button(ui, tw.icon(), muted, 32.0, self.right == Some(tw)).on_hover_text(tw.title()).clicked() {
                    self.toggle(tw);
                }
            }
        });
    }

    /// Shows a tool window, or hides it when it is already showing.
    fn toggle(&mut self, tw: ToolWindow) {
        let slot = if tw == ToolWindow::Terminal { &mut self.bottom } else { &mut self.right };
        *slot = if *slot == Some(tw) { None } else { Some(tw) };
    }

    fn show(&mut self, tw: ToolWindow) {
        if tw == ToolWindow::Terminal {
            self.bottom = Some(tw);
        } else {
            self.right = Some(tw);
        }
    }

    /// Handles a tool window command (⌥F12 etc.) while no project is open.
    pub fn activate(&mut self, tw: ToolWindow) {
        match tw {
            ToolWindow::Terminal | ToolWindow::AiChat | ToolWindow::Database | ToolWindow::Docker | ToolWindow::Kubernetes | ToolWindow::HttpClient => {
                self.toggle(tw)
            }
            ToolWindow::Project => self.projects_panel = !self.projects_panel,
            _ => {}
        }
    }

    fn tool_window_ui(&mut self, ui: &mut egui::Ui, tw: ToolWindow) {
        let hide = ui
            .horizontal(|ui| {
                ui.add_space(6.0);
                ui.label(RichText::new(tw.title()).family(theme::semibold()).color(theme::p().text));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    icons::button(ui, Icon::Hide, theme::p().text_muted, 24.0, false).on_hover_text("Hide").clicked()
                })
                .inner
            })
            .inner;
        ui.add_space(2.0);
        if hide {
            if tw == ToolWindow::Terminal {
                self.bottom = None
            } else {
                self.right = None
            }
            return;
        }
        let home = home();
        match tw {
            ToolWindow::Terminal => self.terminal_ui(ui, &home),
            ToolWindow::Database => self.database.ui(ui, &home),
            ToolWindow::Docker => self.docker.ui(ui, &home),
            ToolWindow::Kubernetes => self.kube.ui(ui),
            ToolWindow::HttpClient => self.http.ui(ui),
            ToolWindow::AiChat => self.pending = self.ai.ui(ui, None, None).or(self.pending.take()),
            _ => {}
        }
    }

    fn terminal_ui(&mut self, ui: &mut egui::Ui, cwd: &Path) {
        let sessions = self.terminal.get_or_insert_with(|| terminal::Sessions::new(cwd));
        if !sessions.ui(ui) {
            self.terminal = None;
            if self.bottom == Some(ToolWindow::Terminal) {
                self.bottom = None;
            }
        }
    }

    fn projects_ui(&mut self, ui: &mut egui::Ui, recent: &[PathBuf], message: Option<&str>, out: &mut Vec<Action>) {
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            ui.label(RichText::new("Projects and Files").family(theme::semibold()).color(theme::p().text));
        });
        ui.add_space(8.0);
        let actions =
            [(Icon::Open, "Open…", Command::OpenFolder), (Icon::Add, "New…", Command::NewProject), (Icon::Git, "Clone Repository…", Command::CloneRepository)];
        for (icon, label, command) in actions {
            let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
            ui.painter().rect_filled(rect.shrink2(vec2(6.0, 0.0)), 8.0, card(r.hovered()));
            icons::paint(ui.painter(), Rect::from_center_size(rect.left_center() + vec2(26.0, 0.0), vec2(16.0, 16.0)), icon, theme::p().text_muted);
            ui.painter().text(rect.left_center() + vec2(44.0, 0.0), Align2::LEFT_CENTER, label, FontId::proportional(13.5), theme::p().text);
            if r.clicked() {
                out.push(Action::Run(command));
            }
            ui.add_space(4.0);
        }
        if let Some(message) = message {
            ui.colored_label(theme::p().red, message);
        }
        ui.add_space(10.0);
        ui.separator();
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            let (rect, _) = ui.allocate_exact_size(vec2(16.0, 28.0), Sense::hover());
            icons::paint(ui.painter(), Rect::from_center_size(rect.center(), vec2(14.0, 14.0)), Icon::Search, theme::p().text_muted);
            ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text("Search projects").frame(false).desired_width(f32::INFINITY));
        });
        ui.separator();

        let filter = self.filter.to_lowercase();
        let home = home().display().to_string();
        while let Ok((path, repos)) = self.nested_rx.try_recv() {
            self.nested.insert(path, repos);
        }
        let groups = group_recent(recent);
        for (top, _) in &groups {
            if !self.nested.contains_key(top) {
                // Found in the background; an empty entry marks the search as started.
                self.nested.insert(top.clone(), Vec::new());
                let (tx, ctx, top) = (self.nested_tx.clone(), ui.ctx().clone(), top.clone());
                std::thread::spawn(move || {
                    let repos = crate::git::repos_below(&top);
                    let _ = tx.send((top, repos));
                    ctx.request_repaint();
                });
            }
        }
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for (top, recent_children) in groups {
                let mut children = recent_children;
                for repo in self.nested.get(&top).into_iter().flatten() {
                    if !children.contains(repo) {
                        children.push(repo.clone());
                    }
                }
                let rel = |child: &PathBuf| child.strip_prefix(&top).map(|p| p.display().to_string()).unwrap_or_default();
                let top_matches = top.to_string_lossy().to_lowercase().contains(&filter);
                let shown: Vec<&PathBuf> = children.iter().filter(|c| filter.is_empty() || rel(c).to_lowercase().contains(&filter)).collect();
                if !top_matches && shown.is_empty() {
                    continue;
                }
                // While searching, a project opens to show the services that match.
                let open = if filter.is_empty() || shown.is_empty() { self.expanded.contains(&top) } else { true };
                let chevron = (!children.is_empty()).then_some(open);
                let detail = top.display().to_string().replacen(&home, "~", 1);
                if self.project_row(ui, &top, &detail, 0.0, chevron, recent.contains(&top), out) {
                    if open {
                        self.expanded.remove(&top);
                    } else {
                        self.expanded.insert(top.clone());
                    }
                }
                if open {
                    let list: Vec<&PathBuf> = if filter.is_empty() { children.iter().collect() } else { shown };
                    for child in list {
                        self.project_row(ui, child, &rel(child), 22.0, None, recent.contains(child), out);
                    }
                }
            }
            if recent.is_empty() {
                ui.add_space(24.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No recent projects yet.").color(theme::p().text_muted));
                });
            }
        });
    }

    /// One project in the list: badge, name, path and branch. Returns true when its
    /// chevron (shown for a project with services below it) was clicked.
    #[allow(clippy::too_many_arguments)]
    fn project_row(
        &mut self,
        ui: &mut egui::Ui,
        path: &Path,
        detail: &str,
        indent: f32,
        chevron: Option<bool>,
        in_recent: bool,
        out: &mut Vec<Action>,
    ) -> bool {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let branch = self.branches.entry(path.to_owned()).or_insert_with(|| git_branch(path)).clone();
        let height = if branch.is_some() { 72.0 } else { 52.0 };
        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
        if r.hovered() {
            ui.painter().rect_filled(rect, 8.0, theme::overlay(12));
        }
        let left = rect.left() + indent;
        let chevron_rect = Rect::from_center_size(pos2(left + 9.0, rect.top() + 20.0), vec2(14.0, 14.0));
        let mut toggled = false;
        if let Some(open) = chevron {
            let icon = if open { Icon::ChevronDown } else { Icon::ChevronRight };
            icons::paint(ui.painter(), chevron_rect, icon, theme::p().text_muted);
            toggled = r.clicked() && r.interact_pointer_pos().is_some_and(|p| chevron_rect.expand(6.0).contains(p));
        }
        let left = left + if chevron.is_some() || indent > 0.0 { 14.0 } else { 0.0 };
        crate::app::paint_badge(ui, pos2(left + 22.0, rect.top() + 20.0), &name);
        let p = ui.painter_at(rect);
        let x = left + 44.0;
        let room = rect.right() - x - 8.0;
        let title = elided(ui, &name, FontId::new(14.0, theme::semibold()), theme::p().text, room);
        p.galley(pos2(x, rect.top() + 20.0 - title.size().y / 2.0), title, theme::p().text);
        let shown = elided(ui, detail, FontId::proportional(12.5), theme::p().text_muted, room);
        p.galley(pos2(x, rect.top() + 40.0 - shown.size().y / 2.0), shown, theme::p().text_muted);
        if let Some(branch) = &branch {
            let icon = Rect::from_center_size(pos2(x + 6.0, rect.top() + 60.0), vec2(13.0, 13.0));
            icons::paint(&p, icon, Icon::Branch, theme::p().text_muted);
            let branch = elided(ui, branch, FontId::proportional(12.5), theme::p().text_muted, room - 18.0);
            p.galley(pos2(x + 18.0, rect.top() + 60.0 - branch.size().y / 2.0), branch, theme::p().text_muted);
        }
        let r = r.on_hover_text(path.display().to_string());
        if r.clicked() && !toggled {
            out.push(Action::Run(Command::OpenRecent(path.to_owned())));
        }
        r.context_menu(|ui| {
            if ui.button("Open").clicked() {
                out.push(Action::Run(Command::OpenRecent(path.to_owned())));
                ui.close_menu();
            }
            if ui.button("Show in Finder").clicked() {
                let _ = std::process::Command::new("open").arg(path).spawn();
                ui.close_menu();
            }
            if ui.button("Copy Path").clicked() {
                ui.ctx().copy_text(path.display().to_string());
                ui.close_menu();
            }
            if in_recent {
                ui.separator();
                if ui.button("Remove from Recent Projects").clicked() {
                    out.push(Action::RemoveRecent(path.to_owned()));
                    ui.close_menu();
                }
            }
        });
        toggled
    }

    fn welcome_tab_ui(&mut self, ui: &mut egui::Ui, settings: &mut Settings, logo: Option<&egui::TextureHandle>, out: &mut Vec<Action>) {
        // Editor tab bar with the single "Welcome to SleepGo" tab.
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            if self.welcome_tab {
                let text = "Welcome to SleepGo";
                let width = 44.0 + ui.fonts(|f| f.layout_no_wrap(text.to_owned(), FontId::proportional(13.0), Color32::WHITE).size().x) + 24.0;
                let (rect, r) = ui.allocate_exact_size(vec2(width, 30.0), Sense::click());
                ui.painter().rect(rect, 7.0, theme::p().tab_selected, Stroke::new(1.0_f32, theme::p().tab_selected_border), egui::StrokeKind::Inside);
                icons::paint(
                    ui.painter(),
                    Rect::from_center_size(rect.left_center() + vec2(18.0, 0.0), vec2(15.0, 15.0)),
                    Icon::Settings,
                    theme::p().text_muted,
                );
                ui.painter().text(rect.left_center() + vec2(32.0, 0.0), Align2::LEFT_CENTER, text, FontId::proportional(13.0), theme::p().text);
                let close = Rect::from_center_size(rect.right_center() - vec2(16.0, 0.0), vec2(16.0, 16.0));
                let on_close = r.hover_pos().is_some_and(|p| close.contains(p));
                icons::paint(ui.painter(), close, Icon::Close, if on_close { theme::p().text } else { theme::p().text_muted });
                if r.clicked() && on_close {
                    self.welcome_tab = false;
                }
            } else {
                ui.allocate_exact_size(vec2(1.0, 30.0), Sense::hover());
            }
        });
        ui.add_space(4.0);
        let rect = ui.available_rect_before_wrap();
        if !self.welcome_tab {
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(rect), |ui| {
                ui.add_space(rect.height() * 0.4);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No files are open").color(theme::p().text_muted));
                    if ui.link("Show Welcome to SleepGo").clicked() {
                        self.welcome_tab = true;
                    }
                });
            });
            return;
        }
        paint_glow(ui, rect);

        // Theme and keymap stay pinned at the bottom of the tab, as in GoLand.
        let footer = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 52.0), rect.max);
        let mut footer_ui = ui.new_child(egui::UiBuilder::new().max_rect(footer).layout(Layout::left_to_right(Align::Center)));
        footer_ui.add_space(((footer.width() - 440.0) / 2.0).max(8.0));
        let theme_name = if settings.light_theme { "Islands Light" } else { "Islands Dark" };
        egui::ComboBox::from_id_salt("welcome-theme").selected_text(format!("Theme: {theme_name}")).width(210.0).show_ui(&mut footer_ui, |ui| {
            for (light, name) in [(false, "Islands Dark"), (true, "Islands Light")] {
                if ui.selectable_label(settings.light_theme == light, name).clicked() && settings.light_theme != light {
                    out.push(Action::Run(Command::SwitchTheme));
                }
            }
        });
        footer_ui.add_space(12.0);
        egui::ComboBox::from_id_salt("welcome-keymap").selected_text("Keymap: GoLand (macOS)").width(210.0).show_ui(&mut footer_ui, |ui| {
            let _ = ui.selectable_label(true, "GoLand (macOS)");
        });
        let body = Rect::from_min_max(rect.min, pos2(rect.right(), footer.top()));
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(body).layout(Layout::top_down(Align::Min)));
        let ui = &mut ui;

        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let width = ui.available_width();
            let content = 600.0_f32.min(width - 32.0);
            ui.add_space((body.height() * 0.12).clamp(20.0, 150.0));
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("Welcome to SleepGo").size(26.0).color(theme::p().text));
                ui.add_space(6.0);
                ui.label(RichText::new("Use the most popular tools right in the IDE").size(13.5).color(theme::p().text_muted));
            });
            ui.add_space(36.0);

            // 3 × 2 tool tiles.
            let tiles = [
                (Icon::Terminal, "Terminal", Some(ToolWindow::Terminal)),
                (Icon::TileDocker, "Docker", Some(ToolWindow::Docker)),
                (Icon::TileKubernetes, "Kubernetes", Some(ToolWindow::Kubernetes)),
                (Icon::TileHttp, "HTTP Client", Some(ToolWindow::HttpClient)),
                (Icon::TileDatabase, "Database", Some(ToolWindow::Database)),
                (Icon::TilePlugin, "Go Tools", None),
            ];
            let gap = 16.0;
            let tile_w = ((content - 2.0 * gap) / 3.0).min(190.0);
            let grid_w = tile_w * 3.0 + gap * 2.0;
            let left = ui.max_rect().left() + (width - grid_w) / 2.0;
            for row in tiles.chunks(3) {
                let top = ui.cursor().top();
                for (i, (icon, label, tw)) in row.iter().enumerate() {
                    let tile = Rect::from_min_size(pos2(left + i as f32 * (tile_w + gap), top), vec2(tile_w, 116.0));
                    let r = ui.interact(tile, ui.id().with(("tile", *label)), Sense::click());
                    ui.painter().rect_filled(tile, 10.0, card(r.hovered()));
                    icons::paint(ui.painter(), Rect::from_center_size(tile.center() - vec2(0.0, 16.0), vec2(26.0, 26.0)), *icon, theme::p().link);
                    ui.painter().text(tile.center() + vec2(0.0, 22.0), Align2::CENTER_CENTER, *label, FontId::proportional(14.5), theme::p().text);
                    if r.clicked() {
                        match tw {
                            Some(tw) => self.show(*tw),
                            None => self.go_tools = Some(GoTools::default()),
                        }
                    }
                }
                ui.allocate_space(vec2(width, 116.0 + gap));
            }

            if settings.show_cli_banner {
                ui.add_space(20.0);
                self.cli_banner(ui, left, grid_w, settings, logo, out);
            }

            ui.add_space(16.0);
        });
    }

    /// "Launch SleepGo from Terminal": installs a `sleepgo` command in PATH.
    fn cli_banner(&mut self, ui: &mut egui::Ui, left: f32, width: f32, settings: &mut Settings, logo: Option<&egui::TextureHandle>, out: &mut Vec<Action>) {
        let top = ui.cursor().top();
        let rect = Rect::from_min_size(pos2(left, top), vec2(width, 196.0));
        let c = theme::p();
        let bg = if theme::is_light() { Color32::from_rgb(232, 230, 252) } else { Color32::from_rgb(45, 38, 86) };
        ui.painter().rect_filled(rect, 10.0, bg);
        let size = (width * 0.3).min(150.0);
        if let Some(logo) = logo {
            let img = Rect::from_min_size(pos2(rect.right() - size - 14.0, rect.bottom() - size - 18.0), vec2(size, size));
            ui.painter().image(logo.id(), img, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        let text_rect = Rect::from_min_max(rect.min + vec2(18.0, 18.0), pos2(rect.right() - size - 28.0, rect.bottom() - 18.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(text_rect).layout(Layout::top_down(Align::Min)));
        child.label(RichText::new("Launch SleepGo from Terminal").size(17.0).family(theme::semibold()).color(c.text));
        child.add_space(4.0);
        child.label(RichText::new("Set up the command in PATH to open SleepGo from Terminal: sleepgo <path>").size(13.5).color(c.text));
        child.add_space(14.0);
        let button = egui::Button::new(RichText::new("Configure…").color(Color32::WHITE)).fill(Color32::from_rgb(107, 67, 240)).min_size(vec2(150.0, 32.0));
        if child.add(button).clicked() {
            self.cli_message = Some(crate::cli::install());
        }
        match &self.cli_message {
            Some(Ok(msg)) => {
                child.label(RichText::new(msg).small().color(c.green));
            }
            Some(Err(msg)) => {
                child.label(RichText::new(msg).small().color(c.red));
            }
            None => {}
        }
        let close = Rect::from_center_size(rect.right_top() + vec2(-18.0, 18.0), vec2(16.0, 16.0));
        let r = ui.interact(close, ui.id().with("cli-banner-close"), Sense::click());
        icons::paint(ui.painter(), close, Icon::Close, if r.hovered() { c.text } else { c.text_muted });
        if r.on_hover_text("Don't show again").clicked() {
            settings.show_cli_banner = false;
            out.push(Action::SaveSettings);
        }
        ui.allocate_space(vec2(width, rect.height()));
    }

    fn status_bar(&mut self, ctx: &egui::Context) {
        let frame = egui::Frame::new().fill(theme::p().main_bg).inner_margin(Margin { left: 12, right: 12, top: 0, bottom: 2 });
        let used = self.memory.used_mb(ctx);
        egui::TopBottomPanel::bottom("welcome-status").show_separator_line(false).exact_height(24.0).frame(frame).show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                let muted = |s: &str| RichText::new(s).color(theme::p().text_muted).size(12.0);
                let (rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                icons::paint(ui.painter(), rect, Icon::Settings, theme::p().text_muted);
                ui.label(muted("Welcome to SleepGo"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let Some(used) = used {
                        ui.label(muted(&format!("{used} MB"))).on_hover_text("Memory used by SleepGo");
                    }
                });
            });
        });
    }
}

/// The soft blue glow at the top of the Welcome tab.
fn paint_glow(ui: &egui::Ui, rect: Rect) {
    let glow = if theme::is_light() { Color32::from_rgba_unmultiplied(80, 120, 255, 40) } else { Color32::from_rgba_unmultiplied(70, 100, 220, 70) };
    let center = pos2(rect.center().x, rect.top());
    let (rx, ry) = (rect.width() * 0.55, rect.height() * 0.45);
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(center, glow);
    let n = 48;
    for i in 0..=n {
        let a = std::f32::consts::PI * i as f32 / n as f32;
        mesh.colored_vertex(pos2(center.x + rx * a.cos(), center.y + ry * a.sin()), Color32::TRANSPARENT);
        if i > 0 {
            mesh.add_triangle(0, i, i + 1);
        }
    }
    ui.painter().with_clip_rect(rect).add(mesh);
}

/// Resident memory of this process, sampled every few seconds off the UI thread.
#[derive(Default)]
struct Memory {
    value: Option<u64>,
    rx: Option<Receiver<u64>>,
    last: Option<Instant>,
}

impl Memory {
    fn used_mb(&mut self, ctx: &egui::Context) -> Option<u64> {
        if let Some(v) = self.rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.value = Some(v);
            self.rx = None;
        }
        if self.rx.is_none() && self.last.is_none_or(|t| t.elapsed() > Duration::from_secs(5)) {
            self.last = Some(Instant::now());
            let (tx, rx) = mpsc::channel();
            self.rx = Some(rx);
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let pid = std::process::id().to_string();
                let out = std::process::Command::new("ps").args(["-o", "rss=", "-p", &pid]).output();
                if let Some(kb) = out.ok().and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<u64>().ok()) {
                    let _ = tx.send(kb / 1024);
                    ctx.request_repaint_after(Duration::from_millis(50));
                }
            });
        }
        self.value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_projects_inside_other_projects() {
        let p = |s: &str| PathBuf::from(s);
        let recent = [p("/w/backend/svc/products"), p("/w/backend"), p("/w/other"), p("/w/backend/promo")];
        assert_eq!(group_recent(&recent), vec![(p("/w/backend"), vec![p("/w/backend/svc/products"), p("/w/backend/promo")]), (p("/w/other"), vec![])]);
    }

    #[test]
    fn reads_branch_from_head() {
        let dir = std::env::temp_dir().join(format!("sleepgo-welcome-{}", std::process::id()));
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        std::fs::write(dir.join(".git/HEAD"), "ref: refs/heads/feature/x\n").unwrap();
        assert_eq!(git_branch(&dir).as_deref(), Some("feature/x"));
        std::fs::write(dir.join(".git/HEAD"), "0123456789abcdef\n").unwrap();
        assert_eq!(git_branch(&dir).as_deref(), Some("01234567"));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(git_branch(&dir), None);
    }
}
