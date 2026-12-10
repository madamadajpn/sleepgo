//! Syntax highlighting for the non-Go files of a Go project, like GoLand's
//! bundled languages: YAML, JSON, Markdown, Dockerfile, Makefile, shell,
//! go.mod/go.sum, SQL, TOML/INI/.properties/.env, XML/HTML, JavaScript/
//! TypeScript, Protobuf, .gitignore, .http requests, CSS, Terraform/HCL,
//! GraphQL and diffs. A small configurable lexer; no extra grammars needed.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;

use eframe::egui::text::LayoutJob;
use eframe::egui::FontId;

use crate::highlight::{self, Decor, Kind};
use crate::theme;

type Spans = Vec<(usize, usize, Kind)>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lang {
    Yaml,
    Json,
    Markdown,
    Dockerfile,
    Makefile,
    Shell,
    GoMod,
    GoSum,
    Sql,
    Ini,
    Xml,
    JavaScript,
    Proto,
    Ignore,
    Http,
    Css,
    Hcl,
    GraphQl,
    Diff,
}

impl Lang {
    /// The language of a file, from its name, like GoLand's file type associations.
    pub fn for_path(path: &Path) -> Option<Lang> {
        let name = path.file_name()?.to_string_lossy().to_lowercase();
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        Some(match (name.as_str(), ext.as_str()) {
            ("go.mod" | "go.work", _) => Lang::GoMod,
            ("go.sum" | "go.work.sum", _) => Lang::GoSum,
            (n, _) if n == "dockerfile" || n.starts_with("dockerfile.") || n.ends_with(".dockerfile") => Lang::Dockerfile,
            ("makefile" | "gnumakefile", _) | (_, "mk") => Lang::Makefile,
            (".gitignore" | ".dockerignore" | ".helmignore" | ".npmignore" | ".gcloudignore", _) => Lang::Ignore,
            (".env" | ".editorconfig" | ".gitconfig" | ".gitattributes" | ".npmrc", _) => Lang::Ini,
            (n, _) if n.starts_with(".env.") => Lang::Ini,
            (_, "yaml" | "yml") => Lang::Yaml,
            (_, "json" | "jsonc" | "json5") => Lang::Json,
            (_, "md" | "markdown") => Lang::Markdown,
            (_, "sh" | "bash" | "zsh" | "command") => Lang::Shell,
            (_, "sql") => Lang::Sql,
            (_, "toml" | "ini" | "cfg" | "conf" | "properties" | "env") => Lang::Ini,
            (_, "xml" | "html" | "htm" | "xhtml" | "svg" | "plist" | "xsd" | "tmpl" | "gohtml") => Lang::Xml,
            (_, "js" | "mjs" | "cjs" | "jsx" | "ts" | "tsx") => Lang::JavaScript,
            (_, "proto") => Lang::Proto,
            (_, "http" | "rest") => Lang::Http,
            (_, "css" | "scss" | "less") => Lang::Css,
            (_, "tf" | "tfvars" | "hcl") => Lang::Hcl,
            (_, "graphql" | "gql" | "graphqls") => Lang::GraphQl,
            (_, "diff" | "patch") => Lang::Diff,
            _ => return None,
        })
    }
}

/// Lexer settings of a C-like/script-like language.
struct Def {
    line_comments: &'static [&'static str],
    block_comment: Option<(&'static str, &'static str)>,
    quotes: &'static [char],
    keywords: &'static [&'static str],
    /// Keywords match case-insensitively (SQL, Dockerfile).
    ignore_case: bool,
    builtins: &'static [&'static str],
    /// `$VAR`, `${VAR}`, `$(VAR)`.
    variables: bool,
    /// The first word of a line before `=`/`:` is a key (INI, .env, Makefile).
    keys: bool,
    /// `[section]` lines.
    sections: bool,
    /// Keywords only count as the first word of a line (Dockerfile instructions).
    keywords_at_line_start: bool,
    /// `name(` is a call.
    calls: bool,
    /// `v1.2.3` module versions are numbers (go.mod).
    versions: bool,
}

const NONE: &[&str] = &[];

