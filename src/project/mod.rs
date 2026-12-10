//! An open project folder: tabs, gopls, git, runner, debugger and their state.
//! The window layout lives in `ui`, tool window contents in `panels`, and
//! popups and dialogs in `popups`.

mod conflicts;
mod findpopup;
mod panels;
mod popups;
mod switcher;
mod ui;
mod usages;

pub use ui::{menu_entry, paint_chevron, toolbar_button};

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use eframe::egui::{self, Pos2};
use serde_json::Value;

use crate::aichat::AiChat;
use crate::autoimport;
use crate::commands::Command;
use crate::database::Database;
use crate::debugger::{Breakpoints, Debugger, LaunchSpec, State};
use crate::diagram::Diagram;
use crate::docker::Docker;
use crate::editor::{self, Action, CompletionPopup, Hover, SignaturePopup, Tab};
use crate::git::{self, Git};
use crate::httpclient::HttpClient;
use crate::intentions::{self, Intention};
use crate::kube::Kube;
use crate::localhistory::{self, Revision};
use crate::lsp::{self, CodeAction, CompletionItem, Diagnostic, Location, LspClient, LspEvent, Severity, Symbol};
use crate::profiler::{self, Profiler};
use crate::runconfig::RunConfig;
use crate::runner::Runner;
use crate::search::{self, FindInFiles};
use crate::settings::Settings;
use crate::terminal;
use crate::toolwindow::{Side, ToolWindow};
use crate::watcher::{Change, Watcher};
use crate::workspace::{self, Entry};
use crate::{diff, highlight, templates, textpos, tools};

const MAX_NAV_HISTORY: usize = 50;
const MAX_RECENT_FILES: usize = 30;
/// Delay after typing before inlay hints, folding and structure are refreshed.
const REFRESH_DELAY: Duration = Duration::from_millis(400);
/// Delay after the cursor stops before usages under it are highlighted.
const HIGHLIGHT_DELAY: Duration = Duration::from_millis(250);

#[derive(Clone)]
enum LspRequest {
    Completion,
    Definition,
    Implementation,
    TypeDefinition,
    Hover,
    QuickDoc(PathBuf, usize),
    Signature(PathBuf),
    References,
    Rename,
    DocumentSymbols(PathBuf),
    Structure(PathBuf),
    WorkspaceSymbols,
    CodeActions,
    Formatting(PathBuf),
    /// Format, then write the file (Actions on Save).
    FormatThenSave(PathBuf),
    OrganizeImports,
    /// Quick fixes for an undefined package name (auto-import of a non-std package).
    AutoImport(PathBuf, String),
    /// Optimize imports, then continue saving.
    OrganizeThenSave(PathBuf),
    Command,
    InlayHints(PathBuf),
    Folding(PathBuf),
    Highlights(PathBuf),
    /// Does this name have implementations (gutter icon)? (file, generation, line, char index, ↓)
    ImplMark(PathBuf, u64, u32, usize, bool),
    /// Code Vision usage count: (file, generation, line of the name).
    UsageCount(PathBuf, u64, u32),
    /// Show Usages popup for the symbol declared at this location.
    UsagesPopup(Location),
    /// ⌘⌥F7: find the declaration first, then its usages.
    DefinitionForUsages,
    /// ⌃⇧P: the type of the expression under the caret.
    ExpressionType(PathBuf, usize),
}

#[derive(Clone, Copy, PartialEq)]
enum EverywhereTab {
    All,
    Types,
    Files,
    Symbols,
    Actions,
}

enum PickerKind {
    Structure,
    Recent,
    /// A fixed list, e.g. several implementations.
    Choices,
    RunConfigs,
    Everywhere {
        tab: EverywhereTab,
        request: Option<i64>,
        sent: String,
    },
}

#[derive(Clone)]
struct PickItem {
    label: String,
    detail: String,
    /// LSP `SymbolKind`; 0 for files and actions.
    kind: u64,
    depth: usize,
    location: Location,
    /// Set for actions (Search Everywhere) and run configurations.
    action: Option<Command>,
    config: Option<usize>,
}

impl PickItem {
    fn file(root: &Path, path: PathBuf) -> Self {
        Self {
            label: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            detail: path.parent().map(|d| rel(root, d)).unwrap_or_default(),
            kind: 0,
            depth: 0,
            location: Location { path, line: 0, col: 0 },
            action: None,
            config: None,
        }
    }

    /// A command to run, shown with its shortcut.
    fn action(command: Command) -> Self {
        let shortcut = crate::commands::shortcut_for(&command).map(|s| egui::Context::default().format_shortcut(&s)).unwrap_or_default();
        Self {
            label: command.title(),
            detail: shortcut,
            kind: 0,
            depth: 0,
            location: Location { path: PathBuf::new(), line: 0, col: 0 },
            action: Some(command),
            config: None,
        }
    }

    fn symbol(s: Symbol) -> Self {
        Self { label: s.name, detail: s.detail, kind: s.kind, depth: s.depth, location: s.location, action: None, config: None }
    }
}

/// A searchable popup list: Search Everywhere, Recent Files, File Structure, …
struct Picker {
    title: String,
    kind: PickerKind,
    query: String,
    selected: usize,
    focus: bool,
    items: Vec<PickItem>,
}

impl Picker {
    fn new(title: &str, kind: PickerKind, items: Vec<PickItem>) -> Self {
        Self { title: title.to_owned(), kind, query: String::new(), selected: 0, focus: true, items }
    }
}

/// The import path of a gopls "Add import: \"path\"" quick fix.
fn import_fix_path(title: &str) -> Option<String> {
    let rest = title.strip_prefix("Add import:")?.trim();
    let path = rest.rsplit(' ').next()?.trim_matches('"');
    (!path.is_empty()).then(|| path.to_owned())
}

enum MenuItem {
    Lsp(CodeAction),
    Local(Intention),
}

impl MenuItem {
    fn title(&self) -> &str {
        match self {
            MenuItem::Lsp(a) => &a.title,
            MenuItem::Local(i) => &i.title,
        }
    }
}

struct CodeActionMenu {
    title: &'static str,
    path: PathBuf,
    items: Vec<MenuItem>,
    selected: usize,
    pos: Pos2,
}

struct RenameDialog {
    path: PathBuf,
    idx: usize,
    name: String,
    focus: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum NewKind {
    GoFile,
    GoApplication,
    GoTest,
    Directory,
}

struct NewItemDialog {
    dir: PathBuf,
    name: String,
    kind: NewKind,
    error: Option<String>,
    focus: bool,
}

/// One line in the Find tool window: a usage or a text match.
#[derive(Clone)]
struct Usage {
    location: Location,
    preview: String,
}

enum TreeAction {
    Open(PathBuf),
    NewFile(PathBuf),
    NewDirectory(PathBuf),
    Reveal(PathBuf),
}

#[derive(Default)]
struct FindBar {
    query: String,
    replace: String,
    opts: search::Options,
    show_replace: bool,
    focus: bool,
    /// ⌘G / ⇧⌘G pressed: move to the next (1) or previous (-1) match.
    step: i8,
    matches: Vec<(usize, usize)>,
    current: Option<usize>,
    error: Option<String>,
    /// (tab path, text version, query, options) the matches were computed for.
    key: Option<(PathBuf, i32, String, search::Options)>,
}

struct QuickDoc {
    path: PathBuf,
    cursor: usize,
    text: String,
}

struct DiffView {
    path: PathBuf,
    titles: (String, String),
    rows: Vec<diff::Row>,
}

/// One editor pane of a split editor.
struct Pane {
    /// Tab shown here; for the focused pane `Project::active` is used instead.
    tab: Option<usize>,
    /// Relative width.
    weight: f32,
}

struct HistoryView {
    path: PathBuf,
    revisions: Vec<Revision>,
    selected: usize,
    rows: Vec<diff::Row>,
}

struct ConfigEditor {
    configs: Vec<RunConfig>,
    selected: usize,
}

#[derive(Default)]
struct CommitState {
    message: String,
    amend: bool,
    /// Changed files left out of the next commit.
    excluded: HashSet<PathBuf>,
}

pub struct Project {
    pub root: PathBuf,
    /// Shown in its own window (Move Tab to New Window) instead of a project tab.
    pub detached: bool,
    settings: Settings,
    tree: Vec<Entry>,
    expanded: HashSet<PathBuf>,
    /// The project's root node in the Project tree is folded.
    root_collapsed: bool,
    files: Vec<PathBuf>,
    tabs: Vec<Tab>,
    /// Tab of the focused editor pane.
    active: Option<usize>,
    /// Editor panes, left to right (one unless split).
    panes: Vec<Pane>,
    focus_pane: usize,
    last_active: Option<PathBuf>,
    recent_files: Vec<PathBuf>,
    closed_tabs: Vec<PathBuf>,
    lsp: Option<LspClient>,
    lsp_status: String,
    lsp_rx: Receiver<LspEvent>,
    pending: HashMap<i64, LspRequest>,
    diagnostics: HashMap<PathBuf, Vec<Diagnostic>>,
    /// Package names auto-import already handled per file, kept while the file still uses
    /// them, so an undone import isn't added again.
    import_tried: HashSet<(PathBuf, String)>,
    completion: Option<CompletionPopup>,
    signature: Option<SignaturePopup>,
    signature_request: Option<i64>,
    hover: Option<Hover>,
    quick_doc: Option<QuickDoc>,
    highlights: (PathBuf, Vec<(usize, usize)>),
    highlight_due: Option<(Instant, PathBuf, usize)>,
    nav_back: Vec<(PathBuf, usize)>,
    nav_forward: Vec<(PathBuf, usize)>,
    selection_stack: Vec<(usize, usize)>,
    breakpoints: Breakpoints,
    bookmarks: HashMap<PathBuf, BTreeSet<u32>>,
    debugger: Option<Debugger>,
    runner: Runner,
    configs: Vec<RunConfig>,
    selected_config: usize,
    selected_test: Option<usize>,
    git: Git,
    commit: CommitState,
    selected_commit: Option<(String, String)>,
    left: Option<ToolWindow>,
    bottom: Option<ToolWindow>,
    right: Option<ToolWindow>,
    picker: Option<Picker>,
    code_actions: Option<CodeActionMenu>,
    rename: Option<RenameDialog>,
    new_item: Option<NewItemDialog>,
    goto_line: Option<String>,
    new_branch: Option<String>,
    config_editor: Option<ConfigEditor>,
    diff: Option<DiffView>,
    history: Option<HistoryView>,
    find_bar: Option<FindBar>,
    find_popup: findpopup::FindPopup,
    /// Earlier Find window results kept by "Open results in new tab".
    find_saved: Vec<(String, Vec<Usage>)>,
    todo: FindInFiles,
    find_title: String,
    usages: Vec<Usage>,
    structure: (PathBuf, Vec<Symbol>),
    status: String,
    terminal: terminal::Sessions,
    profiler: Profiler,
    docker: Docker,
    kube: Kube,
    http: HttpClient,
    ai: AiChat,
    database: Database,
    diagram: Diagram,
    go_version: String,
    /// When each Go tab's inlay hints, folding and structure should be refreshed.
    refresh_due: HashMap<PathBuf, Instant>,
    /// SleepGo's own intentions, shown together with gopls' code actions.
    local_intentions: Vec<Intention>,
    /// Commands for the app to run (Search Everywhere actions, toolbar).
    requests: Vec<Command>,
    /// Project view sizes of files and folders, computed in the background.
    sizes: HashMap<PathBuf, workspace::FileInfo>,
    sizes_rx: Option<Receiver<HashMap<PathBuf, workspace::FileInfo>>>,
    sizes_due: bool,
    /// Code Vision authors from git blame, per file.
    authors_tx: mpsc::Sender<(PathBuf, Vec<(u32, String)>)>,
    authors_rx: Receiver<(PathBuf, Vec<(u32, String)>)>,
    /// Git author (user.name, user.email) and the status bar editor for it.
    git_user: (String, String),
    git_user_edit: Option<(String, String)>,
    usages_popup: Option<usages::UsagesPopup>,
    switcher: Option<switcher::Switcher>,
    /// ⌃⇧0…9 bookmarks: number → (file, zero-based line).
    numbered_bookmarks: HashMap<u8, (PathBuf, u32)>,
    /// Where the last Go to Declaration started, to show usages when it is the declaration itself.
    definition_origin: Option<Location>,
    /// Files whose implementation gutter icons should be (re)computed.
    impl_due: HashSet<PathBuf>,
    /// `go mod download` on open (Settings › Go › Go Modules).
    deps_started: bool,
    deps_rx: Option<Receiver<String>>,
    /// External changes to open files and the tree (GoLand's file watcher).
    watcher: Watcher,
    watched_files: Vec<PathBuf>,
    watch_dirs_due: bool,
    /// An edited tab whose file also changed on disk: GoLand's File Cache Conflict.
    conflict: Option<PathBuf>,
    /// Resolve Conflicts… (the Conflicts dialog and its Merge Revisions window).
    merge_dialog: Option<conflicts::ConflictsDialog>,
    /// Abort Merge waiting for confirmation: the repository.
    abort_merge: Option<PathBuf>,
}

impl Project {
    pub fn new(root: PathBuf, ctx: &egui::Context) -> Self {
        // Start loading the standard library's package names for auto-import.
        let _ = autoimport::std_packages();
        let (tx, lsp_rx) = mpsc::channel();
        let (lsp, lsp_status) = match LspClient::start(&root, tx, ctx.clone()) {
            Ok(client) => (Some(client), "gopls: starting…".to_owned()),
            Err(e) => (None, format!("gopls unavailable: {e}")),
        };
        let tree = workspace::scan(&root);
        let go_version = go_version();
        let (authors_tx, authors_rx) = mpsc::channel();
        let git_user = git::user(&root);
        let mut todo = FindInFiles::default();
        todo.query = r"\b(TODO|FIXME)\b".to_owned();
        todo.opts = search::Options { case_sensitive: true, whole_word: false, regex: true };
        let mut project = Self {
            files: workspace::files(&tree),
            tree,
            expanded: HashSet::new(),
            root_collapsed: false,
            git: Git::new(&root, ctx),
            terminal: terminal::Sessions::new(&root),
            configs: vec![RunConfig::app("."), RunConfig::tests("./...")],
            root,
            detached: false,
            settings: Settings::default(),
            tabs: Vec::new(),
            active: None,
            panes: vec![Pane { tab: None, weight: 1.0 }],
            focus_pane: 0,
            last_active: None,
            recent_files: Vec::new(),
            closed_tabs: Vec::new(),
            lsp,
            lsp_status,
            lsp_rx,
            pending: HashMap::new(),
            diagnostics: HashMap::new(),
            import_tried: HashSet::new(),
            completion: None,
            signature: None,
            signature_request: None,
            hover: None,
            quick_doc: None,
            highlights: (PathBuf::new(), Vec::new()),
            highlight_due: None,
            nav_back: Vec::new(),
            nav_forward: Vec::new(),
            selection_stack: Vec::new(),
            breakpoints: Breakpoints::new(),
            bookmarks: HashMap::new(),
            debugger: None,
            runner: Runner::new(),
            selected_config: 0,
            selected_test: None,
            commit: CommitState::default(),
            selected_commit: None,
            left: Some(ToolWindow::Project),
            bottom: None,
            right: None,
            picker: None,
            code_actions: None,
            rename: None,
            new_item: None,
            goto_line: None,
            new_branch: None,
            config_editor: None,
            diff: None,
            history: None,
            find_bar: None,
            find_popup: findpopup::FindPopup::default(),
            find_saved: Vec::new(),
            todo,
            find_title: String::new(),
            usages: Vec::new(),
            structure: (PathBuf::new(), Vec::new()),
            status: String::new(),
            profiler: Profiler::default(),
            docker: Docker::default(),
            kube: Kube::default(),
            http: HttpClient::default(),
            ai: AiChat::default(),
            database: Database::default(),
            diagram: Diagram::default(),
            go_version,
            refresh_due: HashMap::new(),
            local_intentions: Vec::new(),
            requests: Vec::new(),
            sizes: HashMap::new(),
            sizes_rx: None,
            sizes_due: false,
            authors_tx,
            authors_rx,
            git_user,
            git_user_edit: None,
            deps_started: false,
            deps_rx: None,
            definition_origin: None,
            usages_popup: None,
            switcher: None,
            numbered_bookmarks: HashMap::new(),
            impl_due: HashSet::new(),
            watcher: Watcher::start(ctx),
            watched_files: Vec::new(),
            watch_dirs_due: true,
            conflict: None,
            merge_dialog: None,
            abort_merge: None,
        };
        project.start_sizes(ctx);
        project
    }

