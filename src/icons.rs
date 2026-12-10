//! Icons: the IntelliJ Platform's "expui" SVG icons (Apache 2.0, bundled in
//! assets/icons) rendered with resvg, and SleepGo's own vector drawings for
//! icons without a counterpart (Go files, branches, databases).

use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, TAU};
use std::sync::{Mutex, OnceLock};

use eframe::egui::{self, pos2, vec2, Color32, ColorImage, Painter, Pos2, Rect, Shape, Stroke, TextureHandle, TextureOptions};
use resvg::{tiny_skia, usvg};

use crate::{icon_assets, theme};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Icon {
    Folder,
    /// A bundled IntelliJ Platform file type icon (`fileTypes_*`).
    FileType(&'static str),
    GoFile,
    TestFile,
    ModFile,
    File,
    Project,
    Bookmarks,
    Structure,
    Commit,
    Terminal,
    Problems,
    Run,
    Debug,
    Stop,
    Rerun,
    Branch,
    Search,
    Settings,
    Menu,
    Todo,
    Docker,
    Database,
    Profiler,
    Find,
    Git,
    ChevronDown,
    ChevronRight,
    Close,
    Check,
    Cross,
    Skip,
    ToolRun,
    ToolDebug,
    Warning,
    Function,
    Method,
    Field,
    Interface,
    Struct,
    Constant,
    Variable,
    Package,
    Refresh,
    Hide,
    CollapseAll,
    Locate,
    Resume,
    StepOver,
    StepInto,
    StepOut,
    RerunFailed,
    Kubernetes,
    HttpClient,
    AiChat,
    Filter,
    Pin,
    NewLine,
    SearchHistory,
    PreserveCase,
    Open,
    Add,
    TileDocker,
    TileKubernetes,
    TileHttp,
    TileDatabase,
    TilePlugin,
    // Merge (Conflicts dialog, Merge Revisions window, toolbar widget).
    ApplyNonConflicts,
    ApplyNonConflictsLeft,
    ApplyNonConflictsRight,
    AcceptLeft,
    AcceptRight,
    AppendLeft,
    AppendRight,
    Ignore,
    MagicResolve,
    MagicResolveToolbar,
    Abort,
    Undo,
    Locked,
    Up,
    Down,
}

/// The bundled SVG for `icon`, preferring the 20×20 variant for large icons.
fn asset(icon: Icon, large: bool) -> Option<&'static str> {
    let (small, big) = match icon {
        Icon::Folder => ("nodes_folder", None),
        Icon::FileType(name) => (name, None),
        // SleepGo's own sleeping-gopher Go icons.
        Icon::GoFile => ("sleepgo_go", None),
        Icon::TestFile => ("sleepgo_go_test", None),
        Icon::ModFile => ("sleepgo_go_mod", None),
        Icon::File => ("fileTypes_text", None),
        Icon::Project => ("toolwindows_project", Some("toolwindows_project@20x20")),
        Icon::Bookmarks => ("toolwindows_bookmarks", Some("toolwindows_bookmarks@20x20")),
        Icon::Structure => ("toolwindows_structure", Some("toolwindows_structure@20x20")),
        Icon::Commit => ("toolwindows_commit", Some("toolwindows_commit@20x20")),
        Icon::Terminal => ("toolwindows_terminal", Some("toolwindows_terminal@20x20")),
        Icon::Problems => ("toolwindows_problems", Some("toolwindows_problems@20x20")),
        Icon::ToolRun => ("toolwindows_run", Some("toolwindows_run@20x20")),
        Icon::ToolDebug => ("toolwindows_debug", Some("toolwindows_debug@20x20")),
        Icon::Git => ("toolwindows_vcs", Some("toolwindows_vcs@20x20")),
        Icon::Find => ("toolwindows_find", Some("toolwindows_find@20x20")),
        Icon::Todo => ("toolwindows_todo", Some("toolwindows_todo@20x20")),
        Icon::Docker => ("toolwindows_services", Some("toolwindows_services@20x20")),
        Icon::Profiler => ("toolwindows_profiler", Some("toolwindows_profiler@20x20")),
        Icon::Run => ("run_run", None),
        Icon::Debug => ("run_debug", None),
        Icon::Stop => ("run_stop", None),
        Icon::Rerun => ("run_rerun", None),
        Icon::RerunFailed => ("run_restartFailedTests", None),
        Icon::Resume => ("run_resume", None),
        Icon::StepOver => ("run_stepOver", None),
        Icon::StepInto => ("run_stepInto", None),
        Icon::StepOut => ("run_stepOut", None),
        Icon::Check => ("run_testPassed", None),
        Icon::Cross => ("run_testFailed", None),
        Icon::Skip => ("run_testIgnored", None),
        Icon::Search => ("general_search", None),
        Icon::Settings => ("general_settings", None),
        Icon::Menu => ("general_windowsMenu@20x20", None),
        Icon::ChevronDown => ("general_chevronDown", None),
        Icon::ChevronRight => ("general_chevronRight", None),
        Icon::Close => ("general_closeSmall", None),
        Icon::Refresh => ("general_refresh", None),
        Icon::Hide => ("general_hide", None),
        Icon::CollapseAll => ("general_collapseAll", None),
        Icon::Locate => ("general_locate", None),
        Icon::Function => ("nodes_function", None),
        Icon::Method => ("nodes_method", None),
        Icon::Field => ("nodes_field", None),
        Icon::Interface => ("nodes_interface", None),
        Icon::Struct => ("nodes_class", None),
        Icon::Constant => ("nodes_constant", None),
        Icon::Variable => ("nodes_gvariable", None),
        Icon::Package => ("nodes_package", None),
        Icon::Kubernetes => ("sleepgo_tw_kubernetes", None),
        Icon::HttpClient => ("sleepgo_tw_http", None),
        Icon::AiChat => ("sleepgo_tw_ai", None),
        Icon::Filter => ("sleepgo_filter", None),
        Icon::Pin => ("sleepgo_pin", None),
        Icon::NewLine => ("sleepgo_newline", None),
        Icon::SearchHistory => ("sleepgo_search_history", None),
        Icon::PreserveCase => ("sleepgo_preserve_case", None),
        Icon::Open => ("sleepgo_open", None),
        Icon::Add => ("general_add", None),
        Icon::TileDocker => ("sleepgo_docker", None),
        Icon::TileKubernetes => ("sleepgo_kubernetes", None),
        Icon::TileHttp => ("sleepgo_http", None),
        Icon::TileDatabase => ("sleepgo_database", None),
        Icon::TilePlugin => ("sleepgo_plugin", None),
        Icon::ApplyNonConflicts => ("diff_applyNotConflicts", None),
        Icon::ApplyNonConflictsLeft => ("diff_applyNotConflictsLeft", None),
        Icon::ApplyNonConflictsRight => ("diff_applyNotConflictsRight", None),
        Icon::AcceptLeft => ("diff_arrowRight@14x14", None),
        Icon::AcceptRight => ("diff_arrow@14x14", None),
        Icon::AppendLeft => ("diff_arrowRightDown@14x14", None),
        Icon::AppendRight => ("diff_arrowLeftDown@14x14", None),
        Icon::Ignore => ("diff_remove@14x14", None),
        Icon::MagicResolve => ("diff_magicResolve@14x14", None),
        Icon::MagicResolveToolbar => ("diff_magicResolveToolbar", None),
        Icon::Abort => ("vcs_abort", None),
        Icon::Undo => ("general_undo", None),
        Icon::Locked => ("general_locked", None),
        Icon::Up => ("general_up", None),
        Icon::Down => ("general_down", None),
        _ => return None,
    };
    Some(if large { big.unwrap_or(small) } else { small })
}

