#!/usr/bin/env python3
"""Stream a WPA Hard Faults CSV and attribute faults to their backing files.

Export the Hard Faults table from Windows Performance Analyzer (WPA) as CSV,
then run this tool against that export. It distinguishes pagefile-backed
faults from file-backed driver-cache faults (for example NVIDIA DXCache
``.nvph`` files). A hard fault is not automatically a pagefile read.

Only the Python standard library is used. Rows are aggregated as they are
read; memory scales with distinct backing paths and process names, not with the
number of CSV rows. The full CSV is never retained.
"""

from __future__ import annotations

import argparse
import csv
import json
import re
import sys
from dataclasses import dataclass
from decimal import Decimal, InvalidOperation
from pathlib import Path, PureWindowsPath


ALIASES = {
    "process": ("process", "processname", "faultingprocess"),
    "file": ("filename", "file", "backingfile", "mappedfile"),
    "size": (
        "iosize", "iosizebytes", "iosizekb", "iosizekib",
        "iosizemb", "iosizemib", "iosizegb", "iosizegib",
        "size", "bytesread",
    ),
    "time": (
        "iotime", "iotimems", "iotimes", "iotimeus",
        "ioduration", "durationms",
    ),
    "count": ("count", "faultcount", "numberoffaults", "numfaults"),
}

_SIZE_FACTORS = {
    "": 1,
    "b": 1,
    "byte": 1,
    "bytes": 1,
    "kb": 1024,
    "kib": 1024,
    "mb": 1024**2,
    "mib": 1024**2,
    "gb": 1024**3,
    "gib": 1024**3,
}
_TIME_FACTORS_MS = {
    "": 1,
    "ms": 1,
    "msec": 1,
    "millisecond": 1,
    "milliseconds": 1,
    "us": 0.001,
    "µs": 0.001,
    "μs": 0.001,
    "s": 1000,
    "sec": 1000,
    "second": 1000,
    "seconds": 1000,
}
_QUANTITY = re.compile(
    r"^\s*([-+]?(?:\d+(?:[.,]\d*)?|[.,]\d+)(?:[eE][+-]?\d+)?)\s*"
    r"([A-Za-zµμ]+)?\s*$"
)


@dataclass
class Totals:
    faults: int = 0
    io_bytes: int = 0
    sized_rows: int = 0
    io_time_ms: float = 0.0
    timed_rows: int = 0

    def add(self, size: int | None, duration_ms: float | None, fault_count: int = 1) -> None:
        self.faults += fault_count
        if size is not None:
            self.io_bytes += size
            self.sized_rows += 1
        if duration_ms is not None:
            self.io_time_ms += duration_ms
            self.timed_rows += 1

    def as_dict(self, name: str | None = None) -> dict:
        result = {
            "faults": self.faults,
            "io_bytes": self.io_bytes,
            "sized_rows": self.sized_rows,
            "io_time_ms": round(self.io_time_ms, 3),
            "timed_rows": self.timed_rows,
        }
        if name is not None:
            result["name"] = name
        return result


def _header_key(value: str) -> str:
    return re.sub(r"[^a-z0-9]+", "", value.casefold())


def _column(fieldnames: list[str], aliases: tuple[str, ...], *, required: bool) -> str | None:
    by_key: dict[str, str] = {}
    for name in fieldnames:
        key = _header_key(name)
        if key in by_key:
            raise ValueError(f"duplicate CSV column after normalization: {name!r}")
        by_key[key] = name
    for alias in aliases:
        if alias in by_key:
            return by_key[alias]
    if required:
        raise ValueError(f"missing required WPA column; expected one of {aliases!r}")
    return None


def _decimal(value: str) -> tuple[Decimal, str] | None:
    match = _QUANTITY.match(value or "")
    if not match:
        return None
    number, unit = match.groups()
    if "," in number and "." not in number:
        number = number.replace(",", ".")
    elif "," in number and "." in number:
        number = number.replace(",", "")
    try:
        return Decimal(number), (unit or "").casefold()
    except InvalidOperation:
        return None