    /// Restarts gopls and refreshes the Go version after Settings › Go changed.
    pub fn go_settings_changed(&mut self, ctx: &egui::Context) {
        self.go_version = go_version();
        let (tx, rx) = mpsc::channel();
        self.lsp_rx = rx;
        self.pending.clear();
        self.lsp = None;
        match LspClient::start(&self.root, tx, ctx.clone()) {
            Ok(client) => {
                for tab in self.tabs.iter().filter(|t| t.is_go()) {
                    client.did_open(&tab.path, &tab.text);
                }
                self.lsp = Some(client);
                self.lsp_status = "gopls: starting…".to_owned();
            }
            Err(e) => self.lsp_status = format!("gopls unavailable: {e}"),
        }
    }

    /// Asks gopls, name by name, which interfaces/types have implementations (gutter icons).
    fn request_impl_marks(&mut self, path: &Path) {
        let Some(lsp) = &self.lsp else {
            return;
        };
        let Some(tab) = self.tabs.iter_mut().find(|t| t.path == path && t.is_go()) else {
            return;
        };
        tab.impl_generation += 1;
        tab.impl_marks.clear();
        let generation = tab.impl_generation;
        // Code Vision: how many usages each declaration has (and implementations, for interfaces).
        tab.vision = highlight::vision_names(&tab.text)
            .into_iter()
            .take(300)
            .map(|v| editor::VisionEntry {
                line: v.line,
                idx: tab.text[..v.byte.min(tab.text.len())].chars().count(),
                usages: None,
                implementations: v.interface.then_some(0),
            })
            .collect();
        for v in &tab.vision {
            let (line, col) = textpos::char_to_lsp(&tab.text, v.idx);
            let id = lsp.references(&tab.path, line, col);
            self.pending.insert(id, LspRequest::UsageCount(tab.path.clone(), generation, line));
        }
        for c in highlight::impl_candidates(&tab.text).into_iter().take(300) {
            let idx = tab.text[..c.byte.min(tab.text.len())].chars().count();
            let (line, col) = textpos::char_to_lsp(&tab.text, idx);
            let id = lsp.implementation(&tab.path, line, col);
            self.pending.insert(id, LspRequest::ImplMark(tab.path.clone(), generation, line, idx, c.down));
        }
    }

    /// The identifier at an LSP location, for popup titles.
    fn word_at(&self, l: &Location) -> String {
        let line = self.line_text(l);
        let full = match self.tabs.iter().find(|t| t.path == l.path) {
            Some(t) => t.text.split('\n').nth(l.line as usize).unwrap_or_default().to_owned(),
            None => line,
        };
        let chars: Vec<char> = full.chars().collect();
        let at = (l.col as usize).min(chars.len());
        let is_word = |c: &char| c.is_alphanumeric() || *c == '_';
        let start = chars[..at].iter().rposition(|c| !is_word(c)).map_or(0, |p| p + 1);
        let end = chars[at..].iter().position(|c| !is_word(c)).map_or(chars.len(), |p| at + p);
        chars[start..end].iter().collect()
    }

    /// Reloads an open Annotate column (after a save or a commit).
    fn reblame(&mut self, i: usize) {
        if self.tabs[i].blame.is_some() {
            if let Ok(lines) = self.git.blame(&self.tabs[i].path) {
                self.tabs[i].blame = Some(lines);
            }
        }
    }

    /// Whether Go is set up (GOROOT found); shown as a banner when not.
    pub fn go_missing(&self) -> bool {
        self.go_version.is_empty()
    }

    fn start_sizes(&mut self, ctx: &egui::Context) {
        let (tx, rx) = mpsc::channel();
        self.sizes_rx = Some(rx);
        let (root, ctx) = (self.root.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(workspace::infos(&root));
            ctx.request_repaint();
        });
    }

    /// Recomputes the Code Vision authors of `path` from git blame.
    fn request_authors(&self, path: &Path) {
        if !self.git.is_repo {
            return;
        }
        let Some(top) = self.git.repo_of(path) else {
            return;
        };
        let (tx, path) = (self.authors_tx.clone(), path.to_owned());
        std::thread::spawn(move || {
            let (Ok(blame), Ok(text)) = (git::blame_file(&top, &path), fs::read_to_string(&path)) else {
                return;
            };
            let blocks = highlight::vision_blocks(&path, &text);
            let _ = tx.send((path, git::code_authors(&blame, &blocks)));
        });
    }

    /// `go mod download` once per project, like GoLand's automatic dependency download.
    fn download_dependencies(&mut self) {
        self.deps_started = true;
        if !self.settings.download_deps || !self.root.join("go.mod").is_file() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.deps_rx = Some(rx);
        let root = self.root.clone();
        std::thread::spawn(move || {
            let mut cmd = std::process::Command::new(tools::resolve("go"));
            cmd.current_dir(&root).args(["mod", "download"]);
            let (ok, _, err) = tools::run_capture(&mut cmd);
            let _ = tx.send(if ok {
                "Go module dependencies downloaded".to_owned()
            } else {
                format!("go mod download: {}", err.lines().next().unwrap_or_default())
            });
        });
        self.status = "Downloading Go module dependencies…".to_owned();
    }

    /// Salt for this project's panel and widget ids.
    pub fn ui_id(&self) -> egui::Id {
        egui::Id::new(("project", &self.root))
    }

    pub fn name(&self) -> String {
        self.root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    }

    /// Saves everything and stops child processes before the project is dropped.
    pub fn shutdown(&mut self) {
        // An unresolved File Cache Conflict keeps the disk version; the edits go to Local History.
        if let Some(tab) = self.conflict.as_ref().and_then(|c| self.tabs.iter().find(|t| t.path == *c)) {
            localhistory::record(&tab.path, &tab.text, "Memory changes (File Cache Conflict)");
        }
        self.save_all();
        self.runner.stop();
        if let Some(dbg) = &mut self.debugger {
            dbg.stop();
        }
    }

    fn rescan(&mut self) {
        self.tree = workspace::scan(&self.root);
        self.files = workspace::files(&self.tree);
        self.sizes_due = true;
        self.watch_dirs_due = true;
    }

    /// Hands the open files (and, after a rescan, the tree's folders) to the watcher and
    /// applies what it saw change on disk.
    fn watch_external_changes(&mut self, ctx: &egui::Context) {
        let files: Vec<PathBuf> = self.tabs.iter().map(|t| t.path.clone()).collect();
        if files != self.watched_files || self.watch_dirs_due {
            let dirs = self.watch_dirs_due.then(|| {
                fn walk(entries: &[Entry], out: &mut Vec<PathBuf>) {
                    for e in entries {
                        if let Some(children) = &e.children {
                            out.push(e.path.clone());
                            walk(children, out);
                        }
                    }
                }
                let mut dirs = vec![self.root.clone()];
                walk(&self.tree, &mut dirs);
                dirs
            });
            if dirs.is_some() {
                self.watcher.watch_git(self.git.state_files());
            }
            self.watcher.watch(files.clone(), dirs);
            self.watched_files = files;
            self.watch_dirs_due = false;
        }
        let (mut tree, mut git) = (false, false);
        for change in self.watcher.poll() {
            match change {
                Change::Files(paths) => {
                    for path in paths {
                        if let Some(i) = self.tabs.iter().position(|t| t.path == path) {
                            self.sync_tab(i);
                        }
                    }
                }
                Change::Tree => tree = true,
                Change::Git => git = true,
            }
        }
        if tree {
            self.rescan();
        }
        if tree || git {
            self.git.refresh(ctx);
        }
    }

