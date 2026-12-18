import csv
import sys
from pathlib import Path

import matplotlib.pyplot as plt


def read_samples(path):
    with path.open("r", encoding="utf-8") as file:
        rows = list(csv.DictReader(file, delimiter=";"))
    return (
        [float(row["time"]) for row in rows],
        [float(row["setpoint"]) for row in rows],
        [float(row["output"]) for row in rows],
        [float(row["pid_output"]) for row in rows],
        [float(row["input_u"]) for row in rows],
    )


def main():
    if len(sys.argv) < 3:
        raise SystemExit("Usage: plot.py OUTPUT.png RESULTS.csv [...]")

    output = Path(sys.argv[1])
    _, axes = plt.subplots(3, 1, figsize=(9, 9), sharex=True)
    for csv_path in sys.argv[2:]:
        time, setpoint, value, pid_output, input_u = read_samples(
            Path(csv_path))
        label = Path(csv_path).stem
        axes[0].plot(time, value, label=f"Output y(t), {label}")
        axes[0].plot(time, setpoint, "--", label=f"Setpoint w, {label}")
        axes[1].plot(time, pid_output, label=f"PID output z(t), {label}")
        axes[2].plot(time, input_u, label=f"Plant input u(t), {label}")

    axes[0].set_ylabel("Output")
    axes[0].set_title("PID transient processes")
    axes[1].set_ylabel("PID output z")
    axes[2].set_xlabel("Time")
    axes[2].set_ylabel("Plant input u")
    for axis in axes:
        axis.grid(True)
        axis.legend()
    output.parent.mkdir(parents=True, exist_ok=True)
    plt.tight_layout()
    plt.savefig(output, dpi=150)
    plt.show()


if __name__ == "__main__":
    main()
