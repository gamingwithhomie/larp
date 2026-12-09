#!/usr/bin/env python3
"""Summarize GPU memory counters from a Windows PDH/PerfMon CSV capture.

Example:
    python tools/measure/gpu_memory.py gpu-memory.csv --pid 1234

Capture with typeperf (one-second samples for two minutes):
    typeperf "\GPU Process Memory(*)\Dedicated Usage" "\GPU Process Memory(*)\Shared Usage" "\GPU Adapter Memory(*)\Dedicated Usage" "\GPU Adapter Memory(*)\Shared Usage" -si 1 -sc 120 -f CSV -o gpu-memory.csv

The report keeps process and adapter counters separate. In particular, it never
adds per-process Shared Usage values together to invent an adapter total.
"""
from __future__ import annotations

import argparse
import csv
import io
import json
import math
import re
import sys
from pathlib import Path
from typing import Any, TextIO

_COUNTER = re.compile(
    r"\\GPU (?P<kind>Process|Adapter) Memory\((?P<instance>[^)]+)\)\\"
    r"(?P<metric>Dedicated Usage|Shared Usage)$",
    re.IGNORECASE,
)
_PID = re.compile(r"(?:^|_)pid_(\d+)(?:_|$)", re.IGNORECASE)
_LUID = re.compile(
    r"(?:^|_)luid_(0x[0-9a-f]+)_?(0x[0-9a-f]+)?(?:_|$)",
    re.IGNORECASE,
)
_PHYS = re.compile(r"(?:^|_)phys_(\d+)(?:_|$)", re.IGNORECASE)

_NOTES = [
    "GPU Process Memory values are per-process views; do not sum Shared Usage across PIDs.",
    "Use GPU Adapter Memory values for adapter-level totals; do not add process values to adapter values.",
    "PDH counters are trend diagnostics. Use WPR/WPA to investigate residency and MigrateAllocation failures.",
    "On Windows 10 version 1709 and later, GPU Process Memory counters can report incorrect values; verify dedicated usage with Task Manager Performance, WPR, or WPA: https://learn.microsoft.com/en-us/troubleshoot/windows-client/performance/gpu-process-memory-counters-report-wrong-value",
]


def _parse_bytes(raw: str) -> int | None:
    value = raw.strip()
    if not value or value.casefold() in {"n/a", "na", "--", "not available"}:
        return None
    if "," in value and "." not in value:
        parts = value.split(",")
        if len(parts) == 2 and len(parts[1]) <= 2:
            value = ".".join(parts)
        else:
            value = "".join(parts)
    else:
        value = value.replace(",", "")
    try:
        number = float(value)
    except ValueError:
        return None
    if not math.isfinite(number) or number < 0:
        return None
    return int(math.floor(number + 0.5))


def _identity(kind: str, instance: str) -> dict[str, Any]:
    pid_match = _PID.search(instance) if kind == "Process" else None
    luid_match = _LUID.search(instance)
    phys_match = _PHYS.search(instance)
    luid = None
    if luid_match:
        luid = luid_match.group(1).lower()
        if luid_match.group(2):
            luid += "_" + luid_match.group(2).lower()
    return {
        "pid": int(pid_match.group(1)) if pid_match else None,
        "luid": luid,
        "physical_adapter": int(phys_match.group(1)) if phys_match else None,
    }


def _new_group(identity: dict[str, Any]) -> dict[str, Any]:
    return {
        "identity": identity,
        "metrics": {
            "dedicated": {"peak": None, "last": None, "samples": 0},
            "shared": {"peak": None, "last": None, "samples": 0},
        },
    }


def _summarize_group(group: dict[str, Any]) -> dict[str, Any]:
    result = dict(group["identity"])
    for metric in ("dedicated", "shared"):
        stats = group["metrics"][metric]
        result[f"{metric}_peak_bytes"] = stats["peak"]
        result[f"{metric}_last_bytes"] = stats["last"]
        result[f"{metric}_samples"] = stats["samples"]
    return result


