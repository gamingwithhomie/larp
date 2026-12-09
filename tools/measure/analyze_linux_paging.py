#!/usr/bin/env python3
"""Summarize Linux procfs memory captures without confusing swap occupancy with I/O."""

from __future__ import annotations

import argparse
import csv
import json
import math
import sys
from pathlib import Path
from typing import Any, Iterable, Iterator

SCHEMA_ID = "larp-linux-paging-analysis@1"
MIB = 1024 * 1024

REQUIRED_COLUMNS = (
    "elapsed_sec",
    "pid",
    "process_swap_bytes",
    "system_swap_used_bytes",
    "system_mem_available_bytes",
    "pswpin_bytes_per_sec",
    "pswpout_bytes_per_sec",
    "psi_some_avg10_percent",
    "psi_full_avg10_percent",
)
NUMERIC_COLUMNS = (
    "elapsed_sec",
    "process_swap_bytes",
    "system_swap_used_bytes",
    "system_mem_available_bytes",
    "system_commit_headroom_bytes",
    "pswpin_bytes_per_sec",
    "pswpout_bytes_per_sec",
    "pgmajfault_per_sec",
    "psi_some_avg10_percent",
    "psi_full_avg10_percent",
    "process_rss_bytes",
    "process_rss_anon_bytes",
    "process_rss_file_bytes",
)
PEAK_FIELDS = (
    "process_swap_bytes",
    "system_swap_used_bytes",
    "process_rss_bytes",
    "process_rss_anon_bytes",
    "process_rss_file_bytes",
    "pswpin_bytes_per_sec",
    "pswpout_bytes_per_sec",
    "psi_some_avg10_percent",
    "psi_full_avg10_percent",
    "pgmajfault_per_sec",
)
FLOOR_FIELDS = ("system_mem_available_bytes", "system_commit_headroom_bytes")


def _number(row: dict[str, str | None], name: str, line: int, *, required: bool = False) -> float | None:
    raw = row.get(name)
    if raw is None or not raw.strip():
        if required:
            raise ValueError(f"line {line}: {name} is missing")
        return None
    try:
        value = float(raw)
    except ValueError as exc:
        raise ValueError(f"line {line}: {name} is not numeric") from exc
    if not math.isfinite(value) or value < 0:
        raise ValueError(f"line {line}: {name} must be finite and non-negative")
    if name.endswith("_percent") and value > 100:
        raise ValueError(f"line {line}: {name} must be between 0 and 100")
    return value


def iter_capture(path: Path) -> Iterator[dict[str, Any]]:
    """Yield parsed rows one at a time so long captures do not fill host RAM."""
    with path.open("r", encoding="utf-8-sig", newline="") as stream:
        reader = csv.DictReader(stream)
        fields = reader.fieldnames or []
        if len(fields) != len(set(fields)):
            raise ValueError("CSV has duplicate column names")
        missing = [name for name in REQUIRED_COLUMNS if name not in fields]
        if missing:
            raise ValueError("CSV is missing required columns: " + ", ".join(missing))

        expected_pid: int | None = None
        previous_elapsed: float | None = None
        sample_count = 0
        for line, raw in enumerate(reader, start=2):
            if None in raw:
                raise ValueError(f"line {line}: row has more values than the header")
            pid_text = (raw.get("pid") or "").strip()
            try:
                pid = int(pid_text)
            except ValueError as exc:
                raise ValueError(f"line {line}: pid is not an integer") from exc
            if pid <= 0:
                raise ValueError(f"line {line}: pid must be positive")
            if expected_pid is None:
                expected_pid = pid
            elif pid != expected_pid:
                raise ValueError(f"line {line}: pid changed from {expected_pid} to {pid}")

            parsed: dict[str, Any] = {
                "pid": pid,
                "timestamp_utc": (raw.get("timestamp_utc") or "").strip() or None,
            }
            for name in NUMERIC_COLUMNS:
                parsed[name] = _number(raw, name, line, required=name == "elapsed_sec")
            elapsed = parsed["elapsed_sec"]
            if previous_elapsed is not None and elapsed <= previous_elapsed:
                raise ValueError(f"line {line}: elapsed_sec must increase strictly")
            previous_elapsed = elapsed
            sample_count += 1
            yield parsed

        if sample_count == 0:
            raise ValueError("CSV contains no samples")


def load_capture(path: Path) -> tuple[list[dict[str, Any]], int, str | None, str | None]:
    """Materialize a capture for tests and small callers; the CLI uses iter_capture."""
    rows = list(iter_capture(path))
    if not rows:
        raise ValueError("CSV contains no samples")
    return rows, rows[0]["pid"], rows[0]["timestamp_utc"], rows[-1]["timestamp_utc"]


def _mib(value: float | None) -> float | None:
    return round(value / MIB, 3) if value is not None else None


