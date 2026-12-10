//! The toolbar's project widget popup, laid out like GoLand's (ProjectWidget.Actions):
//! "New Project…", "Open…", "Clone Repository…", then "Open Projects" and "Recent Projects"
//! with a "Search projects" field. Recent projects that share a parent folder are shown as a
//! tree under that folder, so a long list of services stays easy to scan. With Settings ›
//! System Settings › "Default project directory:" set, every project in that folder is listed
//! as a folder tree below them (the list scrolls, like GoLand's 50 recent projects).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui::{self, pos2, vec2, FontId, Id, Key, Rect, RichText, Sense, Stroke};

use crate::commands::Command;
use crate::icons::{self, Icon};
use crate::theme;
use crate::welcome::git_branch;

pub enum Action {
    Run(Command),
    /// Switch to an open project tab.
    Activate(usize),
    RemoveRecent(PathBuf),
}

/// A row the keyboard can select (↑/↓, Enter).
enum Target {
    Open(usize),
    Recent(PathBuf),
}

#[derive(Clone, Default)]
struct State {
    query: String,
    selected: usize,
}

const ROW_H: f32 = 30.0;
const ROW_H2: f32 = 42.0;

/// Draws the popup's contents. `open` are the open project tabs (index, root); `active` is the
/// current one.
pub fn popup(
    ui: &mut egui::Ui,
    recent: &[PathBuf],
    open: &[(usize, PathBuf)],
    active: usize,
    has_project: bool,
    project_dir: Option<&Path>,
    out: &mut Vec<Action>,
) {
    let id = Id::new("project-widget-popup");
    let mut state: State = ui.ctx().data(|d| d.get_temp(id)).unwrap_or_default();
    ui.set_width(420.0);
    ui.spacing_mut().item_spacing.y = 0.0;

    // Search projects (GoLand: welcome.screen.search.projects.empty.text).
    let search = ui
        .horizontal(|ui| {
            ui.add_space(6.0);
            let (icon, _) = ui.allocate_exact_size(vec2(16.0, 28.0), Sense::hover());
            icons::paint(ui.painter(), Rect::from_center_size(icon.center(), vec2(14.0, 14.0)), Icon::Search, theme::p().text_muted);
            egui::TextEdit::singleline(&mut state.query)
                .hint_text("Search projects")
                .desired_width(f32::INFINITY)
                .frame(false)
                .margin(egui::Margin::symmetric(6, 6))
                .show(ui)
        })
        .inner;
    let line = ui.min_rect().bottom();
    ui.painter().hline(ui.min_rect().x_range(), line, Stroke::new(1.0_f32, theme::overlay(30)));
    if !search.response.has_focus() && !ui.ctx().memory(|m| m.focused().is_some()) {
        search.response.request_focus();
    }
    if search.response.changed() {
        state.selected = 0;
    }
    ui.add_space(4.0);
    let query = state.query.trim().to_lowercase();
    let matches = |p: &Path| query.is_empty() || p.to_string_lossy().to_lowercase().contains(&query);

    if query.is_empty() {
        for (command, label) in [(Command::NewProject, "New Project…"), (Command::OpenFolder, "Open…"), (Command::CloneRepository, "Clone Repository…")] {
            if action_row(ui, label) {
                out.push(Action::Run(command));
                ui.close_menu();
            }
        }
    }

    let mut targets: Vec<Target> = Vec::new();
    let open_shown: Vec<&(usize, PathBuf)> = open.iter().filter(|(_, p)| matches(p)).collect();
    let open_roots: Vec<&PathBuf> = open.iter().map(|(_, p)| p).collect();
    let recent_shown: Vec<&PathBuf> = recent.iter().filter(|p| !open_roots.contains(p) && matches(p)).collect();

    // Projects in the default project directory: a folder tree, or the matches while searching.
    let dir_tree = project_dir.map(|d| (d.to_path_buf(), scan_cached(d)));
    let dir_matches: Vec<PathBuf> = match &dir_tree {
        Some((_, nodes)) if !query.is_empty() => {
            let mut all = Vec::new();
            collect_projects(nodes, &mut all);
            all.into_iter().filter(|p| matches(p) && !recent_shown.contains(&p) && !open_roots.contains(&p)).collect()
        }
        _ => Vec::new(),
    };
    let dir_visible = match &dir_tree {
        Some((_, nodes)) if query.is_empty() => count_visible(ui.ctx(), id, nodes),
        _ => dir_matches.len(),
    };

    // Arrow keys move through the projects; Enter opens the selected one.
    let total = (if open.len() > 1 { open_shown.len() } else { 0 }) + recent_shown.len() + dir_visible;
    let (up, down, enter) = ui.input_mut(|i| {
        (
            i.consume_key(egui::Modifiers::NONE, Key::ArrowUp),
            i.consume_key(egui::Modifiers::NONE, Key::ArrowDown),
            i.consume_key(egui::Modifiers::NONE, Key::Enter),
        )
    });
    if total > 0 {
        if down {
            state.selected = (state.selected + 1) % total;
        }
        if up {
            state.selected = (state.selected + total - 1) % total;
        }
        state.selected = state.selected.min(total - 1);
    }

    egui::ScrollArea::vertical().max_height(520.0).auto_shrink([false, true]).show(ui, |ui| {
        if open.len() > 1 && !open_shown.is_empty() {
            section(ui, "Open Projects");
            for (i, root) in &open_shown {
                let selected = targets.len() == state.selected;
                let r = project_row(ui, root, 0.0, selected, *i == active, false, out);
                if r.clicked() {
                    out.push(Action::Activate(*i));
                    ui.close_menu();
                }
                targets.push(Target::Open(*i));
            }
        }
        if !recent_shown.is_empty() {
            section(ui, "Recent Projects");
        }
        for group in groups(&recent_shown) {
            match group {
                Group::Single(path) => {
                    let selected = targets.len() == state.selected;
                    if project_row(ui, path, 0.0, selected, false, true, out).clicked() {
                        out.push(Action::Run(Command::OpenRecent(path.clone())));
                        ui.close_menu();
                    }
                    targets.push(Target::Recent(path.clone()));
                }
                Group::Folder(parent, children) => {
                    // Searching shows every match, so folders open while a query is typed.
                    let key = id.with(("folder", parent.clone()));
                    let mut expanded = !query.is_empty() || ui.ctx().data(|d| d.get_temp::<bool>(key)).unwrap_or(true);
                    if folder_row(ui, &parent, children.len(), expanded).clicked() && query.is_empty() {
                        expanded = !expanded;
                        ui.ctx().data_mut(|d| d.insert_temp(key, expanded));
                    }
                    if expanded {
                        let top = ui.cursor().top();
                        for path in &children {
                            let selected = targets.len() == state.selected;
                            if project_row(ui, path, 22.0, selected, false, true, out).clicked() {
                                out.push(Action::Run(Command::OpenRecent((*path).clone())));
                                ui.close_menu();
                            }
                            targets.push(Target::Recent((*path).clone()));
                        }
                        // Tree guide from the folder down to its last project.
                        let x = ui.min_rect().left() + 15.0;
                        let bottom = ui.cursor().top() - ROW_H / 2.0;
                        ui.painter().vline(x, top..=bottom, Stroke::new(1.0_f32, theme::overlay(40)));
                        let mut y = top + ROW_H / 2.0;
                        for _ in &children {
                            ui.painter().hline(x..=x + 8.0, y, Stroke::new(1.0_f32, theme::overlay(40)));
                            y += ROW_H;
                        }
                    }
                }
            }
        }
        if let Some((dir, nodes)) = &dir_tree {
            if query.is_empty() && !nodes.is_empty() {
                let title = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                section(ui, &format!("Projects in {title}"));
                tree(ui, id, nodes, 0, state.selected, &mut targets, out);
            } else if !dir_matches.is_empty() {
                section(ui, &format!("Projects in {}", dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()));
                for path in &dir_matches {
                    let selected = targets.len() == state.selected;
                    if project_row(ui, path, 0.0, selected, false, false, out).clicked() {
                        out.push(Action::Run(Command::OpenRecent(path.clone())));
                        ui.close_menu();
                    }
                    targets.push(Target::Recent(path.clone()));
                }
            }
        }
        if total == 0 && !query.is_empty() {
            ui.add_space(8.0);
            ui.label(RichText::new("Nothing found").color(theme::p().text_muted));
            ui.add_space(8.0);
        }
    });

    if enter {
        match targets.get(state.selected) {
            Some(Target::Open(i)) => out.push(Action::Activate(*i)),
            Some(Target::Recent(p)) => out.push(Action::Run(Command::OpenRecent(p.clone()))),
            None => {}
        }
        if !targets.is_empty() {
            ui.close_menu();
        }
    }
    if ui.input(|i| i.key_pressed(Key::Escape)) {
        ui.close_menu();
    }

    if has_project && query.is_empty() {
        ui.add_space(4.0);
        ui.separator();
        if action_row(ui, "Close Project") {
            out.push(Action::Run(Command::CloseProject));
            ui.close_menu();
        }
    }
    ui.ctx().data_mut(|d| d.insert_temp(id, state));
}