def _header_unit(header: str, *, time: bool) -> str:
    key = _header_key(header)
    if time:
        if key.endswith("us"):
            return "us"
        if key.endswith("s") and not key.endswith("ms"):
            return "s"
        return "ms"
    for unit in ("gib", "gb", "mib", "mb", "kib", "kb", "bytes", "byte", "b"):
        if key.endswith(unit):
            return unit
    return ""


def _quantity(value: str | None, header: str | None, *, time: bool) -> int | float | None:
    if value is None or not value.strip() or header is None:
        return None
    parsed = _decimal(value)
    if parsed is None:
        return None
    number, unit = parsed
    if not unit:
        unit = _header_unit(header, time=time)
    factors = _TIME_FACTORS_MS if time else _SIZE_FACTORS
    factor = factors.get(unit)
    if factor is None:
        return None
    result = number * Decimal(str(factor))
    return float(result) if time else int(result)


def _fault_count(value: str | None) -> int:
    """Return the number of faults represented by a WPA row.

    WPA exports grouped rows with a Count column. Ungrouped exports omit it
    and are treated as one fault per row. Counts are integers; accept common
    thousands grouping but reject decimal or empty values rather than silently
    turning an aggregate row into a single fault.
    """
    raw = (value or "").strip()
    if re.fullmatch(r"\d+", raw):
        count = int(raw)
    elif re.fullmatch(r"\d{1,3}(?:[,.]\d{3})+", raw):
        count = int(raw.replace(",", "").replace(".", ""))
    else:
        raise ValueError(f"invalid WPA Count value: {value!r}")
    if count < 1:
        raise ValueError(f"WPA Count must be positive: {value!r}")
    return count


def classify_backing_file(path: str) -> str:
    value = (path or "").strip().casefold().replace("/", "\\")
    if not value:
        return "unknown"
    if re.search(r"(?:^|\\)pagefile\.sys(?:$|[?#])", value):
        return "pagefile"
    if "\\dxcache\\" in value or value.endswith(".nvph"):
        return "driver_cache"
    return "other_file"


def _basename(path: str) -> str:
    return PureWindowsPath(path).name if path else "<unknown>"


def _csv_encoding(path: Path) -> str:
    """Detect UTF-16 BOMs used by some Windows CSV exporters."""
    with path.open("rb") as handle:
        prefix = handle.read(4)
    if prefix.startswith((b"\xff\xfe", b"\xfe\xff")):
        return "utf-16"
    return "utf-8-sig"