fn def(lang: Lang) -> Def {
    let base = Def {
        line_comments: NONE,
        block_comment: None,
        quotes: &['"', '\''],
        keywords: NONE,
        ignore_case: false,
        builtins: NONE,
        variables: false,
        keys: false,
        sections: false,
        keywords_at_line_start: false,
        calls: false,
        versions: false,
    };
    match lang {
        Lang::Dockerfile => Def {
            line_comments: &["#"],
            keywords: &[
                "FROM",
                "RUN",
                "CMD",
                "LABEL",
                "MAINTAINER",
                "EXPOSE",
                "ENV",
                "ADD",
                "COPY",
                "ENTRYPOINT",
                "VOLUME",
                "USER",
                "WORKDIR",
                "ARG",
                "ONBUILD",
                "STOPSIGNAL",
                "HEALTHCHECK",
                "SHELL",
                "AS",
            ],
            ignore_case: true,
            variables: true,
            keywords_at_line_start: true,
            ..base
        },
        Lang::Makefile => Def {
            line_comments: &["#"],
            keywords: &["ifeq", "ifneq", "ifdef", "ifndef", "else", "endif", "include", "-include", "define", "endef", "export", "override", ".PHONY"],
            variables: true,
            keys: true,
            ..base
        },
        Lang::Shell => Def {
            line_comments: &["#"],
            quotes: &['"', '\'', '`'],
            keywords: &[
                "if", "then", "else", "elif", "fi", "for", "while", "until", "do", "done", "case", "esac", "in", "function", "return", "export", "local",
                "readonly", "set", "unset", "source", "exit", "break", "continue",
            ],
            builtins: &["echo", "cd", "printf", "read", "test", "true", "false", "eval", "exec", "trap", "shift"],
            variables: true,
            ..base
        },
        Lang::GoMod => Def {
            line_comments: &["//"],
            keywords: &["module", "go", "require", "replace", "exclude", "retract", "toolchain", "godebug", "use"],
            keywords_at_line_start: true,
            versions: true,
            ..base
        },
        Lang::Sql => Def {
            line_comments: &["--", "#"],
            block_comment: Some(("/*", "*/")),
            quotes: &['\'', '"', '`'],
            keywords: &[
                "select",
                "from",
                "where",
                "and",
                "or",
                "not",
                "insert",
                "into",
                "values",
                "update",
                "set",
                "delete",
                "create",
                "table",
                "drop",
                "alter",
                "add",
                "column",
                "index",
                "primary",
                "key",
                "foreign",
                "references",
                "join",
                "left",
                "right",
                "inner",
                "outer",
                "on",
                "as",
                "group",
                "by",
                "order",
                "having",
                "limit",
                "offset",
                "union",
                "all",
                "distinct",
                "case",
                "when",
                "then",
                "else",
                "end",
                "null",
                "is",
                "in",
                "like",
                "between",
                "exists",
                "default",
                "unique",
                "constraint",
                "if",
                "begin",
                "commit",
                "rollback",
                "transaction",
                "view",
                "with",
                "returning",
                "asc",
                "desc",
                "cascade",
                "true",
                "false",
            ],
            ignore_case: true,
            builtins: &[
                "int",
                "integer",
                "bigint",
                "smallint",
                "varchar",
                "char",
                "text",
                "boolean",
                "bool",
                "date",
                "timestamp",
                "timestamptz",
                "numeric",
                "decimal",
                "float",
                "double",
                "serial",
                "bigserial",
                "uuid",
                "json",
                "jsonb",
                "count",
                "sum",
                "avg",
                "min",
                "max",
                "now",
                "coalesce",
            ],
            calls: true,
            ..base
        },
        Lang::Ini => {
            Def { line_comments: &["#", ";"], keywords: &["true", "false", "yes", "no", "on", "off"], keys: true, sections: true, variables: true, ..base }
        }
        Lang::JavaScript => Def {
            line_comments: &["//"],
            block_comment: Some(("/*", "*/")),
            quotes: &['"', '\'', '`'],
            keywords: &[
                "const",
                "let",
                "var",
                "function",
                "return",
                "if",
                "else",
                "for",
                "while",
                "do",
                "switch",
                "case",
                "break",
                "continue",
                "new",
                "class",
                "extends",
                "import",
                "export",
                "from",
                "default",
                "async",
                "await",
                "try",
                "catch",
                "finally",
                "throw",
                "typeof",
                "instanceof",
                "in",
                "of",
                "this",
                "super",
                "interface",
                "type",
                "enum",
                "implements",
                "public",
                "private",
                "protected",
                "readonly",
                "static",
                "as",
                "true",
                "false",
                "null",
                "undefined",
                "void",
                "yield",
                "delete",
            ],
            builtins: &["string", "number", "boolean", "any", "unknown", "never", "object", "console", "Promise", "Array", "Object", "JSON", "Math"],
            calls: true,
            ..base
        },
        Lang::Proto => Def {
            line_comments: &["//"],
            block_comment: Some(("/*", "*/")),
            keywords: &[
                "syntax", "package", "import", "option", "message", "enum", "service", "rpc", "returns", "repeated", "optional", "required", "map", "oneof",
                "reserved", "extend", "stream", "public", "weak", "to", "max", "true", "false",
            ],
            builtins: &[
                "double", "float", "int32", "int64", "uint32", "uint64", "sint32", "sint64", "fixed32", "fixed64", "sfixed32", "sfixed64", "bool", "string",
                "bytes",
            ],
            ..base
        },
        Lang::Css => Def { block_comment: Some(("/*", "*/")), keywords: &["important", "media", "import", "keyframes", "supports"], keys: true, ..base },
        Lang::Hcl => Def {
            line_comments: &["#", "//"],
            block_comment: Some(("/*", "*/")),
            keywords: &[
                "resource",
                "data",
                "variable",
                "output",
                "module",
                "provider",
                "locals",
                "terraform",
                "backend",
                "for",
                "in",
                "if",
                "true",
                "false",
                "null",
                "dynamic",
                "content",
            ],
            variables: true,
            calls: true,
            ..base
        },
        Lang::GraphQl => Def {
            line_comments: &["#"],
            keywords: &[
                "type",
                "query",
                "mutation",
                "subscription",
                "input",
                "enum",
                "fragment",
                "on",
                "schema",
                "interface",
                "union",
                "scalar",
                "directive",
                "extend",
                "implements",
                "true",
                "false",
                "null",
            ],
            builtins: &["ID", "String", "Int", "Float", "Boolean"],
            ..base
        },
        _ => base,
    }
}

