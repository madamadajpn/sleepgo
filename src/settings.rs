//! User settings (⌘,), stored as JSON next to the recent-projects list.

use std::path::PathBuf;

use serde_json::{json, Value};

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub light_theme: bool,
    pub ui_font_size: f32,
    /// Installed editor font family; empty = bundled JetBrains Mono.
    pub editor_font: String,
    pub editor_font_size: f32,
    pub show_inlay_hints: bool,
    pub show_indent_guides: bool,
    /// Actions on Save.
    pub format_on_save: bool,
    pub optimize_imports_on_save: bool,
    /// Go › Imports: "Add unambiguous imports on the fly".
    pub add_imports_on_the_fly: bool,
    /// Go › Imports: "Suggest variants that require additional imports as you type" (gopls `completeUnimported`).
    pub complete_unimported: bool,
    /// The "Launch SleepGo from Terminal" card on the Welcome tab.
    pub show_cli_banner: bool,
    /// Project view: sizes next to files and folders ("Show File Size").
    pub show_file_size: bool,
    /// Project view: when files and folders were created / last modified.
    pub show_created_time: bool,
    pub show_modified_time: bool,
    /// Code Vision: who changed each declaration (git blame).
    pub show_code_authors: bool,
    /// Code Vision: usage and implementation counts.
    pub show_code_usages: bool,
    /// Go › GOROOT; empty = the go found on PATH.
    pub goroot: String,
    /// Go › GOPATH.
    pub use_system_gopath: bool,
    pub gopath: String,
    /// Go › Go Modules.
    pub go_modules: bool,
    /// `KEY=VALUE` lines: GOPROXY, GOPRIVATE, GOFLAGS, …
    pub go_env: String,
    pub vendoring: bool,
    pub download_deps: bool,
    /// Go › Build Tags (editor constraints for gopls); empty = default.
    pub build_os: String,
    pub build_arch: String,
    /// "default", "yes" or "no".
    pub cgo: String,
    pub build_tags: String,
    pub go_experiments: String,
    /// Annotate with Git Blame: shown aspects, name style and colors.
    pub annotate_author: bool,
    pub annotate_date: bool,
    pub annotate_revision: bool,
    pub annotate_names: String,
    pub annotate_colors: String,
    /// Annotate column width (0 = fit the text).
    pub annotate_width: u32,
    /// Tools › Terminal (GoLand's TerminalOptionsProvider).
    pub terminal_option_as_meta: bool,
    pub terminal_copy_on_selection: bool,
    pub terminal_mouse_reporting: bool,
    /// Underline URLs in the terminal (GoLand's "Highlight hyperlinks"); off shows them on hover.
    pub terminal_highlight_hyperlinks: bool,
    /// Appearance & Behavior › System Settings (GoLand's defaults).
    pub reopen_projects: bool,
    /// "Default project directory:" — New Project and Open… start here; the project widget lists its projects.
    pub default_project_dir: String,
    pub autosave_idle: bool,
    pub autosave_idle_secs: u32,
    pub save_on_deactivation: bool,
    pub sync_on_activation: bool,
    /// Editor Tabs › "Mark modified (*)" (off by default in GoLand).
    pub mark_modified_tabs: bool,
}

impl Settings {
    pub fn annotate_style(&self) -> crate::git::AnnotateStyle {
        crate::git::AnnotateStyle {
            author: self.annotate_author,
            date: self.annotate_date,
            revision: self.annotate_revision,
            names: self.annotate_names.clone(),
            colors: self.annotate_colors.clone(),
            width: self.annotate_width,
        }
    }

