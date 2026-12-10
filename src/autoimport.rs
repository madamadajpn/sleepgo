//! Auto-import for Go, like GoLand's "Add unambiguous imports on the fly" and its
//! "Import package" quick fix: finds package names used without an import, the packages
//! they can mean, and adds the import to the file.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use crate::lsp::Diagnostic;
use crate::textpos;

static STD: OnceLock<HashMap<String, Vec<String>>> = OnceLock::new();
static STD_LOADING: AtomicBool = AtomicBool::new(false);

/// Standard library packages by package name (`rand` → crypto/rand, math/rand, math/rand/v2).
/// Loaded once in the background with `go list std`; None until it is ready.
pub fn std_packages() -> Option<&'static HashMap<String, Vec<String>>> {
    if let Some(map) = STD.get() {
        return Some(map);
    }
    if !STD_LOADING.swap(true, Ordering::SeqCst) {
        std::thread::spawn(|| {
            let out = std::process::Command::new(crate::tools::resolve("go"))
                .args(["list", "-e", "-f", "{{if .GoFiles}}{{.Name}} {{.ImportPath}}{{end}}", "std"])
                .output()
                .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
                .unwrap_or_default();
            let _ = STD.set(parse_std_list(&out));
        });
    }
    None
}

/// Parses `go list` lines "name importpath", leaving out packages that can't be imported.
fn parse_std_list(out: &str) -> HashMap<String, Vec<String>> {
    let mut map: HashMap<String, Vec<String>> = HashMap::new();
    for line in out.lines() {
        let Some((name, path)) = line.split_once(' ') else { continue };
        let hidden = path.starts_with("vendor/") || path.starts_with("cmd/") || path.split('/').any(|p| p == "internal");
        if !hidden && name != "main" {
            map.entry(name.to_owned()).or_default().push(path.to_owned());
        }
    }
    for paths in map.values_mut() {
        paths.sort();
    }
    map
}

/// Whether an import path is in the standard library (no dot in its first element).
pub fn is_std(path: &str) -> bool {
    !path.split('/').next().unwrap_or_default().contains('.')
}

/// Package names used as `name.Selector` that gopls reports as undefined, with the
/// char index of the first use. Diagnostics from older text are checked against `text`.
pub fn missing_packages(text: &str, diagnostics: &[Diagnostic]) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    for d in diagnostics {
        if d.raw["code"].as_str() != Some("UndeclaredName") {
            continue;
        }
        let Some(name) = d.message.strip_prefix("undefined: ") else { continue };
        if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '_') || out.iter().any(|(n, _)| n == name) {
            continue;
        }
        let at = textpos::lsp_to_char(text, d.line, d.col);
        let mut chars = text.chars().skip(at);
        let here: String = chars.by_ref().take(name.chars().count()).collect();
        let selector = chars.next() == Some('.');
        let qualified = at > 0 && text.chars().nth(at - 1) == Some('.');
        if here == name && selector && !qualified {
            out.push((name.to_owned(), at));
        }
    }
    out
}

/// Import paths of a Go file, in order.
pub fn imports(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_block = false;
    for line in text.lines() {
        let t = line.trim();
        if in_block {
            if t.starts_with(')') {
                in_block = false;
            } else if let Some(p) = quoted(t) {
                out.push(p);
            }
        } else if let Some(rest) = t.strip_prefix("import") {
            let rest = rest.trim_start();
            if let Some(inner) = rest.strip_prefix('(') {
                in_block = !inner.contains(')');
                if let Some(p) = quoted(inner) {
                    out.push(p);
                }
            } else if let Some(p) = quoted(rest) {
                out.push(p);
            }
        } else if t.starts_with("func ") || t.starts_with("type ") || t.starts_with("var ") || t.starts_with("const ") {
            break;
        }
    }
    out
}

/// The import path in an import spec line (`"fmt"`, `alias "x/y"`, `` `x` ``).
fn quoted(spec: &str) -> Option<String> {
    let start = spec.find(['"', '`'])?;
    let q = spec[start..].chars().next()?;
    let rest = &spec[start + 1..];
    Some(rest[..rest.find(q)?].to_owned())
}

