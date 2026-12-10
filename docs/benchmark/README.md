# Memory and CPU benchmark

Data behind the chart in the main README.

- `sleepgo.csv`, `goland.csv`: one row per sample. `t` is seconds since launch,
  `mem_mb` is the phys footprint summed over the IDE's process tree (as Activity
  Monitor's Memory column), `cpu_pct` is CPU summed over the tree (100 = one
  core), and `procs` is the number of processes in the tree.
- `memory-cpu.svg`: chart rendered from the CSVs.

## Setup (2026-12-09)

- Apple M1 Pro, 16 GB, macOS 15.7.7
- SleepGo 0.1.0 (release build), gopls v0.23.0, Go 1.27.4
- GoLand 2026.2.3 (default `-Xmx2048m`)
- Project: `gin-gonic/gin` at `eb4d4b5`, modules downloaded beforehand
- One IDE at a time, launched with the project path. Each was sampled for 180 s
  from launch. GoLand opened only this project; SleepGo ran with an empty
  settings folder.

## Reproduce

```bash
scripts/benchmark/sample.py <ide-pid> 180 docs/benchmark/<ide>.csv
scripts/benchmark/plot.py
```
