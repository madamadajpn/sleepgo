//! Minimal LSP client for gopls over stdio.

use std::io::{self, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread;

use eframe::egui;
use serde_json::{json, Value};
use url::Url;

use crate::framing::{read_msg, write_msg};
use crate::{textpos, tools};

const INITIALIZE_ID: i64 = 1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Severity {
    Error,
    Warning,
    Info,
    Hint,
}

#[derive(Clone, Debug)]
pub struct Diagnostic {
    /// Zero-based line.
    pub line: u32,
    /// Zero-based column in UTF-16 code units (LSP default).
    pub col: u32,
    /// Zero-based end position (line, UTF-16 column).
    pub end: (u32, u32),
    pub severity: Severity,
    pub message: String,
    /// The original diagnostic, sent back as code action context.
    pub raw: Value,
}

/// A text replacement between two LSP positions (zero-based line, UTF-16 column).
#[derive(Clone, Debug, PartialEq)]
pub struct TextEdit {
    pub start: (u32, u32),
    pub end: (u32, u32),
    pub new_text: String,
}

#[derive(Clone, Debug)]
pub struct CompletionItem {
    pub label: String,
    pub detail: String,
    pub insert: String,
    /// LSP `CompletionItemKind`.
    pub kind: u64,
    /// Edits elsewhere in the file, e.g. adding an import.
    pub additional_edits: Vec<TextEdit>,
    /// A SleepGo live/postfix template rather than a gopls item.
    pub snippet: bool,
    sort: String,
}

impl CompletionItem {
    pub fn template(key: &str, description: &str) -> Self {
        Self {
            label: key.to_owned(),
            detail: description.to_owned(),
            insert: key.to_owned(),
            kind: 15,
            additional_edits: Vec::new(),
            snippet: true,
            sort: String::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Location {
    pub path: PathBuf,
    pub line: u32,
    pub col: u32,
}

#[derive(Clone, Debug)]
pub struct CodeAction {
    pub title: String,
    pub kind: String,
    pub edit: Option<Value>,
    /// A `Command` object ({title, command, arguments}) to execute.
    pub command: Option<Value>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Signature {
    pub label: String,
    /// Char range of the active parameter within `label`.
    pub active: Option<(usize, usize)>,
}

#[derive(Clone, Debug)]
pub struct Symbol {
    pub name: String,
    pub detail: String,
    /// LSP `SymbolKind`.
    pub kind: u64,
    pub depth: usize,
    pub location: Location,
}

pub enum LspEvent {
    Ready,
    Diagnostics {
        path: PathBuf,
        items: Vec<Diagnostic>,
    },
    Response {
        id: i64,
        result: Value,
        error: Option<String>,
    },
    /// The server asked us to apply a `WorkspaceEdit` (e.g. after a command).
    ApplyEdit(Value),
    Message(String),
    Exited,
}

/// Messages are queued until the server answers `initialize`.
struct Shared {
    stdin: ChildStdin,
    ready: bool,
    pending: Vec<Value>,
}

pub struct LspClient {
    child: Child,
    shared: Arc<Mutex<Shared>>,
    next_id: AtomicI64,
}

impl LspClient {
    pub fn start(root: &Path, events: Sender<LspEvent>, ctx: egui::Context) -> io::Result<Self> {
        let mut child = Command::new(tools::resolve("gopls")).current_dir(root).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
        let stdin = child.stdin.take().expect("piped stdin");
        let stdout = child.stdout.take().expect("piped stdout");
        let shared = Arc::new(Mutex::new(Shared { stdin, ready: false, pending: Vec::new() }));

        let root_uri = file_uri(root);
        let code_action_kinds = ["quickfix", "refactor", "refactor.extract", "refactor.inline", "refactor.rewrite", "source", "source.organizeImports"];
        let init = json!({
            "jsonrpc": "2.0",
            "id": INITIALIZE_ID,
            "method": "initialize",
            "params": {
                "processId": std::process::id(),
                "rootUri": root_uri,
                "workspaceFolders": [{ "uri": root_uri, "name": "root" }],
                "initializationOptions": settings(),
                "capabilities": {
                    "workspace": {
                        "applyEdit": true,
                        "workspaceEdit": { "documentChanges": true },
                        "symbol": {}
                    },
                    "textDocument": {
                        "synchronization": { "didSave": false },
                        "publishDiagnostics": {},
                        "completion": {
                            "completionItem": { "snippetSupport": false, "documentationFormat": ["plaintext"] }
                        },
                        "hover": { "contentFormat": ["markdown", "plaintext"] },
                        "definition": {},
                        "references": {},
                        "implementation": {},
                        "typeDefinition": {},
                        "documentHighlight": {},
                        "rename": {},
                        "formatting": {},
                        "documentSymbol": { "hierarchicalDocumentSymbolSupport": true },
                        "inlayHint": {},
                        "foldingRange": { "lineFoldingOnly": true },
                        "signatureHelp": {
                            "signatureInformation": { "parameterInformation": { "labelOffsetSupport": true } }
                        },
                        "codeAction": {
                            "codeActionLiteralSupport": { "codeActionKind": { "valueSet": code_action_kinds } }
                        }
                    }
                }
            }
        });
        write_msg(&mut shared.lock().unwrap().stdin, &init)?;

        let reader_shared = shared.clone();
        thread::spawn(move || read_loop(stdout, reader_shared, events, ctx));
        Ok(Self { child, shared, next_id: AtomicI64::new(INITIALIZE_ID + 1) })
    }

    pub fn did_open(&self, path: &Path, text: &str) {
        self.notify("textDocument/didOpen", json!({ "textDocument": { "uri": file_uri(path), "languageId": "go", "version": 1, "text": text } }));
    }

    pub fn did_change(&self, path: &Path, version: i32, text: &str) {
        self.notify(
            "textDocument/didChange",
            json!({
                "textDocument": { "uri": file_uri(path), "version": version },
                "contentChanges": [{ "text": text }]
            }),
        );
    }

    pub fn did_close(&self, path: &Path) {
        self.notify("textDocument/didClose", json!({ "textDocument": { "uri": file_uri(path) } }));
    }

    pub fn completion(&self, path: &Path, line: u32, col: u32) -> i64 {
        self.request("textDocument/completion", position_params(path, line, col))
    }

    pub fn definition(&self, path: &Path, line: u32, col: u32) -> i64 {
        self.request("textDocument/definition", position_params(path, line, col))
    }

    pub fn implementation(&self, path: &Path, line: u32, col: u32) -> i64 {
        self.request("textDocument/implementation", position_params(path, line, col))
    }

    pub fn type_definition(&self, path: &Path, line: u32, col: u32) -> i64 {
        self.request("textDocument/typeDefinition", position_params(path, line, col))
    }

    pub fn document_highlight(&self, path: &Path, line: u32, col: u32) -> i64 {
        self.request("textDocument/documentHighlight", position_params(path, line, col))
    }

    pub fn hover(&self, path: &Path, line: u32, col: u32) -> i64 {
        self.request("textDocument/hover", position_params(path, line, col))
    }

    pub fn signature_help(&self, path: &Path, line: u32, col: u32) -> i64 {
        self.request("textDocument/signatureHelp", position_params(path, line, col))
    }

    pub fn references(&self, path: &Path, line: u32, col: u32) -> i64 {
        let mut params = position_params(path, line, col);
        params["context"] = json!({ "includeDeclaration": true });
        self.request("textDocument/references", params)
    }

    pub fn rename(&self, path: &Path, line: u32, col: u32, new_name: &str) -> i64 {
        let mut params = position_params(path, line, col);
        params["newName"] = json!(new_name);
        self.request("textDocument/rename", params)
    }

    pub fn document_symbols(&self, path: &Path) -> i64 {
        self.request("textDocument/documentSymbol", json!({ "textDocument": { "uri": file_uri(path) } }))
    }

    pub fn workspace_symbols(&self, query: &str) -> i64 {
        self.request("workspace/symbol", json!({ "query": query }))
    }

    /// Hints for the whole document, up to `end` (its last LSP position).
    pub fn inlay_hints(&self, path: &Path, end: (u32, u32)) -> i64 {
        self.request(
            "textDocument/inlayHint",
            json!({
                "textDocument": { "uri": file_uri(path) },
                "range": { "start": { "line": 0, "character": 0 }, "end": { "line": end.0, "character": end.1 } }
            }),
        )
    }

    pub fn folding_ranges(&self, path: &Path) -> i64 {
        self.request("textDocument/foldingRange", json!({ "textDocument": { "uri": file_uri(path) } }))
    }

    /// Tells gopls that files changed on disk behind its back.
    pub fn did_change_watched_files(&self, paths: &[PathBuf]) {
        let changes: Vec<Value> = paths.iter().map(|p| json!({ "uri": file_uri(p), "type": 2 })).collect();
        self.notify("workspace/didChangeWatchedFiles", json!({ "changes": changes }));
    }

    pub fn formatting(&self, path: &Path) -> i64 {
        self.request("textDocument/formatting", json!({ "textDocument": { "uri": file_uri(path) }, "options": { "tabSize": 4, "insertSpaces": false } }))
    }

    pub fn code_actions(&self, path: &Path, start: (u32, u32), end: (u32, u32), diagnostics: Vec<Value>, only: Option<&[&str]>) -> i64 {
        let mut context = json!({ "diagnostics": diagnostics, "triggerKind": 1 });
        if let Some(only) = only {
            context["only"] = json!(only);
        }
        self.request(
            "textDocument/codeAction",
            json!({
                "textDocument": { "uri": file_uri(path) },
                "range": {
                    "start": { "line": start.0, "character": start.1 },
                    "end": { "line": end.0, "character": end.1 }
                },
                "context": context
            }),
        )
    }

    /// Runs a `Command` object returned in a code action.
    pub fn execute_command(&self, command: &Value) -> i64 {
        self.request("workspace/executeCommand", json!({ "command": command["command"], "arguments": command.get("arguments").cloned().unwrap_or(json!([])) }))
    }

    fn request(&self, method: &str, params: Value) -> i64 {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        self.send(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        id
    }

    fn notify(&self, method: &str, params: Value) {
        self.send(json!({ "jsonrpc": "2.0", "method": method, "params": params }));
    }

    fn send(&self, msg: Value) {
        let mut shared = self.shared.lock().unwrap();
        if shared.ready {
            let _ = write_msg(&mut shared.stdin, &msg);
        } else {
            shared.pending.push(msg);
        }
    }
}

impl Drop for LspClient {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

/// gopls settings: extra analyzers (closer to GoLand's inspections) and inlay hints.
/// Sent at initialize and again whenever gopls asks for its configuration.
fn settings() -> Value {
    crate::gosetup::gopls_settings(json!({
        "staticcheck": true,
        "hints": {
            "assignVariableTypes": true,
            "compositeLiteralFields": true,
            "constantValues": true,
            "functionTypeParameters": true,
            "parameterNames": true,
            "rangeVariableTypes": true
        }
    }))
}

fn position_params(path: &Path, line: u32, col: u32) -> Value {
    json!({ "textDocument": { "uri": file_uri(path) }, "position": { "line": line, "character": col } })
}

fn read_loop(stdout: ChildStdout, shared: Arc<Mutex<Shared>>, events: Sender<LspEvent>, ctx: egui::Context) {
    let mut reader = BufReader::new(stdout);
    while let Some(msg) = read_msg(&mut reader) {
        let method = msg.get("method").and_then(Value::as_str);
        let id = msg.get("id");
        let event = match (method, id) {
            (Some("textDocument/publishDiagnostics"), None) => parse_diagnostics(&msg["params"]),
            (Some("window/showMessage"), None) if msg["params"]["type"].as_u64().is_some_and(|t| t <= 2) => {
                msg["params"]["message"].as_str().map(|m| LspEvent::Message(m.to_owned()))
            }
            // Server-to-client request: answer so gopls never waits on us.
            (Some(method), Some(id)) => {
                let (result, event) = match method {
                    "workspace/configuration" => {
                        let n = msg["params"]["items"].as_array().map_or(0, Vec::len);
                        (Value::Array(vec![settings(); n]), None)
                    }
                    "workspace/applyEdit" => (json!({ "applied": true }), Some(LspEvent::ApplyEdit(msg["params"]["edit"].clone()))),
                    _ => (Value::Null, None),
                };
                let reply = json!({ "jsonrpc": "2.0", "id": id, "result": result });
                let _ = write_msg(&mut shared.lock().unwrap().stdin, &reply);
                event
            }
            (None, Some(id)) if id.as_i64() == Some(INITIALIZE_ID) => {
                let mut shared = shared.lock().unwrap();
                let _ = write_msg(&mut shared.stdin, &json!({ "jsonrpc": "2.0", "method": "initialized", "params": {} }));
                let pending = std::mem::take(&mut shared.pending);
                for m in &pending {
                    let _ = write_msg(&mut shared.stdin, m);
                }
                shared.ready = true;
                Some(LspEvent::Ready)
            }
            (None, Some(id)) => Some(LspEvent::Response {
                id: id.as_i64().unwrap_or(-1),
                result: msg.get("result").cloned().unwrap_or(Value::Null),
                error: msg["error"]["message"].as_str().map(str::to_owned),
            }),
            _ => None,
        };
        if let Some(event) = event {
            let _ = events.send(event);
            ctx.request_repaint();
        }
    }
    let _ = events.send(LspEvent::Exited);
    ctx.request_repaint();
}

fn parse_diagnostics(params: &Value) -> Option<LspEvent> {
    let path = uri_to_path(params["uri"].as_str()?)?;
    let items = params["diagnostics"]
        .as_array()?
        .iter()
        .map(|d| Diagnostic {
            line: d["range"]["start"]["line"].as_u64().unwrap_or(0) as u32,
            col: d["range"]["start"]["character"].as_u64().unwrap_or(0) as u32,
            end: parse_position(&d["range"]["end"]).unwrap_or((0, 0)),
            severity: match d["severity"].as_u64() {
                Some(1) => Severity::Error,
                Some(2) => Severity::Warning,
                Some(3) => Severity::Info,
                _ => Severity::Hint,
            },
            message: d["message"].as_str().unwrap_or_default().to_owned(),
            raw: d.clone(),
        })
        .collect();
    Some(LspEvent::Diagnostics { path, items })
}

fn parse_position(v: &Value) -> Option<(u32, u32)> {
    Some((v["line"].as_u64()? as u32, v["character"].as_u64()? as u32))
}

fn parse_text_edit(v: &Value) -> Option<TextEdit> {
    Some(TextEdit { start: parse_position(&v["range"]["start"])?, end: parse_position(&v["range"]["end"])?, new_text: v["newText"].as_str()?.to_owned() })
}

pub fn parse_text_edits(v: &Value) -> Vec<TextEdit> {
    v.as_array().map(|a| a.iter().filter_map(parse_text_edit).collect()).unwrap_or_default()
}

/// Per-file edits of a `WorkspaceEdit` (`changes` or `documentChanges`).
/// File create/rename/delete operations are not supported and are skipped.
pub fn parse_workspace_edit(v: &Value) -> Vec<(PathBuf, Vec<TextEdit>)> {
    let mut out = Vec::new();
    if let Some(changes) = v["changes"].as_object() {
        for (uri, edits) in changes {
            if let Some(path) = uri_to_path(uri) {
                out.push((path, parse_text_edits(edits)));
            }
        }
    }
    for change in v["documentChanges"].as_array().into_iter().flatten() {
        if let Some(path) = change["textDocument"]["uri"].as_str().and_then(uri_to_path) {
            out.push((path, parse_text_edits(&change["edits"])));
        }
    }
    out
}

/// Applies edits whose positions all refer to the original `text`.
pub fn apply_edits(text: &str, edits: &[TextEdit]) -> String {
    let byte = |(line, col): (u32, u32)| textpos::char_to_byte(text, textpos::lsp_to_char(text, line, col));
    let mut ranges: Vec<(usize, usize, usize, &str)> = edits
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let start = byte(e.start);
            (start, byte(e.end).max(start), i, e.new_text.as_str())
        })
        .collect();
    // Back to front; among equal starts, later edits first so inserts keep array order.
    ranges.sort_by(|a, b| b.0.cmp(&a.0).then(b.2.cmp(&a.2)));
    let mut out = text.to_owned();
    for (start, end, _, new_text) in ranges {
        out.replace_range(start..end, new_text);
    }
    out
}

/// Accepts both `CompletionItem[]` and `CompletionList`.
pub fn parse_completions(result: &Value) -> Vec<CompletionItem> {
    let Some(items) = result.get("items").unwrap_or(result).as_array() else {
        return Vec::new();
    };
    let mut out: Vec<CompletionItem> = items
        .iter()
        .filter_map(|it| {
            let label = it["label"].as_str()?.to_owned();
            let insert = it["textEdit"]["newText"].as_str().or(it["insertText"].as_str()).unwrap_or(&label).to_owned();
            let sort = it["sortText"].as_str().unwrap_or(&label).to_owned();
            Some(CompletionItem {
                detail: it["detail"].as_str().unwrap_or_default().to_owned(),
                kind: it["kind"].as_u64().unwrap_or(0),
                additional_edits: parse_text_edits(&it["additionalTextEdits"]),
                snippet: false,
                label,
                insert,
                sort,
            })
        })
        .collect();
    out.sort_by(|a, b| a.sort.cmp(&b.sort));
    out.truncate(100);
    out
}

/// Accepts `Location`, `Location[]` and `LocationLink[]`.
pub fn parse_locations(result: &Value) -> Vec<Location> {
    let list: Vec<&Value> = match result {
        Value::Array(a) => a.iter().collect(),
        Value::Object(_) => vec![result],
        _ => Vec::new(),
    };
    list.into_iter().filter_map(parse_location).collect()
}

fn parse_location(l: &Value) -> Option<Location> {
    let uri = l["uri"].as_str().or(l["targetUri"].as_str())?;
    let range = if l.get("targetSelectionRange").is_some() { &l["targetSelectionRange"] } else { &l["range"] };
    let (line, col) = parse_position(&range["start"]).unwrap_or((0, 0));
    Some(Location { path: uri_to_path(uri)?, line, col })
}

pub fn parse_hover(result: &Value) -> Option<String> {
    let contents = &result["contents"];
    let text = match contents {
        Value::String(s) => s.clone(),
        Value::Array(a) => a.iter().filter_map(|v| v.as_str().or(v["value"].as_str())).collect::<Vec<_>>().join("\n\n"),
        _ => contents["value"].as_str()?.to_owned(),
    };
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

pub fn parse_signature(result: &Value) -> Option<Signature> {
    let signatures = result["signatures"].as_array()?;
    let index = result["activeSignature"].as_u64().unwrap_or(0) as usize;
    let sig = signatures.get(index).or(signatures.first())?;
    let label = sig["label"].as_str()?.to_owned();
    let active = sig["activeParameter"].as_u64().or(result["activeParameter"].as_u64()).and_then(|i| sig["parameters"].get(i as usize)).and_then(|p| match &p
        ["label"]
    {
        Value::String(s) => {
            let start = label.find(s.as_str())?;
            let start = label[..start].chars().count();
            Some((start, start + s.chars().count()))
        }
        Value::Array(range) => {
            let to_char = |units: u64| {
                let mut seen = 0;
                label
                    .chars()
                    .take_while(|c| {
                        seen += c.len_utf16() as u64;
                        seen <= units
                    })
                    .count()
            };
            Some((to_char(range.first()?.as_u64()?), to_char(range.get(1)?.as_u64()?)))
        }
        _ => None,
    });
    Some(Signature { label, active })
}

pub fn parse_code_actions(result: &Value) -> Vec<CodeAction> {
    result
        .as_array()
        .into_iter()
        .flatten()
        .filter(|a| a.get("disabled").is_none())
        .filter_map(|a| {
            let title = a["title"].as_str()?.to_owned();
            // A bare `Command` has a string `command`; a `CodeAction` has an object.
            let command = if a["command"].is_string() { Some(a.clone()) } else { a.get("command").cloned() };
            Some(CodeAction { title, kind: a["kind"].as_str().unwrap_or_default().to_owned(), edit: a.get("edit").cloned(), command })
        })
        .collect()
}

/// Hierarchical `DocumentSymbol[]` (flattened with depth) or flat `SymbolInformation[]`.
pub fn parse_document_symbols(result: &Value, path: &Path) -> Vec<Symbol> {
    fn walk(items: &[Value], path: &Path, depth: usize, out: &mut Vec<Symbol>) {
        for s in items {
            if s.get("location").is_some() {
                out.extend(parse_symbol_information(s));
                continue;
            }
            let (line, col) = parse_position(&s["selectionRange"]["start"]).unwrap_or((0, 0));
            out.push(Symbol {
                name: s["name"].as_str().unwrap_or_default().to_owned(),
                detail: s["detail"].as_str().unwrap_or_default().to_owned(),
                kind: s["kind"].as_u64().unwrap_or(0),
                depth,
                location: Location { path: path.to_owned(), line, col },
            });
            if let Some(children) = s["children"].as_array() {
                walk(children, path, depth + 1, out);
            }
        }
    }
    let mut out = Vec::new();
    if let Some(items) = result.as_array() {
        walk(items, path, 0, &mut out);
    }
    out
}

/// `DocumentHighlight[]` as (start, end) LSP positions.
pub fn parse_highlights(result: &Value) -> Vec<((u32, u32), (u32, u32))> {
    result.as_array().into_iter().flatten().filter_map(|h| Some((parse_position(&h["range"]["start"])?, parse_position(&h["range"]["end"])?))).collect()
}

/// Inlay hints as (zero-based line, UTF-16 column, label with padding).
pub fn parse_inlay_hints(result: &Value) -> Vec<(u32, u32, String)> {
    result
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|h| {
            let (line, col) = parse_position(&h["position"])?;
            let mut label = match &h["label"] {
                Value::String(s) => s.clone(),
                Value::Array(parts) => parts.iter().filter_map(|p| p["value"].as_str()).collect(),
                _ => return None,
            };
            if h["paddingLeft"] == true {
                label.insert(0, ' ');
            }
            if h["paddingRight"] == true {
                label.push(' ');
            }
            Some((line, col, label))
        })
        .collect()
}

/// Folding ranges as (start line, end line), zero-based and inclusive, spanning 2+ lines.
pub fn parse_folding_ranges(result: &Value) -> Vec<(u32, u32)> {
    let mut ranges: Vec<(u32, u32)> = result
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| Some((r["startLine"].as_u64()? as u32, r["endLine"].as_u64()? as u32)))
        .filter(|(start, end)| end > start)
        .collect();
    ranges.sort_unstable();
    ranges.dedup();
    ranges
}

pub fn parse_workspace_symbols(result: &Value) -> Vec<Symbol> {
    result.as_array().into_iter().flatten().filter_map(parse_symbol_information).collect()
}

fn parse_symbol_information(s: &Value) -> Option<Symbol> {
    Some(Symbol {
        name: s["name"].as_str()?.to_owned(),
        detail: s["containerName"].as_str().unwrap_or_default().to_owned(),
        kind: s["kind"].as_u64().unwrap_or(0),
        depth: 0,
        location: parse_location(&s["location"])?,
    })
}

fn file_uri(path: &Path) -> String {
    Url::from_file_path(path).map(|u| u.to_string()).unwrap_or_default()
}

fn uri_to_path(uri: &str) -> Option<PathBuf> {
    Url::parse(uri).ok()?.to_file_path().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::Receiver;
    use std::time::{Duration, Instant};

    #[test]
    fn parses_responses() {
        let list = json!({ "items": [
            { "label": "Println", "kind": 3, "detail": "func(a ...any)", "sortText": "b", "textEdit": { "newText": "Println" } },
            { "label": "Errorf", "kind": 3, "sortText": "a" }
        ]});
        let items = parse_completions(&list);
        assert_eq!(items[0].label, "Errorf");
        assert_eq!(items[1].insert, "Println");
        assert!(parse_completions(&Value::Null).is_empty());

        let link = json!([{ "targetUri": "file:///tmp/a.go", "targetSelectionRange": { "start": { "line": 3, "character": 5 } } }]);
        assert_eq!(parse_locations(&link), vec![Location { path: "/tmp/a.go".into(), line: 3, col: 5 }]);

        assert_eq!(parse_hover(&json!({ "contents": { "kind": "plaintext", "value": " func f() \n" } })).as_deref(), Some("func f()"));
        assert_eq!(parse_hover(&Value::Null), None);

        let sig =
            json!({ "signatures": [{ "label": "f(a int, b string)", "parameters": [{ "label": [2, 7] }, { "label": "b string" }], "activeParameter": 1 }] });
        assert_eq!(parse_signature(&sig), Some(Signature { label: "f(a int, b string)".into(), active: Some((9, 17)) }));

        let actions = parse_code_actions(&json!([
            { "title": "Fix", "kind": "quickfix", "edit": { "changes": {} } },
            { "title": "Run", "command": "gopls.x", "arguments": [] },
            { "title": "Off", "disabled": { "reason": "no" } }
        ]));
        assert_eq!(actions.len(), 2);
        assert!(actions[0].edit.is_some() && actions[0].command.is_none());
        assert_eq!(actions[1].command.as_ref().unwrap()["command"], "gopls.x");
    }

    #[test]
    fn applies_edits_back_to_front() {
        let text = "package main\n\nfunc main() {\n\tfoo()\n}\n";
        let edits = vec![
            TextEdit { start: (3, 1), end: (3, 4), new_text: "bar".into() },
            TextEdit { start: (1, 0), end: (1, 0), new_text: "import \"fmt\"\n".into() },
            TextEdit { start: (1, 0), end: (1, 0), new_text: "// x\n".into() },
        ];
        assert_eq!(apply_edits(text, &edits), "package main\nimport \"fmt\"\n// x\n\nfunc main() {\n\tbar()\n}\n");

        let ws = json!({ "documentChanges": [{ "textDocument": { "uri": "file:///tmp/a.go", "version": 2 }, "edits": [
            { "range": { "start": { "line": 0, "character": 0 }, "end": { "line": 0, "character": 1 } }, "newText": "X" }
        ]}]});
        let parsed = parse_workspace_edit(&ws);
        assert_eq!(parsed[0].0, PathBuf::from("/tmp/a.go"));
        assert_eq!(parsed[0].1[0].new_text, "X");
    }

    fn wait_for<T>(rx: &Receiver<LspEvent>, mut f: impl FnMut(LspEvent) -> Option<T>) -> T {
        let deadline = Instant::now() + Duration::from_secs(30);
        while Instant::now() < deadline {
            if let Ok(event) = rx.recv_timeout(Duration::from_secs(1)) {
                if let Some(v) = f(event) {
                    return v;
                }
            }
        }
        panic!("timed out waiting for gopls");
    }

    /// Needs gopls and go installed: `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn gopls_end_to_end() {
        let dir = std::env::temp_dir().join(format!("sleepgo-lsp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        let file = dir.join("main.go");
        let src = "package main\n\nimport \"fmt\"\n\nfunc greet() string { return \"hi\" }\n\nfunc main() {\n\tfmt.Println(greet(), undefinedVar)\n}\n";
        std::fs::write(dir.join("go.mod"), "module sample\n\ngo 1.21\n").unwrap();
        std::fs::write(&file, src).unwrap();

        let (tx, rx) = std::sync::mpsc::channel();
        let client = LspClient::start(&dir, tx, egui::Context::default()).unwrap();
        client.did_open(&file, src);

        let diags = wait_for(&rx, |e| match e {
            LspEvent::Diagnostics { path, items } if path == file && !items.is_empty() => Some(items),
            _ => None,
        });
        assert_eq!(diags[0].severity, Severity::Error);
        assert_eq!(diags[0].line, 7);
        assert!(diags[0].message.contains("undefinedVar"), "{}", diags[0].message);

        let response = |id: i64| {
            move |e: LspEvent| match e {
                LspEvent::Response { id: got, result, .. } if got == id => Some(result),
                _ => None,
            }
        };

        // After "\tfmt." on line 7.
        let id = client.completion(&file, 7, 5);
        let items = parse_completions(&wait_for(&rx, response(id)));
        assert!(items.iter().any(|i| i.label == "Println"), "{items:?}");

        // On "greet" in the call.
        let id = client.definition(&file, 7, 14);
        let locs = parse_locations(&wait_for(&rx, response(id)));
        assert_eq!(locs, vec![Location { path: file.clone(), line: 4, col: 5 }]);

        let id = client.hover(&file, 7, 14);
        let hover = parse_hover(&wait_for(&rx, response(id))).unwrap();
        assert!(hover.contains("func greet() string"), "{hover}");

        // After "Println(greet()," — parameter info for Println.
        let id = client.signature_help(&file, 7, 21);
        let sig = parse_signature(&wait_for(&rx, response(id))).unwrap();
        assert!(sig.label.contains("a ...any"), "{sig:?}");

        let id = client.document_highlight(&file, 4, 6);
        assert_eq!(parse_highlights(&wait_for(&rx, response(id))).len(), 2);

        let id = client.references(&file, 4, 6);
        assert_eq!(parse_locations(&wait_for(&rx, response(id))).len(), 2);

        let id = client.rename(&file, 4, 6, "hello");
        let edits = parse_workspace_edit(&wait_for(&rx, response(id)));
        let renamed = apply_edits(src, &edits[0].1);
        assert!(renamed.contains("func hello() string") && renamed.contains("Println(hello(),"), "{renamed}");

        let id = client.document_symbols(&file);
        let symbols = parse_document_symbols(&wait_for(&rx, response(id)), &file);
        let names: Vec<&str> = symbols.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["greet", "main"]);

        // Parameter-name and variable-type hints.
        let calls = "package main\n\nfunc add(a, b int) int { return a + b }\n\nfunc use() {\n\tx := add(1, 2)\n\t_ = x\n}\n";
        let file4 = dir.join("calls.go");
        std::fs::write(&file4, calls).unwrap();
        client.did_open(&file4, calls);
        let id = client.inlay_hints(&file4, textpos::char_to_lsp(calls, calls.chars().count()));
        let hints = parse_inlay_hints(&wait_for(&rx, response(id)));
        let labels: Vec<&str> = hints.iter().map(|h| h.2.trim()).collect();
        assert!(labels.contains(&"a:") && labels.contains(&"b:") && labels.contains(&"int"), "{hints:?}");

        let id = client.folding_ranges(&file);
        let folds = parse_folding_ranges(&wait_for(&rx, response(id)));
        assert!(folds.contains(&(6, 7)), "{folds:?}");

        let id = client.workspace_symbols("greet");
        let symbols = parse_workspace_symbols(&wait_for(&rx, response(id)));
        assert!(symbols.iter().any(|s| s.name == "greet" && s.location.path == file), "{symbols:?}");

        // Unformatted code gets gofmt edits.
        let ugly = "package main\nfunc  main( ) {\n}\n";
        let file2 = dir.join("ugly.go");
        std::fs::write(&file2, ugly).unwrap();
        client.did_open(&file2, ugly);
        let id = client.formatting(&file2);
        let formatted = apply_edits(ugly, &parse_text_edits(&wait_for(&rx, response(id))));
        assert_eq!(formatted, "package main\n\nfunc main() {\n}\n");

        // Unused import is removed by organize imports.
        let imports = "package main\n\nimport \"os\"\n\nfunc main() {}\n";
        let file3 = dir.join("imports.go");
        std::fs::write(&file3, imports).unwrap();
        client.did_open(&file3, imports);
        let id = client.code_actions(&file3, (0, 0), (0, 0), Vec::new(), Some(&["source.organizeImports"]));
        let actions = parse_code_actions(&wait_for(&rx, response(id)));
        let edit = actions.iter().find_map(|a| a.edit.as_ref()).expect("organize imports edit");
        let organized = apply_edits(imports, &parse_workspace_edit(edit)[0].1);
        assert!(!organized.contains("\"os\""), "{organized}");

        drop(client);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
