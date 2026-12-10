//! The Islands Dark look: colors from the IntelliJ Platform's Islands Dark UI
//! theme and editor scheme (plus GoLand's Go colors), Inter for the UI and
//! JetBrains Mono for code — both bundled under the SIL Open Font License.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Stroke, TextStyle};

const fn hex(rgb: u32) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

/// Every color the UI uses, for one theme.
pub struct Palette {
    pub main_bg: Color32,
    pub panel_bg: Color32,
    pub text: Color32,
    pub text_muted: Color32,
    pub text_disabled: Color32,
    pub selection: Color32,
    pub accent: Color32,
    pub tab_selected: Color32,
    pub tab_selected_border: Color32,
    pub popup_bg: Color32,
    pub popup_border: Color32,
    pub control_border: Color32,
    pub link: Color32,
    pub green: Color32,
    pub red: Color32,
    pub yellow: Color32,
    pub editor_text: Color32,
    pub caret_row: Color32,
    pub line_number: Color32,
    pub line_number_current: Color32,
    pub indent_guide: Color32,
    pub matched_brace: Color32,
    pub identifier_under_caret: Color32,
    pub search_match: Color32,
    pub search_match_current: Color32,
    pub hint_fg: Color32,
    pub hint_bg: Color32,
    pub error: Color32,
    pub warning: Color32,
    pub added_lines: Color32,
    pub modified_lines: Color32,
    pub deleted_lines: Color32,
    pub keyword: Color32,
    pub string: Color32,
    pub number: Color32,
    pub comment: Color32,
    pub function_declaration: Color32,
    pub function_call: Color32,
    pub field: Color32,
    pub builtin: Color32,
    pub package: Color32,
    pub type_reference: Color32,
    pub receiver: Color32,
    pub file_modified: Color32,
    pub file_added: Color32,
    pub file_untracked: Color32,
    pub control_bg: Color32,
    pub hover_bg: Color32,
    pub active_bg: Color32,
    pub hover_stroke: Color32,
    pub faint_bg: Color32,
    /// Diff & merge change backgrounds (DIFF_CONFLICT/MODIFIED/INSERTED/DELETED).
    pub diff_conflict: Color32,
    pub diff_modified: Color32,
    pub diff_inserted: Color32,
    pub diff_deleted: Color32,
}

/// Islands Dark (IntelliJ Platform) with GoLand's Go colors.
pub const DARK: Palette = Palette {
    main_bg: hex(0x26282C),
    panel_bg: hex(0x191A1C),
    text: hex(0xD1D3D9),
    text_muted: hex(0x9FA2A8),
    text_disabled: hex(0x5F6269),
    selection: hex(0x2A4371),
    accent: hex(0x3871E1),
    tab_selected: hex(0x233558),
    tab_selected_border: hex(0x2E4D89),
    popup_bg: hex(0x26282C),
    popup_border: hex(0x33353B),
    control_border: hex(0x40434A),
    link: hex(0x548AF7),
    green: hex(0x5FAD65),
    red: hex(0xDB5C5C),
    yellow: hex(0xF2C55C),
    editor_text: hex(0xBCBEC4),
    caret_row: hex(0x1F2024),
    line_number: hex(0x4B5059),
    line_number_current: hex(0xA1A3AB),
    indent_guide: hex(0x323438),
    matched_brace: hex(0x43454A),
    identifier_under_caret: hex(0x373B39),
    search_match: hex(0x114957),
    // The current occurrence is selected, as in GoLand (Darcula SELECTION_BACKGROUND).
    search_match_current: hex(0x214283),
    hint_fg: hex(0x858A94),
    hint_bg: hex(0x393B40),
    error: hex(0xFA6675),
    warning: hex(0xF2C55C),
    added_lines: hex(0x549159),
    modified_lines: hex(0x375FAD),
    deleted_lines: hex(0x868A91),
    keyword: hex(0xCF8E6D),
    string: hex(0x6AAB73),
    number: hex(0x2AACB8),
    comment: hex(0x7A7E85),
    function_declaration: hex(0x56A8F5),
    function_call: hex(0xB09D79),
    field: hex(0xC77DBB),
    builtin: hex(0xCC7832),
    package: hex(0xAFBF7E),
    type_reference: hex(0x6FAFBD),
    receiver: hex(0x4EADE5),
    file_modified: hex(0x6CA0F5),
    file_added: hex(0x73BD79),
    file_untracked: hex(0xD6705E),
    control_bg: hex(0x2B2D30),
    hover_bg: hex(0x393B40),
    active_bg: hex(0x43454A),
    hover_stroke: hex(0x4E5157),
    faint_bg: hex(0x1E1F22),
    // Darcula, which GoLand's "Dark" scheme inherits.
    diff_conflict: hex(0x45302B),
    diff_modified: hex(0x385570),
    diff_inserted: hex(0x294436),
    diff_deleted: hex(0x484A4A),
};