    /// Takes a tab's file from disk when it changed there: silently when the tab is
    /// unmodified, through the File Cache Conflict dialog when it has edits.
    fn sync_tab(&mut self, i: usize) {
        let tab = &self.tabs[i];
        match fs::read_to_string(&tab.path) {
            Ok(disk) if disk == tab.text => {}
            Ok(disk) if !tab.dirty => self.load_from_disk(i, disk),
            Ok(_) => {
                if self.conflict.is_none() {
                    self.conflict = Some(tab.path.clone());
                }
            }
            // Deleted outside: GoLand closes its editor.
            Err(_) if !tab.dirty && !tab.path.exists() => self.close_tab(i),
            Err(_) => {}
        }
    }

    /// Replaces a tab's text with the file's, keeping the caret's line and column.
    fn load_from_disk(&mut self, i: usize, disk: String) {
        let tab = &mut self.tabs[i];
        localhistory::record(&tab.path, &disk, "External change");
        let (line, col) = textpos::char_to_lsp(&tab.text, tab.cursor);
        tab.text = disk;
        tab.version += 1;
        tab.dirty = false;
        tab.cursor = textpos::lsp_to_char(&tab.text, line, col).min(tab.text.chars().count());
        tab.selection = (tab.cursor, tab.cursor);
        tab.snippet = None;
        self.notify_change(i);
        if self.conflict.as_ref() == Some(&self.tabs[i].path) {
            self.conflict = None;
        }
    }

    /// "Sync external changes when switching to the IDE window".
    pub fn sync_external(&mut self, ctx: &egui::Context) {
        // Backwards: a file deleted outside closes its tab.
        for i in (0..self.tabs.len()).rev() {
            self.sync_tab(i);
        }
        self.rescan();
        self.git.refresh(ctx);
    }

    /// The project and its editor tabs, for "Reopen projects on startup".
    pub fn open_state(&self) -> crate::recent::OpenProject {
        crate::recent::OpenProject { root: self.root.clone(), files: self.tabs.iter().map(|t| t.path.clone()).collect(), active_file: self.active }
    }

    /// Reopens the editor tabs saved by `open_state`, in their order.
    pub fn restore_tabs(&mut self, files: &[PathBuf], active: Option<usize>) {
        if !self.tabs.is_empty() {
            return;
        }
        for file in files {
            if let Some(i) = self.open_tab(file.clone(), false) {
                self.active = Some(i);
            }
        }
        if let Some(i) = active.and_then(|a| files.get(a)).and_then(|f| self.tabs.iter().position(|t| t.path == *f)) {
            self.active = Some(i);
        }
    }

    pub fn has_unsaved(&self) -> bool {
        self.tabs.iter().any(|t| t.dirty && self.conflict.as_ref() != Some(&t.path))
    }

    /// GoLand's autosave (idle, switching to another app or the built-in terminal):
    /// writes edited files as they are, without the Actions on Save. A tab in a
    /// File Cache Conflict waits for the user's choice.
    pub fn autosave(&mut self, ctx: &egui::Context) {
        if self.has_unsaved() {
            self.save_all();
            self.git.refresh(ctx);
        }
    }

    pub fn open_file(&mut self, path: PathBuf) -> Option<usize> {
        self.open_tab(path, true)
    }

    /// Opens `path` at a 1-based line and column (`sleepgo --line N --column M`).
    pub fn open_at(&mut self, path: PathBuf, line: u32, column: u32) {
        if let Some(i) = self.open_file(path) {
            let tab = &mut self.tabs[i];
            let idx = textpos::lsp_to_char(&tab.text, line.saturating_sub(1), column.saturating_sub(1));
            tab.jump(idx);
        }
    }

    /// Whether `path` is open in an editor tab.
    pub fn has_open(&self, path: &Path) -> bool {
        self.tabs.iter().any(|t| t.path == path)
    }

    fn open_tab(&mut self, path: PathBuf, activate: bool) -> Option<usize> {
        let path = path.canonicalize().unwrap_or(path);
        if let Some(i) = self.tabs.iter().position(|t| t.path == path) {
            if activate {
                self.active = Some(i);
            }
            return Some(i);
        }
        match fs::read_to_string(&path) {
            Ok(text) => {
                localhistory::record(&path, &text, "Opened");
                let tab = Tab::new(path, text);
                if tab.is_go() {
                    if let Some(lsp) = &self.lsp {
                        lsp.did_open(&tab.path, &tab.text);
                    }
                    self.refresh_due.insert(tab.path.clone(), Instant::now());
                    self.impl_due.insert(tab.path.clone());
                }
                // Code Vision authors for every file type, not only Go.
                self.request_authors(&tab.path);
                // GoLand opens a new tab next to the current one.
                let at = self.active.map_or(self.tabs.len(), |a| a + 1).min(self.tabs.len());
                self.tabs.insert(at, tab);
                if let Some(a) = self.active.filter(|&a| a >= at) {
                    self.active = Some(a + 1);
                }
                for pane in &mut self.panes {
                    if let Some(t) = pane.tab.filter(|&t| t >= at) {
                        pane.tab = Some(t + 1);
                    }
                }
                if activate || self.active.is_none() {
                    self.active = Some(at);
                }
                Some(at)
            }
            Err(e) => {
                self.status = format!("Cannot open {}: {e}", path.display());
                None
            }
        }
    }

    fn goto_char(&mut self, path: PathBuf, idx: usize) {
        if let Some(i) = self.open_file(path) {
            self.tabs[i].jump(idx);
        }
    }

    /// Opens `path` at an LSP position (zero-based line, UTF-16 column).
    fn goto_lsp(&mut self, location: Location) {
        if let Some(i) = self.open_file(location.path) {
            let tab = &mut self.tabs[i];
            let idx = textpos::lsp_to_char(&tab.text, location.line, location.col);
            tab.jump(idx);
        }
    }

    fn goto_line(&mut self, path: PathBuf, line: u32) {
        self.goto_lsp(Location { path, line: line.saturating_sub(1), col: 0 });
    }

    fn current_location(&self) -> Option<(PathBuf, usize)> {
        self.active.map(|i| (self.tabs[i].path.clone(), self.tabs[i].cursor))
    }

    fn push_nav(&mut self) {
        if let Some(here) = self.current_location() {
            self.nav_back.push(here);
            self.nav_forward.clear();
            if self.nav_back.len() > MAX_NAV_HISTORY {
                self.nav_back.remove(0);
            }
        }
    }

    /// Closing a tab saves it, like GoLand's autosave.
    fn close_tab(&mut self, i: usize) {
        if self.tabs[i].dirty {
            self.write_tab(i);
        }
        let tab = self.tabs.remove(i);
        if tab.is_go() {
            if let Some(lsp) = &self.lsp {
                lsp.did_close(&tab.path);
            }
        }
        self.closed_tabs.push(tab.path);
        for (p, pane) in self.panes.iter_mut().enumerate() {
            pane.tab = match pane.tab {
                Some(t) if t > i => Some(t - 1),
                Some(t) if t == i || p == self.focus_pane => None,
                other => other,
            };
        }
        self.active = match self.active {
            Some(a) if a > i => Some(a - 1),
            Some(a) if a == i => None,
            other => other,
        };
        // A pane left without a tab closes, like in GoLand; the last one shows a neighbor tab.
        if self.active.is_none() {
            if self.panes.len() > 1 {
                self.close_pane(self.focus_pane);
            } else if !self.tabs.is_empty() {
                self.active = Some(i.min(self.tabs.len() - 1));
            }
        }
        let focus = self.focus_pane;
        let mut p = 0;
        while p < self.panes.len() && self.panes.len() > 1 {
            if p != focus && self.panes[p].tab.is_none() {
                self.panes.remove(p);
                if p < self.focus_pane {
                    self.focus_pane -= 1;
                }
            } else {
                p += 1;
            }
        }
    }

    fn write_tab(&mut self, i: usize) {
        let tab = &mut self.tabs[i];
        match fs::write(&tab.path, &tab.text) {
            Ok(()) => {
                tab.dirty = false;
                localhistory::record(&tab.path, &tab.text, "");
                self.status = format!("Saved {}", rel(&self.root, &tab.path));
                let path = tab.path.clone();
                self.request_authors(&path);
                self.reblame(i);
                self.impl_due.insert(path);
                // Usages elsewhere may have changed too.
                let open: Vec<PathBuf> = self.tabs.iter().filter(|t| t.is_go()).map(|t| t.path.clone()).collect();
                self.impl_due.extend(open);
            }
            Err(e) => self.status = format!("Cannot save {}: {e}", tab.path.display()),
        }
    }

    /// ⌘S: runs the Actions on Save (optimize imports, reformat) first.
    fn save(&mut self, i: usize, ctx: &egui::Context) {
        let tab = &self.tabs[i];
        let path = tab.path.clone();
        if let (true, Some(lsp)) = (tab.is_go(), &self.lsp) {
            if self.settings.optimize_imports_on_save {
                let id = lsp.code_actions(&path, (0, 0), (0, 0), Vec::new(), Some(&["source.organizeImports"]));
                self.pending.insert(id, LspRequest::OrganizeThenSave(path));
                return;
            }
            if self.settings.format_on_save {
                let id = lsp.formatting(&path);
                self.pending.insert(id, LspRequest::FormatThenSave(path));
                return;
            }
        }
        self.write_tab(i);
        self.git.refresh(ctx);
    }

    /// Writes every edited tab, except one waiting in the File Cache Conflict dialog.
    fn save_all(&mut self) {
        for i in 0..self.tabs.len() {
            if self.tabs[i].dirty && self.conflict.as_ref() != Some(&self.tabs[i].path) {
                self.write_tab(i);
            }
        }
    }

    /// Picks up changes on disk (e.g. from `go fmt`, `git checkout`) in unmodified tabs.
    fn reload_clean_tabs(&mut self) {
        for i in 0..self.tabs.len() {
            if self.tabs[i].dirty {
                continue;
            }
            if let Ok(disk) = fs::read_to_string(&self.tabs[i].path) {
                if disk != self.tabs[i].text {
                    self.load_from_disk(i, disk);
                }
            }
        }
    }

    fn notify_change(&mut self, i: usize) {
        let tab = &self.tabs[i];
        if tab.is_go() {
            if let Some(lsp) = &self.lsp {
                lsp.did_change(&tab.path, tab.version, &tab.text);
            }
            self.refresh_due.insert(tab.path.clone(), Instant::now() + REFRESH_DELAY);
        }
    }

    /// Requests inlay hints, folding ranges and (for the active file) structure when due.
    fn refresh_decorations(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        let due: Vec<PathBuf> = self.refresh_due.iter().filter(|(_, t)| **t <= now).map(|(p, _)| p.clone()).collect();
        if let Some(next) = self.refresh_due.values().filter(|t| **t > now).min() {
            ctx.request_repaint_after(*next - now);
        }
        let active = self.active.map(|i| self.tabs[i].path.clone());
        let Some(lsp) = &self.lsp else {
            return;
        };
        for path in due {
            self.refresh_due.remove(&path);
            // Only Go files go to gopls (it reports "no package metadata" for others).
            let Some(tab) = self.tabs.iter().find(|t| t.path == path && t.is_go()) else {
                continue;
            };
            let end = textpos::char_to_lsp(&tab.text, tab.text.chars().count());
            let id = lsp.inlay_hints(&path, end);
            self.pending.insert(id, LspRequest::InlayHints(path.clone()));
            let id = lsp.folding_ranges(&path);
            self.pending.insert(id, LspRequest::Folding(path.clone()));
            if active.as_ref() == Some(&path) {
                let id = lsp.document_symbols(&path);
                self.pending.insert(id, LspRequest::Structure(path));
            }
        }
        if let Some((at, path, cursor)) = self.highlight_due.clone() {
            if at <= now {
                self.highlight_due = None;
                if let Some(tab) = self.tabs.iter().find(|t| t.path == path && t.is_go()) {
                    let (line, col) = textpos::char_to_lsp(&tab.text, cursor);
                    let id = lsp.document_highlight(&path, line, col);
                    self.pending.insert(id, LspRequest::Highlights(path));
                }
            } else {
                ctx.request_repaint_after(at - now);
            }
        }
    }