def analyze_csv(
    path: Path,
    *,
    process_filter: str | None = None,
    top: int = 10,
    show_paths: bool = False,
) -> dict:
    """Return streaming aggregates for a WPA Hard Faults CSV."""
    if top < 1:
        raise ValueError("top must be at least 1")
    with path.open("r", encoding=_csv_encoding(path), errors="replace", newline="") as handle:
        sample = handle.read(4096)
        handle.seek(0)
        try:
            dialect = csv.Sniffer().sniff(sample, delimiters=",;\t")
        except csv.Error:
            dialect = csv.excel
        reader = csv.DictReader(handle, dialect=dialect)
        if not reader.fieldnames:
            raise ValueError("CSV has no header row")
        process_col = _column(reader.fieldnames, ALIASES["process"], required=True)
        file_col = _column(reader.fieldnames, ALIASES["file"], required=True)
        size_col = _column(reader.fieldnames, ALIASES["size"], required=False)
        time_col = _column(reader.fieldnames, ALIASES["time"], required=False)
        count_col = _column(reader.fieldnames, ALIASES["count"], required=False)

        total = Totals()
        by_backing = {name: Totals() for name in ("pagefile", "driver_cache", "other_file", "unknown")}
        by_file: dict[str, tuple[str, str, Totals]] = {}
        by_process: dict[str, tuple[str, Totals]] = {}
        filter_key = process_filter.casefold() if process_filter else None

        for row in reader:
            process = (row.get(process_col) or "").strip() or "<unknown>"
            if filter_key and filter_key not in process.casefold():
                continue
            backing_path = (row.get(file_col) or "").strip()
            category = classify_backing_file(backing_path)
            size = _quantity(row.get(size_col) if size_col else None, size_col, time=False)
            duration = _quantity(row.get(time_col) if time_col else None, time_col, time=True)
            fault_count = _fault_count(row.get(count_col)) if count_col else 1
            total.add(size, duration, fault_count)
            by_backing[category].add(size, duration, fault_count)

            file_key = backing_path.casefold() or "<unknown>"
            if file_key not in by_file:
                by_file[file_key] = (backing_path, category, Totals())
            by_file[file_key][2].add(size, duration, fault_count)

            process_key = process.casefold()
            if process_key not in by_process:
                by_process[process_key] = (process, Totals())
            by_process[process_key][1].add(size, duration, fault_count)

    def file_item(item: tuple[str, str, Totals]) -> dict:
        raw_path, category, counts = item
        label = raw_path if show_paths else _basename(raw_path)
        result = counts.as_dict(label)
        result["backing"] = category
        if show_paths:
            result["path"] = raw_path
        return result

    files = sorted(by_file.values(), key=lambda item: (-item[2].faults, -item[2].io_bytes, item[0].casefold()))
    processes = sorted(by_process.values(), key=lambda item: (-item[1].faults, -item[1].io_bytes, item[0].casefold()))
    return {
        "input": path.name,
        "process_filter": process_filter,
        "total": total.as_dict(),
        "by_backing": {name: counts.as_dict() for name, counts in by_backing.items()},
        "top_files": [file_item(item) for item in files[:top]],
        "top_processes": [counts.as_dict(name) for name, counts in processes[:top]],
        "interpretation": (
            "Hard faults can read mapped files as well as pagefile.sys. "
            "Only rows whose backing path names pagefile.sys are counted as pagefile faults; "
            "pagefile occupancy alone is not active pagefile I/O."
        ),
    }


def _format_bytes(value: int) -> str:
    amount = float(value)
    for unit in ("B", "KiB", "MiB", "GiB", "TiB"):
        if amount < 1024 or unit == "TiB":
            return f"{amount:.1f} {unit}"
        amount /= 1024
    return f"{amount:.1f} TiB"


def render_text(report: dict) -> str:
    total = report["total"]
    lines = [
        f"Hard faults: {total['faults']:,}",
        f"Known I/O size: {_format_bytes(total['io_bytes'])} ({total['sized_rows']:,} rows)",
        f"Known I/O time: {total['io_time_ms']:.3f} ms ({total['timed_rows']:,} rows)",
        "Backing-file classes:",
    ]
    for name, counts in report["by_backing"].items():
        lines.append(f"  {name}: {counts['faults']:,} faults, {_format_bytes(counts['io_bytes'])}")
    lines.append("Top processes:")
    for item in report["top_processes"]:
        lines.append(f"  {item['faults']:,}  {_format_bytes(item['io_bytes'])}  {item['name']}")
    lines.append("Top backing files:")
    for item in report["top_files"]:
        lines.append(
            f"  {item['faults']:,}  {_format_bytes(item['io_bytes'])}  "
            f"{item['backing']}  {item['name']}"
        )
    lines.append(report["interpretation"])
    return "\n".join(lines)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("csv", type=Path, help="WPA Hard Faults table exported as CSV")
    parser.add_argument("--process", help="only include rows whose process field contains this text")
    parser.add_argument("--top", type=int, default=10, help="number of backing files/processes to show (default: 10)")
    parser.add_argument("--show-paths", action="store_true", help="include full backing paths in the output")
    parser.add_argument("--json", action="store_true", help="write JSON instead of the text summary")
    args = parser.parse_args(argv)
    try:
        report = analyze_csv(args.csv, process_filter=args.process, top=args.top, show_paths=args.show_paths)
    except (OSError, ValueError) as exc:
        print(f"analyze_hardfaults: {exc}", file=sys.stderr)
        return 2
    if args.json:
        print(json.dumps(report, indent=2))
    else:
        print(render_text(report))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())