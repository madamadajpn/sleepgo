//! SleepGo's own intention actions for structs, after GoLand's Generate actions
//! (constructor, getters, setters) and struct-tag intentions. gopls doesn't offer these.

use tree_sitter::{Node, Parser};

use crate::textpos;

pub struct Intention {
    pub title: String,
    /// The whole file after applying the intention.
    pub text: String,
    /// Cursor (char index) afterwards.
    pub cursor: usize,
}

struct Field {
    name: String,
    ty: String,
    /// Byte range of the tag literal, including backticks or quotes.
    tag: Option<(usize, usize)>,
    /// Byte offset where the field declaration ends.
    end: usize,
}

struct StructDecl {
    name: String,
    fields: Vec<Field>,
    /// Byte offset where the type declaration ends.
    end: usize,
}

const KEYWORDS: &[&str] = &[
    "break",
    "case",
    "chan",
    "const",
    "continue",
    "default",
    "defer",
    "else",
    "fallthrough",
    "for",
    "func",
    "go",
    "goto",
    "if",
    "import",
    "interface",
    "map",
    "package",
    "range",
    "return",
    "select",
    "struct",
    "switch",
    "type",
    "var",
];

/// Intentions for the struct type declaration around `cursor`.
pub fn for_cursor(text: &str, cursor: usize) -> Vec<Intention> {
    let Some(decl) = struct_at(text, textpos::char_to_byte(text, cursor)) else {
        return Vec::new();
    };
    if decl.fields.is_empty() {
        return Vec::new();
    }
    let receiver: String = decl.name.chars().next().map(|c| c.to_lowercase().collect()).unwrap_or_default();
    let mut out = Vec::new();

    let ctor = if starts_upper(&decl.name) { format!("New{}", decl.name) } else { format!("new{}", capitalize(&decl.name)) };
    if !text.contains(&format!("func {ctor}(")) {
        let params: Vec<String> = decl.fields.iter().map(|f| format!("{} {}", param_name(&f.name), f.ty)).collect();
        let assigns: Vec<String> = decl.fields.iter().map(|f| format!("\t\t{}: {},", f.name, param_name(&f.name))).collect();
        let code = format!(
            "\n\n// {ctor} creates a new {name}.\nfunc {ctor}({params}) *{name} {{\n\treturn &{name}{{\n{assigns}\n\t}}\n}}",
            name = decl.name,
            params = params.join(", "),
            assigns = assigns.join("\n"),
        );
        out.push(insert_one(text, "Generate constructor", decl.end, &code));
    }

    let getters: Vec<String> = decl
        .fields
        .iter()
        .filter(|f| !starts_upper(&f.name) && !has_method(text, &decl.name, &capitalize(&f.name)))
        .map(|f| {
            format!(
                "\n\nfunc ({receiver} *{name}) {getter}() {ty} {{\n\treturn {receiver}.{field}\n}}",
                name = decl.name,
                getter = capitalize(&f.name),
                ty = f.ty,
                field = f.name,
            )
        })
        .collect();
    if !getters.is_empty() {
        out.push(insert_one(text, "Generate getters", decl.end, &getters.concat()));
    }

    let setters: Vec<String> = decl
        .fields
        .iter()
        .filter(|f| !has_method(text, &decl.name, &format!("Set{}", capitalize(&f.name))))
        .map(|f| {
            let param = param_name(&f.name);
            format!(
                "\n\nfunc ({receiver} *{name}) Set{upper}({param} {ty}) {{\n\t{receiver}.{field} = {param}\n}}",
                name = decl.name,
                upper = capitalize(&f.name),
                ty = f.ty,
                field = f.name,
            )
        })
        .collect();
    if !setters.is_empty() {
        out.push(insert_one(text, "Generate setters", decl.end, &setters.concat()));
    }

    let mut tag_edits: Vec<(usize, String)> = Vec::new();
    for f in &decl.fields {
        let json = format!("json:\"{}\"", snake_case(&f.name));
        match f.tag {
            None => tag_edits.push((f.end, format!(" `{json}`"))),
            Some((start, end)) if !text[start..end].contains("json:") && text[start..end].starts_with('`') => {
                let sep = if end - start > 2 { " " } else { "" };
                tag_edits.push((end - 1, format!("{sep}{json}")));
            }
            Some(_) => {}
        }
    }
    if !tag_edits.is_empty() {
        let mut new_text = text.to_owned();
        tag_edits.sort_by_key(|e| std::cmp::Reverse(e.0));
        for (at, s) in &tag_edits {
            new_text.insert_str(*at, s);
        }
        let cursor = text[..decl.end].chars().count();
        out.push(Intention { title: "Add json tags".to_owned(), text: new_text, cursor });
    }
    out
}

fn insert_one(text: &str, title: &str, at: usize, code: &str) -> Intention {
    let mut new_text = text.to_owned();
    new_text.insert_str(at, code);
    Intention { title: title.to_owned(), cursor: text[..at].chars().count() + code.chars().count(), text: new_text }
}