/// Forgets the search text so the next popup starts empty, and rescans folders and branches.
pub fn reset(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove::<State>(Id::new("project-widget-popup")));
    if let Ok(mut c) = SCAN.lock() {
        c.take();
    }
    if let Ok(mut b) = BRANCHES.lock() {
        b.take();
    }
}

/// A folder of the default project directory: a project (go.mod or .git) or a folder with projects.
struct Node {
    path: PathBuf,
    project: bool,
    children: Vec<Node>,
    count: usize,
}

type ScanCache = Option<(PathBuf, Instant, Arc<Vec<Node>>)>;
static SCAN: Mutex<ScanCache> = Mutex::new(None);
static BRANCHES: Mutex<Option<HashMap<PathBuf, Option<String>>>> = Mutex::new(None);

fn scan_cached(dir: &Path) -> Arc<Vec<Node>> {
    let mut cache = SCAN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((d, at, nodes)) = cache.as_ref() {
        if d == dir && at.elapsed() < Duration::from_secs(30) {
            return nodes.clone();
        }
    }
    let nodes = Arc::new(scan(dir, 0));
    *cache = Some((dir.to_path_buf(), Instant::now(), nodes.clone()));
    nodes
}

fn branch(path: &Path) -> Option<String> {
    let mut cache = BRANCHES.lock().unwrap_or_else(|e| e.into_inner());
    cache.get_or_insert_with(HashMap::new).entry(path.to_path_buf()).or_insert_with(|| git_branch(path)).clone()
}

