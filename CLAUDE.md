# SleepGo

A lightweight Go IDE for macOS that looks and behaves like JetBrains **GoLand**
(New UI, "Islands" theme), written from scratch in **Rust + egui/eframe**.
Goal: GoLand's day-to-day workflow (editing, navigation, refactoring, run/debug,
Git, tool windows) at a fraction of the memory, without the IntelliJ Platform.

Features, layout and shortcuts are checked against an installed GoLand
(`~/Applications/GoLand.app`, default macOS keymap). See `FEATURES.md` for parity
per GoLand action and `KNOWN_ISSUES.md` for known limitations. Personal workflow
preferences go in `CLAUDE.local.md` (git-ignored).

## Build, test, install

```bash
export PATH="$HOME/.cargo/bin:$PATH"
cargo build --release
cargo fmt                                 # rustfmt.toml (160 columns); CI runs cargo fmt --check
cargo clippy --release --all-targets      # must be warning-free
cargo test --release -- --include-ignored # all tests must pass
scripts/install-macos.sh --no-dock        # builds ~/Applications/SleepGo.app (dev.sleepgo.ide)
scripts/third-party-licenses.py           # regenerate THIRD-PARTY-LICENSES.md after dependency changes
```

- SleepGo is MIT OR Apache-2.0 (`LICENSE-MIT`, `LICENSE-APACHE`); `README.md` is the public
  front page (keep its feature list, requirements and "not affiliated with JetBrains" note current).
- `install-macos.sh` builds the `.icns` from `assets/sleepgo.png`, copies the
  binary and the license files (incl. `THIRD-PARTY-LICENSES.md`), and (without `--no-dock`) adds the app to the Dock once.
- Refresh the Dock icon after a logo change:
  `touch ~/Applications/SleepGo.app && /System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f ~/Applications/SleepGo.app && killall Dock`
- Logo: `assets/sleepgo.png` (1024, macOS grid: 824 px tile + transparent margin) and
  `assets/sleepgo-256.png` (window/Welcome), cut from the project's logo image
  (sleeping gopher in a nightcap with a laptop, "SleepGo" wordmark; see `assets/LOGO-NOTICE.txt`). The old drawn
  logo is still `assets/sleepgo.svg` (`cargo run --release --example make_icon`).
- Tools found at runtime: `go`, `gopls`, `dlv` (`~/go/bin`), `git`, `curl`,
  `docker`, `kubectl`, `claude` (`~/.local/bin`) — see `tools::resolve`.

### The `sleepgo` command

Installed at `/usr/local/bin/sleepgo` (same place as JetBrains Toolbox's
`goland`) by Welcome › "Launch SleepGo from Terminal" › Configure… or
`SleepGo.app/Contents/MacOS/sleepgo install-cli`. Same shape as the `goland`
script: `open -na <binary> [-W] --env SLEEPGO_CWD=$PWD --args "$@"`.

```
sleepgo [--wait] [--line N] [--column N] [path…]   # opens in the running instance
sleepgo diff <left> <right>
sleepgo format [-d] <path…>                         # gofmt, no window
```

A running SleepGo listens on `~/Library/Application Support/SleepGo/sleepgo.sock`;
later launches hand their request over and exit (single instance, like GoLand).

User data lives in `~/Library/Application Support/SleepGo/`: `recent.txt`,
`open-projects.txt` (Reopen projects on startup), `settings.json`, `LocalHistory/`,
`ai-chats.json`, `scratches/`, `sleepgo.sock`.

## Architecture (`src/`)

