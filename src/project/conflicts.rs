//! GoLand's merge conflict UI on top of `crate::merge`: the Merge/Rebase toolbar widget
//! actions, the Conflicts dialog (Resolve Conflicts…) and the Merge Revisions window.
//! Resolutions stay in the dialog until Accept and Finish writes them and stages them.

use std::sync::mpsc::TryRecvError;

use eframe::egui::text::LayoutJob;
use eframe::egui::{vec2, Align, Align2, Color32, Event, FontId, Id, Key, Layout, Margin, Modifiers, Rect, RichText, Sense, Shape, Stroke};

use super::*;
use crate::git::{FileStatus, MergeState};
use crate::highlight::Decor;
use crate::icons::{self, Icon};
use crate::merge::{self, ChangeType, Kind, MergeModel, Versions};
use crate::theme;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Resolution {
    Yours,
    Theirs,
    /// Merged by hand or automatically.
    Text(String),
}

struct FileEntry {
    path: PathBuf,
    versions: Versions,
    resolution: Option<Resolution>,
    /// A manual merge left with Save and Close (a "partially resolved" file).
    session: Option<MergeModel>,
}

impl FileEntry {
    fn model(&self) -> MergeModel {
        let v = &self.versions;
        let text = |t: &Option<String>| t.clone().unwrap_or_default();
        MergeModel::new(&text(&v.base), &text(&v.ours), &text(&v.theirs))
    }
}

enum Confirm {
    /// Close with resolutions that were not applied.
    Discard,
    /// Accept a side of a partially merged file.
    Overwrite(usize, merge::Side),
    Revert(usize),
}

enum ViewConfirm {
    Unprocessed,
    Cancel,
}

type Loaded = Result<Vec<(PathBuf, Versions)>, String>;

pub(super) struct ConflictsDialog {
    merge: MergeState,
    loading: Option<Receiver<Loaded>>,
    files: Vec<FileEntry>,
    error: Option<String>,
    selected: Option<usize>,
    unresolved_open: bool,
    resolved_open: bool,
    /// Result of Resolve All Simple Conflicts.
    note: Option<String>,
    /// Whether Resolve All Simple Conflicts has anything to do (recomputed on change).
    simple: Option<bool>,
    confirm: Option<Confirm>,
    view: Option<MergeView>,
}

struct MergeView {
    file: usize,
    model: MergeModel,
    /// The change reached with Next/Previous Difference.
    current: Option<usize>,
    scroll_to: Option<usize>,
    details: [Option<String>; 2],
    confirm: Option<ViewConfirm>,
    /// Highlight spans of the read-only sides, over their whole text.
    spans: [Vec<(usize, usize, highlight::Kind)>; 2],
    hl: Option<highlight::Highlighter>,
    /// Highlighted Result runs by text hash.
    jobs: HashMap<u64, LayoutJob>,
    /// Horizontal scroll of the three panes (synchronized, like GoLand's).
    hscroll: f32,
}

enum Outcome {
    Keep,
    Close,
    Finish,
}

fn text_hash(text: &str) -> u64 {
    let mut h = DefaultHasher::new();
    (text, theme::is_light()).hash(&mut h);
    h.finish()
}

/// `color` mixed into `bg` by `t`: the light change background of the text panes.
fn blend(bg: Color32, color: Color32, t: f32) -> Color32 {
    let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
    Color32::from_rgb(mix(bg.r(), color.r()), mix(bg.g(), color.g()), mix(bg.b(), color.b()))
}

fn change_color(kind: Kind, t: ChangeType) -> Color32 {
    let c = theme::p();
    match (kind, t) {
        (Kind::Conflict, _) => c.diff_conflict,
        (_, ChangeType::Inserted) => c.diff_inserted,
        (_, ChangeType::Deleted) => c.diff_deleted,
        (_, ChangeType::Modified) => c.diff_modified,
    }
}

fn line_count(text: &str) -> usize {
    text.lines().count()
}

/// `~/…` for paths in the home folder, as GoLand prints them.
fn tilde(path: &Path) -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    let s = path.to_string_lossy().into_owned();
    match s.strip_prefix(&home) {
        Some(rest) if !home.is_empty() => format!("~{rest}"),
        _ => s,
    }
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn primary(text: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text).color(Color32::WHITE)).fill(theme::p().accent)
}

/// A frameless toolbar button with an icon and optional text.
fn tool_button(ui: &mut egui::Ui, icon: Icon, text: &str, enabled: bool, hint: &str) -> bool {
    let font = FontId::proportional(13.0);
    let text_w = if text.is_empty() { 0.0 } else { ui.fonts(|f| f.layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE).size().x) + 6.0 };
    let (rect, r) = ui.allocate_exact_size(vec2(26.0 + text_w, 26.0), if enabled { Sense::click() } else { Sense::hover() });
    if enabled && r.hovered() {
        ui.painter().rect_filled(rect, 4.0, theme::overlay(24));
    }
    let c = theme::p();
    let color = if enabled { c.text_muted } else { c.text_disabled };
    icons::paint(ui.painter(), Rect::from_center_size(rect.left_center() + vec2(13.0, 0.0), vec2(16.0, 16.0)), icon, color);
    if !text.is_empty() {
        ui.painter().text(rect.left_center() + vec2(24.0, 0.0), Align2::LEFT_CENTER, text, font, if enabled { c.text } else { c.text_disabled });
    }
    r.on_hover_text(hint).clicked() && enabled
}

/// One of the two filled buttons of the toolbar's Merge/Rebase widget.
pub(super) fn widget_button(ui: &mut egui::Ui, icon: Icon, fill: Color32, hint: &str) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(vec2(30.0, 28.0), Sense::click());
    let fill = if r.hovered() { blend(fill, Color32::WHITE, 0.12) } else { fill };
    ui.painter().rect_filled(rect, 6.0, fill);
    icons::paint_mask(ui.painter(), Rect::from_center_size(rect.center(), vec2(16.0, 16.0)), icon, Color32::WHITE);
    r.on_hover_text(hint)
}

pub(super) const WIDGET_GREEN: Color32 = Color32::from_rgb(0x33, 0x85, 0x55);
pub(super) const WIDGET_RED: Color32 = Color32::from_rgb(0xC5, 0x4E, 0x58);

