#!/usr/bin/env python3
"""Summarize LARP texture-event lifetime diagnostics without loading a whole log.

The input is a normal LARP log produced by a diagnostics-enabled build. The
parser keeps only the first and last samples for the summary and can stream
every parsed sample to CSV, so large logs do not become another memory problem.
Only numeric counters and timestamps are written; raw log lines and paths are
never copied to the report.
"""

from __future__ import annotations

import argparse
import csv
import datetime as dt
import io
import json
import re
import sys
from pathlib import Path
from typing import TextIO

SCHEMA = "larp-texevents-summary@1"

ANSI_RE = re.compile(r"\x1b\[[0-?]*[ -/]*[@-~]")
TIMESTAMP_RE = re.compile(
    r"(?P<timestamp>\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d+)?(?:Z|[+-]\d{2}:\d{2}))"
)
NUMBER = r"\d+(?:\.\d+)?"
COUNTERS4 = r"(?:\d+/){3}\d+"
COUNTERS3 = r"(?:\d+/){2}\d+"

RELEASES_RE = re.compile(
    r"texture events per frame, releases:\s*"
    rf"chunk releases (?P<chunk_releases>{NUMBER}),\s*"
    rf"pager unmaps (?P<pager_unmaps>{NUMBER}),\s*"
    rf"mip handles released (?P<mip_handles_released>{NUMBER});\s*"
    rf"entries removed by all (?P<entries_removed>{NUMBER}),\s*"
    rf"entries meeting a released range from before it left (?P<entries_overlap_left>{NUMBER}),\s*"
    rf"queued uploads dropped (?P<queued_uploads_dropped>{NUMBER}),\s*"
    rf"slots made null (?P<slots_made_null>{NUMBER});\s*"
    r"now (?P<entries>\d+) entries .*?,\s*"
    r"(?P<slots>\d+) slots showing entries,\s*"
    rf"(?P<alive_textures>\d+) host textures alive \((?P<alive_mb>{NUMBER}) MB;\s*"
    r"by what each takes of its heap, up to .*?: (?P<by_size>.*?)\),\s*"
    r"(?P<waiting_uploads>\d+) uploads waiting "
    rf"\((?P<waiting_mb>{NUMBER}) MB\);\s*"
    r"since the start host textures made by .*? (?P<made>" + COUNTERS4 + r"),\s*"
    r"retired (?P<retired>" + COUNTERS4 + r");\s*"
    r"made by who needed them first, .*? (?P<made_by>" + COUNTERS3 + r"),\s*"
    r"the host had no memory for (?P<not_made>\d+),\s*"
    r"made with another description than their footprints' (?P<made_unlike>\d+)"
)

SIZE_BUCKETS = (
    "<=16 KiB",
    "<=32 KiB",
    "<=64 KiB",
    "<=128 KiB",
    "<=256 KiB",
    "<=1 MiB",
    "<=4 MiB",
    ">4 MiB",
)
MADE_KINDS = ("new_address", "other_levels", "another_texture", "mip_handle")
MADE_BY_KINDS = ("texture_thread", "drain", "slot_bind_or_copy")
GAUGE_FIELDS = (
    "entries",
    "slots",
    "alive_textures",
    "alive_mb",
    "waiting_uploads",
    "waiting_mb",
)
CUMULATIVE_FIELDS = (
    "made_new_address",
    "made_other_levels",
    "made_another_texture",
    "made_mip_handle",
    "retired_new_address",
    "retired_other_levels",
    "retired_another_texture",
    "retired_mip_handle",
    "made_by_texture_thread",
    "made_by_drain",
    "made_by_slot_bind_or_copy",
    "not_made",
    "made_unlike",
)
CSV_FIELDS = (
    "timestamp_utc",
    "entries",
    "slots",
    "alive_textures",
    "alive_mb",
    "waiting_uploads",
    "waiting_mb",
    "chunk_releases_per_frame",
    "pager_unmaps_per_frame",
    "mip_handles_released_per_frame",
    "entries_removed_per_frame",
    "entries_overlap_left_per_frame",
    "queued_uploads_dropped_per_frame",
    "slots_made_null_per_frame",
    *CUMULATIVE_FIELDS,
    "alive_by_size_json",
)


def _timestamp(line: str) -> dt.datetime | None:
    match = TIMESTAMP_RE.search(line)
    if not match:
        return None
    value = match.group("timestamp")
    try:
        parsed = dt.datetime.fromisoformat(value.replace("Z", "+00:00"))
    except ValueError:
        return None
    if parsed.tzinfo is None:
        parsed = parsed.replace(tzinfo=dt.timezone.utc)
    return parsed.astimezone(dt.timezone.utc)


def _counter_tuple(value: str, expected: int) -> tuple[int, ...]:
    numbers = tuple(int(part) for part in value.split("/"))
    if len(numbers) != expected:
        raise ValueError(f"expected {expected} counters, got {len(numbers)}")
    return numbers


