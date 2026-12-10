//! Live templates (`abbr` + Tab) and postfix templates (`expr.key` + Tab).
//! The abbreviations follow GoLand's template set; the bodies are SleepGo's own.
//!
//! Body syntax: `$EXPR$` is the postfix expression, `${N:text}` placeholder N
//! (Tab moves through them in order), `$N` a mirror of placeholder N, `$0` the
//! final cursor.

use tree_sitter::Parser;

use crate::textpos;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Scope {
    TopLevel,
    Statement,
    Anywhere,
}

pub struct Template {
    pub key: &'static str,
    pub description: &'static str,
    scope: Scope,
    body: &'static str,
}

const fn t(key: &'static str, description: &'static str, scope: Scope, body: &'static str) -> Template {
    Template { key, description, scope, body }
}

pub const LIVE: &[Template] = &[
    t("imports", "Imports declaration", Scope::TopLevel, "import (\n\t\"$0\"\n)"),
    t("consts", "Constants declaration", Scope::Anywhere, "const (\n\t${1:name} = ${2:value}\n)$0"),
    t("vars", "Variables declaration", Scope::Anywhere, "var (\n\t${1:name} ${2:type}\n)$0"),
    t("types", "Types declaration", Scope::Anywhere, "type (\n\t${1:Name} ${2:any}\n)$0"),
    t("p", "Package declaration", Scope::TopLevel, "package ${1:main}$0"),
    t("iota", "Iota constant declaration", Scope::Anywhere, "const (\n\t${1:Name} = iota$0\n)"),
    t("fori", "Indexed for loop", Scope::Statement, "for ${1:i} := 0; $1 < ${2:n}; $1++ {\n\t$0\n}"),
    t("forr", "For range loop", Scope::Statement, "for ${1:_}, ${2:v} := range ${3:items} {\n\t$0\n}"),
    t("printf", "printf", Scope::Statement, "fmt.Printf(\"${1:%v}\\n\", ${2:args})$0"),
    t("err", "If error", Scope::Statement, "if err != nil {\n\treturn ${1:err}$0\n}"),
    t("main", "Main function", Scope::TopLevel, "func main() {\n\t$0\n}"),
    t("init", "Init function", Scope::TopLevel, "func init() {\n\t$0\n}"),
    t("meth", "Method", Scope::TopLevel, "func (${1:r} *${2:Receiver}) ${3:Name}() {\n\t$0\n}"),
    t("test", "Test", Scope::TopLevel, "func Test${1:Name}(t *testing.T) {\n\t$0\n}"),
    t("bench", "Benchmark", Scope::TopLevel, "func Benchmark${1:Name}(b *testing.B) {\n\tfor i := 0; i < b.N; i++ {\n\t\t$0\n\t}\n}"),
    t("fuzz", "Fuzzing", Scope::TopLevel, "func Fuzz${1:Name}(f *testing.F) {\n\tf.Fuzz(func(t *testing.T, ${2:s string}) {\n\t\t$0\n\t})\n}"),
    t("map", "Map type", Scope::Anywhere, "map[${1:string}]${2:any}$0"),
    t(":", "Variable declaration :=", Scope::Statement, "${1:name} := ${2:value}$0"),
];