fn is_project(dir: &Path) -> bool {
    dir.join("go.mod").is_file() || dir.join(".git").exists()
}

/// Projects under `dir`, up to four folders deep; folders without projects are left out.
fn scan(dir: &Path, depth: usize) -> Vec<Node> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .filter(|p| {
            p.file_name().is_some_and(|n| {
                let n = n.to_string_lossy();
                !n.starts_with('.') && n != "node_modules" && n != "vendor"
            })
        })
        .collect();
    dirs.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
    let mut out = Vec::new();
    for path in dirs {
        if is_project(&path) {
            out.push(Node { path, project: true, children: Vec::new(), count: 1 });
        } else if depth < 3 {
            let children = scan(&path, depth + 1);
            let count = children.iter().map(|c| c.count).sum();
            if count > 0 {
                out.push(Node { path, project: false, children, count });
            }
        }
    }
    out
}

fn collect_projects(nodes: &[Node], out: &mut Vec<PathBuf>) {
    for n in nodes {
        if n.project {
            out.push(n.path.clone());
        } else {
            collect_projects(&n.children, out);
        }
    }
}

/// Folders start collapsed, so the tree first shows the top level of the directory.
fn is_expanded(ctx: &egui::Context, id: Id, path: &Path) -> bool {
    ctx.data(|d| d.get_temp::<bool>(id.with(("dir", path.to_path_buf())))).unwrap_or(false)
}

fn count_visible(ctx: &egui::Context, id: Id, nodes: &[Node]) -> usize {
    nodes
        .iter()
        .map(|n| {
            if n.project {
                1
            } else if is_expanded(ctx, id, &n.path) {
                count_visible(ctx, id, &n.children)
            } else {
                0
            }
        })
        .sum()
}

fn tree(ui: &mut egui::Ui, id: Id, nodes: &[Node], depth: usize, selected: usize, targets: &mut Vec<Target>, out: &mut Vec<Action>) {
    let indent = depth as f32 * 18.0;
    let top = ui.cursor().top();
    let mut stubs = Vec::new();
    for node in nodes {
        stubs.push(ui.cursor().top() + ROW_H / 2.0);
        if node.project {
            let is_selected = targets.len() == selected;
            if project_row(ui, &node.path, indent + 22.0, is_selected, false, false, out).clicked() {
                out.push(Action::Run(Command::OpenRecent(node.path.clone())));
                ui.close_menu();
            }
            targets.push(Target::Recent(node.path.clone()));
        } else {
            let mut expanded = is_expanded(ui.ctx(), id, &node.path);
            if folder_row_at(ui, &node.path, node.count, expanded, indent, false).clicked() {
                expanded = !expanded;
                ui.ctx().data_mut(|d| d.insert_temp(id.with(("dir", node.path.clone())), expanded));
            }
            if expanded {
                tree(ui, id, &node.children, depth + 1, selected, targets, out);
            }
        }
    }
    // Tree guides for nested levels.
    if depth > 0 {
        let x = ui.min_rect().left() + indent - 3.0;
        let stroke = Stroke::new(1.0_f32, theme::overlay(40));
        if let Some(last) = stubs.last() {
            ui.painter().vline(x, top..=*last, stroke);
        }
        for y in stubs {
            ui.painter().hline(x..=x + 8.0, y, stroke);
        }
    }
}