def _size_buckets(value: str) -> list[dict]:
    pairs = re.findall(rf"(\d+)\s*\(({NUMBER})\s*MB\)", value)
    result = []
    for index, (count, megabytes) in enumerate(pairs):
        name = SIZE_BUCKETS[index] if index < len(SIZE_BUCKETS) else f"bucket_{index}"
        result.append({"bucket": name, "count": int(count), "mb": float(megabytes)})
    return result


def parse_line(line: str) -> dict | None:
    """Parse one texture-events release line; ignore other log lines."""
    clean = ANSI_RE.sub("", line)
    match = RELEASES_RE.search(clean)
    if not match:
        return None

    values = match.groupdict()
    try:
        made = _counter_tuple(values["made"], 4)
        retired = _counter_tuple(values["retired"], 4)
        made_by = _counter_tuple(values["made_by"], 3)
        sample = {
            "timestamp_utc": _timestamp(clean),
            "entries": int(values["entries"]),
            "slots": int(values["slots"]),
            "alive_textures": int(values["alive_textures"]),
            "alive_mb": float(values["alive_mb"]),
            "waiting_uploads": int(values["waiting_uploads"]),
            "waiting_mb": float(values["waiting_mb"]),
            "chunk_releases_per_frame": float(values["chunk_releases"]),
            "pager_unmaps_per_frame": float(values["pager_unmaps"]),
            "mip_handles_released_per_frame": float(values["mip_handles_released"]),
            "entries_removed_per_frame": float(values["entries_removed"]),
            "entries_overlap_left_per_frame": float(values["entries_overlap_left"]),
            "queued_uploads_dropped_per_frame": float(values["queued_uploads_dropped"]),
            "slots_made_null_per_frame": float(values["slots_made_null"]),
            "not_made": int(values["not_made"]),
            "made_unlike": int(values["made_unlike"]),
            "alive_by_size": _size_buckets(values["by_size"]),
        }
    except (TypeError, ValueError):
        return None

    for kind, count in zip(MADE_KINDS, made):
        sample[f"made_{kind}"] = count
    for kind, count in zip(MADE_KINDS, retired):
        sample[f"retired_{kind}"] = count
    for kind, count in zip(MADE_BY_KINDS, made_by):
        sample[f"made_by_{kind}"] = count

    sample["made_total"] = sum(made)
    sample["retired_total"] = sum(retired)
    sample["alive_counter_balance"] = sample["alive_textures"] - (
        sample["made_total"] - sample["retired_total"]
    )
    return sample


def _open_log(path: Path) -> TextIO:
    raw = path.open("rb")
    prefix = raw.read(4)
    raw.seek(0)
    if prefix.startswith((b"\xff\xfe", b"\xfe\xff")):
        encoding = "utf-16"
    elif prefix.startswith(b"\xef\xbb\xbf"):
        encoding = "utf-8-sig"
    else:
        encoding = "utf-8"
    return io.TextIOWrapper(raw, encoding=encoding, errors="replace")


def _csv_row(sample: dict) -> dict:
    row = {field: sample.get(field) for field in CSV_FIELDS}
    row["timestamp_utc"] = (
        sample["timestamp_utc"].isoformat().replace("+00:00", "Z")
        if sample["timestamp_utc"] is not None
        else ""
    )
    row["alive_by_size_json"] = json.dumps(sample["alive_by_size"], separators=(",", ":"))
    return row


def _public_sample(sample: dict) -> dict:
    result = {
        field: sample[field]
        for field in (
            "timestamp_utc",
            *GAUGE_FIELDS,
            "made_total",
            "retired_total",
            "alive_counter_balance",
            *CUMULATIVE_FIELDS,
        )
    }
    result["timestamp_utc"] = (
        sample["timestamp_utc"].isoformat().replace("+00:00", "Z")
        if sample["timestamp_utc"] is not None
        else None
    )
    result["alive_by_size"] = sample["alive_by_size"]
    return result


