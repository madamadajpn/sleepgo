use std::hash::{DefaultHasher, Hash, Hasher};

use eframe::egui::text::LayoutJob;
use eframe::egui::{Color32, FontId, TextFormat};

use crate::theme;
use tree_sitter::{Node, Parser};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Plain,
    Keyword,
    String,
    Number,
    Comment,
    /// Type names and references.
    Type,
    /// Function and method declarations.
    Function,
    /// Function and method calls.
    Call,
    /// Predeclared identifiers: `len`, `string`, `nil`, `true`, `iota`, ...
    Builtin,
    /// Struct fields and selected fields.
    Field,
    /// Imported package names.
    Package,
    /// A method receiver and its uses in the method.
    Receiver,
}

fn color(kind: Kind) -> Color32 {
    match kind {
        Kind::Plain => theme::p().editor_text,
        Kind::Keyword => theme::p().keyword,
        Kind::String => theme::p().string,
        Kind::Number => theme::p().number,
        Kind::Comment => theme::p().comment,
        Kind::Type => theme::p().type_reference,
        Kind::Function => theme::p().function_declaration,
        Kind::Call => theme::p().function_call,
        Kind::Builtin => theme::p().builtin,
        Kind::Field => theme::p().field,
        Kind::Package => theme::p().package,
        Kind::Receiver => theme::p().receiver,
    }
}

const BUILTINS: &[&str] = &[
    "any",
    "bool",
    "byte",
    "comparable",
    "complex64",
    "complex128",
    "error",
    "float32",
    "float64",
    "int",
    "int8",
    "int16",
    "int32",
    "int64",
    "rune",
    "string",
    "uint",
    "uint8",
    "uint16",
    "uint32",
    "uint64",
    "uintptr",
    "true",
    "false",
    "iota",
    "nil",
    "append",
    "cap",
    "clear",
    "close",
    "complex",
    "copy",
    "delete",
    "imag",
    "len",
    "make",
    "max",
    "min",
    "new",
    "panic",
    "print",
    "println",
    "real",
    "recover",
];

/// Editor decorations that change the layout but not the text.
#[derive(Default, Hash)]
pub struct Decor {
    /// Inlay-hint gaps: (byte offset, width in points × 100) before the char at that offset.
    pub gaps: Vec<(usize, u32)>,
    /// Folded byte ranges, each made of whole lines including their newline.
    pub hidden: Vec<(usize, usize)>,
}

/// `(start_byte, end_byte, kind)` spans of highlighted tokens.
type Spans = Vec<(usize, usize, Kind)>;

/// Go syntax highlighter backed by tree-sitter. Caches the last parse and layout
/// so egui can call it every frame without reparsing unchanged text.
pub struct Highlighter {
    parser: Parser,
    spans: Option<(u64, Spans)>,
    cache: Option<(u64, LayoutJob)>,
}

impl Highlighter {
    pub fn new() -> Self {
        let mut parser = Parser::new();
        parser.set_language(&tree_sitter_go::LANGUAGE.into()).expect("tree-sitter-go grammar is incompatible");
        Self { parser, spans: None, cache: None }
    }

    pub fn layout(&mut self, text: &str, font: FontId, decor: &Decor) -> LayoutJob {
        let text_hash = hash(&text);
        let hash = hash(&(text_hash, decor, theme::is_light()));
        if let Some((cached, job)) = &self.cache {
            if *cached == hash {
                return job.clone();
            }
        }
        if self.spans.as_ref().is_none_or(|(h, _)| *h != text_hash) {
            let spans = self.spans(text);
            self.spans = Some((text_hash, spans));
        }
        let spans = self.spans.as_ref().map(|(_, s)| s.as_slice()).unwrap_or_default();
        let job = build_job(text, spans, &font, decor);
        self.cache = Some((hash, job.clone()));
        job
    }

    /// Non-overlapping `(start_byte, end_byte, kind)` spans in source order.
    pub fn spans(&mut self, text: &str) -> Spans {
        let Some(tree) = self.parser.parse(text, None) else {
            return Vec::new();
        };
        let root = tree.root_node();
        let mut ctx = Context { src: text.as_bytes(), packages: imported_packages(root, text.as_bytes()), receiver: None };
        let mut out = Vec::new();
        collect(root, &mut ctx, &mut out);
        out
    }
}

