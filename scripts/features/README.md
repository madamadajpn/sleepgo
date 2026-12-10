# Regenerating FEATURES.md

Data only — GoLand's keymaps, XML action descriptors and message bundles; never class files.

```bash
# 1. Extract intellij.platform.ide.impl.jar with the REA tools (open_binary + extract_artifact)
#    or: mkdir /tmp/ide && cd /tmp/ide && unzip -q ~/Applications/GoLand.app/Contents/lib/intellij.platform.ide.impl.jar
cd scripts/features
python3 collect.py <extracted-dir>   # writes goland.json (actions, texts, effective macOS keymap)
# toolwindows.json is checked in (GoLand <toolWindow> descriptors)
python3 gen.py                       # writes ../../FEATURES.md
```

Statuses live in the `S = {}` table and the `GO`/`TW` tables in `gen.py`; update them when
SleepGo changes. Shortcut matches are re-checked against `src/commands.rs` on every run.