type TextureCache = HashMap<(&'static str, bool, u32, bool), Option<TextureHandle>>;

/// Rasterizes a bundled SVG at `px` pixels; `mask` makes it solid white.
fn texture(ctx: &egui::Context, name: &'static str, px: u32, mask: bool) -> Option<TextureHandle> {
    static CACHE: OnceLock<Mutex<TextureCache>> = OnceLock::new();
    let dark = !theme::is_light();
    let mut cache = CACHE.get_or_init(Default::default).lock().ok()?;
    cache
        .entry((name, dark, px, mask))
        .or_insert_with(|| {
            let (_, light_svg, dark_svg) = icon_assets::ICONS.iter().find(|(n, _, _)| *n == name)?;
            let tree = usvg::Tree::from_str(if dark { dark_svg } else { light_svg }, &usvg::Options::default()).ok()?;
            let mut pixmap = tiny_skia::Pixmap::new(px, px)?;
            let scale = px as f32 / tree.size().width().max(tree.size().height());
            resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
            let mut rgba = pixmap.take();
            if mask {
                for p in rgba.as_chunks_mut::<4>().0 {
                    let a = p[3];
                    p[..3].fill(a);
                }
            }
            let image = ColorImage::from_rgba_premultiplied([px as usize, px as usize], &rgba);
            Some(ctx.load_texture(format!("icon-{name}-{dark}-{px}-{mask}"), image, TextureOptions::LINEAR))
        })
        .clone()
}

/// Paints a bundled SVG icon; returns false when `icon` has none.
fn paint_svg(p: &Painter, rect: Rect, icon: Icon, tint: Color32, mask: bool) -> bool {
    let large = rect.width() >= 18.0;
    let Some(name) = asset(icon, large) else {
        return false;
    };
    let px = (rect.width() * p.ctx().pixels_per_point()).round().max(1.0) as u32;
    let Some(tex) = texture(p.ctx(), name, px, mask) else {
        return false;
    };
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    p.image(tex.id(), rect, uv, tint);
    true
}

/// The icon for a file name, like GoLand's file type associations.
pub fn file_icon(name: &str) -> Icon {
    let lower = name.to_lowercase();
    let ext = lower.rsplit_once('.').map(|(_, e)| e).unwrap_or_default();
    let t = |n: &'static str| Icon::FileType(n);
    if name.ends_with("_test.go") {
        Icon::TestFile
    } else if name.ends_with(".go") {
        Icon::GoFile
    } else if lower == "go.mod" {
        Icon::ModFile
    } else if lower == "go.sum" || lower == "go.work.sum" {
        t("sleepgo_go_sum")
    } else if lower == "go.work" {
        t("sleepgo_go_work")
    } else if matches!(lower.as_str(), ".gitignore" | ".dockerignore" | ".helmignore" | ".npmignore" | ".gcloudignore") {
        t("fileTypes_gitignore")
    } else if lower == "dockerfile"
        || lower.starts_with("dockerfile.")
        || ext == "dockerfile"
        || lower.starts_with("docker-compose")
        || lower.starts_with("compose.")
    {
        t("fileTypes_docker")
    } else if lower == ".editorconfig" {
        t("fileTypes_editorConfig")
    } else if matches!(lower.as_str(), "makefile" | "gnumakefile" | ".env" | ".gitconfig" | ".gitattributes" | ".npmrc") || lower.starts_with(".env.") {
        t("fileTypes_config")
    } else if lower == "manifest.mf" {
        t("fileTypes_manifest")
    } else {
        match ext {
            "yaml" | "yml" => t("fileTypes_yaml"),
            "json" | "jsonc" | "json5" => t("fileTypes_json"),
            "md" | "markdown" => t("fileTypes_markdown"),
            "xml" | "plist" | "xsd" => t("fileTypes_xml"),
            "html" | "htm" | "xhtml" | "gohtml" | "tmpl" => t("fileTypes_html"),
            "css" | "scss" | "less" => t("fileTypes_css"),
            "js" | "mjs" | "cjs" | "jsx" => t("fileTypes_javaScript"),
            "ts" | "tsx" => t("fileTypes_typeScript"),
            "sh" | "bash" | "zsh" | "command" => t("fileTypes_shell"),
            "sql" => t("fileTypes_sql"),
            "properties" => t("fileTypes_properties"),
            "toml" => t("fileTypes_toml"),
            "ini" | "cfg" | "conf" | "env" | "mk" => t("fileTypes_config"),
            "tf" | "tfvars" | "hcl" => t("fileTypes_terraform"),
            "graphql" | "gql" | "graphqls" => t("fileTypes_graphql"),
            "http" | "rest" => t("fileTypes_http"),
            "csv" | "tsv" => t("fileTypes_csv"),
            "patch" | "diff" => t("fileTypes_patch"),
            "java" => t("fileTypes_java"),
            "png" | "jpg" | "jpeg" | "gif" | "svg" | "webp" | "ico" | "bmp" | "icns" => t("fileTypes_image"),
            "zip" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "7z" | "jar" | "rar" => t("fileTypes_archive"),
            "ttf" | "otf" | "woff" | "woff2" => t("fileTypes_font"),
            "exe" | "so" | "dylib" | "dll" | "bin" | "a" | "o" | "wasm" | "db" | "sqlite" => t("fileTypes_binaryData"),
            _ => Icon::File,
        }
    }
}

/// Draws `icon` in `rect`. Bundled SVG icons keep their own colors (dimmed
/// when `color` is the disabled text color); vector icons use `color`.
/// GoLand's small ✕ button (search bars, banners).
pub fn close_button(ui: &mut egui::Ui, hint: &str) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(vec2(20.0, 20.0), egui::Sense::click());
    if r.hovered() {
        ui.painter().rect_filled(rect, 4.0, theme::overlay(20));
    }
    paint(ui.painter(), Rect::from_center_size(rect.center(), vec2(16.0, 16.0)), Icon::Close, theme::p().text_muted);
    r.on_hover_text(hint)
}