    /// Applies an Annotate menu choice: "author", "date", "revision", "names:first", "colors:author", …
    pub fn set_annotate_option(&mut self, key: &str) {
        match key.split_once(':') {
            Some(("names", v)) => self.annotate_names = v.to_owned(),
            Some(("colors", v)) => self.annotate_colors = v.to_owned(),
            Some(("width", v)) => self.annotate_width = v.parse::<u32>().unwrap_or(0).min(1000),
            _ => match key {
                "author" => self.annotate_author ^= true,
                "date" => self.annotate_date ^= true,
                "revision" => self.annotate_revision ^= true,
                _ => {}
            },
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            light_theme: false,
            ui_font_size: 13.0,
            // Same editor font as GoLand, when it is installed.
            editor_font: crate::fonts::goland_editor_font().filter(|f| crate::fonts::find_font(f).is_some()).unwrap_or_default(),
            editor_font_size: 13.0,
            show_inlay_hints: true,
            show_indent_guides: true,
            format_on_save: false,
            optimize_imports_on_save: false,
            add_imports_on_the_fly: true,
            complete_unimported: true,
            show_cli_banner: true,
            show_file_size: true,
            show_created_time: true,
            show_modified_time: false,
            show_code_authors: true,
            show_code_usages: true,
            goroot: String::new(),
            use_system_gopath: true,
            gopath: String::new(),
            go_modules: true,
            go_env: String::new(),
            vendoring: true,
            download_deps: true,
            build_os: String::new(),
            build_arch: String::new(),
            cgo: "default".to_owned(),
            build_tags: String::new(),
            go_experiments: String::new(),
            annotate_author: true,
            annotate_date: true,
            annotate_revision: false,
            annotate_names: "full".to_owned(),
            annotate_colors: "order".to_owned(),
            annotate_width: 0,
            terminal_option_as_meta: goland_option_as_meta(),
            terminal_copy_on_selection: false,
            terminal_mouse_reporting: true,
            terminal_highlight_hyperlinks: true,
            reopen_projects: true,
            default_project_dir: String::new(),
            autosave_idle: true,
            autosave_idle_secs: 1,
            save_on_deactivation: true,
            sync_on_activation: true,
            mark_modified_tabs: false,
        }
    }
}

fn path() -> Option<PathBuf> {
    crate::recent::config_dir().map(|d| d.join("settings.json"))
}

impl Settings {
    pub fn load() -> Self {
        path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .map(|v| Self::from_json(&v))
            .unwrap_or_default()
    }

    pub fn save(&self) {
        if let Some(p) = path() {
            if let Some(dir) = p.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(p, serde_json::to_string_pretty(&self.to_json()).unwrap_or_default());
        }
    }

    fn from_json(v: &Value) -> Self {
        let d = Self::default();
        let f = |k: &str, def: f32| v[k].as_f64().map_or(def, |x| (x as f32).clamp(9.0, 28.0));
        let b = |k: &str, def: bool| v[k].as_bool().unwrap_or(def);
        let t = |k: &str, def: &str| v[k].as_str().unwrap_or(def).to_owned();
        Self {
            light_theme: v["theme"] == "light",
            editor_font: v["editorFont"].as_str().map_or(d.editor_font.clone(), str::to_owned),
            ui_font_size: f("uiFontSize", d.ui_font_size),
            editor_font_size: f("editorFontSize", d.editor_font_size),
            show_inlay_hints: b("showInlayHints", d.show_inlay_hints),
            show_indent_guides: b("showIndentGuides", d.show_indent_guides),
            format_on_save: b("formatOnSave", d.format_on_save),
            optimize_imports_on_save: b("optimizeImportsOnSave", d.optimize_imports_on_save),
            add_imports_on_the_fly: b("addImportsOnTheFly", d.add_imports_on_the_fly),
            complete_unimported: b("completeUnimported", d.complete_unimported),
            show_cli_banner: b("showCliBanner", d.show_cli_banner),
            show_file_size: b("showFileSize", d.show_file_size),
            show_created_time: b("showCreatedTime", d.show_created_time),
            show_modified_time: b("showModifiedTime", d.show_modified_time),
            show_code_authors: b("showCodeAuthors", d.show_code_authors),
            show_code_usages: b("showCodeUsages", d.show_code_usages),
            goroot: t("goroot", &d.goroot),
            use_system_gopath: b("useSystemGopath", d.use_system_gopath),
            gopath: t("gopath", &d.gopath),
            go_modules: b("goModules", d.go_modules),
            go_env: t("goEnv", &d.go_env),
            vendoring: b("vendoring", d.vendoring),
            download_deps: b("downloadDeps", d.download_deps),
            build_os: t("buildOs", &d.build_os),
            build_arch: t("buildArch", &d.build_arch),
            cgo: t("cgo", &d.cgo),
            build_tags: t("buildTags", &d.build_tags),
            go_experiments: t("goExperiments", &d.go_experiments),
            annotate_author: b("annotateAuthor", d.annotate_author),
            annotate_date: b("annotateDate", d.annotate_date),
            annotate_revision: b("annotateRevision", d.annotate_revision),
            annotate_names: t("annotateNames", &d.annotate_names),
            annotate_colors: t("annotateColors", &d.annotate_colors),
            annotate_width: v["annotateWidth"].as_u64().map_or(d.annotate_width, |w| w.min(1000) as u32),
            terminal_option_as_meta: b("terminalOptionAsMeta", d.terminal_option_as_meta),
            terminal_copy_on_selection: b("terminalCopyOnSelection", d.terminal_copy_on_selection),
            terminal_mouse_reporting: b("terminalMouseReporting", d.terminal_mouse_reporting),
            terminal_highlight_hyperlinks: b("terminalHighlightHyperlinks", d.terminal_highlight_hyperlinks),
            reopen_projects: b("reopenProjects", d.reopen_projects),
            default_project_dir: t("defaultProjectDirectory", &d.default_project_dir),
            autosave_idle: b("autosaveIdle", d.autosave_idle),
            autosave_idle_secs: v["autosaveIdleSeconds"].as_u64().map_or(d.autosave_idle_secs, |s| s.clamp(1, 3600) as u32),
            save_on_deactivation: b("saveOnDeactivation", d.save_on_deactivation),
            sync_on_activation: b("syncOnActivation", d.sync_on_activation),
            mark_modified_tabs: b("markModifiedTabs", d.mark_modified_tabs),
        }
    }