def analyze_rows(rows: Iterable[dict[str, Any]], pid: int | None = None) -> dict[str, Any]:
    iterator = iter(rows)
    try:
        first = next(iterator)
    except StopIteration as exc:
        raise ValueError("CSV contains no samples") from exc

    expected_pid = first["pid"] if pid is None else pid
    if first["pid"] != expected_pid:
        raise ValueError(f"capture pid {first['pid']} does not match requested pid {expected_pid}")

    peaks: dict[str, float] = {}
    floors: dict[str, float] = {}
    sample_count = 0
    intervals = 0
    swap_in_intervals = 0
    swap_out_intervals = 0
    observed_swap_in_bytes = 0.0
    observed_swap_out_bytes = 0.0
    swap_in_seen = False
    swap_out_seen = False
    psi_observed = False
    swap_occupied = False
    major_faults = False
    previous: dict[str, Any] | None = None
    first_elapsed = first["elapsed_sec"]
    last_elapsed = first_elapsed
    first_timestamp = first.get("timestamp_utc")
    last_timestamp = first_timestamp

    row = first
    sample_count += 1
    for field in PEAK_FIELDS:
        value = row.get(field)
        if value is not None:
            peaks[field] = max(peaks.get(field, value), value)
    for field in FLOOR_FIELDS:
        value = row.get(field)
        if value is not None:
            floors[field] = min(floors.get(field, value), value)
    swap_occupied = swap_occupied or (row.get("process_swap_bytes") or 0) > 0
    swap_occupied = swap_occupied or (row.get("system_swap_used_bytes") or 0) > 0
    psi_observed = psi_observed or (row.get("psi_some_avg10_percent") or 0) > 0
    psi_observed = psi_observed or (row.get("psi_full_avg10_percent") or 0) > 0
    major_faults = major_faults or (row.get("pgmajfault_per_sec") or 0) > 0
    previous = row

    for row in iterator:
        if row["pid"] != expected_pid:
            raise ValueError(f"capture pid changed from {expected_pid} to {row['pid']}")
        elapsed = row["elapsed_sec"] - previous["elapsed_sec"]
        if elapsed <= 0:
            raise ValueError("elapsed_sec must increase strictly")
        intervals += 1
        swap_in = row.get("pswpin_bytes_per_sec")
        swap_out = row.get("pswpout_bytes_per_sec")
        if swap_in is not None:
            swap_in_intervals += 1
            observed_swap_in_bytes += swap_in * elapsed
            swap_in_seen = swap_in_seen or swap_in > 0
        if swap_out is not None:
            swap_out_intervals += 1
            observed_swap_out_bytes += swap_out * elapsed
            swap_out_seen = swap_out_seen or swap_out > 0

        sample_count += 1
        for field in PEAK_FIELDS:
            value = row.get(field)
            if value is not None:
                peaks[field] = max(peaks.get(field, value), value)
        for field in FLOOR_FIELDS:
            value = row.get(field)
            if value is not None:
                floors[field] = min(floors.get(field, value), value)
        swap_occupied = swap_occupied or (row.get("process_swap_bytes") or 0) > 0
        swap_occupied = swap_occupied or (row.get("system_swap_used_bytes") or 0) > 0
        psi_observed = psi_observed or (row.get("psi_some_avg10_percent") or 0) > 0
        psi_observed = psi_observed or (row.get("psi_full_avg10_percent") or 0) > 0
        major_faults = major_faults or (row.get("pgmajfault_per_sec") or 0) > 0
        previous = row
        last_elapsed = row["elapsed_sec"]
        last_timestamp = row.get("timestamp_utc")

    swap_traffic = swap_in_seen or swap_out_seen
    rates_complete = (
        intervals > 0
        and swap_in_intervals == intervals
        and swap_out_intervals == intervals
    )
    if swap_traffic and psi_observed:
        assessment = "swap_traffic_with_memory_stalls"
    elif swap_traffic:
        assessment = "swap_traffic_observed"
    elif not rates_complete:
        assessment = "inconclusive"
    elif psi_observed:
        assessment = "memory_stalls_without_swap_traffic"
    elif swap_occupied:
        assessment = "swap_occupied_without_traffic"
    else:
        assessment = "no_swap_or_psi_signal"

    metrics = {
        "peak_process_swap_mib": _mib(peaks.get("process_swap_bytes")),
        "peak_system_swap_used_mib": _mib(peaks.get("system_swap_used_bytes")),
        "min_system_mem_available_mib": _mib(floors.get("system_mem_available_bytes")),
        "min_system_commit_headroom_mib": _mib(floors.get("system_commit_headroom_bytes")),
        "peak_process_rss_mib": _mib(peaks.get("process_rss_bytes")),
        "peak_process_rss_anon_mib": _mib(peaks.get("process_rss_anon_bytes")),
        "peak_process_rss_file_mib": _mib(peaks.get("process_rss_file_bytes")),
        "observed_swap_in_mib": _mib(observed_swap_in_bytes) if swap_in_intervals else None,
        "observed_swap_out_mib": _mib(observed_swap_out_bytes) if swap_out_intervals else None,
        "peak_swap_in_mib_per_sec": _mib(peaks.get("pswpin_bytes_per_sec")),
        "peak_swap_out_mib_per_sec": _mib(peaks.get("pswpout_bytes_per_sec")),
        "peak_psi_some_avg10_percent": peaks.get("psi_some_avg10_percent"),
        "peak_psi_full_avg10_percent": peaks.get("psi_full_avg10_percent"),
        "peak_pgmajfault_per_sec": peaks.get("pgmajfault_per_sec"),
    }
    return {
        "schema": SCHEMA_ID,
        "pid": expected_pid,
        "samples": sample_count,
        "duration_sec": round(last_elapsed - first_elapsed, 3),
        "first_timestamp_utc": first_timestamp,
        "last_timestamp_utc": last_timestamp,
        "assessment": assessment,
        "signals": {
            "swap_occupied": swap_occupied,
            "swap_traffic_observed": swap_traffic,
            "memory_psi_observed": psi_observed,
            "major_faults_observed": major_faults,
        },
        "metrics": metrics,
        "coverage": {
            "intervals": intervals,
            "swap_in_intervals": swap_in_intervals,
            "swap_out_intervals": swap_out_intervals,
            "swap_in_percent": round(100 * swap_in_intervals / intervals, 1) if intervals else 0.0,
            "swap_out_percent": round(100 * swap_out_intervals / intervals, 1) if intervals else 0.0,
        },
        "interpretation": [
            "process and system swap bytes describe occupancy, not current disk or zram I/O",
            "pswpin/pswpout rates describe swap traffic; totals integrate only intervals with valid rates",
            "major faults can be file-backed and do not by themselves prove pagefile or swap traffic",
            "memory PSI describes time stalled on memory pressure, not the source of the I/O",
        ],
    }


