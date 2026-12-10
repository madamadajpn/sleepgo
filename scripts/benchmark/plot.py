#!/usr/bin/env python3
"""Renders docs/benchmark/memory-cpu.svg from the sampled CSVs (see sample.py).

Two stacked panels on a shared time axis: memory (MB) and CPU (%).
Usage: scripts/benchmark/plot.py
"""
import csv
from pathlib import Path

DIR = Path(__file__).resolve().parent.parent.parent / "docs" / "benchmark"
SERIES = [("SleepGo + gopls", "sleepgo.csv", "s1"), ("GoLand", "goland.csv", "s2")]
W, PANEL_H, LEFT, RIGHT, TOP, GAP = 760, 190, 64, 150, 64, 70
T_MAX = 180


def load(name):
    with open(DIR / name) as f:
        return [(float(r["t"]), float(r["mem_mb"]), float(r["cpu_pct"])) for r in csv.DictReader(f)]


def path(points, x, y):
    return "M" + " L".join(f"{x(t):.1f},{y(v):.1f}" for t, v in points)


def panel(out, data, top, col, title, unit, y_max, ticks, fmt):
    plot_w = W - LEFT - RIGHT
    x = lambda t: LEFT + min(t, T_MAX) / T_MAX * plot_w
    y = lambda v: top + PANEL_H - min(v, y_max) / y_max * PANEL_H
    out.append(f'<text class="title" x="{LEFT}" y="{top - 14}">{title}</text>')
    for v in ticks:
        out.append(f'<line class="grid" x1="{LEFT}" x2="{LEFT + plot_w}" y1="{y(v):.1f}" y2="{y(v):.1f}"/>')
        out.append(f'<text class="tick" x="{LEFT - 8}" y="{y(v) + 4:.1f}" text-anchor="end">{fmt(v)}</text>')
    labels = []
    for name, rows, cls in data:
        pts = [(t, r[col]) for t, *r in rows if t <= T_MAX]
        out.append(f'<path class="line {cls}" d="{path(pts, x, y)}"/>')
        t_end, v_end = pts[-1]
        out.append(f'<circle class="dot {cls}" cx="{x(t_end):.1f}" cy="{y(v_end):.1f}" r="4"/>')
        labels.append([y(v_end), name, f"{fmt(v_end)}{unit}"])
    # Keep end labels inside the panel and at least 32px apart (push upwards).
    labels.sort(reverse=True)
    labels[0][0] = min(labels[0][0], top + PANEL_H - 12)
    for i in range(1, len(labels)):
        labels[i][0] = min(labels[i][0], labels[i - 1][0] - 32)
    for ly, name, value in labels:
        out.append(f'<text class="label" x="{LEFT + plot_w + 12}" y="{ly - 2:.1f}">{name}</text>')
        out.append(f'<text class="value" x="{LEFT + plot_w + 12}" y="{ly + 13:.1f}">{value}</text>')
    return x


def main():
    data = [(name, load(f), cls) for name, f, cls in SERIES]
    h = TOP + 2 * PANEL_H + GAP + 56
    out = [
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {h}" width="{W}" height="{h}" '
        'font-family="-apple-system, BlinkMacSystemFont, Segoe UI, Helvetica, Arial, sans-serif">',
        "<style>",
        ".bg{fill:#ffffff}.title{fill:#191919;font-size:15px;font-weight:600}"
        ".tick,.axis{fill:#666666;font-size:11px}.grid{stroke:#e5e5e5;stroke-width:1}"
        ".label{fill:#191919;font-size:12px;font-weight:600}.value{fill:#666666;font-size:12px}"
        ".line{fill:none;stroke-width:2;stroke-linejoin:round;stroke-linecap:round}"
        ".dot{stroke:#ffffff;stroke-width:2}"
        ".s1{stroke:#257de0}.dot.s1{fill:#257de0}.s2{stroke:#f47230}.dot.s2{fill:#f47230}"
        ".line.s1,.line.s2{fill:none}"
        "@media (prefers-color-scheme: dark){.bg{fill:#191919}.title,.label{fill:#efefef}"
        ".tick,.axis,.value{fill:#9c9c9c}.grid{stroke:#333333}.dot{stroke:#191919}"
        ".s1{stroke:#338ced}.dot.s1{fill:#338ced}.s2{stroke:#e76624}.dot.s2{fill:#e76624}}",
        "</style>",
        f'<rect class="bg" width="{W}" height="{h}" rx="8"/>',
        f'<text class="title" x="{LEFT}" y="26" style="font-size:17px">Same project, first 3 minutes after launch</text>',
        f'<text class="axis" x="{LEFT}" y="44">gin-gonic/gin · Apple M1 Pro, 16 GB, macOS 15.7 · sampled every ~2 s with top(1)</text>',
    ]
    panel(out, data, TOP + 24, 0, "Memory (MB, process tree)", " MB", 3500, [0, 1000, 2000, 3000], lambda v: f"{v:,.0f}")
    top2 = TOP + 24 + PANEL_H + GAP
    x = panel(out, data, top2, 1, "CPU (% of one core, process tree)", "%", 300, [0, 100, 200, 300], lambda v: f"{v:.0f}")
    for t in range(0, T_MAX + 1, 30):
        out.append(f'<text class="tick" x="{x(t):.1f}" y="{top2 + PANEL_H + 18}" text-anchor="middle">{t}s</text>')
    out.append("</svg>")
    (DIR / "memory-cpu.svg").write_text("\n".join(out) + "\n")


if __name__ == "__main__":
    main()