pub fn paint(p: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let size = rect.width().min(rect.height());
    let square = Rect::from_center_size(rect.center(), vec2(size, size));
    let tint = if color == theme::p().text_disabled { Color32::from_white_alpha(if theme::is_light() { 120 } else { 80 }) } else { Color32::WHITE };
    if paint_svg(p, square, icon, tint, false) {
        return;
    }
    paint_vector(p, rect, icon, color);
}

/// Draws `icon` as a solid silhouette in `color` (selected stripe buttons).
pub fn paint_mask(p: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let size = rect.width().min(rect.height());
    let square = Rect::from_center_size(rect.center(), vec2(size, size));
    if !paint_svg(p, square, icon, color, true) {
        paint_vector(p, rect, icon, color);
    }
}

fn paint_vector(p: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let s = rect.width().min(rect.height()) / 16.0;
    let o = rect.center() - vec2(8.0 * s, 8.0 * s);
    let at = |x: f32, y: f32| o + vec2(x * s, y * s);
    let line = Stroke::new(1.3 * s, color);
    let poly = |pts: &[(f32, f32)]| pts.iter().map(|&(x, y)| at(x, y)).collect::<Vec<Pos2>>();
    match icon {
        // Always drawn from their bundled SVGs.
        Icon::FileType(_) | Icon::Kubernetes | Icon::HttpClient | Icon::AiChat | Icon::Open | Icon::Filter | Icon::Pin | Icon::NewLine | Icon::Add => {}
        Icon::SearchHistory | Icon::PreserveCase | Icon::TileDocker | Icon::TileKubernetes | Icon::TileHttp | Icon::TileDatabase | Icon::TilePlugin => {}
        Icon::ApplyNonConflicts | Icon::ApplyNonConflictsLeft | Icon::ApplyNonConflictsRight | Icon::AcceptLeft | Icon::AcceptRight => {}
        Icon::AppendLeft | Icon::AppendRight | Icon::Ignore | Icon::MagicResolve | Icon::MagicResolveToolbar | Icon::Abort => {}
        Icon::Undo | Icon::Locked | Icon::Up | Icon::Down => {}
        Icon::Function | Icon::Method | Icon::Field | Icon::Interface | Icon::Struct | Icon::Constant | Icon::Variable | Icon::Package => {
            let letter = match icon {
                Icon::Function => "f",
                Icon::Method => "m",
                Icon::Field => "F",
                Icon::Interface => "I",
                Icon::Struct => "S",
                Icon::Constant => "c",
                Icon::Package => "p",
                _ => "v",
            };
            p.circle_filled(rect.center(), 6.5 * s, color);
            p.text(rect.center(), eframe::egui::Align2::CENTER_CENTER, letter, eframe::egui::FontId::monospace(9.0 * s), theme::p().panel_bg);
        }
        Icon::Folder => {
            p.add(Shape::convex_polygon(
                poly(&[(1.5, 4.0), (6.0, 4.0), (7.5, 5.5), (14.5, 5.5), (14.5, 13.0), (1.5, 13.0)]),
                Color32::from_rgb(140, 147, 160),
                Stroke::NONE,
            ));
            p.add(Shape::convex_polygon(poly(&[(1.5, 6.5), (14.5, 6.5), (14.5, 13.0), (1.5, 13.0)]), Color32::from_rgb(170, 177, 189), Stroke::NONE));
        }
        Icon::GoFile | Icon::TestFile | Icon::ModFile | Icon::File => {
            let tint = match icon {
                Icon::GoFile => Color32::from_rgb(0, 173, 216),
                Icon::TestFile => Color32::from_rgb(95, 173, 101),
                Icon::ModFile => Color32::from_rgb(174, 138, 190),
                _ => Color32::from_rgb(140, 147, 160),
            };
            let page = poly(&[(3.0, 1.5), (9.5, 1.5), (13.0, 5.0), (13.0, 14.5), (3.0, 14.5)]);
            p.add(Shape::convex_polygon(page, tint.gamma_multiply(0.25), Stroke::new(1.0 * s, tint)));
            p.line_segment([at(9.5, 1.5), at(9.5, 5.0)], Stroke::new(1.0 * s, tint));
            p.line_segment([at(9.5, 5.0), at(13.0, 5.0)], Stroke::new(1.0 * s, tint));
            if icon != Icon::File {
                for y in [8.0, 10.5, 13.0] {
                    p.line_segment([at(5.0, y - 0.5), at(11.0, y - 0.5)], Stroke::new(1.0 * s, tint));
                }
            }
        }
        Icon::Project => {
            p.rect_stroke(Rect::from_min_max(at(2.0, 3.0), at(14.0, 13.0)), 1.5 * s, line, egui_inside());
            p.line_segment([at(2.0, 6.0), at(14.0, 6.0)], line);
            p.line_segment([at(6.0, 6.0), at(6.0, 13.0)], line);
        }
        Icon::Bookmarks => {
            p.add(Shape::closed_line(poly(&[(4.0, 2.0), (12.0, 2.0), (12.0, 14.0), (8.0, 10.5), (4.0, 14.0)]), line));
        }
        Icon::Structure | Icon::CollapseAll => {
            for (y, x) in [(3.5, 2.5), (8.0, 5.5), (12.5, 5.5)] {
                p.rect_filled(Rect::from_center_size(at(x + 1.0, y), vec2(2.5 * s, 2.5 * s)), 0.5 * s, color);
                p.line_segment([at(x + 3.5, y), at(14.0, y)], line);
            }
            p.line_segment([at(3.5, 5.0), at(3.5, 12.5)], line);
            p.line_segment([at(3.5, 8.0), at(5.0, 8.0)], line);
            p.line_segment([at(3.5, 12.5), at(5.0, 12.5)], line);
        }
        Icon::Commit => {
            p.circle_stroke(at(8.0, 8.0), 3.0 * s, line);
            p.line_segment([at(1.5, 8.0), at(5.0, 8.0)], line);
            p.line_segment([at(11.0, 8.0), at(14.5, 8.0)], line);
        }
        Icon::Terminal => {
            p.rect_stroke(Rect::from_min_max(at(1.5, 2.5), at(14.5, 13.5)), 2.0 * s, line, egui_inside());
            p.add(Shape::line(poly(&[(4.5, 6.0), (7.0, 8.0), (4.5, 10.0)]), line));
            p.line_segment([at(8.5, 10.5), at(11.5, 10.5)], line);
        }
        Icon::Problems => {
            p.circle_stroke(at(8.0, 8.0), 6.0 * s, line);
            p.line_segment([at(8.0, 4.5), at(8.0, 9.0)], line);
            p.circle_filled(at(8.0, 11.3), 0.9 * s, color);
        }
        Icon::Run | Icon::ToolRun | Icon::Resume => {
            p.add(Shape::convex_polygon(poly(&[(4.5, 2.5), (13.0, 8.0), (4.5, 13.5)]), color, Stroke::NONE));
        }
        Icon::Warning => {
            p.add(Shape::convex_polygon(poly(&[(8.0, 1.8), (14.8, 13.8), (1.2, 13.8)]), color, Stroke::NONE));
            let ink = Stroke::new(1.6 * s, theme::p().panel_bg);
            p.line_segment([at(8.0, 6.0), at(8.0, 9.8)], ink);
            p.circle_filled(at(8.0, 11.9), 0.9 * s, theme::p().panel_bg);
        }
        Icon::Debug | Icon::ToolDebug => {
            p.add(Shape::convex_polygon(
                (0..16)
                    .map(|i| {
                        let a = i as f32 / 16.0 * TAU;
                        at(8.0 + 3.6 * a.cos(), 9.0 + 4.3 * a.sin())
                    })
                    .collect(),
                Color32::TRANSPARENT,
                line,
            ));
            p.line_segment([at(8.0, 5.0), at(8.0, 13.0)], line);
            for y in [6.5, 9.5, 12.0] {
                p.line_segment([at(2.0, y), at(4.5, y)], line);
                p.line_segment([at(11.5, y), at(14.0, y)], line);
            }
            p.line_segment([at(5.5, 2.0), at(6.8, 4.2)], line);
            p.line_segment([at(10.5, 2.0), at(9.2, 4.2)], line);
        }
        Icon::Stop => {
            p.rect_filled(Rect::from_min_max(at(3.5, 3.5), at(12.5, 12.5)), 1.5 * s, color);
        }
        Icon::Rerun | Icon::RerunFailed | Icon::Refresh => {
            arc(p, at(8.0, 8.0), 5.0 * s, 0.6, TAU - 0.4, line);
            let tip = at(8.0 + 5.0 * 0.6f32.cos(), 8.0 + 5.0 * 0.6f32.sin());
            p.add(Shape::convex_polygon(vec![tip + vec2(-3.0 * s, 0.0), tip + vec2(1.5 * s, -0.5 * s), tip + vec2(0.0, 3.0 * s)], color, Stroke::NONE));
        }
        Icon::Branch | Icon::Git => {
            p.circle_stroke(at(4.5, 3.5), 1.7 * s, line);
            p.circle_stroke(at(4.5, 12.5), 1.7 * s, line);
            p.circle_stroke(at(11.5, 5.5), 1.7 * s, line);
            p.line_segment([at(4.5, 5.2), at(4.5, 10.8)], line);
            p.add(Shape::line(poly(&[(11.5, 7.2), (11.5, 8.5), (4.8, 10.8)]), line));
        }
        Icon::Search | Icon::Find => {
            p.circle_stroke(at(7.0, 7.0), 4.3 * s, line);
            p.line_segment([at(10.2, 10.2), at(14.0, 14.0)], Stroke::new(1.7 * s, color));
        }
        Icon::Settings => {
            p.circle_stroke(at(8.0, 8.0), 2.3 * s, line);
            p.circle_stroke(at(8.0, 8.0), 5.2 * s, line);
            for i in 0..8 {
                let a = i as f32 / 8.0 * TAU;
                let (c, si) = (a.cos(), a.sin());
                p.line_segment([at(8.0 + 5.2 * c, 8.0 + 5.2 * si), at(8.0 + 7.0 * c, 8.0 + 7.0 * si)], Stroke::new(1.8 * s, color));
            }
        }
        Icon::Menu => {
            for y in [4.0, 8.0, 12.0] {
                p.line_segment([at(2.5, y), at(13.5, y)], line);
            }
        }
        Icon::Todo => {
            for (i, y) in [4.0, 8.0, 12.0].into_iter().enumerate() {
                p.add(Shape::line(poly(&[(2.0, y), (3.2, y + 1.2), (5.0, y - 1.2)]), line));
                p.line_segment([at(7.0, y), at(14.0 - i as f32, y)], line);
            }
        }
        Icon::Docker => {
            for (x, y) in [(3.0, 8.0), (5.7, 8.0), (8.4, 8.0), (5.7, 5.3), (8.4, 5.3), (8.4, 2.6)] {
                p.rect_stroke(Rect::from_min_size(at(x, y), vec2(2.3 * s, 2.3 * s)), 0.3 * s, Stroke::new(1.0 * s, color), egui_inside());
            }
            p.add(Shape::line(poly(&[(1.5, 10.8), (14.5, 10.8), (12.5, 13.5), (3.5, 13.5), (1.5, 10.8)]), line));
        }
        Icon::Database => {
            let top = Rect::from_center_size(at(8.0, 3.8), vec2(10.0 * s, 3.4 * s));
            ellipse(p, top, line);
            ellipse(p, top.translate(vec2(0.0, 4.2 * s)), line);
            ellipse(p, top.translate(vec2(0.0, 8.4 * s)), line);
            p.line_segment([at(3.0, 3.8), at(3.0, 12.2)], line);
            p.line_segment([at(13.0, 3.8), at(13.0, 12.2)], line);
        }
        Icon::Profiler => {
            p.add(Shape::line(poly(&[(1.5, 11.0), (4.5, 11.0), (6.5, 4.0), (9.0, 13.0), (11.0, 8.0), (14.5, 8.0)]), line));
        }
        Icon::ChevronDown => {
            p.add(Shape::line(poly(&[(4.5, 6.5), (8.0, 10.0), (11.5, 6.5)]), line));
        }
        Icon::ChevronRight | Icon::StepOver | Icon::StepInto | Icon::StepOut | Icon::Locate => {
            p.add(Shape::line(poly(&[(6.5, 4.5), (10.0, 8.0), (6.5, 11.5)]), line));
        }
        Icon::Close | Icon::Hide => {
            p.line_segment([at(4.5, 4.5), at(11.5, 11.5)], line);
            p.line_segment([at(11.5, 4.5), at(4.5, 11.5)], line);
        }
        Icon::Check => {
            p.add(Shape::line(poly(&[(3.5, 8.5), (6.8, 11.5), (12.5, 4.5)]), Stroke::new(1.8 * s, color)));
        }
        Icon::Cross => {
            p.circle_filled(at(8.0, 8.0), 6.0 * s, color);
            let w = Stroke::new(1.5 * s, theme::p().panel_bg);
            p.line_segment([at(5.6, 5.6), at(10.4, 10.4)], w);
            p.line_segment([at(10.4, 5.6), at(5.6, 10.4)], w);
        }
        Icon::Skip => {
            p.circle_stroke(at(8.0, 8.0), 5.5 * s, line);
            p.line_segment([at(4.5, 11.5), at(11.5, 4.5)], line);
        }
    }
}