def summarize_capture(source: str | TextIO, pid: int | None = None) -> dict[str, Any]:
    reader = csv.reader(io.StringIO(source) if isinstance(source, str) else source)
    try:
        headers = next(reader)
    except StopIteration as exc:
        raise ValueError("capture is empty") from exc

    groups: dict[tuple[str, str], dict[str, Any]] = {}
    columns: list[tuple[int, tuple[str, str], str]] = []
    for index, header in enumerate(headers):
        match = _COUNTER.search(header.strip())
        if not match:
            continue
        kind = match.group("kind").casefold()
        instance = match.group("instance")
        key = (kind, instance.casefold())
        if key not in groups:
            groups[key] = _new_group(_identity(match.group("kind"), instance))
        metric = "dedicated" if match.group("metric").casefold() == "dedicated usage" else "shared"
        columns.append((index, key, metric))

    if not columns:
        raise ValueError(
            "no supported GPU Process Memory or GPU Adapter Memory "
            "Dedicated Usage / Shared Usage counters found"
        )

    first_timestamp = None
    last_timestamp = None
    sample_count = 0
    for row in reader:
        if not row or not any(cell.strip() for cell in row):
            continue
        sample_count += 1
        timestamp = row[0].strip()
        if timestamp:
            if first_timestamp is None:
                first_timestamp = timestamp
            last_timestamp = timestamp
        for index, key, metric in columns:
            if index >= len(row):
                continue
            value = _parse_bytes(row[index])
            if value is None:
                continue
            stats = groups[key]["metrics"][metric]
            if stats["peak"] is None or value > stats["peak"]:
                stats["peak"] = value
            stats["last"] = value
            stats["samples"] += 1

    if sample_count == 0:
        raise ValueError("capture has no data rows")

    process_groups = [
        group for (kind, _), group in groups.items()
        if kind == "process" and group["identity"]["pid"] is not None
    ]
    adapter_groups = [
        group for (kind, _), group in groups.items() if kind == "adapter"
    ]

    if pid is not None:
        process_groups = [
            group for group in process_groups if group["identity"]["pid"] == pid
        ]
        if not process_groups:
            raise ValueError(f"no GPU Process Memory counters found for PID {pid}")
        adapters = {
            (group["identity"]["luid"], group["identity"]["physical_adapter"])
            for group in process_groups
        }
        adapter_groups = [
            group for group in adapter_groups
            if (group["identity"]["luid"], group["identity"]["physical_adapter"]) in adapters
        ]

    if not process_groups and not adapter_groups:
        raise ValueError("capture contains no usable GPU memory instances")

    sort_key = lambda group: (
        group["identity"]["pid"] if group["identity"]["pid"] is not None else -1,
        group["identity"]["luid"] or "",
        group["identity"]["physical_adapter"]
        if group["identity"]["physical_adapter"] is not None else -1,
    )
    return {
        "schema": "larp-gpu-memory-capture@1",
        "sample_count": sample_count,
        "first_timestamp": first_timestamp,
        "last_timestamp": last_timestamp,
        "processes": [_summarize_group(group) for group in sorted(process_groups, key=sort_key)],
        "adapters": [_summarize_group(group) for group in sorted(adapter_groups, key=sort_key)],
        "notes": list(_NOTES),
    }


def summarize_file(path: Path, pid: int | None = None) -> dict[str, Any]:
    with path.open("rb") as raw:
        prefix = raw.read(4)
    if prefix.startswith(bytes((255, 254))):
        encoding = "utf-16-le"
    elif prefix.startswith(bytes((254, 255))):
        encoding = "utf-16-be"
    elif chr(0) in prefix.decode("latin-1"):
        encoding = "utf-16-le" if len(prefix) > 1 and prefix[1] == 0 else "utf-16-be"
    else:
        encoding = "utf-8-sig"

    try:
        with path.open("r", encoding=encoding, newline="") as stream:
            return summarize_capture(stream, pid=pid)
    except UnicodeDecodeError:
        if encoding != "utf-8-sig":
            raise
        with path.open("r", encoding="cp1252", newline="") as stream:
            return summarize_capture(stream, pid=pid)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("capture", type=Path, help="typeperf / PerfMon CSV export")
    parser.add_argument("--pid", type=int, help="limit process rows to this PID")
    parser.add_argument("--output", type=Path, help="write JSON to this path instead of stdout")
    args = parser.parse_args(argv)

    try:
        report = summarize_file(args.capture, pid=args.pid)
    except (OSError, UnicodeError, ValueError) as exc:
        parser.error(str(exc))

    rendered = json.dumps(report, indent=2, sort_keys=True) + "\n"
    if args.output:
        args.output.write_text(rendered, encoding="utf-8")
    else:
        sys.stdout.write(rendered)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
