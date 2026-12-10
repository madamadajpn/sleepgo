use std::fs;
use std::path::{Path, PathBuf};

const SKIP_DIRS: &[&str] = &["node_modules", "target"];
/// GoLand's default "Ignored files and folders"; other dotfiles (.gitignore, .env, .github) are shown.
const IGNORED: &[&str] = &[".git", ".hg", ".svn", ".DS_Store", "CVS", "__pycache__", "_svn", ".idea"];

fn hidden(name: &str) -> bool {
    IGNORED.contains(&name) || SKIP_DIRS.contains(&name) || name.ends_with('~') || name.ends_with(".pyc")
}
const MAX_DEPTH: usize = 8;

pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    /// `None` for files, `Some` for directories.
    pub children: Option<Vec<Entry>>,
}

/// Size and times of a file or folder for the Project view.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FileInfo {
    /// Bytes (folders: their contents).
    pub size: u64,
    /// Unix seconds; 0 when unknown.
    pub created: i64,
    pub modified: i64,
}

fn unix(t: std::io::Result<std::time::SystemTime>) -> i64 {
    t.ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64)
}

/// Size and times of every file and folder the tree shows.
pub fn infos(root: &Path) -> std::collections::HashMap<PathBuf, FileInfo> {
    let sizes = sizes(root);
    sizes
        .into_iter()
        .map(|(path, size)| {
            let meta = fs::metadata(&path).ok();
            let created = meta.as_ref().map_or(0, |m| unix(m.created()));
            let modified = meta.as_ref().map_or(0, |m| unix(m.modified()));
            (path, FileInfo { size, created, modified })
        })
        .collect()
}

/// Local "2026-10-21 14:05" for unix seconds.
pub fn format_time(secs: i64) -> String {
    if secs == 0 {
        return String::new();
    }
    let t = secs + local_offset();
    let days = t.div_euclid(86_400);
    let rem = t.rem_euclid(86_400);
    // Civil date from days since 1970-01-01.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}", rem / 3600, rem % 3600 / 60)
}

/// This machine's UTC offset in seconds (from `date +%z`, read once).
fn local_offset() -> i64 {
    static OFFSET: std::sync::OnceLock<i64> = std::sync::OnceLock::new();
    *OFFSET.get_or_init(|| {
        let out = std::process::Command::new("date").arg("+%z").output().ok();
        let s = out.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned()).unwrap_or_default();
        parse_offset(&s)
    })
}

/// "+0700" → 25200.
fn parse_offset(s: &str) -> i64 {
    let sign = if s.starts_with('-') { -1 } else { 1 };
    let digits: String = s.chars().filter(char::is_ascii_digit).collect();
    if digits.len() != 4 {
        return 0;
    }
    let h: i64 = digits[..2].parse().unwrap_or(0);
    let m: i64 = digits[2..].parse().unwrap_or(0);
    sign * (h * 3600 + m * 60)
}

/// Sizes in bytes of every file and folder the tree shows (folders: their contents).
pub fn sizes(root: &Path) -> std::collections::HashMap<PathBuf, u64> {
    fn walk(dir: &Path, depth: usize, out: &mut std::collections::HashMap<PathBuf, u64>) -> u64 {
        let mut total = 0;
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if hidden(&name) {
                continue;
            }
            let path = e.path();
            let Ok(kind) = e.file_type() else { continue };
            let size = if kind.is_dir() {
                if depth == 0 {
                    continue;
                }
                walk(&path, depth - 1, out)
            } else {
                e.metadata().map_or(0, |m| m.len())
            };
            out.insert(path, size);
            total += size;
        }
        total
    }
    let mut out = std::collections::HashMap::new();
    let total = walk(root, MAX_DEPTH, &mut out);
    out.insert(root.to_owned(), total);
    out
}

/// "532 B", "1.2 kB", "3.4 MB", like GoLand's file size column.
pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["kB", "MB", "GB", "TB"];
    if bytes < 1000 {
        return format!("{bytes} B");
    }
    let mut v = bytes as f64 / 1000.0;
    let mut unit = 0;
    while v >= 1000.0 && unit < UNITS.len() - 1 {
        v /= 1000.0;
        unit += 1;
    }
    if v < 10.0 {
        format!("{v:.1} {}", UNITS[unit])
    } else {
        format!("{v:.0} {}", UNITS[unit])
    }
}

pub fn scan(root: &Path) -> Vec<Entry> {
    scan_dir(root, MAX_DEPTH)
}

fn scan_dir(dir: &Path, depth: usize) -> Vec<Entry> {
    let Ok(read_dir) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut entries: Vec<Entry> = read_dir
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if hidden(&name) {
                return None;
            }
            let path = e.path();
            let is_dir = e.file_type().ok()?.is_dir();
            let children = is_dir.then(|| if depth > 0 { scan_dir(&path, depth - 1) } else { Vec::new() });
            Some(Entry { path, name, children })
        })
        .collect();
    // Directories first, then case-insensitive by name.
    entries.sort_by(|a, b| b.children.is_some().cmp(&a.children.is_some()).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    entries
}

/// All files in the tree, depth-first.
pub fn files(entries: &[Entry]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for entry in entries {
        match &entry.children {
            Some(children) => out.extend(files(children)),
            None => out.push(entry.path.clone()),
        }
    }
    out
}

#[cfg(test)]
mod time_tests {
    use super::*;

    #[test]
    fn formats_times_and_offsets() {
        assert_eq!(parse_offset("+0700"), 25_200);
        assert_eq!(parse_offset("-0130"), -5_400);
        assert_eq!(parse_offset(""), 0);
        assert_eq!(format_time(0), "");
        assert_eq!(format_time(86_400 - local_offset()), "1970-01-02 00:00");
    }
}