    fn activate_tool_window(&mut self, tw: ToolWindow, ctx: &egui::Context, from_stripe: bool) {
        let slot = match tw.side() {
            Side::Left => &mut self.left,
            Side::Bottom => &mut self.bottom,
            Side::Right => &mut self.right,
        };
        // A shown tool window hides again, as in GoLand. Only the Terminal shortcut (⌥F12)
        // first moves the focus back to a shown but unfocused terminal.
        let refocus = tw == ToolWindow::Terminal && !terminal::has_focus(ctx) && !from_stripe;
        if *slot == Some(tw) && !refocus {
            *slot = None;
            if tw == ToolWindow::Terminal {
                ctx.memory_mut(|m| m.surrender_focus(terminal::terminal_id()));
            }
            return;
        }
        *slot = Some(tw);
        match tw {
            ToolWindow::Terminal => ctx.memory_mut(|m| m.request_focus(terminal::terminal_id())),
            ToolWindow::Git => self.git.load_log(ctx),
            ToolWindow::Todo if self.todo.hits.is_empty() && !self.todo.running() => {
                self.todo.start(self.files.clone(), ctx);
            }
            ToolWindow::Structure => {
                if let Some(path) = self.active.map(|i| self.tabs[i].path.clone()) {
                    self.refresh_due.insert(path, Instant::now());
                }
            }
            _ => {}
        }
    }

    /// Shows a tool window without toggling it off.
    fn show_tool_window(&mut self, tw: ToolWindow) {
        match tw.side() {
            Side::Left => self.left = Some(tw),
            Side::Bottom => self.bottom = Some(tw),
            Side::Right => self.right = Some(tw),
        }
    }

    fn run_go(&mut self, args: &[&str], ctx: &egui::Context) {
        self.save_all();
        self.runner.start(&self.root, args, ctx);
        self.show_tool_window(ToolWindow::Run);
    }

    fn run_config(&mut self, index: usize, ctx: &egui::Context) {
        let Some(config) = self.configs.get(index).cloned() else {
            return;
        };
        self.selected_config = index;
        self.save_all();
        self.selected_test = None;
        self.runner.start_config(&self.root, &config, ctx);
        self.show_tool_window(ToolWindow::Run);
    }

    fn debug_config(&mut self, index: usize, ctx: &egui::Context) {
        let Some(config) = self.configs.get(index).cloned() else {
            return;
        };
        self.selected_config = index;
        self.save_all();
        if let Some(dbg) = &mut self.debugger {
            dbg.stop();
        }
        self.debugger = None;
        self.show_tool_window(ToolWindow::Debug);
        let (mode, args) = config.debug_args();
        let program = self.root.join(&config.package);
        let spec = LaunchSpec { mode, program: program.canonicalize().unwrap_or(program), args, env: config.env_pairs() };
        match Debugger::start(&self.root, &spec, ctx) {
            Ok(dbg) => self.debugger = Some(dbg),
            Err(e) => self.status = format!("Cannot start Delve: {e}. Install it with: go install github.com/go-delve/delve/cmd/dlv@latest"),
        }
    }

    /// Selects a configuration with the same name, replacing it, or adds it.
    fn upsert_config(&mut self, config: RunConfig) -> usize {
        match self.configs.iter().position(|c| c.name == config.name) {
            Some(i) => {
                self.configs[i] = config;
                i
            }
            None => {
                self.configs.push(config);
                self.configs.len() - 1
            }
        }
    }

    /// The run configuration for the code at the cursor (⌃⇧R), like GoLand's context configuration.
    fn context_config(&self) -> Option<RunConfig> {
        let tab = &self.tabs[self.active?];
        let package = self.package_of(&tab.path);
        let byte = textpos::char_to_byte(&tab.text, tab.cursor);
        let func = highlight::scope_path(&tab.text, byte).last().cloned().unwrap_or_default();
        let runnable = func == "main" || ["Test", "Benchmark", "Fuzz", "Example"].iter().any(|p| func.starts_with(p));
        Some(if runnable {
            RunConfig::for_function(&package, &func)
        } else if tab.name().ends_with("_test.go") {
            RunConfig::tests(&package)
        } else {
            RunConfig::app(&package)
        })
    }

    fn package_of(&self, path: &Path) -> String {
        let dir = path.parent().map(|d| rel(&self.root, d)).unwrap_or_default();
        if dir.is_empty() {
            ".".to_owned()
        } else {
            format!("./{dir}")
        }
    }

    fn toggle_breakpoint(&mut self, path: PathBuf, line: u32) {
        let lines = self.breakpoints.entry(path.clone()).or_default();
        if !lines.remove(&line) {
            lines.insert(line);
        }
        if let Some(dbg) = &self.debugger {
            dbg.set_breakpoints(&path, &self.breakpoints[&path]);
        }
    }

    /// Path and LSP position of a char index in a Go tab.
    fn position(&self, i: usize, idx: usize) -> Option<(PathBuf, u32, u32)> {
        let tab = self.tabs.get(i).filter(|t| t.is_go())?;
        let (line, col) = textpos::char_to_lsp(&tab.text, idx);
        Some((tab.path.clone(), line, col))
    }

    fn request_at(&mut self, i: usize, idx: usize, kind: LspRequest) -> Option<i64> {
        let (path, line, col) = self.position(i, idx)?;
        if matches!(kind, LspRequest::Definition) {
            self.definition_origin = Some(Location { path: path.clone(), line, col });
        }
        let lsp = self.lsp.as_ref()?;
        let id = match kind {
            LspRequest::Completion => lsp.completion(&path, line, col),
            LspRequest::Definition => lsp.definition(&path, line, col),
            LspRequest::Implementation => lsp.implementation(&path, line, col),
            LspRequest::TypeDefinition => lsp.type_definition(&path, line, col),
            LspRequest::Hover | LspRequest::QuickDoc(..) => lsp.hover(&path, line, col),
            LspRequest::Signature(_) => lsp.signature_help(&path, line, col),
            LspRequest::References | LspRequest::UsagesPopup(_) => lsp.references(&path, line, col),
            LspRequest::DefinitionForUsages => lsp.definition(&path, line, col),
            LspRequest::ExpressionType(..) => lsp.hover(&path, line, col),
            _ => return None,
        };
        self.pending.insert(id, kind);
        Some(id)
    }

    fn active_go_tab(&mut self) -> Option<usize> {
        let i = self.active?;
        if !self.tabs[i].is_go() {
            self.status = "Only available in Go files".to_owned();
            return None;
        }
        Some(i)
    }

    fn editor_focused(&self, ctx: &egui::Context) -> Option<usize> {
        let i = self.active?;
        let id = editor::editor_id(&self.tabs[i].path, self.focus_pane);
        ctx.memory(|m| m.has_focus(id)).then_some(i)
    }

    fn request_signature(&mut self, i: usize, idx: usize) {
        let path = self.tabs[i].path.clone();
        self.signature_request = self.request_at(i, idx, LspRequest::Signature(path));
    }

    /// GoLand's "Add unambiguous imports on the fly": a package used as `name.X` without an
    /// import is imported when exactly one package has that name. Standard library names are
    /// resolved locally; other names ask gopls, whose fix is used only when it is the only one.
    /// Ambiguous names (`rand`, `template`, …) are left to ⌥↩ (Import …).
    fn auto_import(&mut self, path: &Path) {
        let Some(i) = self.tabs.iter().position(|t| t.path == path && t.is_go()) else {
            return;
        };
        let text = &self.tabs[i].text;
        // Forget names the file no longer uses, so a later use is imported again.
        self.import_tried.retain(|(p, name)| p != path || text.contains(&format!("{name}.")));
        if !self.settings.add_imports_on_the_fly {
            return;
        }
        let (Some(diagnostics), Some(std)) = (self.diagnostics.get(path), autoimport::std_packages()) else {
            return;
        };
        let missing = autoimport::missing_packages(text, diagnostics);
        let raw: Vec<(String, Value)> = diagnostics.iter().map(|d| (d.message.clone(), d.raw.clone())).collect();
        let mut std_imports = Vec::new();
        for (name, _) in missing {
            if !self.import_tried.insert((path.to_path_buf(), name.clone())) {
                continue;
            }
            match std.get(&name).map(Vec::as_slice) {
                Some([only]) => std_imports.push(only.clone()),
                Some(_) => {}
                None => {
                    // Asked before any import is added: the diagnostic's range must match
                    // the text gopls has.
                    let (Some(lsp), Some((_, d))) = (&self.lsp, raw.iter().find(|(m, _)| *m == format!("undefined: {name}"))) else {
                        continue;
                    };
                    let pos = |v: &Value| (v["line"].as_u64().unwrap_or(0) as u32, v["character"].as_u64().unwrap_or(0) as u32);
                    let id = lsp.code_actions(path, pos(&d["range"]["start"]), pos(&d["range"]["end"]), vec![d.clone()], Some(&["quickfix"]));
                    self.pending.insert(id, LspRequest::AutoImport(path.to_path_buf(), name));
                }
            }
        }
        for import in std_imports {
            self.insert_import(i, &import);
        }
    }

    /// Adds an import to tab `i`, keeping the caret on the same code.
    fn insert_import(&mut self, i: usize, import: &str) {
        let tab = &mut self.tabs[i];
        let Some((text, at, added)) = autoimport::add_import(&tab.text, import) else {
            return;
        };
        let cursor = if tab.cursor >= at { tab.cursor + added } else { tab.cursor };
        tab.snippet = None;
        tab.set_text(text);
        tab.jump(cursor);
        self.notify_change(i);
        self.status = format!("Added import \"{import}\"");
    }

    /// ⌥↩ "Import …" for every package an undefined name at the caret's line can mean
    /// (GoLand's "Import {0}" / "Package to Import").
    fn import_intentions(&self, i: usize) -> Vec<Intention> {
        let tab = &self.tabs[i];
        let (Some(diagnostics), Some(std)) = (self.diagnostics.get(&tab.path), autoimport::std_packages()) else {
            return Vec::new();
        };
        let line = textpos::char_to_lsp(&tab.text, tab.cursor).0;
        let mut out = Vec::new();
        for (name, at) in autoimport::missing_packages(&tab.text, diagnostics) {
            if textpos::char_to_lsp(&tab.text, at).0 != line {
                continue;
            }
            for import in std.get(&name).into_iter().flatten() {
                if let Some((text, start, added)) = autoimport::add_import(&tab.text, import) {
                    let cursor = if tab.cursor >= start { tab.cursor + added } else { tab.cursor };
                    out.push(Intention { title: format!("Import {import}"), text, cursor });
                }
            }
        }
        out
    }

    fn organize_imports(&mut self, i: usize) {
        let (Some(lsp), Some(tab)) = (&self.lsp, self.tabs.get(i).filter(|t| t.is_go())) else {
            return;
        };
        let id = lsp.code_actions(&tab.path, (0, 0), (0, 0), Vec::new(), Some(&["source.organizeImports"]));
        self.pending.insert(id, LspRequest::OrganizeImports);
    }

    fn show_intentions(&mut self, i: usize) {
        if let Some(tab) = self.tabs.get(i).filter(|t| t.is_go()) {
            self.local_intentions = self.import_intentions(i);
            self.local_intentions.extend(intentions::for_cursor(&tab.text, tab.cursor));
        }
        let Some(tab) = self.tabs.get(i).filter(|t| t.is_go()) else {
            return;
        };
        let Some(lsp) = &self.lsp else {
            let items = std::mem::take(&mut self.local_intentions).into_iter().map(MenuItem::Local).collect();
            let path = tab.path.clone();
            self.open_action_menu("Context Actions", path, items);
            return;
        };
        let (a, b) = if tab.selection.0 == tab.selection.1 { (tab.cursor, tab.cursor) } else { tab.selection };
        let (start, end) = (textpos::char_to_lsp(&tab.text, a), textpos::char_to_lsp(&tab.text, b));
        let diagnostics: Vec<Value> =
            self.diagnostics.get(&tab.path).map(|ds| ds.iter().filter(|d| d.line == start.0).map(|d| d.raw.clone()).collect()).unwrap_or_default();
        let id = lsp.code_actions(&tab.path, start, end, diagnostics, None);
        self.pending.insert(id, LspRequest::CodeActions);
    }

