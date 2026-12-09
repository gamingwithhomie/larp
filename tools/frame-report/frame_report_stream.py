"""Low-memory streaming companion to frame_report.py for long play logs."""
import argparse
import csv
import json
import statistics
import tempfile
from pathlib import Path

import frame_report

HOST = frame_report.HOST
CARD = frame_report.CARD
MEMORY = frame_report.MEMORY
METRICS = (*HOST, *CARD)
MEMORY_KEYS = tuple(MEMORY)
CSV_FIELDS = ("utc", "frames", "p50", "p95", "worst", *METRICS, *MEMORY_KEYS)


def _window_percentile(values, fraction):
    if not values:
        return None
    ordered = sorted(values)
    rank = (len(ordered) - 1) * fraction
    lower = int(rank)
    upper = min(lower + 1, len(ordered) - 1)
    return round(ordered[lower] + (ordered[upper] - ordered[lower]) * (rank - lower), 3)


def summarize_iter(rows):
    """Summarize a one-shot iterator, retaining only percentile samples."""
    weighted = {key: 0.0 for key in METRICS}
    weights = {key: 0 for key in METRICS}
    coverage = {key: 0 for key in (*METRICS, *MEMORY_KEYS)}
    peaks = {key: None for key in MEMORY_KEYS}
    peak_percent = {
        "peak_vram_budget_percent": None,
        "peak_shared_budget_percent": None,
    }
    p95s = []
    gpu_values = {
        key: []
        for key in ("gpu_ms", "gpu_busy_pct")
        if key in HOST
    }
    first = last = None
    frame_count = 0
    worst = None
    count = 0

    for row in rows:
        count += 1
        if first is None:
            first = row["utc"]
        last = row["utc"]
        frames = row["frames"]
        frame_count += frames
        p95s.append(row["p95"])
        worst = row["worst"] if worst is None else max(worst, row["worst"])

        for key in METRICS:
            value = row.get(key)
            if value is not None:
                weighted[key] += value * frames
                weights[key] += frames
                coverage[key] += 1

        for key in MEMORY_KEYS:
            value = row.get(key)
            if value is not None:
                peaks[key] = value if peaks[key] is None else max(peaks[key], value)
                coverage[key] += 1

        for used_key, budget_key, result_key in (
            ("vram_used_mb", "vram_budget_mb", "peak_vram_budget_percent"),
            ("shared_used_mb", "shared_budget_mb", "peak_shared_budget_percent"),
        ):
            used = row.get(used_key)
            budget = row.get(budget_key)
            if used is not None and budget not in (None, 0):
                percent = 100 * used / budget
                previous = peak_percent[result_key]
                peak_percent[result_key] = percent if previous is None else max(previous, percent)

        for key in gpu_values:
            value = row.get(key)
            if value is not None:
                gpu_values[key].append(value)

    if not count:
        raise ValueError("No matching complete windows")

    metrics = {
        key: round(weighted[key] / weights[key], 3) if weights[key] else None
        for key in METRICS
    }
    memory = {
        "peak_vram_used_mb": round(peaks["vram_used_mb"], 3) if peaks["vram_used_mb"] is not None else None,
        "peak_vram_budget_percent": round(peak_percent["peak_vram_budget_percent"], 2)
        if peak_percent["peak_vram_budget_percent"] is not None else None,
        "peak_shared_used_mb": round(peaks["shared_used_mb"], 3) if peaks["shared_used_mb"] is not None else None,
        "peak_shared_budget_percent": round(peak_percent["peak_shared_budget_percent"], 2)
        if peak_percent["peak_shared_budget_percent"] is not None else None,
    }
    result = dict(
        start=first,
        end=last,
        windows=count,
        frames=frame_count,
        fps=round(1000 / metrics["ms"], 2),
        median_window_p95=statistics.median(p95s),
        worst=worst,
        **metrics,
        **memory,
        coverage=coverage,
    )
    if "gpu_ms" in gpu_values:
        values = gpu_values["gpu_ms"]
        result.update(
            median_window_gpu_ms=statistics.median(values) if values else None,
            p95_window_gpu_ms=_window_percentile(values, 0.95),
            peak_window_gpu_ms=max(values, default=None),
        )
    if "gpu_busy_pct" in gpu_values:
        values = gpu_values["gpu_busy_pct"]
        result.update(
            median_window_gpu_busy_pct=statistics.median(values) if values else None,
            p95_window_gpu_busy_pct=_window_percentile(values, 0.95),
            peak_window_gpu_busy_pct=max(values, default=None),
        )
    return result


def _write_rows(rows, writer):
    for row in rows:
        writer.writerow(row)
        yield row


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log", type=Path)
    parser.add_argument("start", help="inclusive ISO timestamp with Z or a numeric offset")
    parser.add_argument("end", help="exclusive ISO timestamp with Z or a numeric offset")
    parser.add_argument("output", type=Path)
    args = parser.parse_args(argv)

    try:
        start, end = frame_report.timestamp(args.start), frame_report.timestamp(args.end)
    except ValueError as exc:
        parser.error(str(exc))
    if start >= end:
        parser.error("start must be earlier than end")

    csv_path = args.output.parent / (args.output.name + ".csv")
    json_path = args.output.parent / (args.output.name + ".json")
    if csv_path.exists() or json_path.exists():
        parser.error("Choose a new output name")

    csv_temp = json_temp = None
    csv_created = False
    try:
        with args.log.open(encoding=frame_report.log_encoding(args.log), errors="replace") as source:
            with tempfile.NamedTemporaryFile(
                mode="w", newline="", encoding="utf-8", dir=csv_path.parent,
                prefix=f".{csv_path.name}.", suffix=".tmp", delete=False,
            ) as destination:
                csv_temp = Path(destination.name)
                writer = csv.DictWriter(destination, fieldnames=CSV_FIELDS)
                writer.writeheader()
                result = summarize_iter(_write_rows(frame_report.windows(source, start, end), writer))

        rendered = json.dumps(result, indent=2)
        with tempfile.NamedTemporaryFile(
            mode="w", encoding="utf-8", dir=json_path.parent,
            prefix=f".{json_path.name}.", suffix=".tmp", delete=False,
        ) as destination:
            json_temp = Path(destination.name)
            destination.write(rendered + "\n")

        if csv_path.exists() or json_path.exists():
            parser.error("Choose a new output name")
        csv_temp.rename(csv_path)
        csv_temp = None
        csv_created = True
        json_temp.rename(json_path)
        json_temp = None
    except (ValueError, OSError) as exc:
        if csv_created:
            csv_path.unlink(missing_ok=True)
        parser.error(str(exc))
    finally:
        for temporary in (csv_temp, json_temp):
            if temporary is not None:
                temporary.unlink(missing_ok=True)

    print(rendered)


if __name__ == "__main__":
    main()
