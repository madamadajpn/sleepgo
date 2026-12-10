//! Local History: automatic snapshots of files, independent of VCS, as in GoLand.
//! Stored under the config directory, one folder per file.

use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_REVISIONS: usize = 100;

#[derive(Clone, Debug, PartialEq)]
pub struct Revision {
    /// Milliseconds since the Unix epoch.
    pub millis: u128,
    pub label: String,
    file: PathBuf,
}

impl Revision {
    pub fn text(&self) -> String {
        fs::read_to_string(&self.file).unwrap_or_default()
    }

    /// "5 minutes ago", "yesterday", …
    pub fn age(&self) -> String {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
        let secs = now.saturating_sub(self.millis) / 1000;
        match secs {
            0..=59 => "Moments ago".to_owned(),
            60..=3599 => format!("{} min ago", secs / 60),
            3600..=86399 => format!("{} h ago", secs / 3600),
            86400..=172799 => "Yesterday".to_owned(),
            _ => format!("{} days ago", secs / 86400),
        }
    }
}

fn base() -> Option<PathBuf> {
    crate::recent::config_dir().map(|d| d.join("LocalHistory"))
}

fn dir_for(base: &Path, path: &Path) -> PathBuf {
    let mut h = DefaultHasher::new();
    path.hash(&mut h);
    base.join(format!("{:016x}", h.finish()))
}

/// Records `text` for `path` unless it equals the latest snapshot.
pub fn record(path: &Path, text: &str, label: &str) {
    if let Some(base) = base() {
        record_in(&base, path, text, label);
    }
}

pub fn list(path: &Path) -> Vec<Revision> {
    base().map(|b| list_in(&b, path)).unwrap_or_default()
}

fn record_in(base: &Path, path: &Path, text: &str, label: &str) {
    let dir = dir_for(base, path);
    if list_in(base, path).first().is_some_and(|r| r.text() == text) {
        return;
    }
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let mut millis = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
    while dir.join(format!("{millis}.txt")).exists() {
        millis += 1;
    }
    let _ = fs::write(dir.join(format!("{millis}.txt")), text);
    if !label.is_empty() {
        let _ = fs::write(dir.join(format!("{millis}.label")), label);
    }
    for old in list_in(base, path).into_iter().skip(MAX_REVISIONS) {
        let _ = fs::remove_file(&old.file);
        let _ = fs::remove_file(old.file.with_extension("label"));
    }
}

/// Newest first.
fn list_in(base: &Path, path: &Path) -> Vec<Revision> {
    let dir = dir_for(base, path);
    let mut revs: Vec<Revision> = fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let file = e.path();
            let millis = file.file_stem()?.to_str()?.parse().ok()?;
            (file.extension()? == "txt").then(|| Revision { millis, label: fs::read_to_string(file.with_extension("label")).unwrap_or_default(), file })
        })
        .collect();
    revs.sort_by_key(|r| std::cmp::Reverse(r.millis));
    revs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_distinct_snapshots() {
        let base = std::env::temp_dir().join(format!("sleepgo-history-{}", std::process::id()));
        let file = Path::new("/project/main.go");
        record_in(&base, file, "v1", "Opened");
        record_in(&base, file, "v1", "");
        record_in(&base, file, "v2", "");
        let revs = list_in(&base, file);
        assert_eq!(revs.len(), 2);
        assert_eq!(revs[0].text(), "v2");
        assert_eq!(revs[1].label, "Opened");
        assert_eq!(revs[0].age(), "Moments ago");
        let _ = fs::remove_dir_all(&base);
    }
}
