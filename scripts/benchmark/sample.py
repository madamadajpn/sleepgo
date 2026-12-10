#!/usr/bin/env python3
"""Samples memory and CPU of a process and all its descendants.

Memory is the phys footprint reported by top(1), the figure Activity Monitor shows.
CPU is summed over the tree (100 = one core). Stops early when the process exits.

Usage: scripts/benchmark/sample.py <root-pid> <seconds> <out.csv>
"""
import subprocess
import sys
import time

UNITS = {"B": 1 / 2**20, "K": 1 / 1024, "M": 1, "G": 1024}


def process_tree(root):
    """PIDs of `root` and its descendants."""
    children = {}
    for line in subprocess.run(["ps", "-axo", "pid=,ppid="], capture_output=True, text=True).stdout.splitlines():
        if line.strip():
            pid, ppid = map(int, line.split())
            children.setdefault(ppid, []).append(pid)
    seen, stack = set(), [root]
    while stack:
        pid = stack.pop()
        if pid not in seen:
            seen.add(pid)
            stack += children.get(pid, [])
    return seen


def to_mb(value):
    """Converts top's MEM column (e.g. "512M", "1.2G+") to MB."""
    value = value.rstrip("+-")
    unit = value[-1] if value[-1] in UNITS else "B"
    number = value[:-1] if value[-1] in UNITS else value
    return float(number) * UNITS[unit]


def alive(pid):
    return subprocess.run(["kill", "-0", str(pid)], capture_output=True).returncode == 0


def main():
    root, seconds, out = int(sys.argv[1]), float(sys.argv[2]), sys.argv[3]
    start = time.time()
    with open(out, "w") as f:
        f.write("t,mem_mb,cpu_pct,procs\n")
        while time.time() - start < seconds and alive(root):
            pids = process_tree(root)
            # Two samples one second apart: top's first sample has no CPU usage.
            top = subprocess.run(["top", "-l", "2", "-s", "1", "-stats", "pid,cpu,mem"], capture_output=True, text=True).stdout
            mem = cpu = 0.0
            count = 0
            for line in top.split("PID")[-1].splitlines()[1:]:
                parts = line.split()
                if len(parts) == 3 and parts[0].isdigit() and int(parts[0]) in pids:
                    cpu += float(parts[1])
                    mem += to_mb(parts[2])
                    count += 1
            f.write(f"{time.time() - start:.1f},{mem:.1f},{cpu:.1f},{count}\n")
            f.flush()


if __name__ == "__main__":
    main()
