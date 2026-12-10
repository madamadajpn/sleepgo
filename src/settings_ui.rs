//! The Settings dialog (⌘,), laid out like GoLand's: a page list on the left
//! and the selected page on the right, including the Go pages (GOROOT,
//! GOPATH, Go Modules, Build Tags) and Version Control › Git.

use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;

use eframe::egui::{self, vec2, Color32, Modifiers, RichText};

use crate::gosetup::{self, DownloadMsg, Release, Sdk};
use crate::settings::Settings;
use crate::{theme, tools};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Page {
    Appearance,
    System,
    Editor,
    Git,
    GoRoot,
    GoPath,
    GoModules,
    BuildTags,
    GoImports,
    ActionsOnSave,
    Terminal,
    GoTools,
}

impl Page {
    /// (page, title, indent) in the order of the page list.
    const ALL: [(Page, &'static str, u8); 12] = [
        (Page::Appearance, "Appearance", 0),
        (Page::System, "System Settings", 1),
        (Page::Editor, "Editor", 0),
        (Page::Git, "Version Control › Git", 0),
        (Page::GoRoot, "Go › GOROOT", 0),
        (Page::GoPath, "GOPATH", 1),
        (Page::GoModules, "Go Modules", 1),
        (Page::BuildTags, "Build Tags", 1),
        (Page::GoImports, "Imports", 1),
        (Page::ActionsOnSave, "Tools › Actions on Save", 0),
        (Page::Terminal, "Terminal", 1),
        (Page::GoTools, "Go Tools", 1),
    ];
}

struct Download {
    releases_rx: Option<Receiver<Result<Vec<Release>, String>>>,
    releases: Vec<Release>,
    show_all: bool,
    selected: usize,
    location: String,
    /// Location typed by the user (kept when the version changes).
    location_edited: bool,
    progress: Option<Receiver<DownloadMsg>>,
    status: String,
    error: Option<String>,
}

pub struct SettingsDialog {
    pub draft: Settings,
    page: Page,
    sdks: Vec<Sdk>,
    /// Global git user.name / user.email, and the values when the dialog opened.
    git_user: (String, String),
    git_user_orig: (String, String),
    download: Option<Download>,
    message: Option<String>,
}

/// What the dialog asks the app to do.
pub enum Outcome {
    None,
    /// Apply these settings (OK or Apply); close the dialog when `close`.
    Apply {
        settings: Box<Settings>,
        close: bool,
    },
    Cancel,
}

fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
}

impl SettingsDialog {
    pub fn new(settings: &Settings, page: Option<Page>) -> Self {
        let git_user = crate::git::global_user();
        Self {
            draft: settings.clone(),
            page: page.unwrap_or(Page::Appearance),
            sdks: gosetup::detect_sdks(),
            git_user_orig: git_user.clone(),
            git_user,
            download: None,
            message: None,
        }
    }

    pub fn go_root_page() -> Page {
        Page::GoRoot
    }

