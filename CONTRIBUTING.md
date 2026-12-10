# Contributing to SleepGo

Thanks for your interest in SleepGo! Bug reports, ideas and pull requests are welcome.

## Before you start

- Please follow our [Code of Conduct](CODE_OF_CONDUCT.md).
- Check [KNOWN_ISSUES.md](KNOWN_ISSUES.md) and [FEATURES.md](FEATURES.md); the
  difference you noticed may already be listed.
- For larger changes, open an issue first so we can agree on the approach.

## Development setup

You need macOS, stable Rust, Go, `gopls`, `dlv` and `git` (see the README).

```bash
cargo build --release
cargo fmt                                            # rustfmt.toml: 160 columns
cargo clippy --release --all-targets -- -D warnings  # must be warning-free
cargo test --release                                 # fast tests (CI runs these)
cargo test --release -- --include-ignored            # also gopls, Delve, shell and git tests
scripts/install-macos.sh --no-dock                   # build ~/Applications/SleepGo.app
```

[CLAUDE.md](CLAUDE.md) describes the architecture: one file per subsystem in `src/`.

## Ground rules

These keep SleepGo legally clean and consistent with GoLand:

1. **Match GoLand's behaviour, not its code.** To learn how GoLand does something, read
   the *data* it ships: message bundles (`*.properties`), `plugin.xml`, keymaps,
   CSS/JS resources. **Never decompile JetBrains code**; write the implementation
   yourself.
2. **Don't add licensed assets.** Only IntelliJ Platform icons that carry an Apache 2.0
   header are bundled, unmodified (see `assets/icons/NOTICE.txt`). Anything from
   proprietary plugins (GoLand's gopher, Docker, Kubernetes, Database icons, …) must be
   redrawn as an original `sleepgo_*.svg`.
3. **Shortcuts follow GoLand's default macOS keymap.**
4. **Colors must stay readable** in both Islands Dark and Light: use solid blends, not
   stacked translucent overlays.
5. **Heavy work runs off the UI thread** (git, gopls, file scans, downloads) and reports
   back through channels; every panel redraws each frame.
6. **Tests must not touch your real SleepGo data** in
   `~/Library/Application Support/SleepGo/`. Use a temporary `HOME` for UI checks.
7. Comments are in English, short and to the point.
8. After changing dependencies, run `scripts/third-party-licenses.py` and commit the
   updated `THIRD-PARTY-LICENSES.md`.

## Pull requests

- Keep each pull request focused on one change, and describe what you tested. For UI
  changes, a screenshot of the SleepGo window helps.
- Make sure `cargo fmt --check`, Clippy and the tests pass, and add a line to
  CHANGELOG.md under Unreleased for user-visible changes.
- By contributing, you agree that your contribution is dual-licensed under MIT OR
  Apache-2.0, like the rest of SleepGo.