/// Zero-based `(first, last)` lines of top-level declarations (funcs, methods,
/// types, vars, consts), for Code Vision.
pub fn declarations(text: &str) -> Vec<(u32, u32)> {
    let mut parser = Parser::new();
    if parser.set_language(&tree_sitter_go::LANGUAGE.into()).is_err() {
        return Vec::new();
    }
    let Some(tree) = parser.parse(text, None) else {
        return Vec::new();
    };
    let root = tree.root_node();
    let mut cursor = root.walk();
    root.children(&mut cursor)
        .filter(|n| matches!(n.kind(), "function_declaration" | "method_declaration" | "type_declaration" | "var_declaration" | "const_declaration"))
        .map(|n| (n.start_position().row as u32, n.end_position().row as u32))
        .collect()
}

/// A name that can carry GoLand's implementation gutter icon: interface types
/// and their methods ("has implementations", ↓), other types and methods
/// with a receiver ("implements", ↑).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImplCandidate {
    /// Byte offset of the name.
    pub byte: usize,
    pub line: u32,
    pub down: bool,
}

pub fn impl_candidates(text: &str) -> Vec<ImplCandidate> {
    let mut parser = Parser::new();
    if parser.set_language(&tree_sitter_go::LANGUAGE.into()).is_err() {
        return Vec::new();
    }
    let Some(tree) = parser.parse(text, None) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let push = |out: &mut Vec<ImplCandidate>, n: Node, down: bool| {
        out.push(ImplCandidate { byte: n.start_byte(), line: n.start_position().row as u32, down });
    };
    let root = tree.root_node();
    let mut cursor = root.walk();
    for decl in root.children(&mut cursor) {
        match decl.kind() {
            "type_declaration" => {
                let mut c = decl.walk();
                for spec in decl.children(&mut c).filter(|n| n.kind() == "type_spec") {
                    let (Some(name), Some(ty)) = (spec.child_by_field_name("name"), spec.child_by_field_name("type")) else {
                        continue;
                    };
                    let interface = ty.kind() == "interface_type";
                    push(&mut out, name, interface);
                    if interface {
                        let mut m = ty.walk();
                        for method in ty.children(&mut m).filter(|n| n.kind() == "method_elem") {
                            if let Some(n) = method.child_by_field_name("name") {
                                push(&mut out, n, true);
                            }
                        }
                    }
                }
            }
            "method_declaration" => {
                if let Some(n) = decl.child_by_field_name("name") {
                    push(&mut out, n, false);
                }
            }
            _ => {}
        }
    }
    out
}

/// Names that get GoLand's Code Vision ("3 usages  1 implementation"): funcs,
/// methods, types and interface methods. `interface` marks interfaces and their
/// methods, which also show their implementation count.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VisionName {
    pub byte: usize,
    pub line: u32,
    pub interface: bool,
}

