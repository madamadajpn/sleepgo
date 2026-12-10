//! Finding installed fonts, so SleepGo can use the same editor font as GoLand
//! (e.g. a Powerline/Nerd font that terminal prompts like Powerlevel10k need).

use std::path::{Path, PathBuf};

fn normalize(s: &str) -> String {
    s.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_lowercase()
}

fn font_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = std::env::var_os("HOME") {
        dirs.push(PathBuf::from(home).join("Library/Fonts"));
    }
    dirs.extend(["/Library/Fonts", "/System/Library/Fonts"].map(PathBuf::from));
    dirs
}

/// The font file for a family name like "SourceCodePro+Powerline+Awesome Regular".
pub fn find_font(family: &str) -> Option<PathBuf> {
    let wanted = normalize(family);
    let wanted_base = wanted.trim_end_matches("regular").to_owned();
    font_dirs().into_iter().flat_map(|d| std::fs::read_dir(d).into_iter().flatten().flatten()).map(|e| e.path()).find(|p| {
        let is_font = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("ttf") || e.eq_ignore_ascii_case("otf"));
        let stem = p.file_stem().map(|s| normalize(&s.to_string_lossy())).unwrap_or_default();
        is_font && (stem == wanted || stem == format!("{wanted_base}regular") || stem == wanted_base)
    })
}

/// macOS fonts used as glyph fallbacks, as Java's font fallback does for GoLand's
/// terminal: Menlo (box drawing, arrows, dingbats), Apple Symbols (⎿ and other
/// technical symbols) and STIX Two Math (⏺ ⏵ ⏸ ⏳). Returns (name, bytes, collection index).
pub fn system_fallbacks() -> Vec<(&'static str, Vec<u8>, u32)> {
    [
        ("Menlo", "/System/Library/Fonts/Menlo.ttc"),
        ("Apple Symbols", "/System/Library/Fonts/Apple Symbols.ttf"),
        ("STIX Two Math", "/System/Library/Fonts/Supplemental/STIXTwoMath.otf"),
    ]
    .into_iter()
    .filter_map(|(name, path)| Some((name, std::fs::read(path).ok()?, 0)))
    .collect()
}

/// GoLand's configured editor font family, from the newest GoLand config.
pub fn goland_editor_font() -> Option<String> {
    let base = PathBuf::from(std::env::var_os("HOME")?).join("Library/Application Support/JetBrains");
    let mut configs: Vec<PathBuf> = std::fs::read_dir(&base)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("GoLand")))
        .collect();
    configs.sort();
    configs.iter().rev().find_map(|dir| family_in(&dir.join("options/editor-font.xml")))
}

fn family_in(file: &Path) -> Option<String> {
    let xml = std::fs::read_to_string(file).ok()?;
    let start = xml.find("name=\"FONT_FAMILY\" value=\"")? + "name=\"FONT_FAMILY\" value=\"".len();
    let end = xml[start..].find('"')?;
    Some(xml[start..start + end].to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_family_and_normalizes() {
        let dir = std::env::temp_dir().join(format!("sleepgo-font-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("editor-font.xml");
        std::fs::write(&file, r#"<application><component name="DefaultFont"><option name="FONT_FAMILY" value="SourceCodePro+Powerline+Awesome Regular" /></component></application>"#).unwrap();
        assert_eq!(family_in(&file).as_deref(), Some("SourceCodePro+Powerline+Awesome Regular"));
        assert_eq!(normalize("SourceCodePro+Powerline+Awesome Regular"), normalize("SourceCodePro+Powerline+Awesome+Regular"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