/// "1 conflict" / "2 conflicts".
fn plural(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

impl Project {
    /// Git › Resolve Conflicts… and the widget's green button.
    pub(super) fn open_conflicts(&mut self, ctx: &egui::Context) {
        let Some(state) = self.git.merge().cloned() else {
            self.status = "No merge in progress".to_owned();
            return;
        };
        self.save_all();
        let (tx, rx) = mpsc::channel();
        let (repo, ctx2) = (state.repo.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(merge::conflicted_files(&repo));
            ctx2.request_repaint();
        });
        self.merge_dialog = Some(ConflictsDialog {
            merge: state,
            loading: Some(rx),
            files: Vec::new(),
            error: None,
            selected: None,
            unresolved_open: true,
            resolved_open: true,
            note: None,
            simple: None,
            confirm: None,
            view: None,
        });
    }

    /// The widget's green button when every conflict is resolved: Commit merge.
    pub(super) fn commit_merge(&mut self, ctx: &egui::Context) {
        if let Some(state) = self.git.merge().cloned() {
            self.save_all();
            self.git.run_in(state.repo, vec![vec!["commit".into(), "--no-edit".into()]], ctx);
            self.status = "Committing merge…".to_owned();
        }
    }

    /// Whether the merging repository still has unmerged files.
    pub(super) fn merge_has_conflicts(&self) -> bool {
        self.git.merge().is_some_and(|m| self.git.statuses.iter().any(|(p, s)| *s == FileStatus::Conflict && p.starts_with(&m.repo)))
    }

    pub(super) fn merge_ui(&mut self, ctx: &egui::Context) {
        self.abort_merge_ui(ctx);
        let Some(mut d) = self.merge_dialog.take() else {
            return;
        };
        if let Some(rx) = &d.loading {
            match rx.try_recv() {
                Ok(Ok(files)) => {
                    d.files = files.into_iter().map(|(path, versions)| FileEntry { path, versions, resolution: None, session: None }).collect();
                    d.selected = (!d.files.is_empty()).then_some(0);
                    d.loading = None;
                }
                Ok(Err(e)) => {
                    d.error = Some(e);
                    d.loading = None;
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => d.loading = None,
            }
        }
        let font = FontId::monospace(self.settings.editor_font_size);
        let outcome = if d.view.is_some() { merge_view_ui(ctx, &mut d, font) } else { conflicts_ui(ctx, &mut d) };
        match outcome {
            Outcome::Keep => self.merge_dialog = Some(d),
            Outcome::Close => {}
            Outcome::Finish => self.finish_merge(d, ctx),
        }
    }

    /// Accept and Finish: writes the resolved files and stages them (`git add` / `git rm`).
    fn finish_merge(&mut self, mut d: ConflictsDialog, ctx: &egui::Context) {
        let repo = d.merge.repo.clone();
        let (mut add, mut rm, mut written) = (Vec::new(), Vec::new(), Vec::new());
        let mut errors = Vec::new();
        d.files.retain(|f| {
            let Some(resolution) = &f.resolution else {
                return true;
            };
            let text = match resolution {
                Resolution::Yours => f.versions.ours.clone(),
                Resolution::Theirs => f.versions.theirs.clone(),
                Resolution::Text(t) => Some(t.clone()),
            };
            let rel = f.path.strip_prefix(&repo).unwrap_or(&f.path).to_string_lossy().into_owned();
            match text {
                Some(text) => match fs::write(&f.path, text) {
                    Ok(()) => {
                        add.push(rel);
                        written.push(f.path.clone());
                    }
                    Err(e) => {
                        errors.push(format!("{rel}: {e}"));
                        return true;
                    }
                },
                None => rm.push(rel),
            }
            false
        });
        let mut steps = Vec::new();
        if !add.is_empty() {
            steps.push([vec!["add".to_owned(), "--".to_owned()], add].concat());
        }
        if !rm.is_empty() {
            steps.push([vec!["rm".to_owned(), "-q".to_owned(), "--".to_owned()], rm].concat());
        }
        if !steps.is_empty() {
            self.git.run_in(repo, steps, ctx);
        }
        for path in written {
            if let Some(i) = self.tabs.iter().position(|t| t.path == path) {
                self.sync_tab(i);
            }
        }
        if !errors.is_empty() {
            self.status = format!("Error saving merged data: {}", errors.join("; "));
        }
        if d.files.is_empty() {
            self.status = "All conflicts have been resolved".to_owned();
            // The merge commit: its message is git's prepared one, without the comments.
            if self.commit.message.trim().is_empty() {
                self.commit.message = d.merge.message.lines().filter(|l| !l.starts_with('#')).collect::<Vec<_>>().join("\n").trim().to_owned();
            }
            self.show_tool_window(ToolWindow::Commit);
        } else {
            d.selected = Some(0);
            d.simple = None;
            self.merge_dialog = Some(d);
        }
    }

    fn abort_merge_ui(&mut self, ctx: &egui::Context) {
        let Some(repo) = self.abort_merge.clone() else {
            return;
        };
        let several = self.git.repos().len() > 1;
        let (mut abort, mut cancel) = (false, false);
        let modal = egui::Modal::new(Id::new("sleepgo-abort-merge")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(RichText::new("Abort Merge").family(theme::semibold()).size(14.0));
            ui.add_space(8.0);
            let suffix = if several { format!(" in {}", file_name(&repo)) } else { String::new() };
            ui.label(format!("Abort merge{suffix}?"));
            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                abort = ui.add(primary("Abort")).clicked();
                cancel = ui.button("Cancel").clicked();
            });
        });
        if abort {
            self.save_all();
            self.git.run_in(repo, vec![vec!["merge".into(), "--abort".into()]], ctx);
            self.merge_dialog = None;
            self.status = "Aborting merge…".to_owned();
            self.abort_merge = None;
        } else if cancel || modal.should_close() {
            self.abort_merge = None;
        }
    }
}