fn starts(chars: &[char], i: usize, s: &str) -> bool {
    (i..).zip(s.chars()).all(|(k, c)| chars.get(k) == Some(&c))
}

/// Char offsets → byte offsets for the spans.
struct Bytes(Vec<usize>);

impl Bytes {
    fn new(text: &str) -> Self {
        let mut v: Vec<usize> = text.char_indices().map(|(b, _)| b).collect();
        v.push(text.len());
        Bytes(v)
    }

    fn span(&self, a: usize, b: usize, kind: Kind) -> (usize, usize, Kind) {
        (self.0[a], self.0[b.min(self.0.len() - 1)], kind)
    }
}

fn lex(text: &str, d: &Def) -> Spans {
    let chars: Vec<char> = text.chars().collect();
    let bytes = Bytes::new(text);
    let mut out = Vec::new();
    let mut i = 0;
    let mut first_word = true;
    while i < chars.len() {
        let c = chars[i];
        if c == '\n' {
            first_word = true;
            i += 1;
            continue;
        }
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if let Some((open, close)) = d.block_comment.filter(|(o, _)| starts(&chars, i, o)) {
            let mut k = i + open.chars().count();
            while k < chars.len() && !starts(&chars, k, close) {
                k += 1;
            }
            let end = (k + close.chars().count()).min(chars.len());
            out.push(bytes.span(i, end, Kind::Comment));
            i = end;
            continue;
        }
        if d.line_comments.iter().any(|m| starts(&chars, i, m)) && (i == 0 || !chars[i - 1].is_alphanumeric() || first_word) {
            let end = (i..chars.len()).find(|&k| chars[k] == '\n').unwrap_or(chars.len());
            out.push(bytes.span(i, end, Kind::Comment));
            i = end;
            continue;
        }
        if d.sections && first_word && c == '[' {
            let end = (i..chars.len()).find(|&k| chars[k] == ']' || chars[k] == '\n').map_or(chars.len(), |k| k + 1);
            out.push(bytes.span(i, end, Kind::Type));
            i = end;
            first_word = false;
            continue;
        }
        if d.quotes.contains(&c) {
            let mut k = i + 1;
            while k < chars.len() && chars[k] != c && (c == '`' || chars[k] != '\n') {
                k += if chars[k] == '\\' { 2 } else { 1 };
            }
            let end = (k + 1).min(chars.len());
            out.push(bytes.span(i, end, Kind::String));
            i = end;
            first_word = false;
            continue;
        }
        if d.variables && c == '$' {
            let mut k = i + 1;
            match chars.get(k) {
                Some('{') | Some('(') => {
                    let close = if chars[k] == '{' { '}' } else { ')' };
                    while k < chars.len() && chars[k] != close && chars[k] != '\n' {
                        k += 1;
                    }
                    k += 1;
                }
                _ => {
                    while k < chars.len() && (chars[k].is_alphanumeric() || chars[k] == '_') {
                        k += 1;
                    }
                }
            }
            let end = k.min(chars.len());
            out.push(bytes.span(i, end, Kind::Builtin));
            i = end.max(i + 1);
            continue;
        }
        if c.is_ascii_digit() && (i == 0 || !(chars[i - 1].is_alphanumeric() || chars[i - 1] == '_')) {
            let mut k = i;
            while k < chars.len() && (chars[k].is_ascii_alphanumeric() || chars[k] == '.' || chars[k] == '_') {
                k += 1;
            }
            out.push(bytes.span(i, k, Kind::Number));
            i = k;
            first_word = false;
            continue;
        }
        if c.is_alphabetic() || c == '_' || c == '.' || c == '-' && first_word {
            let mut k = i + 1;
            while k < chars.len() && (chars[k].is_alphanumeric() || matches!(chars[k], '_' | '-' | '.')) {
                k += 1;
            }
            let word: String = chars[i..k].iter().collect();
            let next = (k..chars.len()).map(|n| chars[n]).find(|ch| *ch != ' ' && *ch != '\t');
            let is_kw = d.keywords.iter().any(|kw| if d.ignore_case { kw.eq_ignore_ascii_case(&word) } else { *kw == word });
            let version = d.versions && word.starts_with('v') && word[1..].starts_with(|c: char| c.is_ascii_digit());
            let kind = if version {
                Some(Kind::Number)
            } else if is_kw && (!d.keywords_at_line_start || first_word) {
                Some(Kind::Keyword)
            } else if d.builtins.iter().any(|b| if d.ignore_case { b.eq_ignore_ascii_case(&word) } else { *b == word }) {
                Some(Kind::Builtin)
            } else if d.keys && first_word && matches!(next, Some('=' | ':')) {
                Some(Kind::Field)
            } else if d.calls && next == Some('(') {
                Some(Kind::Call)
            } else {
                None
            };
            if let Some(kind) = kind {
                out.push(bytes.span(i, k, kind));
            }
            i = k;
            first_word = false;
            continue;
        }
        first_word = false;
        i += 1;
    }
    out
}