    fn to_json(&self) -> Value {
        let mut v = self.to_json_base();
        v["defaultProjectDirectory"] = json!(self.default_project_dir);
        v
    }

    fn to_json_base(&self) -> Value {
        json!({
            "theme": if self.light_theme { "light" } else { "dark" },
            "editorFont": self.editor_font,
            "uiFontSize": self.ui_font_size,
            "editorFontSize": self.editor_font_size,
            "showInlayHints": self.show_inlay_hints,
            "showIndentGuides": self.show_indent_guides,
            "formatOnSave": self.format_on_save,
            "optimizeImportsOnSave": self.optimize_imports_on_save,
            "addImportsOnTheFly": self.add_imports_on_the_fly,
            "completeUnimported": self.complete_unimported,
            "showCliBanner": self.show_cli_banner,
            "showFileSize": self.show_file_size,
            "showCreatedTime": self.show_created_time,
            "showModifiedTime": self.show_modified_time,
            "showCodeAuthors": self.show_code_authors,
            "showCodeUsages": self.show_code_usages,
            "goroot": self.goroot,
            "useSystemGopath": self.use_system_gopath,
            "gopath": self.gopath,
            "goModules": self.go_modules,
            "goEnv": self.go_env,
            "vendoring": self.vendoring,
            "downloadDeps": self.download_deps,
            "buildOs": self.build_os,
            "buildArch": self.build_arch,
            "cgo": self.cgo,
            "buildTags": self.build_tags,
            "goExperiments": self.go_experiments,
            "annotateAuthor": self.annotate_author,
            "annotateDate": self.annotate_date,
            "annotateRevision": self.annotate_revision,
            "annotateNames": self.annotate_names,
            "annotateColors": self.annotate_colors,
            "annotateWidth": self.annotate_width,
            "terminalOptionAsMeta": self.terminal_option_as_meta,
            "terminalCopyOnSelection": self.terminal_copy_on_selection,
            "terminalMouseReporting": self.terminal_mouse_reporting,
            "terminalHighlightHyperlinks": self.terminal_highlight_hyperlinks,
            "reopenProjects": self.reopen_projects,
            "autosaveIdle": self.autosave_idle,
            "autosaveIdleSeconds": self.autosave_idle_secs,
            "saveOnDeactivation": self.save_on_deactivation,
            "syncOnActivation": self.sync_on_activation,
            "markModifiedTabs": self.mark_modified_tabs,
        })
    }
}

/// "Use Option as Meta key" from the newest GoLand's terminal settings (off when absent, as in GoLand).
fn goland_option_as_meta() -> bool {
    let Some(home) = std::env::var_os("HOME") else { return false };
    let dir = PathBuf::from(home).join("Library/Application Support/JetBrains");
    let mut configs: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("GoLand")))
        .collect();
    configs.sort();
    configs
        .last()
        .and_then(|c| std::fs::read_to_string(c.join("options/terminal.xml")).ok())
        .is_some_and(|xml| xml.contains(r#"name="useOptionAsMetaKey" value="true""#))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_round_trip_with_defaults() {
        let s = Settings { light_theme: true, editor_font_size: 15.0, format_on_save: true, ..Settings::default() };
        assert_eq!(Settings::from_json(&s.to_json()), s);
        assert_eq!(Settings::from_json(&json!({ "editorFontSize": 99 })).editor_font_size, 28.0);
        assert_eq!(Settings::from_json(&Value::Null), Settings::default());
    }
}