    fn open_action_menu(&mut self, title: &'static str, path: PathBuf, items: Vec<MenuItem>) {
        if items.is_empty() {
            self.status = format!("No {} available here", title.to_lowercase());
            return;
        }
        let pos = self.active.and_then(|i| self.tabs[i].cursor_rect).map_or(Pos2::new(200.0, 200.0), |r| r.left_bottom());
        self.code_actions = Some(CodeActionMenu { title, path, items, selected: 0, pos });
    }

    fn run_menu_item(&mut self, path: &Path, item: MenuItem) {
        match item {
            MenuItem::Lsp(action) => self.run_code_action(action),
            MenuItem::Local(intention) => {
                if let Some(i) = self.tabs.iter().position(|t| t.path == path) {
                    self.tabs[i].snippet = None;
                    self.tabs[i].set_text(intention.text);
                    self.tabs[i].jump(intention.cursor);
                    self.notify_change(i);
                    self.status = intention.title;
                }
            }
        }
    }

    fn run_code_action(&mut self, action: CodeAction) {
        if let Some(edit) = &action.edit {
            self.apply_workspace_edit(edit);
        }
        if let (Some(command), Some(lsp)) = (&action.command, &self.lsp) {
            let id = lsp.execute_command(command);
            self.pending.insert(id, LspRequest::Command);
        }
        self.status = action.title;
    }

    /// Applies a `WorkspaceEdit`: open tabs are edited in place, other files are
    /// rewritten on disk (and gopls told about it), like GoLand does.
    fn apply_workspace_edit(&mut self, edit: &Value) -> usize {
        let mut changed = 0;
        let mut on_disk = Vec::new();
        for (path, edits) in lsp::parse_workspace_edit(edit) {
            if edits.is_empty() {
                continue;
            }
            let path = path.canonicalize().unwrap_or(path);
            if let Some(i) = self.tabs.iter().position(|t| t.path == path) {
                let tab = &mut self.tabs[i];
                let new_text = lsp::apply_edits(&tab.text, &edits);
                if new_text != tab.text {
                    tab.snippet = None;
                    tab.set_text(new_text);
                    self.notify_change(i);
                    changed += 1;
                }
                continue;
            }
            match fs::read_to_string(&path) {
                Ok(text) => {
                    let new_text = lsp::apply_edits(&text, &edits);
                    if new_text != text {
                        localhistory::record(&path, &text, "");
                        localhistory::record(&path, &new_text, "Refactoring");
                        match fs::write(&path, new_text) {
                            Ok(()) => {
                                on_disk.push(path);
                                changed += 1;
                            }
                            Err(e) => self.status = format!("Cannot write {}: {e}", path.display()),
                        }
                    }
                }
                Err(e) => self.status = format!("Cannot read {}: {e}", path.display()),
            }
        }
        if let (false, Some(lsp)) = (on_disk.is_empty(), &self.lsp) {
            lsp.did_change_watched_files(&on_disk);
        }
        changed
    }

    /// `./dir` of the active file's package, for go test/profile commands.
    fn active_package(&self) -> String {
        self.active.map_or_else(|| ".".to_owned(), |i| self.package_of(&self.tabs[i].path))
    }

    fn run_marker(&mut self, i: usize, line: u32, ctx: &egui::Context) {
        let tab = &self.tabs[i];
        let Some(name) = tab.text.split('\n').nth(line as usize - 1).and_then(editor::run_marker) else {
            return;
        };
        let config = RunConfig::for_function(&self.package_of(&tab.path), name);
        let index = self.upsert_config(config);
        self.run_config(index, ctx);
    }

    fn new_item_dialog(&mut self, dir: Option<PathBuf>, kind: NewKind) {
        let dir = dir.or_else(|| self.active.and_then(|i| self.tabs[i].path.parent().map(Path::to_path_buf))).unwrap_or_else(|| self.root.clone());
        self.new_item = Some(NewItemDialog { dir, name: String::new(), kind, error: None, focus: true });
    }

    /// Next/previous error or warning in the active file, wrapping around (F2/⇧F2).
    fn goto_problem(&mut self, forward: bool) {
        let Some(i) = self.active else {
            return;
        };
        let tab = &self.tabs[i];
        let mut spots: Vec<usize> = self
            .diagnostics
            .get(&tab.path)
            .into_iter()
            .flatten()
            .filter(|d| matches!(d.severity, Severity::Error | Severity::Warning))
            .map(|d| textpos::lsp_to_char(&tab.text, d.line, d.col))
            .collect();
        spots.sort_unstable();
        spots.dedup();
        let target =
            if forward { spots.iter().find(|&&s| s > tab.cursor).or(spots.first()) } else { spots.iter().rev().find(|&&s| s < tab.cursor).or(spots.last()) };
        match target {
            Some(&idx) => self.tabs[i].jump(idx),
            None => self.status = "No problems in this file".to_owned(),
        }
    }

    fn open_everywhere(&mut self, tab: EverywhereTab) {
        let kind = PickerKind::Everywhere { tab, request: None, sent: String::new() };
        self.picker = Some(Picker::new("Search Everywhere", kind, Vec::new()));
    }