/// YAML: `key:` (also after `- `), comments, strings, numbers, booleans, anchors.
fn yaml(text: &str) -> Spans {
    let bytes = Bytes::new(text);
    let mut out = Vec::new();
    let mut offset = 0;
    for line in text.split('\n') {
        let chars: Vec<char> = line.chars().collect();
        let mut i = chars.iter().take_while(|c| c.is_whitespace()).count();
        if starts(&chars, i, "---") || starts(&chars, i, "...") {
            out.push(bytes.span(offset + i, offset + i + 3, Kind::Keyword));
            offset += chars.len() + 1;
            continue;
        }
        if starts(&chars, i, "- ") {
            out.push(bytes.span(offset + i, offset + i + 1, Kind::Keyword));
            i += 2;
        }
        // A key ends at the first ": " (or a line-ending colon) outside quotes.
        if chars.get(i).is_some_and(|c| *c != '#') {
            let key_end = (i..chars.len()).find(|&k| chars[k] == ':' && (k + 1 == chars.len() || chars[k + 1] == ' '));
            let quoted_before = key_end.is_some_and(|e| chars[i..e].contains(&'#'));
            if let (Some(e), false) = (key_end, quoted_before) {
                out.push(bytes.span(offset + i, offset + e, Kind::Field));
                i = e + 1;
            }
        }
        while i < chars.len() {
            let c = chars[i];
            if c == '#' && (i == 0 || chars[i - 1].is_whitespace()) {
                out.push(bytes.span(offset + i, offset + chars.len(), Kind::Comment));
                break;
            }
            if c == '"' || c == '\'' {
                let k = (i + 1..chars.len()).find(|&k| chars[k] == c).map_or(chars.len(), |k| k + 1);
                out.push(bytes.span(offset + i, offset + k, Kind::String));
                i = k;
                continue;
            }
            if c == '&' || c == '*' || c == '!' {
                let k = (i + 1..chars.len()).find(|&k| chars[k].is_whitespace()).unwrap_or(chars.len());
                out.push(bytes.span(offset + i, offset + k, Kind::Builtin));
                i = k;
                continue;
            }
            if !c.is_whitespace() {
                let k = (i..chars.len()).find(|&k| chars[k] == ' ' && chars.get(k + 1) == Some(&'#')).unwrap_or(chars.len());
                let value: String = chars[i..k].iter().collect();
                let v = value.trim();
                let kind = if matches!(v, "true" | "false" | "null" | "~" | "yes" | "no" | "on" | "off") {
                    Some(Kind::Keyword)
                } else if v.parse::<f64>().is_ok() {
                    Some(Kind::Number)
                } else if v == "|" || v == ">" || v == "|-" || v == ">-" {
                    Some(Kind::Keyword)
                } else {
                    Some(Kind::String)
                };
                if let Some(kind) = kind {
                    out.push(bytes.span(offset + i, offset + i + v.chars().count(), kind));
                }
                i = k;
                continue;
            }
            i += 1;
        }
        offset += chars.len() + 1;
    }
    out
}