/// The Conflicts dialog.
fn conflicts_ui(ctx: &egui::Context, d: &mut ConflictsDialog) -> Outcome {
    let c = theme::p();
    let mut outcome = Outcome::Keep;
    let mut open_view = None;
    let mut accept: Option<(usize, merge::Side)> = None;
    let mut revert = None;
    let mut resolve_all = false;
    if d.simple.is_none() && d.loading.is_none() {
        d.simple = Some(d.files.iter().any(|f| {
            f.resolution.is_none() && !f.versions.binary() && {
                let m = f.session.clone().unwrap_or_else(|| f.model());
                m.has_simple() || m.has_non_conflicting(None)
            }
        }));
    }
    let blocked = d.confirm.is_some();
    let size = vec2(880.0, 540.0).min(ctx.screen_rect().size() - vec2(60.0, 60.0));
    let modal = egui::Modal::new(Id::new("sleepgo-conflicts")).frame(egui::Frame::popup(&ctx.style()).fill(c.panel_bg).inner_margin(Margin::same(16))).show(
        ctx,
        |ui| {
            ui.set_width(size.x);
            ui.set_height(size.y);
            ui.vertical_centered(|ui| ui.label(RichText::new("Conflicts").family(theme::semibold()).size(14.0).color(c.text_muted)));
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let bold = |t: &str| RichText::new(t).family(theme::semibold()).size(14.0);
                ui.label(RichText::new("Merging branch ").size(14.0));
                ui.label(bold(&d.merge.theirs));
                ui.label(RichText::new(" into branch ").size(14.0));
                ui.label(bold(&d.merge.ours));
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let enabled = d.simple == Some(true);
                let r = ui.add_enabled(enabled, egui::Button::new(RichText::new("      Resolve All Simple Conflicts").size(13.5)).min_size(vec2(0.0, 30.0)));
                icons::paint(
                    ui.painter(),
                    Rect::from_center_size(r.rect.left_center() + vec2(18.0, 0.0), vec2(16.0, 16.0)),
                    Icon::MagicResolveToolbar,
                    if enabled { c.text } else { c.text_disabled },
                );
                let hint = if enabled {
                    "Apply all non-conflicting changes and resolve simple conflicts (ones that can be resolved through static analysis) across all files"
                } else {
                    "There are no simple conflicts to resolve"
                };
                resolve_all = r.on_hover_text(hint).on_disabled_hover_text(hint).clicked();
                if let Some(note) = &d.note {
                    ui.add_space(8.0);
                    ui.label(RichText::new(note).color(c.text_muted));
                }
            });
            ui.add_space(10.0);

            // The table: Name | Yours (branch) | Theirs (branch).
            let bottom = 48.0;
            let table_h = (ui.available_height() - bottom).max(120.0);
            let (table, _) = ui.allocate_exact_size(vec2(ui.available_width(), table_h), Sense::hover());
            ui.painter().rect_stroke(table, 2.0, Stroke::new(1.0_f32, c.control_border), egui::StrokeKind::Inside);
            let col = 160.0;
            let header = Rect::from_min_size(table.min, vec2(table.width(), 30.0));
            let p = ui.painter();
            let yours_x = header.right() - 2.0 * col;
            for (x, title) in [(yours_x, format!("Yours ({})", d.merge.ours)), (header.right() - col, format!("Theirs ({})", d.merge.theirs))] {
                p.vline(x, header.y_range(), Stroke::new(1.0_f32, c.control_border));
                let galley = ui.fonts(|f| {
                    let mut job = LayoutJob::simple_singleline(title, FontId::proportional(13.5), c.text_muted);
                    job.wrap.max_width = col - 16.0;
                    job.wrap.max_rows = 1;
                    job.wrap.break_anywhere = true;
                    job.wrap.overflow_character = Some('…');
                    f.layout_job(job)
                });
                p.galley(egui::pos2(x + 8.0, header.center().y - galley.size().y / 2.0), galley, c.text_muted);
            }
            p.hline(table.x_range(), header.bottom(), Stroke::new(1.0_f32, c.control_border));
            let body = Rect::from_min_max(egui::pos2(table.left() + 1.0, header.bottom() + 1.0), table.max - vec2(1.0, 1.0));
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(body));
            if let Some(e) = &d.error {
                child.label(RichText::new(format!("Cannot load the conflicts: {e}")).color(c.error));
            } else if d.loading.is_some() {
                child.add_space(8.0);
                child.horizontal(|ui| {
                    ui.add_space(8.0);
                    ui.spinner();
                    ui.label(RichText::new("Loading merge revisions…").color(c.text_muted));
                });
            }
            egui::ScrollArea::vertical().id_salt("conflicts-table").auto_shrink(false).show(&mut child, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let unresolved: Vec<usize> = (0..d.files.len()).filter(|&i| d.files[i].resolution.is_none()).collect();
                let resolved: Vec<usize> = (0..d.files.len()).filter(|&i| d.files[i].resolution.is_some()).collect();
                for (group, members) in [(false, unresolved), (true, resolved)] {
                    if members.is_empty() {
                        continue;
                    }
                    let open = if group { &mut d.resolved_open } else { &mut d.unresolved_open };
                    let (row, r) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
                    if r.clicked() && !blocked {
                        *open = !*open;
                    }
                    let p = ui.painter();
                    let chevron = if *open { Icon::ChevronDown } else { Icon::ChevronRight };
                    icons::paint(p, Rect::from_center_size(row.left_center() + vec2(16.0, 0.0), vec2(14.0, 14.0)), chevron, c.text_muted);
                    let icon_rect = Rect::from_center_size(row.left_center() + vec2(40.0, 0.0), vec2(16.0, 16.0));
                    if group {
                        icons::paint(p, icon_rect, Icon::Check, c.green);
                    } else {
                        icons::paint_mask(p, icon_rect, Icon::Abort, c.red);
                    }
                    let title = if group { "Resolved" } else { "Unresolved" };
                    let title_galley = p.layout_no_wrap(title.to_owned(), egui::FontId::new(14.0, theme::semibold()), c.text);
                    let tx = row.left() + 56.0;
                    p.galley(egui::pos2(tx, row.center().y - title_galley.size().y / 2.0), title_galley.clone(), c.text);
                    p.text(
                        egui::pos2(tx + title_galley.size().x + 8.0, row.center().y),
                        Align2::LEFT_CENTER,
                        plural(members.len(), "file", "files"),
                        FontId::proportional(13.5),
                        c.text_disabled,
                    );
                    if !*open {
                        continue;
                    }
                    for i in members {
                        let f = &d.files[i];
                        let (row, r) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
                        let selected = d.selected == Some(i);
                        let p = ui.painter();
                        if selected {
                            p.rect_filled(row, 0.0, c.selection);
                        } else if r.hovered() {
                            p.rect_filled(row, 0.0, theme::overlay(10));
                        }
                        let name = file_name(&f.path);
                        icons::paint(p, Rect::from_center_size(row.left_center() + vec2(48.0, 0.0), vec2(16.0, 16.0)), icons::file_icon(&name), c.text);
                        let name_end = if group { row.right() - 8.0 } else { row.right() - 2.0 * col };
                        let mut job = LayoutJob::default();
                        job.append(&name, 0.0, egui::TextFormat::simple(FontId::proportional(14.0), if group { c.text_muted } else { c.text }));
                        let how = match &f.resolution {
                            Some(Resolution::Yours) => format!("Accepted ‘Yours’ ({})", d.merge.ours),
                            Some(Resolution::Theirs) => format!("Accepted ‘Theirs’ ({})", d.merge.theirs),
                            Some(Resolution::Text(_)) => "Merged".to_owned(),
                            None if f.session.is_some() => "Partially merged".to_owned(),
                            None => String::new(),
                        };
                        if !how.is_empty() {
                            job.append(&how, 8.0, egui::TextFormat::simple(FontId::proportional(13.5), c.text_muted));
                        }
                        let dir = f.path.parent().map(tilde).unwrap_or_default();
                        job.append(&dir, 8.0, egui::TextFormat::simple(FontId::proportional(13.5), c.text_disabled));
                        job.wrap.break_anywhere = true;
                        job.wrap.max_width = name_end - row.left() - 64.0;
                        job.wrap.max_rows = 1;
                        job.wrap.overflow_character = Some('…');
                        let galley = ui.fonts(|fonts| fonts.layout_job(job));
                        p.galley(egui::pos2(row.left() + 62.0, row.center().y - galley.size().y / 2.0), galley, c.text);
                        if !group {
                            for (k, side, version) in [(0.0, merge::Side::Left, &f.versions.ours), (1.0, merge::Side::Right, &f.versions.theirs)] {
                                let x = yours_x + k * col;
                                let status = if version.is_some() { "Modified" } else { "Deleted" };
                                ui.painter().text(egui::pos2(x + 6.0, row.center().y), Align2::LEFT_CENTER, status, FontId::proportional(14.0), c.text);
                                let b = Rect::from_min_size(egui::pos2(x + col - 82.0, row.top() + 3.0), vec2(74.0, 24.0));
                                if ui.put(b, egui::Button::new("Accept")).clicked() && !blocked {
                                    accept = Some((i, side));
                                }
                            }
                        }
                        if !blocked {
                            if r.clicked() {
                                d.selected = Some(i);
                            }
                            if r.double_clicked() && !group {
                                open_view = Some(i);
                            }
                        }
                        r.context_menu(|ui| {
                            if group {
                                if ui.button("Revert Conflict Resolution").clicked() {
                                    revert = Some(i);
                                    ui.close_menu();
                                }
                            } else {
                                if ui.button("Accept Yours").clicked() {
                                    accept = Some((i, merge::Side::Left));
                                    ui.close_menu();
                                }
                                if ui.button("Accept Theirs").clicked() {
                                    accept = Some((i, merge::Side::Right));
                                    ui.close_menu();
                                }
                                if ui.button("Merge…").clicked() {
                                    open_view = Some(i);
                                    ui.close_menu();
                                }
                            }
                        });
                    }
                }
                if d.loading.is_none() && d.error.is_none() && d.files.iter().all(|f| f.resolution.is_some()) {
                    ui.add_space(12.0);
                    ui.vertical_centered(|ui| ui.label(RichText::new("All conflicts have been resolved").color(c.text_muted)));
                }
            });

            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let selected_unresolved = d.selected.filter(|&i| d.files.get(i).is_some_and(|f| f.resolution.is_none()));
                let first_unresolved = d.files.iter().position(|f| f.resolution.is_none());
                let target = selected_unresolved.or(first_unresolved);
                if ui.add_enabled(target.is_some(), primary("Resolve Manually").min_size(vec2(0.0, 30.0))).clicked() && !blocked {
                    open_view = target;
                }
                let any_resolved = d.files.iter().any(|f| f.resolution.is_some());
                if ui.add_enabled(any_resolved, egui::Button::new("Accept and Finish").min_size(vec2(0.0, 30.0))).clicked() && !blocked {
                    outcome = Outcome::Finish;
                }
                if ui.add(egui::Button::new("Close").min_size(vec2(72.0, 30.0))).clicked() && !blocked {
                    d.confirm = Some(Confirm::Discard);
                }
            });
        },
    );
    if modal.should_close() && !blocked {
        d.confirm = Some(Confirm::Discard);
    }
    // Nothing to lose: close at once.
    if matches!(d.confirm, Some(Confirm::Discard)) && d.files.iter().all(|f| f.resolution.is_none() && f.session.is_none()) {
        return Outcome::Close;
    }

    if resolve_all && !blocked {
        let (mut fixed, mut left_conflicts, mut left_files) = (0, 0, 0);
        for f in d.files.iter_mut().filter(|f| f.resolution.is_none() && !f.versions.binary()) {
            let mut m = f.session.take().unwrap_or_else(|| f.model());
            m.apply_non_conflicting(None);
            fixed += m.resolve_simple();
            if m.all_resolved() {
                f.resolution = Some(Resolution::Text(m.result()));
            } else {
                left_conflicts += m.counts().1;
                left_files += 1;
                f.session = m.touched().then_some(m);
            }
        }
        d.note = Some(if left_files == 0 {
            "All conflicts were resolved automatically".to_owned()
        } else if fixed == 0 {
            "No conflicts were resolved automatically".to_owned()
        } else {
            let verb = if left_conflicts == 1 { "requires" } else { "require" };
            format!(
                "{} resolved. {} in {} still {verb} attention",
                plural(fixed, "conflict", "conflicts"),
                plural(left_conflicts, "conflict", "conflicts"),
                plural(left_files, "file", "files")
            )
        });
        d.simple = None;
    }
    if let Some((i, side)) = accept {
        if d.files[i].session.as_ref().is_some_and(MergeModel::touched) {
            d.confirm = Some(Confirm::Overwrite(i, side));
        } else {
            accept_side(d, i, side);
        }
    }
    if let Some(i) = revert {
        d.confirm = Some(Confirm::Revert(i));
    }
    if let Some(i) = open_view {
        open_merge_view(d, i);
    }
    confirm_ui(ctx, d, &mut outcome);
    outcome
}