    pub fn execute(&mut self, command: Command, ctx: &egui::Context) {
        let dbg = self.debugger.as_mut().filter(|d| d.state == State::Paused);
        match command {
            Command::NewGoFile => self.new_item_dialog(None, NewKind::GoFile),
            Command::NewDirectory => self.new_item_dialog(None, NewKind::Directory),
            Command::Save => {
                if let Some(i) = self.active {
                    self.save(i, ctx);
                }
            }
            Command::SaveAll => {
                self.save_all();
                self.git.refresh(ctx);
            }
            Command::CloseTab => {
                if let Some(i) = self.active {
                    self.close_tab(i);
                }
            }
            Command::ReopenClosedTab => {
                if let Some(path) = self.closed_tabs.pop() {
                    self.open_file(path);
                }
            }
            Command::Find | Command::Replace => {
                let selected: String = self
                    .active
                    .map(|i| {
                        let t = &self.tabs[i];
                        t.text.chars().skip(t.selection.0).take(t.selection.1 - t.selection.0).collect()
                    })
                    .filter(|s: &String| !s.contains('\n'))
                    .unwrap_or_default();
                let bar = self.find_bar.get_or_insert_with(FindBar::default);
                if !selected.is_empty() {
                    bar.query = selected;
                }
                bar.show_replace = command == Command::Replace;
                bar.focus = true;
            }
            Command::FindInFiles => self.open_find_popup(false),
            Command::ReplaceInFiles => self.open_find_popup(true),
            Command::ExpandSelection => {
                if let Some(i) = self.active_go_tab() {
                    let tab = &mut self.tabs[i];
                    let current = if tab.selection.0 == tab.selection.1 { (tab.cursor, tab.cursor) } else { tab.selection };
                    if let Some((a, b)) = editor::expand_selection(&tab.text, current) {
                        self.selection_stack.push(current);
                        tab.select(a, b);
                    }
                }
            }
            Command::ShrinkSelection => {
                if let (Some(i), Some((a, b))) = (self.active, self.selection_stack.pop()) {
                    self.tabs[i].select(a, b);
                }
            }
            Command::MoveLineUp | Command::MoveLineDown => {
                if let Some(i) = self.editor_focused(ctx) {
                    self.tabs[i].move_lines(command == Command::MoveLineUp);
                    self.notify_change(i);
                }
            }
            Command::SearchEverywhere => self.open_everywhere(EverywhereTab::All),
            Command::GotoAction => self.open_everywhere(EverywhereTab::Actions),
            Command::GoToClass => self.open_everywhere(EverywhereTab::Types),
            Command::GoToFile => self.open_everywhere(EverywhereTab::Files),
            Command::GoToSymbol => self.open_everywhere(EverywhereTab::Symbols),
            Command::RecentFiles => {
                let current = self.active.map(|i| self.tabs[i].path.clone());
                let items = self.recent_files.iter().filter(|p| Some(*p) != current.as_ref()).map(|p| PickItem::file(&self.root, p.clone())).collect();
                self.picker = Some(Picker::new("Recent Files", PickerKind::Recent, items));
            }
            Command::GotoLine => {
                if let Some(i) = self.active {
                    let (line, col) = textpos::char_to_lsp(&self.tabs[i].text, self.tabs[i].cursor);
                    self.goto_line = Some(format!("{}:{}", line + 1, col + 1));
                }
            }
            Command::FileStructure if self.active.is_some_and(|i| self.tabs[i].md.is_some()) => {
                // Markdown: the headings, indented by level.
                let i = self.active.expect("active tab");
                let path = self.tabs[i].path.clone();
                let items = crate::markdown::headings(&self.tabs[i].text)
                    .into_iter()
                    .map(|(level, title, line)| PickItem {
                        label: title,
                        detail: format!("H{level}"),
                        kind: 0,
                        depth: level.saturating_sub(1),
                        location: Location { path: path.clone(), line: line as u32, col: 0 },
                        action: None,
                        config: None,
                    })
                    .collect();
                self.picker = Some(Picker::new("File Structure", PickerKind::Structure, items));
            }
            Command::FileStructure => {
                if let (Some(i), Some(lsp)) = (self.active.filter(|&i| self.tabs[i].is_go()), &self.lsp) {
                    let path = self.tabs[i].path.clone();
                    let id = lsp.document_symbols(&path);
                    self.pending.insert(id, LspRequest::DocumentSymbols(path));
                }
            }
            Command::GoToDefinition => {
                if let Some(i) = self.active {
                    self.request_at(i, self.tabs[i].cursor, LspRequest::Definition);
                }
            }
            Command::GoToImplementation | Command::GoToTypeDeclaration => {
                if let Some(i) = self.active_go_tab() {
                    let kind = if command == Command::GoToImplementation { LspRequest::Implementation } else { LspRequest::TypeDefinition };
                    self.request_at(i, self.tabs[i].cursor, kind);
                }
            }
            Command::Switcher | Command::SwitcherBack => self.switcher(command == Command::Switcher),
            Command::NextSplitter | Command::PrevSplitter => self.next_splitter(command == Command::NextSplitter),
            Command::FindNext | Command::FindPrevious => {
                // ⌘G / ⇧⌘G: the find bar's next/previous match (opening it if needed).
                if self.find_bar.is_none() {
                    self.execute(Command::Find, ctx);
                }
                if let Some(bar) = &mut self.find_bar {
                    bar.step = if command == Command::FindNext { 1 } else { -1 };
                }
            }
            Command::NextUsageUnderCaret | Command::PrevUsageUnderCaret => self.next_usage_under_caret(command == Command::NextUsageUnderCaret),
            Command::MethodDown | Command::MethodUp => self.method_up_down(command == Command::MethodDown),
            Command::CodeBlockStart | Command::CodeBlockEnd => self.code_block_edge(command == Command::CodeBlockEnd),
            Command::ToggleNumberedBookmark(n) => self.numbered_bookmark(n, true),
            Command::GotoNumberedBookmark(n) => self.numbered_bookmark(n, false),
            Command::GotoRelated => self.goto_related(),
            Command::NewScratchFile => self.new_scratch_file(),
            Command::VcsQuickList => self.vcs_quick_list(),
            Command::ShowNavBar => self.show_nav_bar(),
            Command::ExpressionType => {
                if let Some(i) = self.active_go_tab() {
                    let (path, cursor) = (self.tabs[i].path.clone(), self.tabs[i].cursor);
                    self.request_at(i, cursor, LspRequest::ExpressionType(path, cursor));
                }
            }
            Command::ShowUsages => {
                if let Some(i) = self.active_go_tab() {
                    self.request_at(i, self.tabs[i].cursor, LspRequest::DefinitionForUsages);
                }
            }
            Command::FindUsages => {
                if let Some(i) = self.active_go_tab() {
                    self.request_at(i, self.tabs[i].cursor, LspRequest::References);
                }
            }
            Command::Back => {
                if let Some((path, idx)) = self.nav_back.pop() {
                    if let Some(here) = self.current_location() {
                        self.nav_forward.push(here);
                    }
                    self.goto_char(path, idx);
                }
            }
            Command::Forward => {
                if let Some((path, idx)) = self.nav_forward.pop() {
                    if let Some(here) = self.current_location() {
                        self.nav_back.push(here);
                    }
                    self.goto_char(path, idx);
                }
            }
            Command::NextTab | Command::PreviousTab => {
                if let Some(a) = self.active.filter(|_| !self.tabs.is_empty()) {
                    let n = self.tabs.len();
                    self.active = Some(if command == Command::NextTab { (a + 1) % n } else { (a + n - 1) % n });
                }
            }
            Command::NextError | Command::PreviousError => self.goto_problem(command == Command::NextError),
            Command::ToggleBookmark => {
                if let Some(i) = self.active {
                    let tab = &self.tabs[i];
                    let line = textpos::char_to_lsp(&tab.text, tab.cursor).0;
                    let set = self.bookmarks.entry(tab.path.clone()).or_default();
                    if !set.remove(&line) {
                        set.insert(line);
                    }
                }
            }
            Command::ShowIntentions => {
                if let Some(i) = self.active_go_tab() {
                    self.show_intentions(i);
                }
            }
            Command::Generate => {
                if let Some(i) = self.active_go_tab() {
                    let tab = &self.tabs[i];
                    let items =
                        intentions::for_cursor(&tab.text, tab.cursor).into_iter().filter(|it| it.title.starts_with("Generate")).map(MenuItem::Local).collect();
                    let path = tab.path.clone();
                    self.open_action_menu("Generate", path, items);
                }
            }
            Command::QuickDoc => {
                if let Some(i) = self.active_go_tab() {
                    let (path, cursor) = (self.tabs[i].path.clone(), self.tabs[i].cursor);
                    self.request_at(i, cursor, LspRequest::QuickDoc(path, cursor));
                }
            }
            Command::ParameterInfo => {
                if let Some(i) = self.active_go_tab() {
                    self.request_signature(i, self.tabs[i].cursor);
                }
            }
            Command::Reformat => {
                if let (Some(i), Some(lsp)) = (self.active.filter(|&i| self.tabs[i].is_go()), &self.lsp) {
                    let path = self.tabs[i].path.clone();
                    let id = lsp.formatting(&path);
                    self.pending.insert(id, LspRequest::Formatting(path));
                }
            }
            Command::OptimizeImports => {
                if let Some(i) = self.active_go_tab() {
                    self.organize_imports(i);
                }
            }
            Command::CollapseRegion | Command::ExpandRegion | Command::CollapseAll | Command::ExpandAll => {
                if let Some(i) = self.active {
                    let tab = &mut self.tabs[i];
                    match command {
                        Command::CollapseRegion => tab.collapse_at_cursor(),
                        Command::ExpandRegion => tab.expand_at_cursor(),
                        Command::CollapseAll => tab.collapse_all(),
                        _ => tab.expand_all(),
                    }
                }
            }
            Command::Activate(tw) => self.activate_tool_window(tw, ctx, false),
            Command::HideAllToolWindows => {
                let all_hidden = self.left.is_none() && self.bottom.is_none() && self.right.is_none();
                if all_hidden {
                    self.left = Some(ToolWindow::Project);
                } else {
                    (self.left, self.bottom, self.right) = (None, None, None);
                }
            }
            // Settings live in the app.
            Command::ToggleInlayHints | Command::SwitchTheme => {}
            Command::PackageDiagram => self.diagram.show(&self.root, ctx),
            Command::ProfileCpu | Command::ProfileMemory => {
                let kind = if command == Command::ProfileCpu { profiler::Kind::Cpu } else { profiler::Kind::Memory };
                self.save_all();
                let package = self.active_package();
                self.profiler.start(&self.root, &package, kind, ctx);
                self.show_tool_window(ToolWindow::Profiler);
            }
            Command::CommentLine | Command::DuplicateLine | Command::DeleteLine => {
                if let Some(i) = self.editor_focused(ctx) {
                    let tab = &mut self.tabs[i];
                    match command {
                        Command::CommentLine => tab.toggle_comment(),
                        Command::DuplicateLine => tab.duplicate(),
                        _ => tab.delete_lines(),
                    }
                    self.notify_change(i);
                }
            }
            Command::Rename => {
                if let Some(i) = self.active_go_tab() {
                    let tab = &self.tabs[i];
                    let start = textpos::word_start(&tab.text, tab.cursor);
                    let name: String = tab.text.chars().skip(start).take_while(|c| textpos::is_ident(*c)).collect();
                    if name.is_empty() {
                        self.status = "Place the cursor on a name to rename".to_owned();
                    } else {
                        self.rename = Some(RenameDialog { path: tab.path.clone(), idx: start, name, focus: true });
                    }
                }
            }
            Command::Run => self.run_config(self.selected_config, ctx),
            Command::Debug => self.debug_config(self.selected_config, ctx),
            Command::RunContext | Command::DebugContext => {
                if let Some(config) = self.context_config() {
                    let index = self.upsert_config(config);
                    if command == Command::RunContext {
                        self.run_config(index, ctx);
                    } else {
                        self.debug_config(index, ctx);
                    }
                }
            }
            Command::ChooseRunConfiguration => {
                let items = self
                    .configs
                    .iter()
                    .enumerate()
                    .map(|(i, c)| PickItem {
                        label: c.name.clone(),
                        detail: c.go_args().join(" "),
                        kind: 0,
                        depth: 0,
                        location: Location { path: PathBuf::new(), line: 0, col: 0 },
                        action: None,
                        config: Some(i),
                    })
                    .collect();
                self.picker = Some(Picker::new("Run", PickerKind::RunConfigs, items));
            }
            Command::EditConfigurations => {
                self.config_editor = Some(ConfigEditor { configs: self.configs.clone(), selected: self.selected_config });
            }
            Command::Build => self.run_go(&["build", "./..."], ctx),
            Command::Test => {
                let index = self.upsert_config(RunConfig::tests("./..."));
                self.run_config(index, ctx);
            }
            Command::GoModTidy => self.run_go(&["mod", "tidy"], ctx),
            Command::GoVet => self.run_go(&["vet", "./..."], ctx),
            Command::GoGenerate => self.run_go(&["generate", "./..."], ctx),
            Command::GoFmtProject => self.run_go(&["fmt", "./..."], ctx),
            Command::Stop => {
                self.runner.stop();
                if let Some(dbg) = &mut self.debugger {
                    dbg.stop();
                }
            }
            Command::ToggleBreakpoint => {
                if let Some(tab) = self.active.map(|i| &self.tabs[i]) {
                    let line = textpos::char_to_lsp(&tab.text, tab.cursor).0 + 1;
                    self.toggle_breakpoint(tab.path.clone(), line);
                }
            }
            Command::Resume => dbg.into_iter().for_each(Debugger::resume),
            Command::StepOver => dbg.into_iter().for_each(Debugger::step_over),
            Command::StepInto => dbg.into_iter().for_each(Debugger::step_into),
            Command::StepOut => dbg.into_iter().for_each(Debugger::step_out),
            Command::Commit => self.show_tool_window(ToolWindow::Commit),
            Command::Push => {
                self.git.run(vec!["push".into()], ctx);
                self.status = "Pushing…".to_owned();
            }
            Command::UpdateProject => {
                self.save_all();
                self.git.run(vec!["pull".into(), "--ff-only".into()], ctx);
                self.status = "Updating project…".to_owned();
            }
            Command::NewBranch => self.new_branch = Some(String::new()),
            Command::ResolveConflicts => self.open_conflicts(ctx),
            Command::CommitMerge => self.commit_merge(ctx),
            Command::AbortMerge => match self.git.merge() {
                Some(m) => self.abort_merge = Some(m.repo.clone()),
                None => self.status = "No merge in progress".to_owned(),
            },
            Command::Annotate => {
                if let Some(i) = self.active {
                    if self.tabs[i].blame.take().is_none() {
                        match self.git.blame(&self.tabs[i].path) {
                            Ok(lines) => self.tabs[i].blame = Some(lines),
                            Err(e) => self.status = format!("Cannot annotate: {}", e.trim()),
                        }
                    }
                }
            }
            Command::ShowLocalHistory => {
                if let Some(i) = self.active {
                    let path = self.tabs[i].path.clone();
                    let revisions = localhistory::list(&path);
                    let rows = revisions.first().map(|r| diff::rows(&r.text(), &self.tabs[i].text)).unwrap_or_default();
                    self.history = Some(HistoryView { path, revisions, selected: 0, rows });
                }
            }
            Command::SplitRight => {
                if self.active.is_some() {
                    // The new pane opens the same file to the right and takes focus.
                    let half = self.panes[self.focus_pane].weight / 2.0;
                    self.panes[self.focus_pane].weight = half;
                    self.panes[self.focus_pane].tab = self.active;
                    self.panes.insert(self.focus_pane + 1, Pane { tab: None, weight: half });
                    self.focus_pane += 1;
                }
            }
            Command::Unsplit => {
                if self.panes.len() > 1 {
                    self.close_pane(self.focus_pane);
                }
            }
            Command::SelectNextOccurrence | Command::UnselectOccurrence | Command::SelectAllOccurrences => {
                if let Some(i) = self.editor_focused(ctx) {
                    let tab = &mut self.tabs[i];
                    match command {
                        Command::SelectNextOccurrence => tab.select_next_occurrence(),
                        Command::UnselectOccurrence => tab.unselect_occurrence(),
                        _ => tab.select_all_occurrences(),
                    }
                }
            }
            Command::NewProject
            | Command::OpenFolder
            | Command::OpenFile
            | Command::CloneRepository
            | Command::OpenRecent(_)
            | Command::CloseProject
            | Command::NextProjectWindow
            | Command::PreviousProjectWindow
            | Command::MoveTabToNewWindow
            | Command::MergeAllWindows
            | Command::Settings
            | Command::Exit
            | Command::SetupGoroot
            | Command::ToggleFileSize
            | Command::AnnotateOption(_)
            | Command::ViewOption(_)
            | Command::ZoomInIde
            | Command::ZoomOutIde
            | Command::ResetIdeZoom
            | Command::IncreaseFontSize
            | Command::DecreaseFontSize
            | Command::ToggleFullScreen
            | Command::MinimizeWindow => {}
        }
    }