| File | Role |
|---|---|
| `main.rs` | CLI parsing (`cli`), single-instance handoff, PATH/Go env setup, window options |
| `app.rs` | `SleepGoApp`: project tabs, toolbar, native menu, command dispatch, Settings/New Project/Clone dialogs, CLI requests, diff windows |
| `commands.rs` | `Command` enum, titles, **GoLand macOS keymap** (`shortcuts()`; more specific shortcuts first), main menu |
| `macmenu.rs` | Native macOS menu bar (muda) built from `commands::main_menu()` |
| `cli.rs` | `sleepgo` command: args, Unix-socket server/client, launcher script install |
| `projectwidget.rs` | Toolbar project widget popup (GoLand's ProjectWidget.Actions): search, New/Open/Clone, Open Projects, Recent Projects tree grouped by parent folder |
| `welcome.rs` | No-project window: Projects and Files, Welcome tab tiles, CLI banner, tool windows without a project |
| `project/mod.rs` | `Project`: tabs, panes, gopls requests/responses, git, runner, debugger, Code Vision, implementation marks, command handling |
| `project/ui.rs` | Window layout: stripes, islands, editor panes (split, Markdown layout), status bar, GOROOT banner, git user widget |
| `project/panels.rs` | Tool window contents (Project tree with sizes/times, Commit, Structure, Run, Debug, Problems, Terminal, Git, Find, TODO, …) |
| `project/popups.rs` | Search Everywhere and other pickers, rename, new item, go to line, config editor, diff/history |
| `project/findpopup.rs` | Find/Replace in Files popup (⇧⌘F/⇧⌘R) |
| `project/usages.rs` | Show Usages popup (⌘⌥F7 / ⌘-click on a declaration) |
| `project/switcher.rs` | Switcher (⌃Tab) and keymap navigation actions (method up/down, bookmarks 0–9, Go to Related, scratch, nav bar, VCS popup) |
| `editor.rs` | Code editor widget: gutter (numbers, breakpoints, folding, run/impl icons, Annotate column), caret/multi-caret, inlay hints, Code Vision, highlights, completion/signature/hover popups, editor key handling |
| `highlight.rs` | Go highlighting (tree-sitter), declarations, implementation candidates, Code Vision names |
| `langs.rs` | Highlighting for YAML, JSON, Markdown, Dockerfile, Makefile, shell, go.mod/sum, SQL, INI/.env/TOML, XML/HTML, JS/TS, proto, .gitignore, .http, CSS, HCL, GraphQL, diff |
| `markdown.rs` | Markdown parser, native preview (GoLand default.css metrics), scroll sync, styling actions, TOC, HTML export |
| `lsp.rs` / `framing.rs` | gopls client over stdio (Content-Length framing shared with DAP) |
| `dap.rs` / `debugger.rs` | Delve (`dlv dap`) client and debug session state |
| `runner.rs` / `runconfig.rs` | `go run/build/test` in the background, run configurations, `go test -json` tree |
| `git.rs` | git CLI over every repository of the project (VCS roots): status, branches, log, blame/Annotate, code authors, user config |
| `localhistory.rs` | Local History snapshots |
| `search.rs` | Find/replace engine, Find in Files (context filter, masks, preserve case) |
| `terminal.rs` | PTY terminal with vt100; session tabs (`Sessions`), Find bar |
| `termglyphs.rs` | Terminal cell graphics drawn as shapes (box drawing, blocks, Powerline, like Ghostty's sprite font) and WCAG minimum contrast |
| `watcher.rs` | Polls open files and tree folders for external changes (GoLand's file watcher) |
| `aichat.rs` | AI Chat tool window on the Claude Code CLI (`claude -p --output-format stream-json`) |
| `docker.rs`, `kube.rs`, `httpclient.rs`, `database.rs`, `profiler.rs`, `diagram.rs`, `gotools.rs` | Docker, Kubernetes, HTTP Client, Database, pprof Profiler, package diagram, Go Tools installer |
| `gosetup.rs` / `settings_ui.rs` / `settings.rs` | Go setup (GOROOT detect/download, GOPATH, modules env, build tags → gopls), Settings dialog, persisted settings |
| `theme.rs`, `fonts.rs`, `icons.rs`, `icon_assets.rs` | Islands Dark/Light palette, fonts (incl. the GoLand editor font when GoLand is installed), SVG icons |
| `autoimport.rs` | Auto-import ("Add unambiguous imports on the fly"): undefined package names from gopls diagnostics, std package index (`go list std`), import insertion in sorted groups, ⌥↩ Import … candidates |
| `intentions.rs`, `templates.rs`, `textpos.rs`, `workspace.rs`, `recent.rs`, `tools.rs`, `toolwindow.rs` | Intentions, live/postfix templates, position conversions, project tree scan/sizes/times, recent projects, tool lookup, tool window ids |

Assets: `assets/icons` (IntelliJ Platform expui icons, Apache 2.0 + `sleepgo_*` originals),
`assets/fonts` (JetBrains Mono, Inter — OFL), `assets/markdown/default.css`
(GoLand Markdown preview CSS, MIT, used for HTML export), `assets/sleepgo.png` (logo; gopher after Renee French's Go gopher, CC BY 4.0).

## Project rules

1. **Match GoLand.** Before cloning a feature, read GoLand's shipped *data*
   (message bundles `*.properties`, `plugin.xml`, keymaps `keymaps/*.xml`,
   CSS/JS resources) with the REA tools or `unzip -p`, so nothing is missed.
2. **Never decompile JetBrains code.** Resources and UI strings only; write the
   implementation ourselves.
3. **Licensed assets are not copied.** Only IntelliJ Platform files that carry an
   Apache 2.0 header (expui icons) are bundled, unmodified, listed in
   `assets/icons/NOTICE.txt`. Icons from proprietary plugins (GoLand's Go gopher,
   Docker, Kubernetes, HTTP Client, Database) are redrawn as SleepGo originals
   (`sleepgo_*.svg`, e.g. the sleeping-gopher Go file icons). Files without a
   license header (C/C++/Vue icons) are not used.
4. **Shortcuts follow GoLand's default macOS keymap** ("Mac OS X 10.5+").
   While the terminal has focus only ⌘ shortcuts (and ⌃Tab) reach the IDE.
5. **Logo:** keep the sleeping-gopher logo; show previews before changing it.
6. **Colors must stay readable:** soft solid blends (e.g. Annotate), no stacked
   white overlays; both Islands Dark and Light.
7. **Screenshots: only the SleepGo/GoLand window, never the full screen** (a
   full-screen shot once captured private data from another app). Verify UI with a
   temporary in-app hook (env `SLEEPGO_SCREENSHOT` → `ViewportCommand::Screenshot`,
   optional raw-input hook for clicks/drags) and **remove the hook afterwards**.
8. **Test runs must not touch a developer's own SleepGo data:** test builds bypass
   the single-instance handoff and the socket listener (a SleepGo may be running);
   UI checks run with a temporary `HOME`. If a test leaves entries in `recent.txt`,
   `open-projects.txt`, `LocalHistory/` or `settings.json`, remove only those
   (check contents first). Never delete the socket, chats or history.
9. Shell: `rm` with variables uses `"${VAR:?}"`; scratch files go in a temporary directory.
10. Report honestly what was and wasn't tested.

## Design decisions

- **egui immediate mode, one process.** Fast to iterate, small binary; every
  panel redraws each frame, so heavy work (git, gopls, file sizes, blame, searches,
  downloads) runs on threads and reports through channels.
- **CLI tools instead of libraries**: gopls (LSP), Delve (DAP), git, gofmt, curl,
  docker, kubectl, claude. Keeps SleepGo small and behaves like the tools GoLand
  wraps.
- **Go highlighting with tree-sitter**, other languages with a small configurable
  lexer (`langs.rs`) — no extra grammar dependencies.
- **Code Vision** = gopls `references`/`implementation` per declaration (tree-sitter
  finds the names) + `git blame`; recomputed on open/save.
- **Go setup is process-wide env** (GOROOT bin first in PATH, GOPATH, module env),
  so go, gopls and the terminal agree; Build Tags go only to gopls settings
  (editor constraints, like GoLand).
- **Single instance via a Unix socket** so `sleepgo <path>` opens a project tab in
  the running window, as GoLand's launcher does.
- **Markdown preview is native egui**, not a web view: the layout follows GoLand's
  `default.css` metrics; scroll sync uses per-block source lines like `ScrollSync.js`.
- **Settings** are JSON in Application Support; the Settings dialog edits a draft
  and applies on OK/Apply (restarting gopls when Go settings change).