def summarize(first: dict, last: dict, sample_count: int, warnings: list[str]) -> dict:
    first_time = first["timestamp_utc"]
    last_time = last["timestamp_utc"]
    elapsed = None

    if sample_count < 2:
        warnings.append("only_one_sample_no_growth_rate")
    elif "timestamps_not_monotonic" in warnings:
        warnings.append("growth_rates_unavailable_non_monotonic_timestamps")
    elif "cumulative_counters_reset" in warnings:
        warnings.append("growth_rates_unavailable_counter_reset")
    elif first_time is None or last_time is None:
        warnings.append("timestamps_missing")
    else:
        elapsed = (last_time - first_time).total_seconds()
        if elapsed <= 0:
            warnings.append("timestamps_not_increasing")
            elapsed = None

    valid_deltas = sample_count >= 2 and "cumulative_counters_reset" not in warnings

    def delta(field: str):
        return last[field] - first[field] if valid_deltas else None

    def per_minute(value):
        if value is None or elapsed is None:
            return None
        return round(value * 60.0 / elapsed, 3)

    made_delta = delta("made_total")
    retired_delta = delta("retired_total")
    net_created = (
        made_delta - retired_delta
        if made_delta is not None and retired_delta is not None
        else None
    )
    alive_delta = delta("alive_textures")
    alive_mb_delta = delta("alive_mb")
    waiting_mb_delta = delta("waiting_mb")
    made_by_delta = {
        kind: delta(f"made_by_{kind}") for kind in MADE_BY_KINDS
    }
    growth = {
        "alive_textures_delta": alive_delta,
        "alive_textures_per_min": per_minute(alive_delta),
        "alive_mb_delta": round(alive_mb_delta, 3) if alive_mb_delta is not None else None,
        "alive_mb_per_min": per_minute(alive_mb_delta),
        "entries_delta": delta("entries"),
        "slots_delta": delta("slots"),
        "waiting_uploads_delta": delta("waiting_uploads"),
        "waiting_mb_delta": round(waiting_mb_delta, 3) if waiting_mb_delta is not None else None,
        "made_total_delta": made_delta,
        "retired_total_delta": retired_delta,
        "net_created_delta": net_created,
        "net_created_per_min": per_minute(net_created),
        "alive_delta_minus_net_created": (
            alive_delta - net_created
            if alive_delta is not None and net_created is not None
            else None
        ),
        "made_by_delta": made_by_delta,
    }

    return {
        "schema": SCHEMA,
        "sample_count": sample_count,
        "elapsed_seconds": round(elapsed, 3) if elapsed is not None else None,
        "first": _public_sample(first),
        "last": _public_sample(last),
        "growth": growth,
        "warnings": sorted(set(warnings)),
    }


def _write_json(path: Path, data: dict) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data, indent=2, sort_keys=True) + "\n", encoding="utf-8")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Summarize LARP texture-event lifetime counters from a diagnostics log."
    )
    parser.add_argument("log", type=Path, help="LARP log from a diagnostics-enabled build")
    parser.add_argument("--csv", type=Path, help="write the parsed time series to this CSV")
    parser.add_argument("--json", type=Path, help="write the first/last growth summary to this JSON")
    args = parser.parse_args(argv)

    log_path = args.log
    outputs = [path.resolve() for path in (args.csv, args.json) if path is not None]
    if log_path.resolve() in outputs:
        print("error: output path must not overwrite the input log", file=sys.stderr)
        return 2
    if args.csv is not None and args.json is not None and args.csv.resolve() == args.json.resolve():
        print("error: CSV and JSON outputs must be different files", file=sys.stderr)
        return 2

    csv_handle = None
    writer = None
    try:
        if args.csv is not None:
            args.csv.parent.mkdir(parents=True, exist_ok=True)
            csv_handle = args.csv.open("w", encoding="utf-8", newline="")
            writer = csv.DictWriter(csv_handle, fieldnames=CSV_FIELDS)
            writer.writeheader()
    except OSError as exc:
        if csv_handle is not None:
            csv_handle.close()
        print(f"error: cannot create CSV output: {exc}", file=sys.stderr)
        return 2

    first = last = previous = None
    sample_count = 0
    warnings = []
    cumulative_reset = False
    timestamp_regression = False
    size_bucket_mismatch = False
    try:
        with _open_log(log_path) as source:
            for line in source:
                sample = parse_line(line)
                if sample is None:
                    continue
                if len(sample["alive_by_size"]) != len(SIZE_BUCKETS):
                    size_bucket_mismatch = True
                if first is None:
                    first = sample
                if previous is not None:
                    if (
                        sample["timestamp_utc"] is not None
                        and previous["timestamp_utc"] is not None
                        and sample["timestamp_utc"] < previous["timestamp_utc"]
                    ):
                        timestamp_regression = True
                    if any(sample[field] < previous[field] for field in CUMULATIVE_FIELDS):
                        cumulative_reset = True
                if writer is not None:
                    writer.writerow(_csv_row(sample))
                last = previous = sample
                sample_count += 1
    except OSError as exc:
        if csv_handle is not None:
            csv_handle.close()
        print(f"error: cannot read log or write CSV: {exc}", file=sys.stderr)
        return 2
    finally:
        if csv_handle is not None and not csv_handle.closed:
            csv_handle.close()

    if sample_count == 0 or first is None or last is None:
        print("error: no texture-event release summaries found in the log", file=sys.stderr)
        return 2
    if cumulative_reset:
        warnings.append("cumulative_counters_reset")
    if timestamp_regression:
        warnings.append("timestamps_not_monotonic")
    if size_bucket_mismatch:
        warnings.append("size_bucket_count_changed")

    summary = summarize(first, last, sample_count, warnings)
    if args.json is not None:
        try:
            _write_json(args.json, summary)
        except OSError as exc:
            print(f"error: cannot write JSON summary: {exc}", file=sys.stderr)
            return 2
    print(json.dumps(summary, indent=2, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