    fn poll(&mut self, ctx: &egui::Context) {
        self.watch_external_changes(ctx);
        while let Ok(event) = self.lsp_rx.try_recv() {
            match event {
                LspEvent::Ready => self.lsp_status = "gopls: ready".to_owned(),
                LspEvent::Diagnostics { path, items } => {
                    if items.is_empty() {
                        self.diagnostics.remove(&path);
                    } else {
                        self.diagnostics.insert(path.clone(), items);
                    }
                    self.auto_import(&path);
                }
                LspEvent::Response { id, result, error } => self.handle_response(id, &result, error, ctx),
                LspEvent::ApplyEdit(edit) => {
                    self.apply_workspace_edit(&edit);
                }
                LspEvent::Message(message) => self.status = message,
                LspEvent::Exited => self.lsp_status = "gopls: exited".to_owned(),
            }
        }
        if let Some(i) = self.active {
            let path = self.tabs[i].path.clone();
            self.git.follow(&path, ctx);
        }
        if self.runner.poll() {
            self.reload_clean_tabs();
            self.rescan();
            self.git.refresh(ctx);
        }
        if self.git.poll(ctx) {
            self.reload_clean_tabs();
            self.rescan();
            // Commits change who wrote what.
            for path in self.tabs.iter().map(|t| t.path.clone()).collect::<Vec<_>>() {
                self.request_authors(&path);
            }
            for i in 0..self.tabs.len() {
                self.reblame(i);
            }
            self.git_user = git::user(&self.root);
        }
        if !self.impl_due.is_empty() && self.lsp_status == "gopls: ready" {
            for path in std::mem::take(&mut self.impl_due) {
                self.request_impl_marks(&path);
            }
        }
        if self.sizes_due && self.sizes_rx.is_none() {
            self.sizes_due = false;
            self.start_sizes(ctx);
        }
        if let Some(sizes) = self.sizes_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.sizes = sizes;
            self.sizes_rx = None;
        }
        while let Ok((path, authors)) = self.authors_rx.try_recv() {
            if let Some(tab) = self.tabs.iter_mut().find(|t| t.path == path) {
                tab.authors = authors;
            }
        }
        if !self.deps_started {
            self.download_dependencies();
        }
        if let Some(msg) = self.deps_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.deps_rx = None;
            self.status = msg;
        }
        self.todo.poll();
        self.refresh_decorations(ctx);
        if self.runner.is_running() {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        if let Some(dbg) = &mut self.debugger {
            if let Some((path, line)) = dbg.poll(&self.breakpoints) {
                self.goto_line(path, line);
            }
        }
        // Track the most recently used files (⌘E).
        let active = self.active.map(|i| self.tabs[i].path.clone());
        if active.is_some() && active != self.last_active {
            if let Some(path) = &active {
                self.recent_files.retain(|p| p != path);
                self.recent_files.insert(0, path.clone());
                self.recent_files.truncate(MAX_RECENT_FILES);
                self.refresh_due.entry(path.clone()).or_insert_with(Instant::now);
            }
            self.last_active = active;
            self.selection_stack.clear();
        }
    }

    fn handle_response(&mut self, id: i64, result: &Value, error: Option<String>, ctx: &egui::Context) {
        let Some(kind) = self.pending.remove(&id) else {
            return;
        };
        if let Some(error) = error {
            match kind {
                LspRequest::Completion | LspRequest::Hover | LspRequest::Highlights(_) | LspRequest::ImplMark(..) | LspRequest::UsageCount(..) => {}
                LspRequest::Signature(_) => self.signature = None,
                LspRequest::FormatThenSave(path) | LspRequest::OrganizeThenSave(path) => {
                    // Still save, like GoLand does when a save action fails.
                    if let Some(i) = self.tabs.iter().position(|t| t.path == path) {
                        self.write_tab(i);
                    }
                }
                _ => self.status = error,
            }
            return;
        }
        let then_save = matches!(kind, LspRequest::FormatThenSave(_));
        match kind {
            LspRequest::Completion => {
                let mut close = false;
                if let Some(popup) = self.completion.as_mut().filter(|p| p.request_id == Some(id)) {
                    let mut items = lsp::parse_completions(result);
                    if let Some(tab) = self.tabs.iter().find(|t| t.path == popup.path) {
                        let typed: String = tab.text.chars().skip(popup.anchor).take(popup.cursor - popup.anchor).collect();
                        for t in templates::completions(&tab.text, popup.anchor, popup.cursor) {
                            let item = CompletionItem::template(t.key, t.description);
                            if t.key == typed {
                                items.insert(0, item);
                            } else {
                                items.push(item);
                            }
                        }
                    }
                    popup.selected = 0;
                    close = items.is_empty();
                    popup.items = items;
                }
                if close {
                    self.completion = None;
                }
            }
            LspRequest::Definition | LspRequest::Implementation | LspRequest::TypeDefinition => {
                let mut locations = lsp::parse_locations(result);
                // Go to Declaration on the declaration itself shows its usages, as in GoLand.
                let origin = self.definition_origin.take().filter(|_| matches!(kind, LspRequest::Definition));
                if let (Some(o), [only]) = (&origin, locations.as_slice()) {
                    if only.path == o.path && only.line == o.line && o.col >= only.col && o.col <= only.col + 80 {
                        if let Some(lsp) = &self.lsp {
                            let id = lsp.references(&o.path, o.line, o.col);
                            self.pending.insert(id, LspRequest::UsagesPopup(only.clone()));
                        }
                        return;
                    }
                }
                match locations.len() {
                    0 => self.status = "Nothing found".to_owned(),
                    1 => {
                        self.push_nav();
                        self.goto_lsp(locations.remove(0));
                    }
                    _ => {
                        let items = locations
                            .into_iter()
                            .map(|l| PickItem {
                                label: self.line_text(&l),
                                detail: format!("{}:{}", rel(&self.root, &l.path), l.line + 1),
                                kind: 0,
                                depth: 0,
                                location: l,
                                action: None,
                                config: None,
                            })
                            .collect();
                        self.picker = Some(Picker::new("Choose Implementation", PickerKind::Choices, items));
                    }
                }
            }
            LspRequest::Hover => {
                if let Some(hover) = self.hover.as_mut().filter(|h| h.request_id == Some(id)) {
                    hover.text = lsp::parse_hover(result);
                }
            }
            LspRequest::QuickDoc(path, cursor) => match lsp::parse_hover(result) {
                Some(text) => self.quick_doc = Some(QuickDoc { path, cursor, text }),
                None => self.status = "No documentation found".to_owned(),
            },
            LspRequest::Signature(path) => {
                if self.signature_request == Some(id) {
                    self.signature = lsp::parse_signature(result).map(|s| SignaturePopup { path, label: s.label, active: s.active });
                }
            }
            LspRequest::ExpressionType(path, cursor) => match lsp::parse_hover(result) {
                // The signature line only, like GoLand's Type Info.
                Some(text) => {
                    let first = text.lines().find(|l| !l.trim().is_empty() && !l.starts_with("```")).unwrap_or_default().to_owned();
                    self.quick_doc = Some(QuickDoc { path, cursor, text: format!("```go\n{first}\n```") });
                }
                None => self.status = "No type information".to_owned(),
            },
            LspRequest::DefinitionForUsages => {
                if let (Some(decl), Some(lsp)) = (lsp::parse_locations(result).into_iter().next(), &self.lsp) {
                    let id = lsp.references(&decl.path, decl.line, decl.col);
                    self.pending.insert(id, LspRequest::UsagesPopup(decl));
                } else {
                    self.status = "Cannot find a declaration here".to_owned();
                }
            }
            LspRequest::UsagesPopup(origin) => {
                let all = lsp::parse_locations(result);
                let others: Vec<&Location> = all.iter().filter(|l| !(l.path == origin.path && l.line == origin.line)).collect();
                match others.len() {
                    0 => self.status = format!("No usages of '{}' found", self.word_at(&origin)),
                    // One usage: go straight there, as GoLand does.
                    1 => {
                        let target = others[0].clone();
                        self.push_nav();
                        self.goto_lsp(target);
                    }
                    _ => {
                        let anchor = self.active.and_then(|i| self.tabs[i].cursor_rect).map_or(egui::pos2(300.0, 140.0), |r| r.left_bottom());
                        self.open_usages_popup(origin, all, anchor);
                    }
                }
            }
            LspRequest::UsageCount(path, generation, line) => {
                // References include the declaration itself; GoLand doesn't count it.
                let n = lsp::parse_locations(result).iter().filter(|l| !(l.path == path && l.line == line)).count();
                if let Some(tab) = self.tabs.iter_mut().find(|t| t.path == path && t.impl_generation == generation) {
                    if let Some(v) = tab.vision.iter_mut().find(|v| v.line == line) {
                        v.usages = Some(n);
                    }
                }
            }
            LspRequest::ImplMark(path, generation, line, idx, down) => {
                let found = lsp::parse_locations(result).len();
                if down {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.path == path && t.impl_generation == generation) {
                        if let Some(v) = tab.vision.iter_mut().find(|v| v.line == line && v.implementations.is_some()) {
                            v.implementations = Some(found);
                        }
                    }
                }
                if found > 0 {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.path == path && t.impl_generation == generation) {
                        if !tab.impl_marks.iter().any(|m| m.0 == line) {
                            tab.impl_marks.push((line, idx, down));
                        }
                    }
                }
            }
            LspRequest::References => {
                let locations = lsp::parse_locations(result);
                self.find_title = format!("Usages ({})", locations.len());
                self.usages = locations.into_iter().map(|location| Usage { preview: self.line_text(&location), location }).collect();
                self.show_tool_window(ToolWindow::Find);
            }
            LspRequest::Rename => {
                let files = self.apply_workspace_edit(result);
                self.status = format!("Renamed in {files} file(s)");
            }
            LspRequest::DocumentSymbols(path) => {
                let items = lsp::parse_document_symbols(result, &path).into_iter().map(PickItem::symbol).collect();
                self.picker = Some(Picker::new("File Structure", PickerKind::Structure, items));
            }
            LspRequest::Structure(path) => self.structure = (path.clone(), lsp::parse_document_symbols(result, &path)),
            LspRequest::WorkspaceSymbols => {
                if let Some(picker) = &mut self.picker {
                    if let PickerKind::Everywhere { request: Some(r), tab, .. } = picker.kind {
                        if r == id {
                            let types_only = tab == EverywhereTab::Types;
                            picker.items = lsp::parse_workspace_symbols(result)
                                .into_iter()
                                .filter(|s| !types_only || matches!(s.kind, 5 | 11 | 23 | 26))
                                .map(|s| {
                                    let mut item = PickItem::symbol(s);
                                    let file = rel(&self.root, &item.location.path);
                                    item.detail = if item.detail.is_empty() { file } else { format!("{}  {file}", item.detail) };
                                    item
                                })
                                .take(200)
                                .collect();
                            picker.selected = 0;
                        }
                    }
                }
            }
            LspRequest::CodeActions => {
                let mut actions = lsp::parse_code_actions(result);
                // gopls offers one guess per undefined package; ours lists every candidate.
                if self.local_intentions.iter().any(|i| i.title.starts_with("Import ")) {
                    actions.retain(|a| import_fix_path(&a.title).is_none());
                }
                // Quick fixes first, like GoLand's intention popup.
                actions.sort_by_key(|a| !a.kind.starts_with("quickfix"));
                // Import fixes first (GoLand puts "Import …" at the top), then gopls, then the rest.
                let (imports, others): (Vec<Intention>, Vec<Intention>) =
                    std::mem::take(&mut self.local_intentions).into_iter().partition(|i| i.title.starts_with("Import "));
                let mut items: Vec<MenuItem> = imports.into_iter().map(MenuItem::Local).collect();
                items.extend(actions.into_iter().map(MenuItem::Lsp));
                items.extend(others.into_iter().map(MenuItem::Local));
                if let Some(path) = self.active.map(|i| self.tabs[i].path.clone()) {
                    self.open_action_menu("Context Actions", path, items);
                }
            }
            LspRequest::InlayHints(path) => {
                if let Some(tab) = self.tabs.iter_mut().find(|t| t.path == path) {
                    tab.hints =
                        lsp::parse_inlay_hints(result).into_iter().map(|(line, col, label)| (textpos::lsp_to_char(&tab.text, line, col), label)).collect();
                }
            }
            LspRequest::Folding(path) => {
                if let Some(tab) = self.tabs.iter_mut().find(|t| t.path == path) {
                    tab.folds = lsp::parse_folding_ranges(result);
                    let starts: Vec<u32> = tab.folds.iter().map(|f| f.0).collect();
                    tab.folded.retain(|s| starts.contains(s));
                }
            }
            LspRequest::Highlights(path) => {
                if let Some(tab) = self.tabs.iter().find(|t| t.path == path) {
                    let ranges = lsp::parse_highlights(result)
                        .into_iter()
                        .map(|(s, e)| (textpos::lsp_to_char(&tab.text, s.0, s.1), textpos::lsp_to_char(&tab.text, e.0, e.1)))
                        .collect();
                    self.highlights = (path, ranges);
                }
            }
            LspRequest::Formatting(path) | LspRequest::FormatThenSave(path) => {
                let edits = lsp::parse_text_edits(result);
                if let Some(i) = self.tabs.iter().position(|t| t.path == path) {
                    if !edits.is_empty() {
                        let tab = &mut self.tabs[i];
                        let (line, col) = textpos::char_to_lsp(&tab.text, tab.cursor);
                        tab.snippet = None;
                        tab.set_text(lsp::apply_edits(&tab.text, &edits));
                        let idx = textpos::lsp_to_char(&tab.text, line, col);
                        tab.jump(idx);
                        self.notify_change(i);
                    }
                    if then_save {
                        self.write_tab(i);
                        self.git.refresh(ctx);
                    } else {
                        self.status = if edits.is_empty() { "Already formatted" } else { "Reformatted" }.to_owned();
                    }
                }
            }
            LspRequest::AutoImport(path, name) => {
                // Only an unambiguous fix is applied, like GoLand's on-the-fly import.
                let paths: Vec<String> = lsp::parse_code_actions(result).iter().filter_map(|a| import_fix_path(&a.title)).collect();
                match (paths.as_slice(), self.tabs.iter().position(|t| t.path == path)) {
                    ([only], Some(i)) => self.insert_import(i, only),
                    // No candidate yet (gopls still loading, stale range): try again next time.
                    ([], _) => {
                        self.import_tried.remove(&(path, name));
                    }
                    _ => {}
                }
            }
            LspRequest::OrganizeImports => {
                if let Some(action) = lsp::parse_code_actions(result).into_iter().next() {
                    self.run_code_action(action);
                }
            }
            LspRequest::OrganizeThenSave(path) => {
                if let Some(edit) = lsp::parse_code_actions(result).into_iter().find_map(|a| a.edit) {
                    self.apply_workspace_edit(&edit);
                }
                let format = self.settings.format_on_save;
                match (format, &self.lsp, self.tabs.iter().position(|t| t.path == path)) {
                    (true, Some(lsp), Some(_)) => {
                        let id = lsp.formatting(&path);
                        self.pending.insert(id, LspRequest::FormatThenSave(path));
                    }
                    (_, _, Some(i)) => {
                        self.write_tab(i);
                        self.git.refresh(ctx);
                    }
                    _ => {}
                }
            }
            LspRequest::Command => {}
        }
    }

    fn line_text(&self, location: &Location) -> String {
        let from_tab = self.tabs.iter().find(|t| t.path == location.path).map(|t| t.text.clone());
        let text = from_tab.or_else(|| fs::read_to_string(&location.path).ok()).unwrap_or_default();
        text.split('\n').nth(location.line as usize).unwrap_or_default().trim().to_owned()
    }

    fn handle_editor_action(&mut self, i: usize, action: Action, ctx: &egui::Context) {
        match action {
            Action::Changed => {
                self.notify_change(i);
                self.highlights.1.clear();
            }
            Action::CursorMoved => {
                let tab = &self.tabs[i];
                let inside = self.highlights.0 == tab.path && self.highlights.1.iter().any(|&(a, b)| a <= tab.cursor && tab.cursor <= b);
                if !inside {
                    self.highlights.1.clear();
                }
                if tab.is_go() {
                    self.highlight_due = Some((Instant::now() + HIGHLIGHT_DELAY, tab.path.clone(), tab.cursor));
                }
                if self.quick_doc.as_ref().is_some_and(|q| q.path != tab.path || q.cursor != tab.cursor) {
                    self.quick_doc = None;
                }
            }
            Action::Completion(idx) => {
                let id = self.request_at(i, idx, LspRequest::Completion);
                match (id, self.completion.as_mut()) {
                    (Some(id), Some(popup)) => popup.request_id = Some(id),
                    _ => self.completion = None,
                }
            }
            Action::SignatureHelp(idx) => self.request_signature(i, idx),
            Action::ShowUsagesAt(idx) => {
                if let Some((path, line, col)) = self.position(i, idx) {
                    self.request_at(i, idx, LspRequest::UsagesPopup(Location { path, line, col }));
                }
            }
            Action::GotoImplementation(idx) => {
                self.request_at(i, idx, LspRequest::Implementation);
            }
            Action::Definition(idx) => {
                self.request_at(i, idx, LspRequest::Definition);
            }
            Action::Hover(idx) => {
                let id = self.request_at(i, idx, LspRequest::Hover);
                if let Some(hover) = self.hover.as_mut() {
                    hover.request_id = Some(id.unwrap_or(-1));
                }
            }
            Action::ToggleBreakpoint(line) => self.toggle_breakpoint(self.tabs[i].path.clone(), line),
            Action::RunMarker(line) => self.run_marker(i, line, ctx),
            Action::OrganizeImports => self.organize_imports(i),
            Action::ShowCommit(hash) => {
                let details = self.git.show_commit(&hash);
                self.selected_commit = Some((hash, details));
                self.show_tool_window(ToolWindow::Git);
                self.git.load_log(ctx);
            }
            Action::AnnotateOption(key) => self.requests.push(Command::AnnotateOption(key)),
            Action::ToggleAnnotate => {
                let previous = self.active;
                self.active = Some(i);
                self.execute(Command::Annotate, ctx);
                self.active = previous;
            }
        }
    }

    /// Moves focus to editor pane `p`.
    fn focus_pane(&mut self, p: usize) {
        if p != self.focus_pane && p < self.panes.len() {
            self.panes[self.focus_pane].tab = self.active;
            self.active = self.panes[p].tab;
            self.focus_pane = p;
        }
    }

    /// Removes pane `p`, giving its width to a neighbor.
    fn close_pane(&mut self, p: usize) {
        if self.panes.len() < 2 {
            return;
        }
        if p == self.focus_pane {
            let other = if p + 1 < self.panes.len() { p + 1 } else { p - 1 };
            self.focus_pane(other);
        }
        let removed = self.panes.remove(p);
        if p < self.focus_pane {
            self.focus_pane -= 1;
        }
        let neighbor = p.min(self.panes.len() - 1);
        self.panes[neighbor].weight += removed.weight;
    }

    /// Recomputes gutter change markers when the text or git state changed.
    fn update_line_changes(&mut self, i: usize) {
        let mut hasher = DefaultHasher::new();
        self.tabs[i].text.hash(&mut hasher);
        self.git.generation.hash(&mut hasher);
        let key = hasher.finish();
        if self.tabs[i].changes_key == key {
            return;
        }
        let path = self.tabs[i].path.clone();
        let head = self.git.head_text(&path).map(str::to_owned);
        let tab = &mut self.tabs[i];
        tab.changes = head.map(|h| git::line_changes(&h, &tab.text)).unwrap_or_default();
        tab.changes_key = key;
    }
}