pub fn vision_names(text: &str) -> Vec<VisionName> {
    let mut parser = Parser::new();
    if parser.set_language(&tree_sitter_go::LANGUAGE.into()).is_err() {
        return Vec::new();
    }
    let Some(tree) = parser.parse(text, None) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let push = |out: &mut Vec<VisionName>, n: Node, interface: bool| {
        out.push(VisionName { byte: n.start_byte(), line: n.start_position().row as u32, interface });
    };
    let root = tree.root_node();
    let mut cursor = root.walk();
    for decl in root.children(&mut cursor) {
        match decl.kind() {
            "function_declaration" | "method_declaration" => {
                if let Some(n) = decl.child_by_field_name("name") {
                    push(&mut out, n, false);
                }
            }
            "type_declaration" => {
                let mut c = decl.walk();
                for spec in decl.children(&mut c).filter(|n| n.kind() == "type_spec") {
                    let (Some(name), Some(ty)) = (spec.child_by_field_name("name"), spec.child_by_field_name("type")) else {
                        continue;
                    };
                    let interface = ty.kind() == "interface_type";
                    push(&mut out, name, interface);
                    if interface {
                        let mut m = ty.walk();
                        for method in ty.children(&mut m).filter(|n| n.kind() == "method_elem") {
                            if let Some(n) = method.child_by_field_name("name") {
                                push(&mut out, n, true);
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
    out
}

pub fn plain(text: &str, font: FontId, decor: &Decor) -> LayoutJob {
    build_job(text, &[], &font, decor)
}

#[cfg(test)]
mod decl_tests {
    #[test]
    fn finds_top_level_declarations() {
        let src = "package a\n\n// F does it.\nfunc F() {\n\treturn\n}\n\ntype T struct {\n\tx int\n}\n";
        assert_eq!(super::declarations(src), [(3, 5), (7, 9)]);
    }

    #[test]
    fn finds_code_vision_names() {
        let src = "package a\n\ntype S interface {\n\tRun() error\n}\n\nfunc F() {}\n\nfunc (t T) Run() error { return nil }\n";
        let v: Vec<(u32, bool)> = super::vision_names(src).iter().map(|c| (c.line, c.interface)).collect();
        assert_eq!(v, [(2, true), (3, true), (6, false), (8, false)]);
    }

    #[test]
    fn finds_implementation_candidates() {
        let src = "package a\n\ntype S interface {\n\tRun() error\n}\n\ntype T struct{}\n\nfunc (t T) Run() error { return nil }\n";
        let c: Vec<(u32, bool)> = super::impl_candidates(src).iter().map(|c| (c.line, c.down)).collect();
        assert_eq!(c, [(2, true), (3, true), (6, false), (8, false)]);
    }
}

fn hash(value: &impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

/// Names of the declarations enclosing `byte`, outermost first (for breadcrumbs).
pub fn scope_path(text: &str, byte: usize) -> Vec<String> {
    let mut parser = Parser::new();
    if parser.set_language(&tree_sitter_go::LANGUAGE.into()).is_err() {
        return Vec::new();
    }
    let Some(tree) = parser.parse(text, None) else {
        return Vec::new();
    };
    let Some(mut node) = tree.root_node().descendant_for_byte_range(byte, byte) else {
        return Vec::new();
    };
    let mut names = Vec::new();
    loop {
        if matches!(node.kind(), "function_declaration" | "method_declaration" | "type_spec") {
            if let Some(name) = node.child_by_field_name("name").and_then(|n| n.utf8_text(text.as_bytes()).ok()) {
                let receiver = (node.kind() == "method_declaration")
                    .then(|| node.child_by_field_name("receiver"))
                    .flatten()
                    .and_then(|r| receiver_type(r, text.as_bytes()));
                names.push(match receiver {
                    Some(t) => format!("{t}.{name}"),
                    None => name.to_owned(),
                });
            }
        }
        match node.parent() {
            Some(parent) => node = parent,
            None => break,
        }
    }
    names.reverse();
    names
}

struct Context<'a> {
    src: &'a [u8],
    packages: Vec<String>,
    /// Receiver name of the method being walked.
    receiver: Option<String>,
}

/// Names under which imported packages are used: the alias, or the last path element.
fn imported_packages(root: Node, src: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if node.kind() == "import_spec" {
            let alias = node.child_by_field_name("name").and_then(|n| n.utf8_text(src).ok());
            let path = node.child_by_field_name("path").and_then(|n| n.utf8_text(src).ok()).unwrap_or_default();
            let last = path.trim_matches('"').rsplit('/').next().unwrap_or_default();
            out.push(alias.unwrap_or(last).to_owned());
            continue;
        }
        if matches!(node.kind(), "source_file" | "import_declaration" | "import_spec_list") {
            let mut cursor = node.walk();
            stack.extend(node.children(&mut cursor));
        }
    }
    out
}

fn receiver_param(receiver: Node) -> Option<Node> {
    let mut cursor = receiver.walk();
    let param = receiver.named_children(&mut cursor).find(|c| c.kind() == "parameter_declaration");
    param
}

fn receiver_type(receiver: Node, src: &[u8]) -> Option<String> {
    let ty = receiver_param(receiver)?.child_by_field_name("type")?.utf8_text(src).ok()?;
    Some(ty.trim_start_matches('*').split('[').next().unwrap_or(ty).to_owned())
}

fn receiver_name(method: Node, src: &[u8]) -> Option<String> {
    let param = receiver_param(method.child_by_field_name("receiver")?)?;
    Some(param.child_by_field_name("name")?.utf8_text(src).ok()?.to_owned())
}

fn collect(node: Node, ctx: &mut Context, out: &mut Spans) {
    if let Some(kind) = classify(node, ctx) {
        out.push((node.start_byte(), node.end_byte(), kind));
        return;
    }
    let outer = (node.kind() == "method_declaration").then(|| std::mem::replace(&mut ctx.receiver, receiver_name(node, ctx.src)));
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        collect(child, ctx, out);
    }
    if let Some(outer) = outer {
        ctx.receiver = outer;
    }
}

fn classify(node: Node, ctx: &Context) -> Option<Kind> {
    let kind = node.kind();
    if !node.is_named() {
        // Anonymous alphabetic tokens are keywords: func, package, return, ...
        return kind.chars().all(|c| c.is_ascii_alphabetic()).then_some(Kind::Keyword);
    }
    let text = || node.utf8_text(ctx.src).unwrap_or_default();
    match kind {
        "comment" => Some(Kind::Comment),
        "interpreted_string_literal" | "raw_string_literal" | "rune_literal" => Some(Kind::String),
        "int_literal" | "float_literal" | "imaginary_literal" => Some(Kind::Number),
        "true" | "false" | "nil" | "iota" => Some(Kind::Builtin),
        "package_identifier" => Some(Kind::Package),
        "type_identifier" if BUILTINS.contains(&text()) => Some(Kind::Builtin),
        "type_identifier" => Some(Kind::Type),
        "field_identifier" if is_function_name(node) => Some(if is_declaration(node) { Kind::Function } else { Kind::Call }),
        "field_identifier" => Some(Kind::Field),
        "identifier" => {
            if is_function_name(node) {
                if is_declaration(node) {
                    return Some(Kind::Function);
                }
                return Some(if BUILTINS.contains(&text()) { Kind::Builtin } else { Kind::Call });
            }
            let parent = node.parent()?;
            if parent.kind() == "selector_expression"
                && parent.child_by_field_name("operand").is_some_and(|o| o.id() == node.id())
                && ctx.packages.iter().any(|p| p == text())
            {
                return Some(Kind::Package);
            }
            (ctx.receiver.as_deref() == Some(text())).then_some(Kind::Receiver)
        }
        _ => None,
    }
}

fn is_declaration(node: Node) -> bool {
    node.parent().is_some_and(|p| matches!(p.kind(), "function_declaration" | "method_declaration" | "method_elem"))
}

fn is_function_name(node: Node) -> bool {
    let Some(parent) = node.parent() else {
        return false;
    };
    let field_is = |n: Node, field: &str, target: Node| n.child_by_field_name(field).is_some_and(|c| c.id() == target.id());
    match parent.kind() {
        "function_declaration" | "method_declaration" | "method_elem" => field_is(parent, "name", node),
        "call_expression" => field_is(parent, "function", node),
        "selector_expression" => {
            field_is(parent, "field", node) && parent.parent().is_some_and(|gp| gp.kind() == "call_expression" && field_is(gp, "function", parent))
        }
        _ => false,
    }
}

/// A layout from byte spans, for languages other than Go (see `langs`).
pub fn job_with_spans(text: &str, spans: &[(usize, usize, Kind)], font: &FontId, decor: &Decor) -> LayoutJob {
    build_job(text, spans, font, decor)
}

fn build_job(text: &str, spans: &[(usize, usize, Kind)], font: &FontId, decor: &Decor) -> LayoutJob {
    // Fill the gaps between highlighted spans with plain text.
    let mut segments = Vec::new();
    let mut pos = 0;
    for &(start, end, kind) in spans {
        if start < pos || end > text.len() {
            continue;
        }
        if start > pos {
            segments.push((pos, start, Kind::Plain));
        }
        segments.push((start, end, kind));
        pos = end;
    }
    if pos < text.len() {
        segments.push((pos, text.len(), Kind::Plain));
    }

    // Split segments wherever a hint gap or folded range begins or ends.
    let mut cuts: Vec<usize> = decor.gaps.iter().map(|g| g.0).collect();
    cuts.extend(decor.hidden.iter().flat_map(|&(a, b)| [a, b]));
    cuts.sort_unstable();
    cuts.dedup();

    let mut hidden_format = TextFormat::simple(FontId::monospace(1.0), Color32::TRANSPARENT);
    hidden_format.line_height = Some(0.0);
    let mut job = LayoutJob::default();
    for (start, end, kind) in segments {
        let inner = cuts.iter().copied().filter(|&c| c > start && c < end && text.is_char_boundary(c));
        let mut bounds: Vec<usize> = std::iter::once(start).chain(inner).collect();
        bounds.push(end);
        for w in bounds.windows(2) {
            let (a, b) = (w[0], w[1]);
            let hidden = decor.hidden.iter().any(|&(hs, he)| a >= hs && a < he);
            let format = if hidden { hidden_format.clone() } else { TextFormat::simple(font.clone(), color(kind)) };
            let gap = decor.gaps.iter().find(|g| g.0 == a).map_or(0.0, |g| g.1 as f32 / 100.0);
            job.append(&text[a..b], if hidden { 0.0 } else { gap }, format);
        }
    }
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_go_tokens() {
        let src = "package demo\n\nimport \"fmt\"\n\n// hi\ntype T struct{ n int }\n\nfunc (t *T) Get() int { return t.n }\n\nfunc main() {\n\tx := len(\"a\") + 42\n\tfmt.Println(x, nil, helper())\n}\n";
        let spans = Highlighter::new().spans(src);
        let all = |s: &str| spans.iter().filter(|(a, b, _)| &src[*a..*b] == s).map(|t| t.2).collect::<Vec<_>>();
        let find = |s: &str| all(s).first().copied();
        assert_eq!(find("package"), Some(Kind::Keyword));
        assert_eq!(find("// hi"), Some(Kind::Comment));
        assert_eq!(find("main"), Some(Kind::Function));
        assert_eq!(find("Get"), Some(Kind::Function));
        assert_eq!(find("42"), Some(Kind::Number));
        assert_eq!(find("\"a\""), Some(Kind::String));
        assert_eq!(find("fmt"), Some(Kind::Package));
        assert_eq!(find("Println"), Some(Kind::Call));
        assert_eq!(find("helper"), Some(Kind::Call));
        assert_eq!(find("len"), Some(Kind::Builtin));
        assert_eq!(find("nil"), Some(Kind::Builtin));
        assert_eq!(all("int"), [Kind::Builtin, Kind::Builtin]);
        assert_eq!(find("T"), Some(Kind::Type));
        assert_eq!(all("t"), [Kind::Receiver, Kind::Receiver]);
        assert_eq!(all("n"), [Kind::Field, Kind::Field]);
    }

    #[test]
    fn scope_paths() {
        let src = "package p\n\ntype S struct{}\n\nfunc (s *S) Run() {\n\tx := 1\n}\n";
        let at = src.find("x :=").unwrap();
        assert_eq!(scope_path(src, at), ["S.Run"]);
        assert!(scope_path(src, 3).is_empty());
    }

    #[test]
    fn layout_covers_whole_text() {
        let src = "package main\nfunc f() int { return 1 }\n";
        let job = Highlighter::new().layout(src, FontId::monospace(14.0), &Decor::default());
        assert_eq!(job.text, src);
        let decor = Decor { gaps: vec![(8, 1200)], hidden: vec![(13, 41)] };
        let job = Highlighter::new().layout(src, FontId::monospace(14.0), &decor);
        assert_eq!(job.text, src);
        assert!(job.sections.iter().any(|s| s.byte_range.start == 8 && s.leading_space == 12.0));
        assert!(job.sections.iter().filter(|s| s.byte_range.start >= 13).all(|s| s.format.line_height == Some(0.0)));
    }
}

/// Zero-based `(first, last)` line ranges that carry a Code Vision author in any file:
/// Go declarations, or the top-level blocks of other file types (YAML keys and documents,
/// JSON first-level keys, Markdown headings, Dockerfile stages, Makefile targets, shell
/// functions, proto messages, SQL statements, TOML/INI sections). Without any, the whole file.
pub fn vision_blocks(path: &std::path::Path, text: &str) -> Vec<(u32, u32)> {
    let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if ext == "go" {
        return declarations(text);
    }
    let lines: Vec<&str> = text.split('\n').collect();
    let starts: Vec<usize> = lines.iter().enumerate().filter(|(_, l)| block_start(&name, &ext, l)).map(|(i, _)| i).collect();
    let last_line = |end: usize| {
        // A block ends before the next one, without its trailing blank lines.
        let mut e = end;
        while e > 0 && lines.get(e).is_some_and(|l| l.trim().is_empty()) {
            e -= 1;
        }
        e as u32
    };
    if starts.is_empty() {
        let first = lines.iter().position(|l| !l.trim().is_empty()).unwrap_or(0);
        return if text.trim().is_empty() { Vec::new() } else { vec![(first as u32, last_line(lines.len().saturating_sub(1)))] };
    }
    starts
        .iter()
        .enumerate()
        .map(|(k, &s)| {
            let end = starts.get(k + 1).map_or(lines.len().saturating_sub(1), |n| n - 1);
            (s as u32, last_line(end).max(s as u32))
        })
        .collect()
}

fn block_start(name: &str, ext: &str, line: &str) -> bool {
    let t = line.trim_start();
    let top = t.len() == line.len();
    let word = |w: &str| t.len() > w.len() && t[..w.len()].eq_ignore_ascii_case(w) && t.as_bytes()[w.len()].is_ascii_whitespace();
    match ext {
        "yaml" | "yml" => top && !t.is_empty() && !t.starts_with('#') && !t.starts_with('-') && t.contains(':'),
        "json" => line.starts_with("  \"") && !line.starts_with("   ") || line.starts_with("\t\"") && !line.starts_with("\t\t"),
        "md" | "markdown" => t.starts_with('#') && top,
        "sh" | "bash" | "zsh" => top && (t.starts_with("function ") || t.split_whitespace().next().is_some_and(|w| w.ends_with("()"))),
        "proto" => top && ["message ", "service ", "enum ", "extend "].iter().any(|k| t.starts_with(k)),
        "sql" => top && ["create", "alter", "insert", "update", "delete", "drop", "select", "with"].iter().any(|k| word(k)),
        "toml" | "ini" | "cfg" | "conf" => top && t.starts_with('['),
        "tf" | "hcl" => top && ["resource ", "data ", "module ", "variable ", "output ", "provider ", "locals"].iter().any(|k| t.starts_with(k)),
        "http" | "rest" => t.starts_with("###"),
        _ if name == "dockerfile" || name.starts_with("dockerfile.") || ext == "dockerfile" => word("from"),
        _ if name == "makefile" || ext == "mk" => {
            top && !t.starts_with('#')
                && !t.starts_with('.')
                && t.split_once(':').is_some_and(|(a, b)| !a.contains('=') && !a.contains(' ') && !b.starts_with('='))
        }
        _ => false,
    }
}

#[cfg(test)]
mod vision_block_tests {
    use super::vision_blocks;
    use std::path::Path;

    #[test]
    fn yaml_top_level_keys() {
        let text = "apiVersion: v1\nkind: ConfigMap\ndata:\n  a: 1\n  b: 2\n\n";
        assert_eq!(vision_blocks(Path::new("cm.yaml"), text), vec![(0, 0), (1, 1), (2, 4)]);
    }

    #[test]
    fn other_files_get_one_block() {
        assert_eq!(vision_blocks(Path::new("notes.txt"), "\nhello\nworld\n"), vec![(1, 2)]);
        assert!(vision_blocks(Path::new("empty.txt"), "\n\n").is_empty());
    }

    #[test]
    fn makefile_targets_and_markdown_headings() {
        assert_eq!(vision_blocks(Path::new("Makefile"), "X := 1\nbuild:\n\tgo build\ntest: build\n\tgo test\n"), vec![(1, 2), (3, 4)]);
        assert_eq!(vision_blocks(Path::new("README.md"), "# A\ntext\n## B\nmore\n"), vec![(0, 1), (2, 3)]);
    }
}