fn accept_side(d: &mut ConflictsDialog, i: usize, side: merge::Side) {
    let f = &mut d.files[i];
    f.session = None;
    f.resolution = Some(match side {
        merge::Side::Left => Resolution::Yours,
        merge::Side::Right => Resolution::Theirs,
    });
    d.simple = None;
    d.selected = d.files.iter().position(|f| f.resolution.is_none()).or(Some(i));
}

fn open_merge_view(d: &mut ConflictsDialog, i: usize) {
    let f = &mut d.files[i];
    if f.versions.binary() {
        d.note = Some(format!("{} is a binary file: accept Yours or Theirs", file_name(&f.path)));
        return;
    }
    let model = f.session.take().unwrap_or_else(|| f.model());
    let mut hl = None;
    let left: String = model.segments.iter().map(|s| s.left.as_str()).collect();
    let right: String = model.segments.iter().map(|s| s.right.as_str()).collect();
    let spans = [crate::langs::spans_any(&f.path, &left, &mut hl), crate::langs::spans_any(&f.path, &right, &mut hl)];
    let first = model.segments.iter().position(|s| !s.resolved());
    d.selected = Some(i);
    d.view = Some(MergeView {
        file: i,
        model,
        current: first,
        scroll_to: first,
        details: [None, None],
        confirm: None,
        spans,
        hl,
        jobs: HashMap::new(),
        hscroll: 0.0,
    });
}

fn confirm_ui(ctx: &egui::Context, d: &mut ConflictsDialog, outcome: &mut Outcome) {
    let Some(confirm) = &d.confirm else {
        return;
    };
    let (title, message, yes, no) = match confirm {
        Confirm::Discard => {
            ("Discard Changes?", "Closing the dialog will discard your changes in partially resolved files".to_owned(), "Discard Changes", "Continue Merge")
        }
        Confirm::Overwrite(_, side) => (
            "Overwrite Changes",
            format!(
                "This file already contains merged changes. Accepting changes from ‘{}’ will discard and overwrite them.",
                if *side == merge::Side::Left { "Yours" } else { "Theirs" }
            ),
            "Discard and Accept",
            "Cancel",
        ),
        Confirm::Revert(_) => {
            ("Confirm Revert", "All changes will be reverted. The file will return to its original conflicted state.".to_owned(), "Revert", "Cancel")
        }
    };
    let (yes_clicked, no_clicked, closed) = small_dialog(ctx, "sleepgo-conflicts-confirm", title, &message, yes, no);
    if yes_clicked {
        match d.confirm.take() {
            Some(Confirm::Discard) => *outcome = Outcome::Close,
            Some(Confirm::Overwrite(i, side)) => accept_side(d, i, side),
            Some(Confirm::Revert(i)) => {
                d.files[i].resolution = None;
                d.files[i].session = None;
                d.simple = None;
            }
            None => {}
        }
    } else if no_clicked || closed {
        d.confirm = None;
    }
}

/// A small modal question; returns (yes, no, closed with Esc).
fn small_dialog(ctx: &egui::Context, id: &str, title: &str, message: &str, yes: &str, no: &str) -> (bool, bool, bool) {
    let (mut y, mut n) = (false, false);
    let modal = egui::Modal::new(Id::new(id)).show(ctx, |ui| {
        ui.set_width(420.0);
        ui.label(RichText::new(title).family(theme::semibold()).size(14.0));
        ui.add_space(8.0);
        ui.label(message);
        ui.add_space(12.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            y = ui.add(primary(yes)).clicked();
            n = ui.button(no).clicked();
        });
    });
    (y, n, modal.should_close())
}

/// The Merge Revisions window for one file.
fn byte_at(text: &str, ch: usize) -> usize {
    text.char_indices().nth(ch).map_or(text.len(), |(b, _)| b)
}