/// JSON: keys (strings before `:`) as fields, values as strings/numbers/keywords.
fn json(text: &str) -> Spans {
    let chars: Vec<char> = text.chars().collect();
    let bytes = Bytes::new(text);
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '/' && chars.get(i + 1) == Some(&'/') {
            let k = (i..chars.len()).find(|&k| chars[k] == '\n').unwrap_or(chars.len());
            out.push(bytes.span(i, k, Kind::Comment));
            i = k;
        } else if c == '"' {
            let mut k = i + 1;
            while k < chars.len() && chars[k] != '"' && chars[k] != '\n' {
                k += if chars[k] == '\\' { 2 } else { 1 };
            }
            let end = (k + 1).min(chars.len());
            let key = (end..chars.len()).map(|n| chars[n]).find(|ch| !ch.is_whitespace()) == Some(':');
            out.push(bytes.span(i, end, if key { Kind::Field } else { Kind::String }));
            i = end;
        } else if c == '-' || c.is_ascii_digit() {
            let k = (i + 1..chars.len()).find(|&k| !(chars[k].is_ascii_digit() || matches!(chars[k], '.' | 'e' | 'E' | '+' | '-'))).unwrap_or(chars.len());
            out.push(bytes.span(i, k, Kind::Number));
            i = k;
        } else if c.is_alphabetic() {
            let k = (i..chars.len()).find(|&k| !chars[k].is_alphabetic()).unwrap_or(chars.len());
            out.push(bytes.span(i, k, Kind::Keyword));
            i = k;
        } else {
            i += 1;
        }
    }
    out
}