/// Islands Light (IntelliJ Platform "Light" scheme) with GoLand's Go light colors.
pub const LIGHT: Palette = Palette {
    main_bg: hex(0xE9EAEE),
    panel_bg: hex(0xFFFFFF),
    text: hex(0x1E1F22),
    text_muted: hex(0x5F6269),
    text_disabled: hex(0x9FA2A8),
    selection: hex(0xD0DFFE),
    accent: hex(0x3871E1),
    tab_selected: hex(0xE3EBFE),
    tab_selected_border: hex(0xA7C5FF),
    popup_bg: hex(0xFFFFFF),
    popup_border: hex(0xD3D5DB),
    control_border: hex(0xD1D3D9),
    link: hex(0x2F5EB9),
    green: hex(0x208A3C),
    red: hex(0xDB3B4B),
    yellow: hex(0xC29E4A),
    editor_text: hex(0x080808),
    caret_row: hex(0xF5F8FE),
    line_number: hex(0xAEB3C2),
    line_number_current: hex(0x767A8A),
    indent_guide: hex(0xEBECF0),
    matched_brace: hex(0x93D9D9),
    identifier_under_caret: hex(0xEDEBFC),
    search_match: hex(0xFCE8B2),
    // The current occurrence is selected, as in GoLand (Default SELECTION_BACKGROUND).
    search_match_current: hex(0xA6D2FF),
    hint_fg: hex(0x6C707E),
    hint_bg: hex(0xEBECF0),
    error: hex(0xE55757),
    warning: hex(0xD9A343),
    added_lines: hex(0x7FC784),
    modified_lines: hex(0x88ADF7),
    deleted_lines: hex(0x767A8A),
    keyword: hex(0x0033B3),
    string: hex(0x067D17),
    number: hex(0x1750EB),
    comment: hex(0x8C8C8C),
    function_declaration: hex(0x00627A),
    function_call: hex(0x36666B),
    field: hex(0x871094),
    builtin: hex(0x0033B3),
    package: hex(0x805900),
    type_reference: hex(0x336ECC),
    receiver: hex(0x008A91),
    file_modified: hex(0x2F65CA),
    file_added: hex(0x2E8B3E),
    file_untracked: hex(0xC7504A),
    control_bg: hex(0xF7F8FA),
    hover_bg: hex(0xDFE1E5),
    active_bg: hex(0xD3D5DB),
    hover_stroke: hex(0xC9CCD6),
    faint_bg: hex(0xF7F8FA),
    // Default, with the Light scheme's DIFF_MODIFIED.
    diff_conflict: hex(0xFFD5CC),
    diff_modified: hex(0xC2D8F2),
    diff_inserted: hex(0xBEE6BE),
    diff_deleted: hex(0xD6D6D6),
};

static LIGHT_MODE: AtomicBool = AtomicBool::new(false);

/// The active palette.
pub fn p() -> &'static Palette {
    if is_light() {
        &LIGHT
    } else {
        &DARK
    }
}

pub fn is_light() -> bool {
    LIGHT_MODE.load(Ordering::Relaxed)
}

pub fn set_light(light: bool) {
    LIGHT_MODE.store(light, Ordering::Relaxed);
}

/// Bold UI text (tool window titles).
pub fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}

/// Installs the UI and editor fonts. `editor_font` is an installed font family
/// (e.g. GoLand's editor font); empty means the bundled JetBrains Mono.
pub fn install(ctx: &egui::Context, ui_size: f32, editor_font: &str) {
    let mut fonts = FontDefinitions::default();
    // GoLand's editor font (often a Powerline/Nerd font) is also a glyph fallback,
    // so terminal prompts like Powerlevel10k render their symbols.
    let goland = crate::fonts::goland_editor_font();
    let mut user_fonts: Vec<String> = Vec::new();
    for family in [editor_font.to_owned(), goland.unwrap_or_default()] {
        if family.is_empty() || user_fonts.contains(&family) {
            continue;
        }
        if let Some(bytes) = crate::fonts::find_font(&family).and_then(|p| std::fs::read(p).ok()) {
            fonts.font_data.insert(family.clone(), Arc::new(FontData::from_owned(bytes)));
            user_fonts.push(family);
        }
    }
    let mut add = |name: &str, bytes: &'static [u8]| {
        fonts.font_data.insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    };
    add("Inter", include_bytes!("../assets/fonts/Inter-Regular.otf"));
    add("Inter-SemiBold", include_bytes!("../assets/fonts/Inter-SemiBold.otf"));
    add("JetBrainsMono", include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf"));
    add("JetBrainsMono-Bold", include_bytes!("../assets/fonts/JetBrainsMono-Bold.ttf"));
    let mut system: Vec<String> = Vec::new();
    for (name, bytes, index) in crate::fonts::system_fallbacks() {
        fonts.font_data.insert(name.to_owned(), Arc::new(FontData { index, ..FontData::from_owned(bytes) }));
        system.push(name.to_owned());
    }
    // egui's own fonts stay as fallbacks for symbols and emoji.
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    let mono_fallback = fonts.families[&FontFamily::Monospace].clone();
    fonts.families.insert(FontFamily::Proportional, [vec!["Inter".to_owned()], fallback.clone(), system.clone()].concat());
    let mut mono: Vec<String> = Vec::new();
    if user_fonts.iter().any(|f| f == editor_font) {
        mono.push(editor_font.to_owned());
    }
    mono.push("JetBrainsMono".to_owned());
    mono.extend(user_fonts.iter().filter(|f| *f != editor_font).cloned());
    mono.extend(system.iter().cloned());
    mono.extend(mono_fallback.iter().cloned());
    fonts.families.insert(FontFamily::Monospace, mono);
    fonts.families.insert(semibold(), [vec!["Inter-SemiBold".to_owned()], fallback].concat());
    fonts.families.insert(FontFamily::Name("mono-bold".into()), [vec!["JetBrainsMono-Bold".to_owned()], system.clone(), mono_fallback].concat());
    ctx.set_fonts(fonts);
    apply_style(ctx, ui_size);
}