/// GoLand's editor keys in the Result pane (`GoEnterHandler`, `GoBraceHandler`,
/// `GoQuoteHandler`, paste with "Indent block"): Enter keeps and extends the indentation,
/// brackets and quotes come in pairs, `}` on a blank line outdents, pasted lines take the
/// caret line's indentation. Handled events are removed so the TextEdit skips them.
fn result_typing(ctx: &egui::Context, id: Id, body: &mut String) -> bool {
    if !ctx.memory(|m| m.has_focus(id)) {
        return false;
    }
    let Some(mut state) = egui::text_edit::TextEditState::load(ctx, id) else {
        return false;
    };
    let Some(range) = state.cursor.char_range() else {
        return false;
    };
    let [a, b] = range.sorted();
    let (mut sel_a, mut sel_b) = (a.index, b.index);
    let events = ctx.input(|i| i.events.clone());
    let mut handled = vec![false; events.len()];
    let mut edited = false;
    for (n, event) in events.iter().enumerate() {
        let (start, end) = (byte_at(body, sel_a), byte_at(body, sel_b));
        let line_start = body[..start].rfind('\n').map_or(0, |i| i + 1);
        let before = &body[line_start..start];
        let indent: String = before.chars().take_while(|c| *c == '\t' || *c == ' ').collect();
        let next = body[end..].chars().next();
        let prev = body[..start].chars().next_back();
        // (replacement, caret offset in chars from sel_a)
        let edit: Option<(String, usize)> = match event {
            Event::Key { key: Key::Enter, pressed: true, modifiers, .. } if modifiers.is_none() => {
                let opener = before.trim_end().chars().last();
                let between = matches!((opener, next), (Some('{'), Some('}')) | (Some('('), Some(')')) | (Some('['), Some(']')));
                if between {
                    let first = format!("\n{indent}\t");
                    let n = first.chars().count();
                    Some((format!("{first}\n{indent}"), n))
                } else {
                    let extra = if matches!(opener, Some('{' | '(' | '[')) { "\t" } else { "" };
                    let text = format!("\n{indent}{extra}");
                    let n = text.chars().count();
                    Some((text, n))
                }
            }
            Event::Text(t) if t.chars().count() == 1 => {
                let c = t.chars().next().unwrap_or(' ');
                match c {
                    '(' | '[' | '{' | '"' | '`' | '\'' => {
                        let close = match c {
                            '(' => ')',
                            '[' => ']',
                            '{' => '}',
                            quote => quote,
                        };
                        let quote = c == close;
                        if sel_a != sel_b {
                            let inner = &body[start..end];
                            let n = inner.chars().count() + 1;
                            Some((format!("{c}{inner}{close}"), n))
                        } else if quote && next == Some(c) {
                            sel_a += 1;
                            sel_b = sel_a;
                            handled[n] = true;
                            None
                        } else if next.is_none_or(|n| n.is_whitespace() || ")]},;:".contains(n))
                            && (!quote || prev.is_none_or(|p| !(p.is_alphanumeric() || p == '_') && p != c))
                        {
                            Some((format!("{c}{close}"), 1))
                        } else {
                            None
                        }
                    }
                    ')' | ']' | '}' if sel_a == sel_b && next == Some(c) => {
                        sel_a += 1;
                        sel_b = sel_a;
                        handled[n] = true;
                        None
                    }
                    '}' if sel_a == sel_b && before.ends_with('\t') && before.trim().is_empty() => {
                        // Outdent: replace the last tab before the caret.
                        sel_a -= 1;
                        Some(("}".to_owned(), 1))
                    }
                    _ => None,
                }
            }
            Event::Paste(t) if t.contains('\n') => {
                let lines: Vec<&str> = t.split('\n').collect();
                let lead = |l: &str| l.chars().take_while(|c| *c == '\t' || *c == ' ').count();
                // A first line copied from its start counts for the common indentation too.
                let skip_first = lines[0].trim().is_empty() || lead(lines[0]) == 0;
                let common = lines.iter().skip(usize::from(skip_first)).filter(|l| !l.trim().is_empty()).map(|l| lead(l)).min().unwrap_or(0);
                let strip = |l: &str| l.chars().skip(common.min(lead(l))).collect::<String>();
                let first = if before.trim().is_empty() { lines[0].trim_start().to_owned() } else { strip(lines[0]) };
                let mut out = first;
                for l in &lines[1..] {
                    out.push('\n');
                    if !l.trim().is_empty() {
                        out.push_str(&indent);
                        out.push_str(&strip(l));
                    }
                }
                let n = out.chars().count();
                Some((out, n))
            }
            _ => None,
        };
        if let Some((text, caret)) = edit {
            let (start, end) = (byte_at(body, sel_a), byte_at(body, sel_b));
            body.replace_range(start..end, &text);
            sel_a += caret;
            sel_b = sel_a;
            handled[n] = true;
            edited = true;
        } else if !handled[n]
            && matches!(event, Event::Text(_) | Event::Paste(_) | Event::Key { key: Key::Enter | Key::Tab | Key::Backspace | Key::Delete, pressed: true, .. })
        {
            // Keep event order: the TextEdit handles everything from here on.
            break;
        }
    }
    if !handled.iter().any(|h| *h) {
        return false;
    }
    state.cursor.set_char_range(Some(egui::text_selection::CCursorRange::one(egui::text::CCursor::new(sel_a))));
    state.store(ctx, id);
    ctx.input_mut(|i| {
        let mut n = 0;
        i.events.retain(|_| {
            let keep = !handled.get(n).copied().unwrap_or(false);
            n += 1;
            keep
        });
    });
    edited
}