/// Markdown: headings, emphasis, code spans and fences, links, lists, quotes.
fn markdown(text: &str) -> Spans {
    let bytes = Bytes::new(text);
    let mut out = Vec::new();
    let mut offset = 0;
    let mut fence = false;
    for line in text.split('\n') {
        let chars: Vec<char> = line.chars().collect();
        let n = chars.len();
        let t = line.trim_start();
        let indent = n - t.chars().count();
        if t.starts_with("```") || t.starts_with("~~~") {
            fence = !fence;
            out.push(bytes.span(offset, offset + n, Kind::Comment));
        } else if fence {
            out.push(bytes.span(offset, offset + n, Kind::String));
        } else if t.starts_with('#') {
            out.push(bytes.span(offset, offset + n, Kind::Keyword));
        } else if t.starts_with('>') {
            out.push(bytes.span(offset, offset + n, Kind::Comment));
        } else {
            let mut i = 0;
            if t.starts_with("- ") || t.starts_with("* ") || t.starts_with("+ ") {
                out.push(bytes.span(offset + indent, offset + indent + 1, Kind::Keyword));
                i = indent + 2;
            }
            while i < n {
                let c = chars[i];
                if c == '`' {
                    let k = (i + 1..n).find(|&k| chars[k] == '`').map_or(n, |k| k + 1);
                    out.push(bytes.span(offset + i, offset + k, Kind::String));
                    i = k;
                } else if (c == '*' || c == '_') && chars.get(i + 1) == Some(&c) {
                    let k = (i + 2..n.saturating_sub(1)).find(|&k| chars[k] == c && chars[k + 1] == c).map_or(n, |k| k + 2);
                    out.push(bytes.span(offset + i, offset + k, Kind::Function));
                    i = k;
                } else if c == '[' {
                    match (i + 1..n).find(|&k| chars[k] == ']') {
                        Some(close) if chars.get(close + 1) == Some(&'(') => {
                            let end = (close + 2..n).find(|&k| chars[k] == ')').map_or(n, |k| k + 1);
                            out.push(bytes.span(offset + i, offset + close + 1, Kind::Type));
                            out.push(bytes.span(offset + close + 1, offset + end, Kind::String));
                            i = end;
                        }
                        _ => i += 1,
                    }
                } else {
                    i += 1;
                }
            }
        }
        offset += n + 1;
    }
    out
}

/// XML/HTML: tags, attributes, attribute values, comments, entities.
fn xml(text: &str) -> Spans {
    let chars: Vec<char> = text.chars().collect();
    let bytes = Bytes::new(text);
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if starts(&chars, i, "<!--") {
            let k = (i..chars.len()).find(|&k| starts(&chars, k, "-->")).map_or(chars.len(), |k| k + 3);
            out.push(bytes.span(i, k, Kind::Comment));
            i = k;
        } else if chars[i] == '<' {
            // Tag name, then attributes up to '>'.
            let mut k = i + 1;
            while k < chars.len() && matches!(chars[k], '/' | '!' | '?') {
                k += 1;
            }
            let name_end = (k..chars.len()).find(|&n| !(chars[n].is_alphanumeric() || matches!(chars[n], ':' | '-' | '_' | '.'))).unwrap_or(chars.len());
            out.push(bytes.span(i, name_end, Kind::Keyword));
            k = name_end;
            while k < chars.len() && chars[k] != '>' {
                let c = chars[k];
                if c == '"' || c == '\'' {
                    let e = (k + 1..chars.len()).find(|&n| chars[n] == c).map_or(chars.len(), |n| n + 1);
                    out.push(bytes.span(k, e, Kind::String));
                    k = e;
                } else if c.is_alphabetic() {
                    let e = (k..chars.len()).find(|&n| !(chars[n].is_alphanumeric() || matches!(chars[n], ':' | '-' | '_'))).unwrap_or(chars.len());
                    out.push(bytes.span(k, e, Kind::Field));
                    k = e;
                } else {
                    k += 1;
                }
            }
            if k < chars.len() {
                out.push(bytes.span(k.saturating_sub(usize::from(chars[k - 1] == '/')), k + 1, Kind::Keyword));
            }
            i = k + 1;
        } else if chars[i] == '&' {
            let k = (i..chars.len().min(i + 12)).find(|&k| chars[k] == ';').map_or(i + 1, |k| k + 1);
            out.push(bytes.span(i, k, Kind::Builtin));
            i = k;
        } else {
            i += 1;
        }
    }
    out
}

/// One kind per line: by its first characters.
fn by_line(text: &str, kind_of: impl Fn(&str) -> Option<Kind>) -> Spans {
    let mut out = Vec::new();
    let mut offset = 0;
    for line in text.split('\n') {
        if let Some(kind) = kind_of(line) {
            out.push((offset, offset + line.len(), kind));
        }
        offset += line.len() + 1;
    }
    out
}