pub fn apply_style(ctx: &egui::Context, ui_size: f32) {
    let c = p();
    ctx.style_mut(|style| {
        style.text_styles = [
            (TextStyle::Heading, FontId::new(ui_size + 5.0, semibold())),
            (TextStyle::Body, FontId::proportional(ui_size)),
            (TextStyle::Button, FontId::proportional(ui_size)),
            (TextStyle::Small, FontId::proportional(ui_size - 2.0)),
            (TextStyle::Monospace, FontId::monospace(ui_size)),
        ]
        .into();
        style.spacing.item_spacing = egui::vec2(8.0, 5.0);
        style.spacing.button_padding = egui::vec2(8.0, 3.0);
        style.spacing.interact_size.y = 24.0;
        style.spacing.menu_margin = Margin::same(6);

        let v = &mut style.visuals;
        *v = if is_light() { egui::Visuals::light() } else { egui::Visuals::dark() };
        v.panel_fill = c.main_bg;
        v.window_fill = c.popup_bg;
        v.window_stroke = Stroke::new(1.0_f32, c.popup_border);
        v.window_corner_radius = CornerRadius::same(10);
        v.menu_corner_radius = CornerRadius::same(8);
        v.extreme_bg_color = c.panel_bg;
        v.faint_bg_color = c.faint_bg;
        v.code_bg_color = c.hint_bg;
        v.hyperlink_color = c.link;
        v.selection.bg_fill = c.selection;
        v.selection.stroke = Stroke::new(1.0_f32, c.text);
        v.warn_fg_color = c.yellow;
        v.error_fg_color = c.red;
        let shadow = if is_light() { 40 } else { 90 };
        v.window_shadow.color = Color32::from_black_alpha(shadow);
        v.popup_shadow.color = Color32::from_black_alpha(shadow);

        let w = &mut v.widgets;
        let radius = CornerRadius::same(6);
        w.noninteractive.bg_fill = c.panel_bg;
        w.noninteractive.weak_bg_fill = c.panel_bg;
        w.noninteractive.bg_stroke = Stroke::new(1.0_f32, c.popup_border);
        w.noninteractive.fg_stroke = Stroke::new(1.0_f32, c.text);
        w.noninteractive.corner_radius = radius;
        w.inactive.bg_fill = c.control_bg;
        w.inactive.weak_bg_fill = c.control_bg;
        w.inactive.bg_stroke = Stroke::new(1.0_f32, c.control_border);
        w.inactive.fg_stroke = Stroke::new(1.0_f32, c.text);
        w.inactive.corner_radius = radius;
        w.hovered.bg_fill = c.hover_bg;
        w.hovered.weak_bg_fill = c.hover_bg;
        w.hovered.bg_stroke = Stroke::new(1.0_f32, c.hover_stroke);
        w.hovered.fg_stroke = Stroke::new(1.0_f32, c.text);
        w.hovered.corner_radius = radius;
        w.hovered.expansion = 0.0;
        w.active.bg_fill = c.active_bg;
        w.active.weak_bg_fill = c.active_bg;
        w.active.bg_stroke = Stroke::new(1.0_f32, c.accent);
        w.active.fg_stroke = Stroke::new(1.0_f32, c.text);
        w.active.corner_radius = radius;
        w.active.expansion = 0.0;
        w.open = w.active;
    });
}

/// The rounded panel ("island") that holds the editor and each tool window.
pub fn island() -> egui::Frame {
    egui::Frame::new().fill(p().panel_bg).corner_radius(10).inner_margin(Margin::symmetric(6, 6))
}

/// A hover/highlight overlay that works on both themes.
pub fn overlay(alpha: u8) -> Color32 {
    if is_light() {
        Color32::from_black_alpha(alpha)
    } else {
        Color32::from_white_alpha(alpha)
    }
}

/// One line of text cut to `max_width` with "…" at the end (long tab names, like GoLand's tabs).
pub fn truncated(painter: &egui::Painter, text: String, font: FontId, color: Color32, max_width: f32) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text, font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_width.max(0.0));
    painter.layout_job(job)
}
