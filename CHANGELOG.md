# Changelog

All notable changes to SleepGo are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.0] - 2026-12-10

First public release (early beta).

### Added

- Go editor with tree-sitter highlighting, multi-caret, folding, inlay hints,
  completion, signature help, Code Vision, live and postfix templates,
  intentions and split panes.
- Code insight via gopls: navigation, Show Usages, Rename, diagnostics, and
  auto-import of unambiguous packages with ⌥↩ Import … for ambiguous ones.
- Run configurations, a `go test -json` test tree and the Delve debugger.
- Git: status, commit, branches, log, Annotate, several repositories per
  project and a merge-conflict UI.
- Tool windows: Project, Terminal (PTY, session tabs, clickable URLs),
  Problems, TODO, Local History, Docker, Kubernetes, HTTP Client, Database,
  pprof Profiler and AI Chat (Claude Code CLI).
- Native Markdown preview styled after GoLand's.
- Single instance and the `sleepgo` command (`--line`, `--wait`, `diff`, `format`).

[Unreleased]: https://github.com/madamadajpn/sleepgo/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/madamadajpn/sleepgo/releases/tag/v0.1.0