pub const POSTFIX: &[Template] = &[
    t("if", "if expr {}", Scope::Statement, "if $EXPR$ {\n\t$0\n}"),
    t("else", "if !expr {}", Scope::Statement, "if !$EXPR$ {\n\t$0\n}"),
    t("not", "!expr", Scope::Anywhere, "!$EXPR$$0"),
    t("nn", "if expr != nil {}", Scope::Statement, "if $EXPR$ != nil {\n\t$0\n}"),
    t("nil", "if expr == nil {}", Scope::Statement, "if $EXPR$ == nil {\n\t$0\n}"),
    t("for", "for _, v := range expr", Scope::Statement, "for _, ${1:v} := range $EXPR$ {\n\t$0\n}"),
    t("forr", "for i, v := range expr", Scope::Statement, "for ${1:i}, ${2:v} := range $EXPR$ {\n\t$0\n}"),
    t("var", "name := expr", Scope::Statement, "${1:name} := $EXPR$$0"),
    t("return", "return expr", Scope::Statement, "return $EXPR$$0"),
    t("len", "len(expr)", Scope::Anywhere, "len($EXPR$)$0"),
    t("cap", "cap(expr)", Scope::Anywhere, "cap($EXPR$)$0"),
    t("close", "close(expr)", Scope::Statement, "close($EXPR$)$0"),
    t("panic", "panic(expr)", Scope::Statement, "panic($EXPR$)$0"),
    t("print", "fmt.Printf(\"%v\\n\", expr)", Scope::Statement, "fmt.Printf(\"${1:%v}\\n\", $EXPR$)$0"),
    t("println", "fmt.Println(expr)", Scope::Statement, "fmt.Println($EXPR$)$0"),
    t("par", "(expr)", Scope::Anywhere, "($EXPR$)$0"),
    t("append", "append(expr, )", Scope::Anywhere, "append($EXPR$, $0)"),
    t("aappend", "expr = append(expr, )", Scope::Statement, "$EXPR$ = append($EXPR$, $0)"),
    t("sort", "sort.Slice(expr, ...)", Scope::Statement, "sort.Slice($EXPR$, func(i, j int) bool {\n\treturn $0\n})"),
];

/// Packages a template body may reference; their import is added afterwards.
const IMPORTING: &[&str] = &["fmt.", "sort.", "testing."];

#[derive(Debug, PartialEq)]
pub struct Expansion {
    /// Char range of the source text to replace.
    pub start: usize,
    pub end: usize,
    pub text: String,
    /// Absolute char ranges of the placeholders in Tab order; the last one is
    /// the final cursor (`$0`, or the end).
    pub stops: Vec<(usize, usize)>,
    /// (stop index, absolute char range) of each mirror.
    pub mirrors: Vec<(usize, usize, usize)>,
    pub needs_import: bool,
}

/// Expands the postfix or live template right before `cursor`, if any.
pub fn expand_at(text: &str, cursor: usize) -> Option<Expansion> {
    expand_postfix(text, cursor).or_else(|| expand_live(text, cursor))
}

/// Templates offered in the completion popup for the word `[anchor, cursor)`.
pub fn completions(text: &str, anchor: usize, cursor: usize) -> Vec<&'static Template> {
    let chars: Vec<char> = text.chars().take(cursor).collect();
    let prefix: String = chars.get(anchor..).map(|c| c.iter().collect()).unwrap_or_default();
    if anchor > 0 && chars.get(anchor - 1) == Some(&'.') {
        POSTFIX.iter().filter(|t| t.key.starts_with(&prefix)).collect()
    } else if !prefix.is_empty() {
        let depth = brace_depth(&chars[..anchor]);
        LIVE.iter().filter(|t| t.key.starts_with(&prefix) && scope_ok(t.scope, depth)).collect()
    } else {
        Vec::new()
    }
}

fn expand_live(text: &str, cursor: usize) -> Option<Expansion> {
    let chars: Vec<char> = text.chars().take(cursor).collect();
    LIVE.iter().find_map(|t| {
        let key: Vec<char> = t.key.chars().collect();
        let start = cursor.checked_sub(key.len())?;
        if chars.get(start..)? != key.as_slice() {
            return None;
        }
        // The abbreviation must be a whole word.
        let before = start.checked_sub(1).map(|i| chars[i]);
        if before.is_some_and(|c| textpos::is_ident(c) || c == '.' || (t.key == ":" && !c.is_whitespace())) {
            return None;
        }
        if !scope_ok(t.scope, brace_depth(&chars[..start])) {
            return None;
        }
        Some(render(t, "", text, start, cursor))
    })
}

fn expand_postfix(text: &str, cursor: usize) -> Option<Expansion> {
    let key_start = textpos::word_start(text, cursor);
    let chars: Vec<char> = text.chars().collect();
    if key_start == 0 || key_start == cursor || chars.get(key_start - 1) != Some(&'.') {
        return None;
    }
    let key: String = chars[key_start..cursor].iter().collect();
    let template = POSTFIX.iter().find(|t| t.key == key)?;
    let dot = key_start - 1;
    // Parse without ".key" so the expression is well-formed.
    let stripped: String = chars[..dot].iter().chain(&chars[cursor..]).collect();
    let dot_byte = textpos::char_to_byte(&stripped, dot);
    let expr_start = expression_ending_at(&stripped, dot_byte)?;
    let start = stripped[..expr_start].chars().count();
    Some(render(template, &stripped[expr_start..dot_byte], text, start, cursor))
}