fn egui_inside() -> eframe::egui::StrokeKind {
    eframe::egui::StrokeKind::Inside
}

fn arc(p: &Painter, center: Pos2, r: f32, from: f32, to: f32, stroke: Stroke) {
    let n = 24;
    let pts = (0..=n)
        .map(|i| {
            let a = from + (to - from) * i as f32 / n as f32;
            center + vec2(r * a.cos(), r * a.sin())
        })
        .collect();
    p.add(Shape::line(pts, stroke));
}

fn ellipse(p: &Painter, rect: Rect, stroke: Stroke) {
    let pts = (0..32)
        .map(|i| {
            let a = i as f32 / 32.0 * TAU - FRAC_PI_2;
            pos2(rect.center().x + rect.width() / 2.0 * a.cos(), rect.center().y + rect.height() / 2.0 * a.sin())
        })
        .collect();
    p.add(Shape::closed_line(pts, stroke));
}

/// A square icon button; returns its response.
pub fn button(ui: &mut eframe::egui::Ui, icon: Icon, color: Color32, size: f32, selected: bool) -> eframe::egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), eframe::egui::Sense::click());
    let bg = if selected {
        theme::p().accent
    } else if response.hovered() {
        theme::overlay(24)
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, 6.0, bg);
    // 20 px icons in 32 px stripe buttons, 16 px elsewhere, as in the New UI.
    let inner = if size >= 32.0 { 20.0 } else { 16.0 };
    let icon_rect = Rect::from_center_size(rect.center(), vec2(inner, inner));
    if selected {
        paint_mask(ui.painter(), icon_rect, icon, Color32::WHITE);
    } else {
        paint(ui.painter(), icon_rect, icon, color);
    }
    response
}