/// .http requests: methods, URLs, headers, `###` separators, comments, JSON bodies.
fn http(text: &str) -> Spans {
    const METHODS: [&str; 9] = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS", "TRACE", "CONNECT"];
    let mut out = Vec::new();
    let mut offset = 0;
    for line in text.split('\n') {
        let t = line.trim_start();
        let lead = line.len() - t.len();
        if t.starts_with("###") || t.starts_with('#') || t.starts_with("//") {
            out.push((offset, offset + line.len(), Kind::Comment));
        } else if let Some(m) = METHODS.iter().find(|m| t.starts_with(&format!("{m} "))) {
            out.push((offset + lead, offset + lead + m.len(), Kind::Keyword));
            out.push((offset + lead + m.len() + 1, offset + line.len(), Kind::String));
        } else if let Some(colon) = t.find(':').filter(|&c| c > 0 && t[..c].chars().all(|ch| ch.is_alphanumeric() || ch == '-')) {
            out.push((offset + lead, offset + lead + colon, Kind::Field));
        } else {
            out.extend(json(line).into_iter().map(|(a, b, k)| (offset + a, offset + b, k)));
        }
        offset += line.len() + 1;
    }
    out
}

/// go.sum: module path, version, hash.
fn go_sum(text: &str) -> Spans {
    let mut out = Vec::new();
    let mut offset = 0;
    for line in text.split('\n') {
        let mut pos = 0;
        for (n, word) in line.split(' ').enumerate() {
            let kind = match n {
                1 => Some(Kind::Number),
                2 => Some(Kind::String),
                _ => None,
            };
            if let Some(kind) = kind {
                out.push((offset + pos, offset + pos + word.len(), kind));
            }
            pos += word.len() + 1;
        }
        offset += line.len() + 1;
    }
    out
}

pub fn spans(lang: Lang, text: &str) -> Spans {
    let mut spans = match lang {
        Lang::Yaml => yaml(text),
        Lang::Json => json(text),
        Lang::Markdown => markdown(text),
        Lang::Xml => xml(text),
        Lang::Http => http(text),
        Lang::GoSum => go_sum(text),
        Lang::Ignore => by_line(text, |l| {
            let t = l.trim_start();
            if t.starts_with('#') {
                Some(Kind::Comment)
            } else if t.starts_with('!') {
                Some(Kind::Keyword)
            } else {
                None
            }
        }),
        Lang::Diff => by_line(text, |l| {
            if l.starts_with("+++") || l.starts_with("---") || l.starts_with("diff ") || l.starts_with("index ") {
                Some(Kind::Keyword)
            } else if l.starts_with("@@") {
                Some(Kind::Comment)
            } else if l.starts_with('+') {
                Some(Kind::String)
            } else if l.starts_with('-') {
                Some(Kind::Number)
            } else {
                None
            }
        }),
        _ => lex(text, &def(lang)),
    };
    spans.retain(|s| s.0 < s.1);
    spans.sort_by_key(|s| s.0);
    // Overlaps (a value inside a comment, …): keep the first.
    let mut end = 0;
    spans.retain(|s| {
        let keep = s.0 >= end;
        if keep {
            end = s.1;
        }
        keep
    });
    spans
}

/// A cached highlighter for one non-Go file.
pub struct LangHighlighter {
    pub lang: Lang,
    cache: Option<(u64, LayoutJob)>,
}

impl LangHighlighter {
    pub fn new(lang: Lang) -> Self {
        Self { lang, cache: None }
    }

    pub fn layout(&mut self, text: &str, font: FontId, decor: &Decor) -> LayoutJob {
        let mut h = DefaultHasher::new();
        (text, decor, theme::is_light(), font.size.to_bits()).hash(&mut h);
        let key = h.finish();
        if let Some((k, job)) = &self.cache {
            if *k == key {
                return job.clone();
            }
        }
        let job = highlight::job_with_spans(text, &spans(self.lang, text), &font, decor);
        self.cache = Some((key, job.clone()));
        job
    }
}

/// Highlighted layout for any file: Go through tree-sitter, others through this module.
pub fn layout_any(path: &Path, text: &str, font: FontId, decor: &Decor, go: &mut Option<crate::highlight::Highlighter>) -> LayoutJob {
    if path.extension().is_some_and(|e| e == "go") {
        return go.get_or_insert_with(crate::highlight::Highlighter::new).layout(text, font, decor);
    }
    match Lang::for_path(path) {
        Some(lang) => highlight::job_with_spans(text, &spans(lang, text), &font, decor),
        None => highlight::plain(text, font, decor),
    }
}