    pub fn ui(&mut self, ctx: &egui::Context) -> Outcome {
        let mut outcome = Outcome::None;
        let escape = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, egui::Key::Escape));
        if escape && self.download.is_none() {
            return Outcome::Cancel;
        }
        if escape {
            self.download = None;
        }
        egui::Window::new("Settings").collapsible(false).resizable(false).fixed_size([860.0, 540.0]).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(
            ctx,
            |ui| {
                ui.horizontal_top(|ui| {
                    // Page list.
                    ui.vertical(|ui| {
                        ui.set_width(210.0);
                        for (page, title, indent) in Page::ALL {
                            ui.horizontal(|ui| {
                                ui.add_space(f32::from(indent) * 16.0);
                                if ui.selectable_label(self.page == page, title).clicked() {
                                    self.page = page;
                                }
                            });
                        }
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        ui.set_width(600.0);
                        ui.set_min_height(470.0);
                        egui::ScrollArea::vertical().max_height(470.0).show(ui, |ui| self.page_ui(ui));
                    });
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if let Some(m) = &self.message {
                        ui.label(RichText::new(m).small().color(theme::p().text_muted));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                        let ok = ui.add(egui::Button::new(RichText::new("OK").color(Color32::WHITE)).fill(theme::p().accent)).clicked();
                        let apply = ui.button("Apply").clicked();
                        if ui.button("Cancel").clicked() {
                            outcome = Outcome::Cancel;
                        }
                        if ok || apply {
                            self.save_git_user();
                            outcome = Outcome::Apply { settings: Box::new(self.draft.clone()), close: ok };
                        }
                    });
                });
            },
        );
        self.download_ui(ctx);
        outcome
    }

    fn save_git_user(&mut self) {
        if self.git_user == self.git_user_orig {
            return;
        }
        let (name, email) = (self.git_user.0.trim().to_owned(), self.git_user.1.trim().to_owned());
        self.message = Some(match crate::git::set_user(&home(), true, &name, &email) {
            Ok(()) => format!("Git author set to {name} <{email}>"),
            Err(e) => format!("Cannot set Git author: {}", e.trim()),
        });
        self.git_user_orig = self.git_user.clone();
    }

    fn page_ui(&mut self, ui: &mut egui::Ui) {
        let d = &mut self.draft;
        let title = |ui: &mut egui::Ui, t: &str| {
            ui.label(RichText::new(t).size(16.0).family(theme::semibold()).color(theme::p().text));
            ui.add_space(6.0);
        };
        let hint = |ui: &mut egui::Ui, t: &str| {
            ui.label(RichText::new(t).small().color(theme::p().text_muted));
        };
        match self.page {
            Page::Appearance => {
                title(ui, "Appearance");
                ui.horizontal(|ui| {
                    ui.label("Theme:");
                    ui.radio_value(&mut d.light_theme, false, "Islands Dark");
                    ui.radio_value(&mut d.light_theme, true, "Islands Light");
                });
                ui.add(egui::Slider::new(&mut d.ui_font_size, 11.0..=18.0).text("UI font size"));
                ui.checkbox(&mut d.show_file_size, "Project view: Show File Size");
                ui.checkbox(&mut d.show_created_time, "Project view: Show Creation Time");
                ui.checkbox(&mut d.show_modified_time, "Project view: Show Modification Time");
                hint(ui, "Shown next to file and folder names in the Project tool window.");
            }
            Page::Editor => {
                title(ui, "Editor");
                let goland_font = crate::fonts::goland_editor_font().filter(|f| crate::fonts::find_font(f).is_some());
                ui.horizontal(|ui| {
                    ui.label("Font:");
                    let current = if d.editor_font.is_empty() { "JetBrains Mono".to_owned() } else { d.editor_font.clone() };
                    egui::ComboBox::from_id_salt("editor-font").selected_text(current).show_ui(ui, |ui| {
                        ui.selectable_value(&mut d.editor_font, String::new(), "JetBrains Mono");
                        if let Some(f) = &goland_font {
                            ui.selectable_value(&mut d.editor_font, f.clone(), format!("{f} (GoLand)"));
                        }
                    });
                });
                ui.add(egui::Slider::new(&mut d.editor_font_size, 10.0..=24.0).text("Font size"));
                ui.checkbox(&mut d.show_inlay_hints, "Show inlay hints");
                ui.checkbox(&mut d.show_indent_guides, "Show indent guides");
                ui.checkbox(&mut d.show_code_usages, "Code Vision: Usages and implementations");
                ui.checkbox(&mut d.show_code_authors, "Code Vision: Code author");
                hint(ui, "Who changed each function and type (from git blame), after its first line.");
                ui.add_space(8.0);
                ui.label(RichText::new("Editor Tabs").strong());
                ui.checkbox(&mut d.mark_modified_tabs, "Mark modified (*)");
                hint(ui, "Files are saved automatically (System Settings › Autosave), so GoLand doesn't mark edited tabs by default.");
            }
            Page::Git => {
                title(ui, "Version Control › Git");
                ui.label("Default author for commits (git config --global):");
                egui::Grid::new("git-global").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                    ui.label("Name:");
                    ui.add(egui::TextEdit::singleline(&mut self.git_user.0).desired_width(320.0));
                    ui.end_row();
                    ui.label("Email:");
                    ui.add(egui::TextEdit::singleline(&mut self.git_user.1).desired_width(320.0));
                    ui.end_row();
                });
                hint(ui, "A project can use its own author: click the 👤 name in the status bar.");
                ui.label(RichText::new(format!("git: {}", tools::resolve("git").display())).monospace().small().color(theme::p().text_muted));
            }
            Page::GoRoot => self.goroot_ui(ui),
            Page::GoPath => {
                title(ui, "GOPATH");
                ui.checkbox(&mut d.use_system_gopath, "Use GOPATH that's defined in system environment");
                ui.add_enabled_ui(!d.use_system_gopath, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Global GOPATH:");
                        ui.add(egui::TextEdit::singleline(&mut d.gopath).hint_text(home().join("go").display().to_string()).desired_width(360.0));
                        if ui.button("…").clicked() {
                            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                d.gopath = dir.display().to_string();
                            }
                        }
                    });
                });
                let mut cmd = std::process::Command::new(tools::resolve("go"));
                cmd.args(["env", "GOPATH"]);
                let (_, current, _) = tools::run_capture(&mut cmd);
                hint(ui, &format!("Current GOPATH: {}", current.trim()));
            }
            Page::GoModules => {
                title(ui, "Go Modules");
                ui.checkbox(&mut d.go_modules, "Enable Go modules integration");
                ui.add_space(4.0);
                ui.label("Environment:");
                ui.add(
                    egui::TextEdit::multiline(&mut d.go_env)
                        .desired_rows(5)
                        .desired_width(560.0)
                        .font(egui::TextStyle::Monospace)
                        .hint_text("GOPROXY=https://proxy.golang.org,direct\nGOPRIVATE=gitrepo.example.com/*\nGOFLAGS=-v"),
                );
                hint(ui, "GOPROXY, GOPRIVATE, and other environment variables, one KEY=VALUE per line. Used by every go command SleepGo runs.");
                ui.horizontal_wrapped(|ui| {
                    for (key, example) in
                        [("GOPROXY", "https://proxy.golang.org,direct"), ("GOPRIVATE", ""), ("GONOSUMDB", ""), ("GOFLAGS", ""), ("GOTOOLCHAIN", "local")]
                    {
                        if ui.small_button(format!("+ {key}")).clicked() && !d.go_env.contains(&format!("{key}=")) {
                            if !d.go_env.is_empty() && !d.go_env.ends_with('\n') {
                                d.go_env.push('\n');
                            }
                            d.go_env.push_str(&format!("{key}={example}\n"));
                        }
                    }
                });
                ui.add_space(6.0);
                ui.checkbox(&mut d.vendoring, "Enable vendoring support automatically");
                ui.checkbox(&mut d.download_deps, "Download Go module dependencies when a project opens");
            }
            Page::BuildTags => {
                title(ui, "Build Tags");
                hint(ui, "Editor constraints: which files gopls analyzes. They don't change go build/run.");
                egui::Grid::new("build-tags").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                    let combo = |ui: &mut egui::Ui, id: &str, value: &mut String, options: &[&str]| {
                        let shown = if value.is_empty() { "default".to_owned() } else { value.clone() };
                        egui::ComboBox::from_id_salt(id).selected_text(shown).width(200.0).show_ui(ui, |ui| {
                            ui.selectable_value(value, String::new(), "default");
                            for o in options {
                                ui.selectable_value(value, (*o).to_owned(), *o);
                            }
                        });
                    };
                    ui.label("OS:");
                    combo(ui, "tags-os", &mut d.build_os, &gosetup::OSES);
                    ui.end_row();
                    ui.label("Arch:");
                    combo(ui, "tags-arch", &mut d.build_arch, &gosetup::ARCHES);
                    ui.end_row();
                    ui.label("Cgo support:");
                    egui::ComboBox::from_id_salt("tags-cgo").selected_text(d.cgo.clone()).width(200.0).show_ui(ui, |ui| {
                        for o in ["default", "yes", "no"] {
                            ui.selectable_value(&mut d.cgo, o.to_owned(), o);
                        }
                    });
                    ui.end_row();
                    ui.label("Custom tags:");
                    ui.add(egui::TextEdit::singleline(&mut d.build_tags).hint_text("integration e2e").desired_width(360.0));
                    ui.end_row();
                    ui.label("Experiments:");
                    ui.add(egui::TextEdit::singleline(&mut d.go_experiments).hint_text("rangefunc,loopvar").desired_width(360.0));
                    ui.end_row();
                });
            }
            Page::GoImports => {
                title(ui, "Go › Imports");
                ui.label(RichText::new("Auto Imports and Completion").strong());
                ui.checkbox(&mut d.add_imports_on_the_fly, "Add unambiguous imports on the fly");
                hint(
                    ui,
                    "While editing code, automatically add imports when there is only one importable package with matching name. Otherwise ⌥↩ offers Import ….",
                );
                ui.checkbox(&mut d.complete_unimported, "Suggest variants that require additional imports as you type");
                hint(ui, "Completion also lists packages that aren't imported yet and adds the import when you pick one.");
            }
            Page::ActionsOnSave => {
                title(ui, "Tools › Actions on Save");
                ui.checkbox(&mut d.optimize_imports_on_save, "Optimize imports");
                ui.checkbox(&mut d.format_on_save, "Reformat code");
            }
            Page::System => {
                title(ui, "Appearance & Behavior › System Settings");
                ui.label(RichText::new("Project").strong());
                ui.checkbox(&mut d.reopen_projects, "Reopen projects on startup");
                ui.horizontal(|ui| {
                    ui.label("Default project directory:");
                    ui.add(egui::TextEdit::singleline(&mut d.default_project_dir).desired_width(320.0));
                    if ui.button("Browse…").clicked() {
                        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                            d.default_project_dir = dir.display().to_string();
                        }
                    }
                });
                hint(ui, "New projects are created here, Open… starts here, and the project widget lists the projects in this folder.");
                ui.add_space(8.0);
                ui.label(RichText::new("Autosave").strong());
                ui.horizontal(|ui| {
                    ui.checkbox(&mut d.autosave_idle, "Save files if the IDE is idle for");
                    ui.add_enabled(d.autosave_idle, egui::DragValue::new(&mut d.autosave_idle_secs).range(1..=3600));
                    ui.label("seconds");
                });
                ui.checkbox(&mut d.save_on_deactivation, "Save files when switching to a different application or a built-in terminal");
                ui.add_space(8.0);
                ui.label(RichText::new("Sync external changes:").strong());
                ui.checkbox(&mut d.sync_on_activation, "When switching to the IDE window or opening an editor tab");
                hint(
                    ui,
                    "Open files changed on disk (terminal, git, AI agents) are reloaded while SleepGo is open; edited ones ask first (File Cache Conflict).",
                );
            }
            Page::Terminal => {
                title(ui, "Tools › Terminal");
                ui.checkbox(&mut d.terminal_mouse_reporting, "Mouse reporting");
                hint(ui, "The wheel scrolls full-screen programs (less, vim, git log); mouse clicks go to programs that ask for them.");
                ui.checkbox(&mut d.terminal_copy_on_selection, "Copy to clipboard on selection");
                ui.checkbox(&mut d.terminal_highlight_hyperlinks, "Highlight hyperlinks");
                hint(ui, "Click a link to open it in the default browser; right-click for Copy Link Address.");
                ui.checkbox(&mut d.terminal_option_as_meta, "Use Option as Meta key");
                hint(ui, "⌥B / ⌥F / ⌥⌫ move and delete by word in the shell. Imported from GoLand's terminal settings.");
            }
            Page::GoTools => {
                title(ui, "Go Tools");
                for tool in ["go", "gopls", "dlv", "staticcheck", "git", "claude"] {
                    let path = tools::resolve(tool);
                    let found = path.is_absolute();
                    let text = if found { path.display().to_string() } else { "not found".to_owned() };
                    ui.label(RichText::new(format!("{tool}: {text}")).monospace().color(if found { theme::p().text_muted } else { theme::p().red }));
                }
                hint(ui, "Install or update them from the Welcome screen › Go Tools.");
            }
        }
    }

    fn goroot_ui(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("GOROOT").size(16.0).family(theme::semibold()).color(theme::p().text));
        ui.add_space(6.0);
        let d = &mut self.draft;
        let label = |path: &str, sdks: &[Sdk]| {
            if path.is_empty() {
                return "Automatic (go on PATH)".to_owned();
            }
            match sdks.iter().find(|s| s.path == Path::new(path)) {
                Some(s) => format!("{}  {}", s.version.replacen("go", "Go ", 1), s.path.display()),
                None => match gosetup::sdk_version(Path::new(path)) {
                    Some(v) => format!("{}  {path}", v.replacen("go", "Go ", 1)),
                    None => format!("{path} (invalid)"),
                },
            }
        };
        ui.horizontal(|ui| {
            ui.label("SDK:");
            egui::ComboBox::from_id_salt("goroot").selected_text(label(&d.goroot, &self.sdks)).width(420.0).show_ui(ui, |ui| {
                ui.selectable_value(&mut d.goroot, String::new(), "Automatic (go on PATH)");
                for s in &self.sdks {
                    let p = s.path.display().to_string();
                    ui.selectable_value(&mut d.goroot, p.clone(), label(&p, &self.sdks));
                }
            });
        });
        ui.horizontal(|ui| {
            if ui.button("Add Local…").clicked() {
                if let Some(dir) = rfd::FileDialog::new().set_title("Select GOROOT").pick_folder() {
                    match gosetup::sdk_version(&dir) {
                        Some(version) => {
                            d.goroot = dir.display().to_string();
                            if !self.sdks.iter().any(|s| s.path == dir) {
                                self.sdks.push(Sdk { path: dir, version });
                            }
                            self.message = None;
                        }
                        None => self.message = Some(format!("{} is not a valid Go SDK (no bin/go or VERSION)", dir.display())),
                    }
                }
            }
            if ui.button("Download…").clicked() {
                self.download = Some(Download {
                    releases_rx: Some(gosetup::load_releases(false)),
                    releases: Vec::new(),
                    show_all: false,
                    selected: 0,
                    location: String::new(),
                    location_edited: false,
                    progress: None,
                    status: String::new(),
                    error: None,
                });
            }
            if ui.button("Rescan").clicked() {
                self.sdks = gosetup::detect_sdks();
            }
        });
        ui.add_space(8.0);
        if self.sdks.is_empty() {
            ui.colored_label(theme::p().yellow, "No Go SDK found. Use Download… to install one.");
        } else {
            ui.label(RichText::new("Detected SDKs:").small().color(theme::p().text_muted));
            for s in &self.sdks {
                ui.label(RichText::new(format!("  {}   {}", s.version, s.path.display())).monospace().small().color(theme::p().text_muted));
            }
        }
        ui.add_space(6.0);
        ui.label(
            RichText::new("The SDK's bin goes first in PATH for every go command, gopls and the terminal SleepGo starts.").small().color(theme::p().text_muted),
        );
    }

    fn download_ui(&mut self, ctx: &egui::Context) {
        let Some(dl) = &mut self.download else {
            return;
        };
        if let Some(result) = dl.releases_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            dl.releases_rx = None;
            match result {
                Ok(r) => {
                    dl.releases = r;
                    dl.selected = 0;
                    dl.error = None;
                }
                Err(e) => dl.error = Some(e),
            }
        }
        let mut finished = None;
        if let Some(rx) = &dl.progress {
            while let Ok(msg) = rx.try_recv() {
                match msg {
                    DownloadMsg::Status(s) => dl.status = s,
                    DownloadMsg::Done(r) => finished = Some(r),
                }
            }
        }
        if let Some(result) = finished {
            dl.progress = None;
            match result {
                Ok(path) => {
                    let version = gosetup::sdk_version(&path).unwrap_or_default();
                    self.message = Some(format!("{} installed", version.replacen("go", "Go ", 1)));
                    self.draft.goroot = path.display().to_string();
                    self.sdks = gosetup::detect_sdks();
                    if !self.sdks.iter().any(|s| s.path == path) {
                        self.sdks.insert(0, Sdk { path, version });
                    }
                    self.download = None;
                    return;
                }
                Err(e) => dl.error = Some(e),
            }
        }
        if !dl.location_edited {
            if let Some(r) = dl.releases.get(dl.selected) {
                dl.location = gosetup::default_location(&r.version).display().to_string();
            }
        }
        let busy = dl.progress.is_some();
        let mut start = false;
        let mut close = false;
        egui::Window::new("Download Go SDK")
            .collapsible(false)
            .resizable(false)
            .fixed_size([520.0, 0.0])
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Grid::new("download-sdk").num_columns(2).spacing([12.0, 10.0]).show(ui, |ui| {
                    ui.label("Version:");
                    ui.horizontal(|ui| {
                        let shown = dl.releases.get(dl.selected).map_or_else(
                            || if dl.releases_rx.is_some() { "Loading…".to_owned() } else { "—".to_owned() },
                            |r| format!("{}{}", r.version.replacen("go", "Go ", 1), if r.stable { "" } else { " (unstable)" }),
                        );
                        ui.add_enabled_ui(!busy, |ui| {
                            egui::ComboBox::from_id_salt("sdk-version").selected_text(shown).width(220.0).show_ui(ui, |ui| {
                                for (i, r) in dl.releases.iter().enumerate() {
                                    ui.selectable_value(&mut dl.selected, i, r.version.replacen("go", "Go ", 1));
                                }
                            });
                        });
                        let changed = ui
                            .add_enabled(!busy, egui::Checkbox::new(&mut dl.show_all, "Show all"))
                            .on_hover_text("Include archived and unstable releases in the version list.")
                            .changed();
                        if changed {
                            dl.releases.clear();
                            dl.releases_rx = Some(gosetup::load_releases(dl.show_all));
                        }
                    });
                    ui.end_row();
                    ui.label("Location:");
                    ui.horizontal(|ui| {
                        if ui.add_enabled(!busy, egui::TextEdit::singleline(&mut dl.location).desired_width(340.0)).changed() {
                            dl.location_edited = true;
                        }
                        if ui.add_enabled(!busy, egui::Button::new("…")).clicked() {
                            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                let version = dl.releases.get(dl.selected).map(|r| r.version.clone()).unwrap_or_default();
                                dl.location = dir.join(version).display().to_string();
                                dl.location_edited = true;
                            }
                        }
                    });
                    ui.end_row();
                });
                if busy {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(&dl.status);
                    });
                }
                if let Some(e) = &dl.error {
                    ui.colored_label(theme::p().red, e);
                }
                ui.add_space(4.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    let ok = !busy && dl.releases.get(dl.selected).is_some() && !dl.location.trim().is_empty();
                    start = ui
                        .add_enabled(ok, egui::Button::new(RichText::new("Download").color(Color32::WHITE)).fill(theme::p().accent).min_size(vec2(90.0, 0.0)))
                        .clicked();
                    close = ui.add_enabled(!busy, egui::Button::new("Cancel")).clicked();
                });
            });
        if start {
            if let Some(r) = dl.releases.get(dl.selected).cloned() {
                dl.error = None;
                dl.progress = Some(gosetup::download(r, PathBuf::from(dl.location.trim()), ctx.clone()));
            }
        }
        if close {
            self.download = None;
        }
    }
}