fn struct_at(text: &str, byte: usize) -> Option<StructDecl> {
    let mut parser = Parser::new();
    parser.set_language(&tree_sitter_go::LANGUAGE.into()).ok()?;
    let tree = parser.parse(text, None)?;
    let mut node = tree.root_node().descendant_for_byte_range(byte, byte)?;
    while node.kind() != "type_declaration" {
        node = node.parent()?;
    }
    let decl_end = node.end_byte();
    let mut cursor = node.walk();
    let spec = node.named_children(&mut cursor).find(|c| c.kind() == "type_spec")?;
    let name = spec.child_by_field_name("name")?.utf8_text(text.as_bytes()).ok()?.to_owned();
    let body = spec.child_by_field_name("type").filter(|t| t.kind() == "struct_type")?;
    let mut cursor = body.walk();
    let list = body.named_children(&mut cursor).find(|c| c.kind() == "field_declaration_list")?;
    let src = |n: Node| n.utf8_text(text.as_bytes()).unwrap_or_default().to_owned();
    let mut fields = Vec::new();
    let mut cursor = list.walk();
    for decl in list.named_children(&mut cursor).filter(|c| c.kind() == "field_declaration") {
        let Some(ty) = decl.child_by_field_name("type") else {
            continue;
        };
        let tag = decl.child_by_field_name("tag").map(|t| (t.start_byte(), t.end_byte()));
        let mut names_cursor = decl.walk();
        // Embedded fields have no name and are skipped.
        for name in decl.children_by_field_name("name", &mut names_cursor) {
            fields.push(Field { name: src(name), ty: src(ty), tag, end: decl.end_byte() });
        }
    }
    Some(StructDecl { name, fields, end: decl_end })
}

fn has_method(text: &str, type_name: &str, method: &str) -> bool {
    text.lines().any(|l| l.starts_with("func (") && l.contains(&format!("{type_name}) {method}(")))
}

fn starts_upper(s: &str) -> bool {
    s.chars().next().is_some_and(char::is_uppercase)
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// `Name` → `name`, `ID` → `id`, `HTTPServer` → `httpServer`; keywords get a `_` suffix.
fn param_name(field: &str) -> String {
    let chars: Vec<char> = field.chars().collect();
    let upper = chars.iter().take_while(|c| c.is_uppercase()).count();
    // Lower the leading acronym, but keep the capital that starts the next word.
    let lower = if upper == chars.len() || upper <= 1 { upper.max(1) } else { upper - 1 };
    let name: String = chars.iter().enumerate().map(|(i, c)| if i < lower { c.to_lowercase().next().unwrap_or(*c) } else { *c }).collect();
    if KEYWORDS.contains(&name.as_str()) {
        format!("{name}_")
    } else {
        name
    }
}

/// `UserID` → `user_id`, `HTTPServer` → `http_server`.
fn snake_case(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::new();
    for (i, &c) in chars.iter().enumerate() {
        if c.is_uppercase() && i > 0 {
            let prev_lower = chars[i - 1].is_lowercase() || chars[i - 1].is_ascii_digit();
            let next_lower = chars.get(i + 1).is_some_and(|n| n.is_lowercase());
            if prev_lower || (chars[i - 1].is_uppercase() && next_lower) {
                out.push('_');
            }
        }
        out.extend(c.to_lowercase());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRC: &str = "package p\n\ntype User struct {\n\tID   int\n\tname string `db:\"name\"`\n\tType string\n}\n";

    fn intention<'a>(list: &'a [Intention], title: &str) -> &'a Intention {
        list.iter().find(|i| i.title == title).unwrap_or_else(|| panic!("no {title}"))
    }

    #[test]
    fn generates_struct_code() {
        let list = for_cursor(SRC, 20);
        let ctor = intention(&list, "Generate constructor");
        assert!(ctor.text.ends_with(
            "}\n\n// NewUser creates a new User.\nfunc NewUser(id int, name string, type_ string) *User {\n\treturn &User{\n\t\tID: id,\n\t\tname: name,\n\t\tType: type_,\n\t}\n}\n"
        ), "{}", ctor.text);

        let getters = intention(&list, "Generate getters");
        assert!(getters.text.contains("func (u *User) Name() string {\n\treturn u.name\n}"));
        assert!(!getters.text.contains("func (u *User) ID()"));

        let setters = intention(&list, "Generate setters");
        assert!(setters.text.contains("func (u *User) SetType(type_ string) {\n\tu.Type = type_\n}"));

        let tags = intention(&list, "Add json tags");
        assert!(tags.text.contains("ID   int `json:\"id\"`"));
        assert!(tags.text.contains("name string `db:\"name\" json:\"name\"`"));
        assert!(tags.text.contains("Type string `json:\"type\"`"));
    }

    #[test]
    fn nothing_outside_structs() {
        assert!(for_cursor(SRC, 3).is_empty());
        assert_eq!(snake_case("UserID"), "user_id");
        assert_eq!(snake_case("HTTPServer"), "http_server");
        assert_eq!(param_name("HTTPServer"), "httpServer");
        assert_eq!(param_name("URL"), "url");
    }
}
