#!/usr/bin/env python3
"""Create output and control plots from the simulator CSV file."""
import argparse
import csv
from pathlib import Path
import matplotlib.pyplot as plt

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("csv_file", type=Path)
    parser.add_argument("output_png", type=Path)
    parser.add_argument("--title", default="PID closed-loop response")
    args = parser.parse_args()

    with args.csv_file.open("r", newline="", encoding="utf-8-sig") as f:
        rows = list(csv.DictReader(f))
    if not rows:
        raise SystemExit("CSV contains no data rows.")

    k = [int(r["step"]) for r in rows]
    ref = [float(r["setpoint"]) for r in rows]
    u = [float(r["control"]) for r in rows]
    y = [float(r["output"]) for r in rows]

    args.output_png.parent.mkdir(parents=True, exist_ok=True)
    fig, (ax1, ax2) = plt.subplots(2, 1, figsize=(10, 7), sharex=True)
    ax1.plot(k, y, label="Plant output y(k)", linewidth=2)
    ax1.plot(k, ref, "--", label="Setpoint", linewidth=1.5)
    ax1.set_ylabel("Output / temperature")
    ax1.set_title(args.title)
    ax1.grid(True, alpha=0.3)
    ax1.legend()
    ax2.plot(k, u, label="Control u(k)", color="tab:red")
    ax2.set_xlabel("Discrete step k")
    ax2.set_ylabel("Control signal")
    ax2.grid(True, alpha=0.3)
    ax2.legend()
    fig.tight_layout()
    fig.savefig(args.output_png, dpi=160)
    print(f"Plot saved: {args.output_png}")

if __name__ == "__main__":
    main()
