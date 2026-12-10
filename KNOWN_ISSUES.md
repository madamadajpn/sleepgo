# Known issues and limitations

SleepGo is an early beta. This page lists what is known to be missing or different from
GoLand. [FEATURES.md](FEATURES.md) has the complete status per GoLand action.

Found something else? Please open an issue with the steps to reproduce, your macOS
version and, if useful, a screenshot of the SleepGo window.

## Platform

- macOS only (11 or later). Built and tested on Apple Silicon; Intel Macs are untested.
- Code insight, debugging and Git need the external tools on your machine: `go`,
  `gopls`, `dlv` and `git` (see the README).
- The Light theme is supported, but not every screen has been checked against GoLand's
  Light theme yet.

## Not implemented yet

- **Refactoring:** only Rename. Change Signature, Inline, Move, Safe Delete and a
  dedicated Extract are missing (some gopls code actions are available with ⌥↩).
- **Debugger:** Evaluate Expression, watches, goroutines view, conditional and
  temporary breakpoints, Run to Cursor, coverage.
- **VCS:** changelists, shelf, rollback of single lines, commit message history,
  editable diff, rebase and cherry-pick conflict UI, starting a merge from Git › Merge….
- **Navigation:** Call/Type Hierarchy, Recent Locations, Last Edit Location, Find
  Usages in File.
- **Other languages:** files other than Go get syntax highlighting only (about 20
  formats), without completion or inspections.

## Differences and limitations by area

### Editor and code insight

- Code Vision ("3 usages · 1 implementation · author") is shown at the end of the
  declaration line; GoLand shows it above.
- Several GoLand keymap actions are still missing; see FEATURES.md.
- Editor tab menu: Close Unmodified Tabs and Close All but Pinned are missing.

### Windows, tabs and Welcome screen

- ⌃→ / ⌃← (switch tabs) may be taken by macOS Mission Control, as in GoLand.
- A project window can't be dragged back onto the tab bar; use Window › Merge All
  Project Windows.
- Welcome screen: no Remote Development; the keymap selector has one entry (GoLand
  macOS); the Plugins tile opens the Go Tools installer.

### Search

- The Find in Files preview is read-only, and there are four named scopes.

### Git

- With several repositories in one project, the branch popup and the Git log filter
  are not per repository yet.
- Merge Revisions window: no ↑/↓ across change blocks in the Result pane and no
  options (eye) button; selection works within one block; the Result isn't reformatted
  with gofmt.

### Terminal

- Missing: split sessions, Move to Editor, the command completion popup, clickable
  file paths, OSC 8 hyperlinks, type-ahead prediction, cursor shapes requested by
  programs (DECSCUSR), a real bold face and ligatures. Plain URLs are clickable.

### Markdown preview

- The preview is drawn natively. It follows GoLand's `default.css` closely but is not
  pixel-identical to GoLand's browser-based preview.
- Missing: Mermaid and PlantUML diagrams, MathJax, Find in the preview, PDF export,
  Word/Pandoc import, table editing intentions.
- Alert icons are simplified shapes.

### AI Chat

- Needs the [Claude Code](https://claude.com/claude-code) CLI. There are no
  interactive permission prompts; choose a mode instead (edit files, plan, auto).
