<p align="center">
  <img src="assets/sleepgo-256.png" width="160" alt="SleepGo logo: a sleeping gopher with a laptop">
</p>

# SleepGo

[![CI](https://github.com/madamadajpn/sleepgo/actions/workflows/ci.yml/badge.svg)](https://github.com/madamadajpn/sleepgo/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)

A lightweight Go IDE for macOS, written from scratch in Rust with
[egui](https://github.com/emilk/egui). SleepGo follows the day-to-day workflow,
layout and default macOS keymap of JetBrains GoLand (New UI, "Islands" theme):
editing, navigation, Git, run/debug and tool windows. It needs a fraction of the
memory because it doesn't run the IntelliJ Platform or a JVM.

![SleepGo editing gin's context.go: project tree, Code Vision, inlay hints and the terminal](docs/screenshots/sleepgo.png)

## Why SleepGo: a fraction of GoLand's memory

SleepGo is for people who like GoLand's workflow and keymap but want an IDE that
stays light. That helps on a 8–16 GB laptop, with several projects open, or with
Docker and a browser running alongside it.

![Memory and CPU of SleepGo and GoLand on the same project](docs/benchmark/memory-cpu.svg)

| Same project (gin-gonic/gin), 2–3 min after launch | SleepGo | GoLand 2026.2 | Difference |
|---|---|---|---|
| Memory, IDE process | **144 MB** | 2,211 MB | ~15× less |
| Memory, everything incl. gopls | **~740 MB** | ~2,430 MB | ~3× less |
| Peak memory during startup | **855 MB** | 3,358 MB | ~4× less |
| Average CPU once settled | **0.4 %** | 15 % | GoLand still busy analyzing |
| App size | 12 MB binary | 3.4 GB app bundle (with JVM) | |

Measured on an Apple M1 Pro with 16 GB and macOS 15.7. Each IDE ran on its own
with the same project, and both were sampled with `top` (phys footprint, the
figure Activity Monitor shows) every ~2 s. SleepGo's numbers include `gopls`,
which does SleepGo's code insight; GoLand has its own engine and doesn't run
gopls. The raw data and the scripts are in [docs/benchmark](docs/benchmark).
Numbers vary with the project and the machine; larger projects mostly grow
gopls's share.

> **Status: early beta (0.1).** SleepGo is usable day to day, but many GoLand actions
> are still missing. See [FEATURES.md](FEATURES.md) for parity per action and
> [KNOWN_ISSUES.md](KNOWN_ISSUES.md) for known limitations.

> SleepGo is an independent project. It is **not affiliated with, endorsed by or
> sponsored by JetBrains s.r.o.** or the Go project. GoLand and IntelliJ are
> trademarks of JetBrains s.r.o.; Go is a trademark of Google LLC. The names are
> used only to describe compatibility.

## Features

- **Editor:** tree-sitter Go highlighting, multi-caret, folding, inlay hints,
  completion, signature help, hover, live and postfix templates, intentions
  (⌥↩), split panes, Code Vision (usages, implementations, author).
- **Code insight via gopls:** Go to Declaration/Implementation, Show Usages
  (⌥⌘F7), Rename, formatting, diagnostics, implementation gutter icons.
- **Auto-import:** a package you use is imported as you type when only one package
  has that name (`context.Background()` adds `"context"`); for ambiguous names such
  as `rand`, ⌥↩ offers Import crypto/rand, math/rand, …
- **Navigation:** Search Everywhere, Switcher (⌃Tab), Recent Files, bookmarks
  0–9, method up/down, Structure, navigation bar.
- **Search:** Find/Replace in file and in files (⇧⌘F / ⇧⌘R) with scopes, masks
  and preview.
- **Run and debug:** run configurations, `go test -json` test tree, Delve
  debugger (breakpoints, stepping, variables).
- **Git:** status, commit, branches, log, Annotate (blame), diff and merge-conflict
  resolution, several repositories per project.
- **Tool windows:** Project, Terminal (PTY with session tabs and clickable URLs), Problems, TODO,
  Local History, Docker, Kubernetes, HTTP Client, Database, pprof Profiler,
  and an AI Chat backed by the Claude Code CLI.
- **Other files:** highlighting for about 20 formats (YAML, JSON, Dockerfile, SQL,
  proto, …) and a native Markdown preview.
- **Single instance plus a `sleepgo` terminal command**, like the `goland` launcher.

## Requirements

- macOS 11 or later. Built and tested on Apple Silicon; Intel Macs should work from source but are untested.
- [Rust](https://rustup.rs) (stable) to build
- [Go](https://go.dev/dl/), plus the tools SleepGo calls when it finds them:
  - `gopls` (code insight): `go install golang.org/x/tools/gopls@latest`
  - `dlv` (debugger): `go install github.com/go-delve/delve/cmd/dlv@latest`
  - `git`
  - Optional: `docker`, `kubectl`, `curl`, and [`claude`](https://claude.com/claude-code)
    for AI Chat

SleepGo looks for tools in `PATH`, `~/go/bin` and the usual Homebrew locations.
Settings › Go detects or downloads a GOROOT, and the Welcome screen's Go Tools
page installs the missing Go tools.

## Build from source

```bash
git clone https://github.com/madamadajpn/sleepgo.git
cd sleepgo
cargo build --release
./target/release/sleepgo            # run without installing
```

### Install as a macOS app

```bash
scripts/install-macos.sh            # builds ~/Applications/SleepGo.app and adds it to the Dock
scripts/install-macos.sh --no-dock  # same, but leaves the Dock alone
```

The app is ad-hoc signed on your machine, so Gatekeeper doesn't block it.

### The `sleepgo` command

Use Welcome › "Launch SleepGo from Terminal" › Configure…, or run
`~/Applications/SleepGo.app/Contents/MacOS/sleepgo install-cli`. Either one
installs `/usr/local/bin/sleepgo`:

```text
sleepgo [--wait] [--line N] [--column N] [path…]   # open in the running SleepGo
sleepgo diff <left> <right>                         # diff two files
sleepgo format [-d] <path…>                         # gofmt, no window
```

## Your data

SleepGo keeps its settings, recent projects, Local History, AI chats and scratch
files in `~/Library/Application Support/SleepGo/`. If GoLand is installed,
SleepGo reads (never writes) your GoLand editor font and the terminal's
"Option as Meta" setting from `~/Library/Application Support/JetBrains/GoLand*`.
SleepGo has no telemetry and no update check. It goes online only for things you
do: downloading a Go SDK (`go.dev/dl`) or Go tools (`go install`), HTTP Client
requests, AI Chat (through the `claude` CLI), and remote images in a Markdown
preview (fetched with `curl`, as GoLand's preview does). gopls and `go` may also
fetch modules through your module proxy.

## Development

```bash
cargo fmt --check                                    # rustfmt.toml: 160 columns
cargo clippy --release --all-targets -- -D warnings  # must be warning-free
cargo test --release                                 # fast tests (CI runs these)
cargo test --release -- --include-ignored            # also gopls, Delve, shell and git tests
scripts/third-party-licenses.py                      # regenerate THIRD-PARTY-LICENSES.md after dependency changes
```

Contributions are welcome. Please read [CONTRIBUTING.md](CONTRIBUTING.md) first:
match GoLand's behaviour by reading its shipped *data* (keymaps, message bundles,
CSS), never its code, and don't bundle licensed assets. [CLAUDE.md](CLAUDE.md)
describes the architecture (one file per subsystem in `src/`). Report security
problems privately as described in [SECURITY.md](SECURITY.md). Everyone taking part
follows the [Code of Conduct](CODE_OF_CONDUCT.md); changes per release are in
[CHANGELOG.md](CHANGELOG.md), and accessibility support is described in
[ACCESSIBILITY.md](ACCESSIBILITY.md).

## Support SleepGo

SleepGo is free and open source. If it's useful to you, a donation helps keep it
going — thank you!

**USDT on BNB Smart Chain (BEP20):**

```text
0xbaaFf28969a8a8271A1c3113263a0b1fd930C8ea
```

> Send only **USDT on the BEP20 (BNB Smart Chain) network** to this address. Tokens
> sent on another network (ERC20, TRC20, …) or other coins can't be recovered.

Not able to donate? Starring the repository, reporting bugs and sharing SleepGo
help just as much.

## License

SleepGo is dual-licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option. Unless you explicitly state otherwise, any contribution you
intentionally submit for inclusion is dual-licensed as above, without any
additional terms or conditions.

### Third-party material

- Rust crates: [THIRD-PARTY-LICENSES.md](THIRD-PARTY-LICENSES.md)
- UI icons: IntelliJ Platform "expui" icons, Apache 2.0, unmodified. See
  [assets/icons/NOTICE.txt](assets/icons/NOTICE.txt). The `sleepgo_*.svg` icons are
  SleepGo originals.
- Fonts: JetBrains Mono and Inter, SIL Open Font License 1.1 (`assets/fonts/`)
- Markdown preview CSS: `assets/markdown/default.css`, MIT
- Logo: made by the SleepGo maintainer with Google Gemini; the gopher is derived from
  the Go gopher by Renee French, CC BY 4.0. See [assets/LOGO-NOTICE.txt](assets/LOGO-NOTICE.txt).