/// Byte offset where the largest expression ending exactly at `end` starts.
fn expression_ending_at(src: &str, end: usize) -> Option<usize> {
    if end == 0 {
        return None;
    }
    let mut parser = Parser::new();
    parser.set_language(&tree_sitter_go::LANGUAGE.into()).ok()?;
    let tree = parser.parse(src, None)?;
    let mut node = tree.root_node().descendant_for_byte_range(end - 1, end)?;
    let mut best = None;
    loop {
        if node.end_byte() == end && is_expression(node.kind()) {
            best = Some(node);
        } else if best.is_some() {
            break;
        }
        match node.parent() {
            Some(parent) => node = parent,
            None => break,
        }
    }
    best.map(|n| n.start_byte())
}

fn is_expression(kind: &str) -> bool {
    kind.ends_with("_expression")
        || matches!(
            kind,
            "identifier"
                | "int_literal"
                | "float_literal"
                | "imaginary_literal"
                | "rune_literal"
                | "interpreted_string_literal"
                | "raw_string_literal"
                | "true"
                | "false"
                | "nil"
                | "iota"
                | "composite_literal"
                | "func_literal"
        )
}

fn scope_ok(scope: Scope, depth: usize) -> bool {
    match scope {
        Scope::TopLevel => depth == 0,
        Scope::Statement => depth > 0,
        Scope::Anywhere => true,
    }
}

/// `{` nesting depth, skipping strings, runes and comments.
fn brace_depth(chars: &[char]) -> usize {
    let mut depth: usize = 0;
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '/' if chars.get(i + 1) == Some(&'/') => {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
            }
            '/' if chars.get(i + 1) == Some(&'*') => {
                i += 2;
                while i < chars.len() && !(chars[i] == '*' && chars.get(i + 1) == Some(&'/')) {
                    i += 1;
                }
                i += 1;
            }
            q @ ('"' | '\'' | '`') => {
                i += 1;
                while i < chars.len() && chars[i] != q {
                    if q != '`' && chars[i] == '\\' {
                        i += 1;
                    }
                    i += 1;
                }
            }
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            _ => {}
        }
        i += 1;
    }
    depth
}