def render_text(report: dict[str, Any]) -> str:
    metrics = report["metrics"]
    coverage = report["coverage"]
    lines = [
        f"Linux paging capture: PID {report['pid']}, {report['samples']} samples, {report['duration_sec']:.1f} s",
        f"Assessment: {report['assessment']}",
        f"Process VmSwap peak: {metrics['peak_process_swap_mib'] if metrics['peak_process_swap_mib'] is not None else 'n/a'} MiB",
        f"Host swap used peak: {metrics['peak_system_swap_used_mib'] if metrics['peak_system_swap_used_mib'] is not None else 'n/a'} MiB",
        f"MemAvailable minimum: {metrics['min_system_mem_available_mib'] if metrics['min_system_mem_available_mib'] is not None else 'n/a'} MiB",
        f"Observed swap-in: {metrics['observed_swap_in_mib'] if metrics['observed_swap_in_mib'] is not None else 'n/a'} MiB ({coverage['swap_in_percent']:.1f}% interval coverage)",
        f"Observed swap-out: {metrics['observed_swap_out_mib'] if metrics['observed_swap_out_mib'] is not None else 'n/a'} MiB ({coverage['swap_out_percent']:.1f}% interval coverage)",
        f"Peak memory PSI some/full: {metrics['peak_psi_some_avg10_percent'] if metrics['peak_psi_some_avg10_percent'] is not None else 'n/a'}% / {metrics['peak_psi_full_avg10_percent'] if metrics['peak_psi_full_avg10_percent'] is not None else 'n/a'}%",
        f"Peak major faults: {metrics['peak_pgmajfault_per_sec'] if metrics['peak_pgmajfault_per_sec'] is not None else 'n/a'} / s",
        "Swap occupancy is not proof of active paging; use the swap rates and PSI together.",
    ]
    return "\n".join(lines)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Analyze Linux procfs memory samples and distinguish swap occupancy from active paging."
    )
    parser.add_argument("capture", type=Path, help="CSV written by sample_memory_linux.py")
    parser.add_argument("--json-out", type=Path, help="write the analysis JSON to a new file")
    args = parser.parse_args(argv)

    try:
        report = analyze_rows(iter_capture(args.capture))
        print(render_text(report))
        if args.json_out is not None:
            with args.json_out.open("x", encoding="utf-8", newline="\n") as stream:
                json.dump(report, stream, indent=2, allow_nan=False)
                stream.write("\n")
    except (OSError, csv.Error, ValueError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2
    return 2 if report["assessment"] == "inconclusive" else 0


if __name__ == "__main__":
    raise SystemExit(main())
