#!/usr/bin/env python3
"""Summarize the D3D12 command-allocator pool counters emitted by larp-gpu."""

from __future__ import annotations

import argparse
import json
import re
import statistics
import sys
from collections import deque
from dataclasses import dataclass
from io import TextIOWrapper
from pathlib import Path
from typing import Iterable, TextIO

_NUMBER = r"[0-9]+(?:\.[0-9]+)?"
_LINE = re.compile(
    rf"command allocators a frame:\s*(?P<recorded>{_NUMBER}) recorded into,\s*"
    rf"(?P<lists>{_NUMBER}) lists opened on them \((?P<per_allocator>{_NUMBER}) an allocator\),\s*"
    rf"(?P<resets>{_NUMBER}) reset;\s*(?P<alive>[0-9]+) alive,\s*"
    rf"(?P<free>[0-9]+) of them reset and free;\s*"
    rf"host lists not sent as they held nothing\s*(?P<empty>{_NUMBER})"
    rf"(?:;\s*host lists skipped as untouched \(no work or barriers\)\s*(?P<untouched>{_NUMBER}))?",
    re.IGNORECASE,
)

NOTE = (
    "Counts are command-allocator objects, not bytes. They do not measure process RAM, "
    "driver allocation size, pagefile use, or hard faults."
)


@dataclass(frozen=True, slots=True)
class Sample:
    recorded: float
    lists: float
    per_allocator: float
    resets: float
    alive: int
    free: int
    empty: float
    untouched: float | None


def parse_line(line: str) -> Sample | None:
    """Parse one allocator diagnostic line; return None for every other line."""
    match = _LINE.search(line)
    if match is None:
        return None
    values = match.groupdict()
    return Sample(
        recorded=float(values["recorded"]),
        lists=float(values["lists"]),
        per_allocator=float(values["per_allocator"]),
        resets=float(values["resets"]),
        alive=int(values["alive"]),
        free=int(values["free"]),
        empty=float(values["empty"]),
        untouched=float(values["untouched"]) if values["untouched"] is not None else None,
    )


def parse_lines(lines: Iterable[str]):
    """Yield only complete allocator samples from a log stream."""
    for line in lines:
        sample = parse_line(line)
        if sample is not None:
            yield sample


def parse_text(text: str) -> list[Sample]:
    """Convenience wrapper used by tests and small in-memory inputs."""
    return list(parse_lines(text.splitlines()))


class _Series:
    """O(1) full-capture aggregates plus a bounded tail for median statistics."""

    def __init__(self, tail: int) -> None:
        self.count = 0
        self.minimum: float | int | None = None
        self.maximum: float | int | None = None
        self.total = 0.0
        self.last: float | int | None = None
        self.tail: deque[float | int] = deque(maxlen=tail)

    def add(self, value: float | int) -> None:
        self.count += 1
        self.minimum = value if self.minimum is None else min(self.minimum, value)
        self.maximum = value if self.maximum is None else max(self.maximum, value)
        self.total += value
        self.last = value
        self.tail.append(value)

    def full(self) -> dict:
        if not self.count:
            return {"min": None, "mean": None, "max": None, "last": None}
        return {
            "min": self.minimum,
            "mean": round(self.total / self.count, 2),
            "max": self.maximum,
            "last": self.last,
        }

    def tail_median(self) -> float | int | None:
        return statistics.median(self.tail) if self.tail else None


class SummaryAccumulator:
    """Accumulate a log without retaining its lines or all parsed samples."""

    def __init__(self, tail: int = 30) -> None:
        if tail < 1:
            raise ValueError("tail must be at least 1")
        self.tail_size = tail
        self.series = {
            name: _Series(tail)
            for name in ("alive", "free", "recorded", "lists", "per_allocator", "resets", "empty", "untouched")
        }

    def add(self, sample: Sample) -> None:
        for name in ("alive", "free", "recorded", "lists", "per_allocator", "resets", "empty"):
            self.series[name].add(getattr(sample, name))
        if sample.untouched is not None:
            self.series["untouched"].add(sample.untouched)

    def build(self) -> dict:
        alive = self.series["alive"].last
        free = self.series["free"].last
        fraction = (free / alive) if alive else None
        return {
            "samples": self.series["alive"].count,
            "allocators": {
                "alive": self.series["alive"].full(),
                "free": self.series["free"].full(),
                "free_fraction_last": round(fraction, 4) if fraction is not None else None,
            },
            "tail": {
                "samples": len(self.series["free"].tail),
                "alive_median": self.series["alive"].tail_median(),
                "free_median": self.series["free"].tail_median(),
                "free_max": max(self.series["free"].tail) if self.series["free"].tail else None,
            },
            "per_frame": {
                name: self.series[name].full()
                for name in ("recorded", "lists", "per_allocator", "resets", "empty", "untouched")
            },
            "note": NOTE,
        }


def summarize(samples: Iterable[Sample], tail: int = 30) -> dict:
    accumulator = SummaryAccumulator(tail)
    for sample in samples:
        accumulator.add(sample)
    return accumulator.build()


def _human(summary: dict) -> str:
    alive = summary["allocators"]["alive"]
    free = summary["allocators"]["free"]
    fraction = summary["allocators"]["free_fraction_last"]
    percent = "n/a" if fraction is None else f"{fraction * 100:.1f}%"
    tail = summary["tail"]
    return "\n".join((
        f"samples: {summary['samples']}",
        f"alive allocators: min {alive['min']}, mean {alive['mean']}, max {alive['max']}, last {alive['last']}",
        f"idle free pool: min {free['min']}, mean {free['mean']}, max {free['max']}, last {free['last']} ({percent} of alive)",
        f"tail (last {tail['samples']}): median {tail['alive_median']} alive / {tail['free_median']} free; max {tail['free_max']} free",
        f"note: {summary['note']}",
    ))


def _open_log(path: Path) -> TextIOWrapper:
    """Open UTF-8 or BOM-marked UTF-16 logs while keeping reads streaming."""
    raw = path.open("rb")
    try:
        prefix = raw.read(4)
        raw.seek(0)
        if prefix.startswith((bytes((0xFF, 0xFE)), bytes((0xFE, 0xFF)))):
            encoding = "utf-16"
        elif prefix.startswith(bytes((0xEF, 0xBB, 0xBF))):
            encoding = "utf-8-sig"
        else:
            encoding = "utf-8"
    except OSError:
        raw.close()
        raise
    return TextIOWrapper(raw, encoding=encoding, errors="replace")

def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Summarize command-allocator alive/free counters from a larp play.log."
    )
    parser.add_argument("log", help="play.log path, or - to read stdin")
    parser.add_argument(
        "--tail", type=int, default=30,
        help="number of final samples used for tail medians (default: 30)",
    )
    parser.add_argument("--json", action="store_true", help="write a machine-readable JSON summary")
    args = parser.parse_args(argv)
    if args.tail < 1:
        parser.error("--tail must be at least 1")

    try:
        if args.log == "-":
            lines: TextIO = sys.stdin
            summary = summarize(parse_lines(lines), tail=args.tail)
        else:
            with _open_log(Path(args.log)) as handle:
                summary = summarize(parse_lines(handle), tail=args.tail)
    except OSError as exc:
        print(f"analyze_command_allocators.py: cannot read {args.log}: {exc}", file=sys.stderr)
        return 2

    if summary["samples"] == 0:
        print(
            f"analyze_command_allocators.py: no command-allocator samples found in {args.log}",
            file=sys.stderr,
        )
        return 2
    if args.json:
        print(json.dumps(summary, indent=2, allow_nan=False))
    else:
        print(_human(summary))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