/// Adds `import "path"` to a Go file like GoLand: into the import block in sorted order,
/// standard library first and other packages in a group after it. Returns the new text and
/// the char index where text was inserted with the number of chars added, so a caret after
/// it can be moved along. None when the path is already imported or the file has no package clause.
pub fn add_import(text: &str, path: &str) -> Option<(String, usize, usize)> {
    if imports(text).iter().any(|p| p == path) {
        return None;
    }
    let lines: Vec<&str> = text.split('\n').collect();
    let line_start = |n: usize| lines[..n].iter().map(|l| l.len() + 1).sum::<usize>();
    let spec = format!("\t\"{path}\"");
    let (byte, insert) = if let Some(open) = lines.iter().position(|l| l.trim_start().starts_with("import (") && !l.contains(')')) {
        // An import block: groups are separated by blank lines.
        let close = open + lines[open..].iter().position(|l| l.trim_start().starts_with(')'))?;
        let entries: Vec<(usize, String)> = (open + 1..close).filter_map(|n| quoted(lines[n].trim()).map(|p| (n, p))).collect();
        let std = is_std(path);
        let same_kind: Vec<&(usize, String)> = entries.iter().filter(|(_, p)| is_std(p) == std).collect();
        match same_kind.iter().find(|(_, p)| p.as_str() > path).or(same_kind.last()) {
            Some(&&(n, ref p)) if p.as_str() > path => (line_start(n), format!("{spec}\n")),
            Some(&&(n, _)) => (line_start(n + 1), format!("{spec}\n")),
            // No import of this kind yet: std goes first, others get their own group last.
            None if std => (line_start(open + 1), if entries.is_empty() { format!("{spec}\n") } else { format!("{spec}\n\n") }),
            None => (line_start(close), if entries.is_empty() { format!("{spec}\n") } else { format!("\n{spec}\n") }),
        }
    } else if let Some(single) = lines.iter().position(|l| l.starts_with("import ")) {
        let singles = lines.iter().filter(|l| l.starts_with("import ")).count();
        if singles == 1 {
            // One single import becomes a block with both.
            let existing = lines[single]["import ".len()..].trim();
            let old = quoted(existing)?;
            let (a, b) = if is_std(&old) == is_std(path) {
                if old.as_str() < path {
                    (format!("\t{existing}"), spec.clone())
                } else {
                    (spec.clone(), format!("\t{existing}"))
                }
            } else if is_std(path) {
                (spec.clone(), format!("\n\t{existing}"))
            } else {
                (format!("\t{existing}"), format!("\n{spec}"))
            };
            let block = format!("import (\n{a}\n{b}\n)");
            let start = line_start(single);
            let mut out = text.to_owned();
            out.replace_range(start..start + lines[single].len(), &block);
            let added = out.chars().count() - text.chars().count();
            return Some((out, text[..start].chars().count(), added));
        }
        let last = lines.iter().rposition(|l| l.starts_with("import "))?;
        (line_start(last + 1), format!("import \"{path}\"\n"))
    } else {
        // No imports: after the package clause.
        let pkg = lines.iter().position(|l| l.starts_with("package "))?;
        (line_start(pkg) + lines[pkg].len(), format!("\n\nimport \"{path}\""))
    };
    let mut out = text.to_owned();
    out.insert_str(byte, &insert);
    Some((out, text[..byte].chars().count(), insert.chars().count()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_into_a_block_in_sorted_groups() {
        let text = "package main\n\nimport (\n\t\"fmt\"\n\t\"os\"\n\n\t\"github.com/x/y\"\n)\n\nfunc main() {}\n";
        let (out, at, n) = add_import(text, "context").unwrap();
        assert_eq!(out, "package main\n\nimport (\n\t\"context\"\n\t\"fmt\"\n\t\"os\"\n\n\t\"github.com/x/y\"\n)\n\nfunc main() {}\n");
        assert_eq!((at, n), (23, 11));
        let (out, ..) = add_import(text, "strings").unwrap();
        assert!(out.contains("\t\"os\"\n\t\"strings\"\n\n\t\"github.com/x/y\""));
        let (out, ..) = add_import(text, "github.com/a/b").unwrap();
        assert!(out.contains("\n\n\t\"github.com/a/b\"\n\t\"github.com/x/y\"\n)"));
        assert!(add_import(text, "fmt").is_none());
    }

    #[test]
    fn adds_a_new_group_for_the_other_kind() {
        let text = "package main\n\nimport (\n\t\"fmt\"\n)\n";
        let (out, ..) = add_import(text, "github.com/x/y").unwrap();
        assert_eq!(out, "package main\n\nimport (\n\t\"fmt\"\n\n\t\"github.com/x/y\"\n)\n");
        let text = "package main\n\nimport (\n\t\"github.com/x/y\"\n)\n";
        let (out, ..) = add_import(text, "fmt").unwrap();
        assert_eq!(out, "package main\n\nimport (\n\t\"fmt\"\n\n\t\"github.com/x/y\"\n)\n");
    }

    #[test]
    fn turns_a_single_import_into_a_block_and_handles_no_imports() {
        let (out, ..) = add_import("package main\n\nimport \"fmt\"\n\nfunc main() {}\n", "context").unwrap();
        assert_eq!(out, "package main\n\nimport (\n\t\"context\"\n\t\"fmt\"\n)\n\nfunc main() {}\n");
        let (out, at, n) = add_import("package main\n\nfunc main() {}\n", "context").unwrap();
        assert_eq!(out, "package main\n\nimport \"context\"\n\nfunc main() {}\n");
        assert_eq!((at, n), (12, 18));
    }

    #[test]
    fn lists_imports_with_aliases() {
        let text = "package a\n\nimport x \"fmt\"\nimport (\n\t_ \"embed\"\n\tm `math`\n)\n\nfunc f() {}\nimport \"late\"\n";
        assert_eq!(imports(text), ["fmt", "embed", "math"]);
    }

    #[test]
    fn std_list_drops_internal_and_groups_by_name() {
        let map = parse_std_list("rand crypto/rand\nrand math/rand\nrand crypto/internal/rand\nmain cmd/go\ncontext context\nhttp net/http\n");
        assert_eq!(map["rand"], ["crypto/rand", "math/rand"]);
        assert_eq!(map["context"], ["context"]);
        assert!(!map.contains_key("main"));
    }

    #[test]
    fn finds_undefined_package_selectors_only() {
        let text = "package main\n\nfunc main() {\n\tctx := context.Background()\n\tx := foo\n\t_ = a.rand\n}\n";
        let diag = |line: u32, col: u32, name: &str| Diagnostic {
            line,
            col,
            end: (line, col + name.len() as u32),
            severity: crate::lsp::Severity::Error,
            message: format!("undefined: {name}"),
            raw: serde_json::json!({ "code": "UndeclaredName" }),
        };
        let found = missing_packages(text, &[diag(3, 8, "context"), diag(4, 6, "foo"), diag(5, 7, "rand")]);
        assert_eq!(found, [("context".to_owned(), 36)]);
    }
}