/// Highlight spans for any file (see `layout_any`).
pub fn spans_any(path: &Path, text: &str, go: &mut Option<crate::highlight::Highlighter>) -> Spans {
    if path.extension().is_some_and(|e| e == "go") {
        return go.get_or_insert_with(crate::highlight::Highlighter::new).spans(text);
    }
    Lang::for_path(path).map(|lang| spans(lang, text)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(lang: Lang, text: &str) -> Vec<(String, Kind)> {
        spans(lang, text).into_iter().map(|(a, b, k)| (text[a..b].to_owned(), k)).collect()
    }

    #[test]
    fn detects_languages() {
        let l = |p: &str| Lang::for_path(Path::new(p));
        assert_eq!(l("a/config.yaml"), Some(Lang::Yaml));
        assert_eq!(l("Dockerfile"), Some(Lang::Dockerfile));
        assert_eq!(l("build/api.Dockerfile"), Some(Lang::Dockerfile));
        assert_eq!(l(".gitignore"), Some(Lang::Ignore));
        assert_eq!(l("go.mod"), Some(Lang::GoMod));
        assert_eq!(l(".env.local"), Some(Lang::Ini));
        assert_eq!(l("Makefile"), Some(Lang::Makefile));
        assert_eq!(l("main.go"), None);
    }

    #[test]
    fn highlights_yaml_json_and_dockerfile() {
        assert_eq!(
            kinds(Lang::Yaml, "server:\n  port: 8080 # p\n  name: \"api\"\n  debug: true"),
            [
                ("server".into(), Kind::Field),
                ("port".into(), Kind::Field),
                ("8080".into(), Kind::Number),
                ("# p".into(), Kind::Comment),
                ("name".into(), Kind::Field),
                ("\"api\"".into(), Kind::String),
                ("debug".into(), Kind::Field),
                ("true".into(), Kind::Keyword)
            ]
        );
        assert_eq!(
            kinds(Lang::Json, r#"{"a": 1, "b": "x", "c": null}"#),
            [
                ("\"a\"".into(), Kind::Field),
                ("1".into(), Kind::Number),
                ("\"b\"".into(), Kind::Field),
                ("\"x\"".into(), Kind::String),
                ("\"c\"".into(), Kind::Field),
                ("null".into(), Kind::Keyword)
            ]
        );
        let docker = kinds(Lang::Dockerfile, "FROM golang:1.23 AS build\n# c\nRUN go build -o /app $FLAGS");
        assert!(docker.contains(&("FROM".into(), Kind::Keyword)));
        assert!(docker.contains(&("RUN".into(), Kind::Keyword)));
        assert!(docker.contains(&("# c".into(), Kind::Comment)));
        assert!(docker.contains(&("$FLAGS".into(), Kind::Builtin)));
        assert!(!docker.contains(&("build".into(), Kind::Keyword)));
    }

    #[test]
    fn highlights_gomod_sql_ini_and_markdown() {
        let m = kinds(Lang::GoMod, "module x\n\ngo 1.23\n\nrequire github.com/a/b v1.2.3 // indirect");
        assert!(m.contains(&("module".into(), Kind::Keyword)));
        assert!(m.contains(&("require".into(), Kind::Keyword)));
        assert!(m.contains(&("// indirect".into(), Kind::Comment)));
        assert!(m.contains(&("v1.2.3".into(), Kind::Number)));
        let s = kinds(Lang::Sql, "SELECT id FROM users WHERE name = 'x' -- c");
        assert!(s.contains(&("SELECT".into(), Kind::Keyword)));
        assert!(s.contains(&("'x'".into(), Kind::String)));
        assert!(s.contains(&("-- c".into(), Kind::Comment)));
        let ini = kinds(Lang::Ini, "[db]\nHOST=localhost\n# c");
        assert_eq!(ini[0], ("[db]".into(), Kind::Type));
        assert_eq!(ini[1], ("HOST".into(), Kind::Field));
        let md = kinds(Lang::Markdown, "# Title\nSome `code` and **bold**.\n```go\nx := 1\n```");
        assert_eq!(md[0], ("# Title".into(), Kind::Keyword));
        assert!(md.contains(&("`code`".into(), Kind::String)));
        assert!(md.contains(&("**bold**".into(), Kind::Function)));
        assert!(md.contains(&("x := 1".into(), Kind::String)));
    }
}