enum Group<'a> {
    Single(&'a PathBuf),
    Folder(PathBuf, Vec<&'a PathBuf>),
}

/// Recent projects in recent order; two or more with the same parent folder become one
/// folder node at the place of the most recent of them.
fn groups<'a>(list: &[&'a PathBuf]) -> Vec<Group<'a>> {
    let parent = |p: &PathBuf| p.parent().map(Path::to_path_buf).unwrap_or_default();
    let mut out: Vec<Group<'a>> = Vec::new();
    for &path in list {
        let dir = parent(path);
        if out.iter().any(|g| matches!(g, Group::Folder(d, _) if *d == dir)) {
            continue;
        }
        let members: Vec<&PathBuf> = list.iter().copied().filter(|p| parent(p) == dir).collect();
        if members.len() >= 2 {
            out.push(Group::Folder(dir, members));
        } else {
            out.push(Group::Single(path));
        }
    }
    out
}

fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(6.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
    ui.painter().text(rect.left_center() + vec2(8.0, 0.0), egui::Align2::LEFT_CENTER, title, FontId::proportional(11.5), theme::p().text_muted);
}

fn action_row(ui: &mut egui::Ui, label: &str) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
    if r.hovered() {
        ui.painter().rect_filled(rect, 5.0, theme::p().selection);
    }
    ui.painter().text(rect.left_center() + vec2(8.0, 0.0), egui::Align2::LEFT_CENTER, label, FontId::proportional(13.0), theme::p().text);
    r.clicked()
}

fn folder_row(ui: &mut egui::Ui, dir: &Path, count: usize, expanded: bool) -> egui::Response {
    folder_row_at(ui, dir, count, expanded, 0.0, true)
}

fn folder_row_at(ui: &mut egui::Ui, dir: &Path, count: usize, expanded: bool, indent: f32, show_path: bool) -> egui::Response {
    let (full, r) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
    let rect = Rect::from_min_max(pos2(full.left() + indent, full.top()), full.max);
    let c = theme::p();
    if r.hovered() {
        ui.painter().rect_filled(full, 5.0, theme::overlay(14));
    }
    let chevron = if expanded { Icon::ChevronDown } else { Icon::ChevronRight };
    icons::paint(ui.painter(), Rect::from_center_size(rect.left_center() + vec2(15.0, 0.0), vec2(12.0, 12.0)), chevron, c.text_muted);
    icons::paint(ui.painter(), Rect::from_center_size(rect.left_center() + vec2(33.0, 0.0), vec2(15.0, 15.0)), Icon::Folder, c.text_muted);
    let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "/".into());
    let x = rect.left() + 46.0;
    let title = theme::truncated(ui.painter(), name, FontId::new(13.0, theme::semibold()), c.text, 180.0);
    let tw = title.size().x;
    ui.painter().galley(pos2(x, rect.center().y - title.size().y / 2.0), title, c.text);
    let badge = format!("{count}");
    let bx = x + tw + 8.0;
    let galley = ui.painter().layout_no_wrap(badge, FontId::proportional(10.5), c.text_muted);
    let pill = Rect::from_min_size(pos2(bx, rect.center().y - 8.0), vec2(galley.size().x + 10.0, 16.0));
    ui.painter().rect_filled(pill, 8.0, theme::overlay(22));
    ui.painter().galley(pill.center() - galley.size() / 2.0, galley, c.text_muted);
    if show_path {
        let room = rect.right() - pill.right() - 16.0;
        let shown = theme::truncated(ui.painter(), tilde(dir), FontId::proportional(11.5), c.text_muted, room);
        ui.painter().galley(pos2(rect.right() - 8.0 - shown.size().x, rect.center().y - shown.size().y / 2.0), shown, c.text_muted);
    }
    r.on_hover_text(dir.display().to_string())
}