fn render(template: &Template, expr: &str, text: &str, start: usize, end: usize) -> Expansion {
    let line_start = textpos::lsp_to_char(text, textpos::char_to_lsp(text, start).0, 0);
    let indent: String = text.chars().skip(line_start).take_while(|c| *c == '\t' || *c == ' ').collect();
    // Indent the body's own lines first, so a multi-line expression is kept as is.
    let body = template.body.replace('\n', &format!("\n{indent}")).replace("$EXPR$", expr);

    let mut out = String::new();
    let mut count = 0;
    let mut placeholders: Vec<(u32, usize, usize)> = Vec::new();
    let mut mirrors: Vec<(u32, usize, usize)> = Vec::new();
    let mut cursor = None;
    let mut rest = body.as_str();
    while let Some(c) = rest.chars().next() {
        let digits = |s: &str| s.chars().take_while(char::is_ascii_digit).count();
        if let Some(r) = rest.strip_prefix("$0") {
            cursor = Some(count);
            rest = r;
        } else if let Some(r) = rest.strip_prefix("${").filter(|r| digits(r) > 0) {
            let n_len = digits(r);
            let n: u32 = r[..n_len].parse().unwrap_or(0);
            let r = r[n_len..].strip_prefix(':').unwrap_or(&r[n_len..]);
            let close = r.find('}').unwrap_or(r.len());
            let value = &r[..close];
            placeholders.push((n, count, count + value.chars().count()));
            out.push_str(value);
            count += value.chars().count();
            rest = r.get(close + 1..).unwrap_or("");
        } else if let Some(r) = rest.strip_prefix('$').filter(|r| digits(r) > 0) {
            let n_len = digits(r);
            let n: u32 = r[..n_len].parse().unwrap_or(0);
            let value: String = placeholders.iter().find(|p| p.0 == n).map(|p| out.chars().skip(p.1).take(p.2 - p.1).collect()).unwrap_or_default();
            mirrors.push((n, count, count + value.chars().count()));
            out.push_str(&value);
            count += value.chars().count();
            rest = &r[n_len..];
        } else {
            out.push(c);
            count += 1;
            rest = &rest[c.len_utf8()..];
        }
    }
    placeholders.sort_by_key(|p| p.0);
    placeholders.dedup_by_key(|p| p.0);
    let order: Vec<u32> = placeholders.iter().map(|p| p.0).collect();
    let end_stop = cursor.unwrap_or(count);
    let mut stops: Vec<(usize, usize)> = placeholders.iter().map(|p| (start + p.1, start + p.2)).collect();
    stops.push((start + end_stop, start + end_stop));
    let mirrors = mirrors.into_iter().filter_map(|(n, a, b)| Some((order.iter().position(|&o| o == n)?, start + a, start + b))).collect();
    Expansion { start, end, needs_import: IMPORTING.iter().any(|p| out.contains(p)), text: out, stops, mirrors }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(text: &str, cursor: usize) -> (String, (usize, usize)) {
        let e = expand_at(text, cursor).expect("expansion");
        let chars: Vec<char> = text.chars().collect();
        let out: String = chars[..e.start].iter().collect::<String>() + &e.text + &chars[e.end..].iter().collect::<String>();
        (out, e.stops[0])
    }

    fn cursor_at_end(s: &str) -> usize {
        s.chars().count()
    }

    #[test]
    fn live_templates_respect_scope() {
        let src = "package main\n\nmain";
        let (out, sel) = apply(src, cursor_at_end(src));
        assert_eq!(out, "package main\n\nfunc main() {\n\t\n}");
        assert_eq!(sel, (29, 29));

        // `fori` only expands inside a function body.
        assert_eq!(expand_at("package main\nfori", 17), None);
        let src = "func f() {\n\tfori";
        let e = expand_at(src, cursor_at_end(src)).unwrap();
        assert_eq!(e.text, "for i := 0; i < n; i++ {\n\t\t\n\t}");
        let slice = |r: (usize, usize)| e.text.chars().skip(r.0 - e.start).take(r.1 - r.0).collect::<String>();
        assert_eq!(e.stops.iter().map(|&s| slice(s)).collect::<Vec<_>>(), ["i", "n", ""]);
        assert_eq!(e.mirrors.iter().map(|m| (m.0, slice((m.1, m.2)))).collect::<Vec<_>>(), [(0, "i".to_owned()), (0, "i".to_owned())]);

        // Not part of a longer word, and braces inside strings don't count.
        let src = "func f() {\n\tx := \"}\"\n\tmyerr";
        assert_eq!(expand_at(src, cursor_at_end(src)), None);
        let src = "func f() {\n\tx := \"}\"\n\terr";
        assert!(expand_at(src, cursor_at_end(src)).is_some());
    }

    #[test]
    fn postfix_templates_wrap_the_expression() {
        let src = "func f() {\n\tuser.Load(id).nn";
        let (out, _) = apply(src, cursor_at_end(src));
        assert_eq!(out, "func f() {\n\tif user.Load(id) != nil {\n\t\t\n\t}");

        let src = "func f() {\n\tx := len(items.par";
        let (out, _) = apply(src, cursor_at_end(src));
        assert_eq!(out, "func f() {\n\tx := len((items)");

        let src = "func f() {\n\tnames.for";
        let e = expand_at(src, cursor_at_end(src)).unwrap();
        assert_eq!(e.text, "for _, v := range names {\n\t\t\n\t}");
        assert!(!e.needs_import);

        let src = "func f() {\n\tcount.println";
        assert!(expand_at(src, cursor_at_end(src)).unwrap().needs_import);
        assert_eq!(expand_at("func f() {\n\tx.unknown", 21), None);
    }

    #[test]
    fn completion_offers_matching_templates() {
        let keys = |text: &str, anchor: usize| -> Vec<&str> { completions(text, anchor, text.chars().count()).iter().map(|t| t.key).collect() };
        assert_eq!(keys("func f() {\n\tx.n", 14), ["not", "nn", "nil"]);
        assert_eq!(keys("package main\nma", 13), ["main", "map"]);
        assert_eq!(keys("func f() {\n\tma", 12), ["map"]);
    }
}