fn merge_view_ui(ctx: &egui::Context, d: &mut ConflictsDialog, font: FontId) -> Outcome {
    let c = theme::p();
    let Some(v) = d.view.as_mut() else {
        return Outcome::Keep;
    };
    let path = d.files[v.file].path.clone();
    let repo = d.merge.repo.clone();
    let blocked = v.confirm.is_some();
    #[derive(PartialEq)]
    enum Act {
        None,
        Close,
        SaveClose,
        Apply,
        Accept(merge::Side),
    }
    let mut act = Act::None;
    let unresolved: Vec<usize> = (0..v.model.segments.len()).filter(|&i| !v.model.segments[i].resolved()).collect();
    let next_diff = |current: Option<usize>, forward: bool| -> Option<usize> {
        let cur = current.unwrap_or(if forward { 0 } else { usize::MAX });
        if forward {
            unresolved.iter().copied().find(|&i| current.is_none_or(|_| i > cur)).or(unresolved.first().copied())
        } else {
            unresolved.iter().rev().copied().find(|&i| i < cur).or(unresolved.last().copied())
        }
    };
    if !blocked {
        let (next, prev, left, right) = ctx.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::F7),
                i.consume_key(Modifiers::SHIFT, Key::F7),
                i.consume_key(Modifiers::CTRL | Modifiers::MAC_CMD, Key::ArrowRight),
                i.consume_key(Modifiers::CTRL | Modifiers::MAC_CMD, Key::ArrowLeft),
            )
        });
        if next || prev {
            v.current = next_diff(v.current, next);
            v.scroll_to = v.current;
        }
        for (pressed, side) in [(left, merge::Side::Left), (right, merge::Side::Right)] {
            if let Some(i) = v.current.filter(|_| pressed) {
                if v.model.segments[i].pending(side) {
                    v.model.apply(i, side);
                }
            }
        }
    }
    let size = ctx.screen_rect().size() - vec2(48.0, 48.0);
    let modal = egui::Modal::new(Id::new("sleepgo-merge-revisions"))
        .frame(egui::Frame::popup(&ctx.style()).fill(c.panel_bg).inner_margin(Margin::same(0)))
        .show(ctx, |ui| {
            ui.set_width(size.x);
            ui.set_height(size.y);
            ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
            // Title.
            ui.add_space(8.0);
            let title_top = ui.cursor().top();
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(format!("Merge Revisions for {}", path.display())).family(theme::semibold()).size(13.5).color(c.text_muted))
            });
            let close = Rect::from_center_size(egui::pos2(ui.max_rect().right() - 18.0, title_top + 8.0), vec2(20.0, 20.0));
            let resp = ui.interact(close, Id::new("sleepgo-merge-close"), Sense::click());
            if resp.hovered() {
                ui.painter().rect_filled(close, 4.0, theme::overlay(30));
            }
            icons::paint(ui.painter(), close.shrink(3.0), Icon::Ignore, c.text_muted);
            if resp.on_hover_text("Close").clicked() {
                act = Act::Close;
            }
            ui.add_space(6.0);
            // Toolbar.
            egui::Frame::new().inner_margin(Margin::symmetric(8, 2)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let has = !unresolved.is_empty();
                    if tool_button(ui, Icon::Up, "", has, "Previous Difference  ⇧F7") {
                        v.current = next_diff(v.current, false);
                        v.scroll_to = v.current;
                    }
                    if tool_button(ui, Icon::Down, "", has, "Next Difference  F7") {
                        v.current = next_diff(v.current, true);
                        v.scroll_to = v.current;
                    }
                    ui.separator();
                    ui.label(RichText::new("Apply non-conflicting changes:").color(c.text));
                    if tool_button(
                        ui,
                        Icon::ApplyNonConflictsLeft,
                        "Left",
                        v.model.has_non_conflicting(Some(merge::Side::Left)),
                        "Apply Non-Conflicting Changes from the Left Side",
                    ) {
                        v.model.apply_non_conflicting(Some(merge::Side::Left));
                    }
                    if tool_button(ui, Icon::ApplyNonConflicts, "All", v.model.has_non_conflicting(None), "Apply All Non-Conflicting Changes") {
                        v.model.apply_non_conflicting(None);
                    }
                    if tool_button(
                        ui,
                        Icon::ApplyNonConflictsRight,
                        "Right",
                        v.model.has_non_conflicting(Some(merge::Side::Right)),
                        "Apply Non-Conflicting Changes from the Right Side",
                    ) {
                        v.model.apply_non_conflicting(Some(merge::Side::Right));
                    }
                    ui.separator();
                    if tool_button(ui, Icon::MagicResolveToolbar, "", v.model.has_simple(), "Resolve Simple Conflicts") {
                        v.model.resolve_simple();
                    }
                    if tool_button(ui, Icon::Undo, "", v.model.can_undo(), "Undo") {
                        v.model.undo();
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(8.0);
                        let (changes, conflicts) = v.model.counts();
                        let text = if changes + conflicts == 0 {
                            "All changes have been processed".to_owned()
                        } else {
                            let ch = match changes {
                                0 => "No changes".to_owned(),
                                n => plural(n, "change", "changes"),
                            };
                            let co = match conflicts {
                                0 => "No conflicts".to_owned(),
                                n => plural(n, "conflict", "conflicts"),
                            };
                            format!("{ch}, {co}")
                        };
                        ui.label(RichText::new(text).size(14.0).color(c.text));
                    });
                });
            });
            ui.add_space(4.0);

            // Geometry shared by the titles and the panes.
            let row_h = ui.fonts(|f| f.row_height(&font));
            let char_w = ui.fonts(|f| f.glyph_width(&font, '0'));
            let most = v.model.segments.iter().map(|s| line_count(&s.left).max(line_count(&s.right)).max(line_count(&s.result))).sum::<usize>();
            let digits = most.max(1).to_string().len().max(2) as f32;
            let num_w = char_w * digits + 14.0;
            let mark_w = 56.0;
            let full_w = ui.available_width() - 12.0;
            let text_w = ((full_w - 3.0 * num_w - 2.0 * mark_w) / 3.0).max(80.0);
            let x_lmark = text_w;
            let x_lnum = x_lmark + mark_w;
            let x_onum = x_lnum + num_w;
            let x_result = x_onum + num_w;
            let x_rnum = x_result + text_w;
            let x_rmark = x_rnum + num_w;
            let x_right = x_rmark + mark_w;

            // Titles: Changes from <branch> | Result | Changes from <branch>.
            let (titles, _) = ui.allocate_exact_size(vec2(full_w, 30.0), Sense::hover());
            let mut show_details = None;
            for (k, x, branch) in [(0, 0.0, &d.merge.ours), (1, x_right, &d.merge.theirs)] {
                let rect = Rect::from_min_size(titles.min + vec2(x + 6.0, 0.0), vec2(text_w - 6.0, 30.0));
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(Layout::left_to_right(Align::Center)));
                child.spacing_mut().item_spacing.x = 2.0;
                let (icon, _) = child.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                icons::paint(child.painter(), icon, Icon::Locked, c.text_muted);
                child.label(RichText::new("Changes from ").size(14.0).color(c.text));
                // The branch name gives way to "Show Details".
                let room = (rect.right() - child.cursor().left() - 110.0).max(40.0);
                child.scope(|ui| {
                    ui.set_max_width(room);
                    ui.add(egui::Label::new(RichText::new(branch).family(theme::semibold()).size(14.0).color(c.text)).truncate());
                });
                child.add_space(10.0);
                if child.link(RichText::new("Show Details").size(14.0)).clicked() {
                    show_details = Some(k);
                }
            }
            let result_title = Rect::from_min_size(titles.min + vec2(x_result + 6.0, 0.0), vec2(text_w, 30.0));
            let mut job = LayoutJob::default();
            job.append("Result", 0.0, egui::TextFormat::simple(FontId::proportional(14.0), c.text));
            job.append(&file_name(&path), 8.0, egui::TextFormat::simple(FontId::proportional(14.0), c.text_disabled));
            let galley = ui.fonts(|f| f.layout_job(job));
            ui.painter().galley(egui::pos2(result_title.left(), result_title.center().y - galley.size().y / 2.0), galley, c.text);
            if let Some(k) = show_details {
                let side = if k == 0 { merge::Side::Left } else { merge::Side::Right };
                v.details[k] = match v.details[k].take() {
                    Some(_) => None,
                    None => Some(merge::side_commits(&repo, &path, side)),
                };
            }
            if v.details.iter().any(Option::is_some) {
                let (rect, _) = ui.allocate_exact_size(vec2(full_w, 90.0), Sense::hover());
                for (k, x) in [(0, 0.0), (1, x_right)] {
                    if let Some(text) = &v.details[k] {
                        let r = Rect::from_min_size(rect.min + vec2(x + 6.0, 0.0), vec2(text_w - 6.0, 86.0));
                        ui.painter().rect_filled(r, 4.0, c.faint_bg);
                        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink(4.0)));
                        egui::ScrollArea::vertical().id_salt(("merge-details", k)).show(&mut child, |ui| {
                            let shown = if text.trim().is_empty() { "No commits changed this file" } else { text.as_str() };
                            ui.label(RichText::new(shown).monospace().size(12.0).color(c.text_muted));
                        });
                    }
                }
            }
            ui.painter().hline(titles.x_range(), ui.cursor().top(), Stroke::new(1.0_f32, c.control_border));

            // The three panes.
            let body_h = (ui.available_height() - 62.0).max(100.0);
            let (body, _) = ui.allocate_exact_size(vec2(ui.available_width(), body_h), Sense::hover());
            let (hbar, _) = ui.allocate_exact_size(vec2(full_w, 10.0), Sense::hover());
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(body));
            let scroll = egui::ScrollArea::vertical().id_salt(("merge-panes", v.file)).auto_shrink(false);
            let MergeView { model, spans, hl, jobs, scroll_to, current, file, hscroll, .. } = v;
            // Horizontal scrolling: the widest line of each pane against the visible width.
            let view_w = text_w - 8.0;
            let widest = |text: fn(&merge::Segment) -> &str| {
                model.segments.iter().flat_map(|s| text(s).lines()).map(|l| l.chars().count()).max().unwrap_or(0) as f32 * char_w + 2.0 * char_w
            };
            let content = [widest(|s| &s.left), widest(|s| &s.result), widest(|s| &s.right)];
            let max_off = |k: usize| (content[k] - view_w).max(0.0);
            if ui.rect_contains_pointer(body) {
                let dx = ui.input(|i| i.smooth_scroll_delta.x);
                if dx != 0.0 {
                    *hscroll -= dx;
                }
            }
            // One scrollbar under each pane.
            for (k, x) in [(0usize, 0.0), (1, x_result), (2, x_right)] {
                if max_off(k) <= 0.0 {
                    continue;
                }
                let track = Rect::from_min_size(hbar.min + vec2(x + 6.0, 2.0), vec2(view_w, 6.0));
                let resp = ui.interact(track, Id::new(("merge-hbar", *file, k)), Sense::drag());
                let off = hscroll.min(max_off(k));
                if resp.dragged() {
                    *hscroll = off + resp.drag_delta().x * content[k] / view_w;
                }
                let thumb_w = (view_w * view_w / content[k]).max(20.0);
                let thumb_x = off / max_off(k) * (view_w - thumb_w);
                let thumb = Rect::from_min_size(track.min + vec2(thumb_x, 0.0), vec2(thumb_w, 6.0));
                let alpha = if resp.hovered() || resp.dragged() { 90 } else { 50 };
                ui.painter().rect_filled(thumb, 3.0, theme::overlay(alpha));
            }
            *hscroll = hscroll.clamp(0.0, (0..3).map(max_off).fold(0.0, f32::max));
            let off = [hscroll.min(max_off(0)), hscroll.min(max_off(1)), hscroll.min(max_off(2))];
            let mut follow_caret: Option<f32> = None;
            let mut ops: Vec<(usize, merge::Side, bool)> = Vec::new();
            let mut magic = None;
            scroll.show(&mut child, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                let simple: Vec<bool> = (0..model.segments.len()).map(|i| model.simple(i).is_some()).collect();
                let last = model.segments.len().saturating_sub(1);
                let (mut ln, mut on, mut rn) = (1usize, 1usize, 1usize);
                let (mut loff, mut roff) = (0usize, 0usize);
                for (i, seg) in model.segments.iter_mut().enumerate() {
                    let (nl, nr, no) = (line_count(&seg.left), line_count(&seg.right), line_count(&seg.result));
                    let open = !seg.resolved();
                    let rows = nl.max(nr).max(no).max(usize::from(open));
                    let (rect, _) = ui.allocate_exact_size(vec2(full_w, rows as f32 * row_h), Sense::hover());
                    if *scroll_to == Some(i) {
                        ui.scroll_to_rect(rect.expand2(vec2(0.0, 3.0 * row_h)), Some(Align::Center));
                        *scroll_to = None;
                    }
                    let (left_start, right_start) = (loff, roff);
                    loff += seg.left.len();
                    roff += seg.right.len();
                    if !ui.is_rect_visible(rect) {
                        (ln, on, rn) = (ln + nl, on + no, rn + nr);
                        continue;
                    }
                    let top = rect.top();
                    let x0 = rect.left();
                    let p = ui.painter().clone();
                    let col = |x: f32, w: f32, n: usize| Rect::from_min_size(egui::pos2(x0 + x, top), vec2(w, (n as f32 * row_h).max(0.0)));
                    let light = |color: Color32| blend(c.panel_bg, color, if theme::is_light() { 0.6 } else { 0.5 });
                    // Change backgrounds and the connecting gutters.
                    if seg.kind != Kind::Equal {
                        let result_color = [merge::Side::Left, merge::Side::Right]
                            .into_iter()
                            .find(|&s| seg.pending(s) && seg.changed(s))
                            .map(|s| change_color(seg.kind, seg.change_type(s)));
                        for (side, x_text, x_gap0, x_gap1, n) in
                            [(merge::Side::Left, 0.0, x_lmark, x_result, nl), (merge::Side::Right, x_right, x_rnum, x_right, nr)]
                        {
                            if !seg.changed(side) {
                                continue;
                            }
                            let color = change_color(seg.kind, seg.change_type(side));
                            let band = col(x_text, text_w, n);
                            if seg.pending(side) {
                                if n == 0 {
                                    p.hline(band.x_range(), top, Stroke::new(2.0_f32, color));
                                } else {
                                    p.rect_filled(band, 0.0, light(color));
                                }
                                // Gutter between this side and the Result.
                                let (hs, ho) = ((n as f32 * row_h).max(2.0), (no as f32 * row_h).max(2.0));
                                let (a, b) = (x0 + x_gap0, x0 + x_gap1);
                                let pts = if side == merge::Side::Left {
                                    vec![egui::pos2(a, top), egui::pos2(b, top), egui::pos2(b, top + ho), egui::pos2(a, top + hs)]
                                } else {
                                    vec![egui::pos2(a, top), egui::pos2(b, top), egui::pos2(b, top + hs), egui::pos2(a, top + ho)]
                                };
                                p.add(Shape::convex_polygon(pts, color, Stroke::NONE));
                            } else if n == 0 {
                                p.hline(band.x_range(), top, Stroke::new(1.0_f32, color));
                            } else {
                                p.rect_stroke(band.shrink2(vec2(1.0, 0.0)), 0.0, Stroke::new(1.0_f32, color), egui::StrokeKind::Inside);
                            }
                        }
                        if let Some(color) = result_color {
                            let band = col(x_result, text_w, no);
                            if no == 0 {
                                p.hline(band.x_range(), top, Stroke::new(2.0_f32, color));
                            } else {
                                p.rect_filled(band, 0.0, light(color));
                            }
                        }
                        if *current == Some(i) && open {
                            p.vline(x0 + x_result + 1.0, top..=top + (no.max(1) as f32 * row_h), Stroke::new(2.0_f32, c.accent));
                        }
                    }
                    // Line numbers (brighter over a change, as on GoLand's colored gutter).
                    let number_color = if open { c.line_number_current } else { c.line_number };
                    for (x, start, n) in [(x_lnum, ln, nl), (x_onum, on, no), (x_rnum, rn, nr)] {
                        for k in 0..n {
                            p.text(
                                egui::pos2(x0 + x + num_w - 8.0, top + (k as f32 + 0.5) * row_h),
                                Align2::RIGHT_CENTER,
                                (start + k).to_string(),
                                font.clone(),
                                number_color,
                            );
                        }
                    }
                    (ln, on, rn) = (ln + nl, on + no, rn + nr);
                    // A pane's text area: as wide as its widest line, shifted by the horizontal
                    // scroll and cut at the pane's edge. A child Ui leaves this row's layout alone.
                    let pane_ui = |ui: &mut egui::Ui, k: usize, x: f32, n: usize| {
                        let clip = col(x + 6.0, view_w, n);
                        let rect = Rect::from_min_size(clip.min - vec2(off[k], 0.0), vec2(content[k].max(view_w), clip.height()));
                        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                        child.set_clip_rect(clip.intersect(ui.clip_rect()));
                        child
                    };
                    // The read-only sides, highlighted over their whole text; selectable for copying.
                    for (k, x, start, text, sp) in [(0usize, 0.0, left_start, &seg.left, &spans[0]), (2, x_right, right_start, &seg.right, &spans[1])] {
                        if text.is_empty() {
                            continue;
                        }
                        let end = start + text.len();
                        let local: Vec<(usize, usize, highlight::Kind)> =
                            sp.iter().filter(|s| s.1 > start && s.0 < end).map(|s| (s.0.max(start) - start, s.1.min(end) - start, s.2)).collect();
                        let mut shown: &str = text.strip_suffix('\n').unwrap_or(text);
                        let mut job = highlight::job_with_spans(shown, &local, &font, &Decor::default());
                        job.wrap.max_width = f32::INFINITY;
                        let mut layouter = |ui: &egui::Ui, _: &str, _: f32| ui.fonts(|f| f.layout_job(job.clone()));
                        let mut child = pane_ui(ui, k, x, rows);
                        egui::TextEdit::multiline(&mut shown)
                            .id(Id::new(("merge-side", *file, i, k)))
                            .font(font.clone())
                            .text_color(c.editor_text)
                            .frame(false)
                            .margin(Margin::ZERO)
                            .desired_width(child.max_rect().width())
                            .desired_rows(1)
                            .layouter(&mut layouter)
                            .show(&mut child);
                    }
                    // Markers: ✕ ignore, » / « apply (or append), the wand on a simple conflict.
                    let marker = |ui: &mut egui::Ui, x: f32, icon: Icon, hint: &str, id: (usize, u8)| -> bool {
                        let r = Rect::from_center_size(egui::pos2(x0 + x, top + row_h / 2.0), vec2(18.0, 18.0));
                        let resp = ui.interact(r, Id::new(("merge-marker", *file, id)), Sense::click());
                        if resp.hovered() {
                            ui.painter().rect_filled(r, 3.0, theme::overlay(30));
                        }
                        icons::paint(ui.painter(), Rect::from_center_size(r.center(), vec2(14.0, 14.0)), icon, c.text_muted);
                        resp.on_hover_text(hint).clicked()
                    };
                    if seg.left_pending {
                        if simple[i] && marker(ui, x_lmark + 10.0, Icon::MagicResolve, "Resolve Automatically", (i, 0)) {
                            magic = Some(i);
                        }
                        if marker(ui, x_lmark + 28.0, Icon::Ignore, "Ignore Left Side", (i, 1)) {
                            ops.push((i, merge::Side::Left, false));
                        }
                        let (icon, hint) =
                            if seg.appends(merge::Side::Left) { (Icon::AppendLeft, "Append Left Side") } else { (Icon::AcceptLeft, "Accept Left Side") };
                        if marker(ui, x_lmark + 46.0, icon, hint, (i, 2)) {
                            ops.push((i, merge::Side::Left, true));
                        }
                    }
                    if seg.right_pending {
                        let (icon, hint) =
                            if seg.appends(merge::Side::Right) { (Icon::AppendRight, "Append Right Side") } else { (Icon::AcceptRight, "Accept Right Side") };
                        if marker(ui, x_rmark + 10.0, icon, hint, (i, 3)) {
                            ops.push((i, merge::Side::Right, true));
                        }
                        if marker(ui, x_rmark + 28.0, Icon::Ignore, "Ignore Right Side", (i, 4)) {
                            ops.push((i, merge::Side::Right, false));
                        }
                    }
                    // The Result: editable, one text field per run.
                    if rows > 0 {
                        let had_newline = seg.result.ends_with('\n') || (seg.result.is_empty() && i < last);
                        let mut body = seg.result.strip_suffix('\n').unwrap_or(&seg.result).to_owned();
                        let mut layouter = |ui: &egui::Ui, s: &str, _w: f32| {
                            let key = text_hash(s);
                            if jobs.len() > 512 {
                                jobs.clear();
                            }
                            let mut job = jobs.entry(key).or_insert_with(|| crate::langs::layout_any(&path, s, font.clone(), &Decor::default(), hl)).clone();
                            job.wrap.max_width = f32::INFINITY;
                            ui.fonts(|f| f.layout_job(job))
                        };
                        let mut child = pane_ui(ui, 1, x_result, rows.max(no.max(1)));
                        let edit_id = Id::new(("merge-result", *file, i));
                        let typed_smart = result_typing(ui.ctx(), edit_id, &mut body);
                        let edit = egui::TextEdit::multiline(&mut body)
                            .id(edit_id)
                            .font(font.clone())
                            .frame(false)
                            .margin(Margin::ZERO)
                            .desired_width(child.max_rect().width())
                            .desired_rows(1)
                            .lock_focus(true)
                            .layouter(&mut layouter);
                        let out = edit.show(&mut child);
                        let r = &out.response;
                        // Typing or moving the caret keeps it in view horizontally.
                        let typed = ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, .. } | egui::Event::Text(_))));
                        if let Some(range) = out.cursor_range.filter(|_| r.has_focus() && (r.changed() || typed)) {
                            let cx = out.galley.pos_from_cursor(&range.primary).min.x;
                            if cx < off[1] {
                                follow_caret = Some(cx);
                            } else if cx > off[1] + view_w - 2.0 * char_w {
                                follow_caret = Some(cx - view_w + 2.0 * char_w);
                            }
                        }
                        if r.changed() || typed_smart {
                            seg.result = if had_newline { body + "\n" } else { body };
                        }
                        if r.gained_focus() && open {
                            *current = Some(i);
                        }
                    }
                }
            });
            if let Some(x) = follow_caret {
                *hscroll = x.max(0.0);
            }
            if let Some(i) = magic {
                model.resolve(i);
            }
            for (i, side, apply) in ops {
                if apply {
                    model.apply(i, side);
                } else {
                    model.ignore(i, side);
                }
                *current = model.segments.iter().enumerate().skip(i).find(|(_, s)| !s.resolved()).map(|(k, _)| k).or(*current);
            }

            // Buttons.
            ui.add_space(10.0);
            egui::Frame::new().inner_margin(Margin::symmetric(12, 0)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    if ui.add(egui::Button::new("Accept Left").min_size(vec2(0.0, 30.0))).clicked() {
                        act = Act::Accept(merge::Side::Left);
                    }
                    if ui.add(egui::Button::new("Accept Right").min_size(vec2(0.0, 30.0))).clicked() {
                        act = Act::Accept(merge::Side::Right);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(primary("Apply Changes").min_size(vec2(0.0, 30.0))).clicked() {
                            act = Act::Apply;
                        }
                        if ui.add(egui::Button::new("Cancel").min_size(vec2(0.0, 30.0))).clicked() {
                            act = Act::Close;
                        }
                        if ui.add(egui::Button::new("Save and Close").min_size(vec2(0.0, 30.0))).clicked() {
                            act = Act::SaveClose;
                        }
                    });
                });
            });
        });
    if modal.should_close() && !blocked {
        act = Act::Close;
    }
    if blocked && act != Act::None {
        act = Act::None;
    }
    let v = d.view.as_mut().expect("merge view");
    match act {
        Act::None => {}
        Act::Close => {
            if v.model.touched() {
                v.confirm = Some(ViewConfirm::Cancel);
            } else {
                d.view = None;
            }
        }
        Act::SaveClose => {
            let v = d.view.take().expect("merge view");
            d.files[v.file].session = v.model.touched().then_some(v.model);
            d.simple = None;
        }
        Act::Apply => {
            if v.model.all_resolved() {
                let v = d.view.take().expect("merge view");
                d.files[v.file].resolution = Some(Resolution::Text(v.model.result()));
                d.simple = None;
                d.selected = d.files.iter().position(|f| f.resolution.is_none());
            } else {
                v.confirm = Some(ViewConfirm::Unprocessed);
            }
        }
        Act::Accept(side) => {
            let file = v.file;
            d.view = None;
            accept_side(d, file, side);
        }
    }
    // Questions on top of the window.
    if let Some(v) = d.view.as_mut() {
        if let Some(confirm) = &v.confirm {
            let (title, message, yes, no) = match confirm {
                ViewConfirm::Cancel => {
                    ("Cancel File Merge", "Are you sure you want to exit without applying changes?".to_owned(), "Cancel Merge", "Continue Merge")
                }
                ViewConfirm::Unprocessed => {
                    let (changes, conflicts) = v.model.counts();
                    let mut parts = Vec::new();
                    if conflicts > 0 {
                        parts.push(plural(conflicts, "unresolved conflict", "unresolved conflicts"));
                    }
                    if changes > 0 {
                        parts.push(plural(changes, "unprocessed change", "unprocessed changes"));
                    }
                    let verb = if conflicts + changes == 1 { "remains" } else { "remain" };
                    (
                        "Unprocessed Changes",
                        format!("{} still {verb}. The file will be saved exactly as shown in the Result pane.", parts.join(" and ")),
                        "Save Current Result",
                        "Back to Resolving",
                    )
                }
            };
            let (yes_clicked, no_clicked, closed) = small_dialog(ctx, "sleepgo-merge-confirm", title, &message, yes, no);
            if yes_clicked {
                let unprocessed = matches!(v.confirm, Some(ViewConfirm::Unprocessed));
                let v = d.view.take().expect("merge view");
                if unprocessed {
                    d.files[v.file].resolution = Some(Resolution::Text(v.model.result()));
                    d.simple = None;
                    d.selected = d.files.iter().position(|f| f.resolution.is_none());
                }
            } else if no_clicked || closed {
                v.confirm = None;
            }
        }
    }
    Outcome::Keep
}