/// A project: badge, name and branch, plus the folder for a project outside a group.
/// Hovering shows ✕ (Remove from Recent Projects) for recent ones.
fn project_row(ui: &mut egui::Ui, path: &Path, indent: f32, selected: bool, current: bool, in_recent: bool, out: &mut Vec<Action>) -> egui::Response {
    let two_lines = indent == 0.0;
    let h = if two_lines { ROW_H2 } else { ROW_H };
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
    let c = theme::p();
    let close_rect = Rect::from_center_size(rect.right_center() - vec2(14.0, 0.0), vec2(14.0, 14.0));
    let on_close = in_recent && r.hover_pos().is_some_and(|p| close_rect.expand(3.0).contains(p));
    if selected || r.hovered() {
        ui.painter().rect_filled(rect, 5.0, c.selection);
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let left = rect.left() + indent;
    let badge_center = pos2(left + 18.0, rect.center().y);
    crate::app::paint_badge(ui, badge_center, &name);
    let x = left + 36.0;
    let right_limit = if in_recent && r.hovered() { close_rect.left() - 6.0 } else { rect.right() - 8.0 };
    let branch = branch(path);
    // Branch on the right (icon + name), as the welcome screen shows it.
    let mut text_right = right_limit;
    if let Some(branch) = &branch {
        let g = theme::truncated(ui.painter(), branch.clone(), FontId::proportional(11.5), c.text_muted, 130.0);
        let bx = right_limit - g.size().x;
        let line_y = if two_lines { rect.top() + 14.0 } else { rect.center().y };
        icons::paint(ui.painter(), Rect::from_center_size(pos2(bx - 9.0, line_y), vec2(12.0, 12.0)), Icon::Branch, c.text_muted);
        ui.painter().galley(pos2(bx, line_y - g.size().y / 2.0), g, c.text_muted);
        text_right = bx - 22.0;
    }
    let name_y = if two_lines { rect.top() + 14.0 } else { rect.center().y };
    let title = theme::truncated(ui.painter(), name, FontId::new(13.0, theme::semibold()), c.text, (text_right - x).max(20.0));
    let tw = title.size().x;
    ui.painter().galley(pos2(x, name_y - title.size().y / 2.0), title, c.text);
    if current {
        ui.painter().circle_filled(pos2(x + tw + 8.0, name_y), 3.0, c.accent);
    }
    if two_lines {
        let dir = path.parent().map(tilde).unwrap_or_default();
        let g = theme::truncated(ui.painter(), dir, FontId::proportional(11.5), c.text_muted, right_limit - x);
        ui.painter().galley(pos2(x, rect.top() + 30.0 - g.size().y / 2.0), g, c.text_muted);
    }
    if in_recent && r.hovered() {
        icons::paint(ui.painter(), close_rect, Icon::Close, if on_close { c.text } else { c.text_muted });
    }
    let r = r.on_hover_text(path.display().to_string());
    r.context_menu(|ui| {
        if ui.button("Open").clicked() {
            out.push(Action::Run(Command::OpenRecent(path.to_owned())));
            ui.close_menu();
        }
        if ui.button("Copy Path").clicked() {
            ui.ctx().copy_text(path.display().to_string());
            ui.close_menu();
        }
        if ui.button("Show in Finder").clicked() {
            let _ = std::process::Command::new("open").arg(path).spawn();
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
    if on_close && r.clicked() {
        out.push(Action::RemoveRecent(path.to_owned()));
        // Not an open: the caller sees the click, so hand back a response that was not clicked.
        return ui.interact(Rect::NOTHING, Id::new("project-widget-noop"), Sense::hover());
    }
    r
}

/// `~/…` for folders under the home folder.
fn tilde(path: &Path) -> String {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    match path.strip_prefix(&home) {
        Ok(rest) if !home.as_os_str().is_empty() => format!("~/{}", rest.display()),
        _ => path.display().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_projects_by_parent_folder() {
        let a = PathBuf::from("/w/axis/user");
        let b = PathBuf::from("/w/solo");
        let c = PathBuf::from("/w/axis/otp");
        let list = vec![&a, &b, &c];
        let g = groups(&list);
        assert_eq!(g.len(), 2);
        assert!(matches!(&g[0], Group::Folder(d, m) if d == Path::new("/w/axis") && m.len() == 2));
        assert!(matches!(&g[1], Group::Single(p) if *p == &b));
    }
}