/// Creates the file or directory. Returns its path and, for a file, the cursor position.
fn create_new_item(dialog: &NewItemDialog) -> Result<(PathBuf, Option<usize>), String> {
    let name = dialog.name.trim();
    if name.is_empty() || name.contains('/') {
        return Err("Enter a name without '/'".to_owned());
    }
    if dialog.kind == NewKind::Directory {
        let path = dialog.dir.join(name);
        if path.exists() {
            return Err(format!("{name} already exists"));
        }
        fs::create_dir_all(&path).map_err(|e| e.to_string())?;
        return Ok((path, None));
    }
    let base = name.trim_end_matches(".go");
    let base = if dialog.kind == NewKind::GoTest && !base.ends_with("_test") { format!("{base}_test") } else { base.to_owned() };
    let path = dialog.dir.join(format!("{base}.go"));
    if path.exists() {
        return Err(format!("{base}.go already exists"));
    }
    let content = new_go_file(dialog.kind, &infer_package(&dialog.dir), &base);
    fs::write(&path, &content).map_err(|e| e.to_string())?;
    let cursor = content.find("{\n\t").map_or(content.chars().count(), |b| content[..b].chars().count() + 3);
    Ok((path, Some(cursor)))
}

fn new_go_file(kind: NewKind, package: &str, base: &str) -> String {
    match kind {
        NewKind::GoApplication => "package main\n\nfunc main() {\n\t\n}\n".to_owned(),
        NewKind::GoTest => {
            let subject = base.trim_end_matches("_test");
            let mut chars = subject.chars();
            let name: String = chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default();
            format!("package {package}\n\nimport \"testing\"\n\nfunc Test{name}(t *testing.T) {{\n\t\n}}\n")
        }
        NewKind::GoFile | NewKind::Directory => format!("package {package}\n"),
    }
}

/// The package of existing non-test Go files in `dir`, else a name derived from the directory.
fn infer_package(dir: &Path) -> String {
    let declared = fs::read_dir(dir).into_iter().flatten().flatten().find_map(|e| {
        let name = e.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".go") || name.ends_with("_test.go") {
            return None;
        }
        let src = fs::read_to_string(e.path()).ok()?;
        src.lines().find_map(|l| l.trim().strip_prefix("package ")?.split_whitespace().next().map(str::to_owned))
    });
    declared.unwrap_or_else(|| {
        let name: String = dir
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default()
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '_' })
            .collect();
        if name.is_empty() || name.starts_with(|c: char| c.is_ascii_digit()) {
            "main".to_owned()
        } else {
            name
        }
    })
}

/// `go version` without the `go version` prefix, e.g. `go1.27.1`.
fn go_version() -> String {
    let mut cmd = std::process::Command::new(tools::resolve("go"));
    cmd.arg("env").arg("GOVERSION");
    let (ok, out, _) = tools::run_capture(&mut cmd);
    if ok {
        out.trim().replacen("go", "Go ", 1)
    } else {
        String::new()
    }
}

/// Files matching `query`, best first: name contains it, then path contains it,
/// then the name contains its letters in order.
fn filter_files(root: &Path, files: &[PathBuf], query: &str) -> Vec<PathBuf> {
    let query = query.to_lowercase();
    let mut scored: Vec<(u8, usize, &PathBuf)> = files
        .iter()
        .filter_map(|p| {
            let name = p.file_name()?.to_string_lossy().to_lowercase();
            let relative = rel(root, p).to_lowercase();
            let score = if name.contains(&query) {
                0
            } else if relative.contains(&query) {
                1
            } else if is_subsequence(&query, &name) {
                2
            } else {
                return None;
            };
            Some((score, relative.len(), p))
        })
        .collect();
    scored.sort();
    scored.into_iter().take(100).map(|(_, _, p)| p.clone()).collect()
}

fn is_subsequence(needle: &str, haystack: &str) -> bool {
    let mut hay = haystack.chars();
    needle.chars().all(|c| hay.any(|h| h == c))
}

fn rel(root: &Path, path: &Path) -> String {
    path.strip_prefix(root).unwrap_or(path).display().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_filter_ranks_name_matches_first() {
        let root = Path::new("/p");
        let files: Vec<PathBuf> = ["/p/cmd/server/main.go", "/p/main_test.go", "/p/internal/maintenance/x.go", "/p/m_a_i_n.go"].map(PathBuf::from).to_vec();
        let names: Vec<String> = filter_files(root, &files, "main").iter().map(|p| rel(root, p)).collect();
        assert_eq!(names, ["main_test.go", "cmd/server/main.go", "internal/maintenance/x.go", "m_a_i_n.go"]);
        assert_eq!(filter_files(root, &files, "zzz"), Vec::<PathBuf>::new());
    }

    #[test]
    fn new_files_from_templates() {
        let dir = std::env::temp_dir().join(format!("sleepgo-new-{}", std::process::id()));
        let pkg_dir = dir.join("my-utils");
        fs::create_dir_all(&pkg_dir).unwrap();
        assert_eq!(infer_package(&pkg_dir), "my_utils");
        fs::write(pkg_dir.join("a.go"), "// doc\npackage utils\n").unwrap();
        assert_eq!(infer_package(&pkg_dir), "utils");

        let dialog = |name: &str, kind| NewItemDialog { dir: pkg_dir.clone(), name: name.into(), kind, error: None, focus: false };
        let (path, cursor) = create_new_item(&dialog("parser", NewKind::GoTest)).unwrap();
        assert_eq!(path, pkg_dir.join("parser_test.go"));
        let src = fs::read_to_string(&path).unwrap();
        assert_eq!(src, "package utils\n\nimport \"testing\"\n\nfunc TestParser(t *testing.T) {\n\t\n}\n");
        assert_eq!(src.chars().nth(cursor.unwrap()), Some('\n'));
        assert!(create_new_item(&dialog("parser_test.go", NewKind::GoTest)).is_err());
        assert!(create_new_item(&dialog("sub", NewKind::Directory)).unwrap().0.is_dir());
        let _ = fs::remove_dir_all(&dir);
    }
}
