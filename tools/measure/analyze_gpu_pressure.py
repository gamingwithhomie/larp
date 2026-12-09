#!/usr/bin/env python3
"""Extract a timestamped GPU-pressure timeline from a LARP play.log.

This is a read-only, standard-library diagnostic tool. It correlates host frame
samples with local/shared GPU-memory budgets, process memory, stream refusals,
and in-play pipeline waits. Correlation is not proof of causation.
"""
from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

_ANSI = re.compile(r"\x1b\[[0-9;]*m")
_HOST = re.compile(
    r"(?P<fps>[\d.]+)\s+fps,\s*(?P<frame_ms>[\d.]+)\s+ms/frame\s+"
    r"\((?P<prepare_ms>[\d.]+)\s+ms preparing:.*?;\s*"
    r"(?P<gpu_ms>[\d.]+)\s+ms on the GPU;.*?\),\s*"
    r"(?P<draws>[\d,]+)\s+draws/frame;\s*dropped per frame:\s*"
    r"(?P<dropped>[\d,]+)\s+without a host pipeline.*?"
    r"the card about\s+(?P<busy>[\d.]+)% busy",
    re.IGNORECASE,
)
_CARD = re.compile(
    r"card memory, the system's count: the card's own in use\s+"
    r"(?P<local>\d+)\s+MB of a budget of\s+(?P<local_budget>\d+)\s+MB, "
    r"the PC's shared with the card in use\s+(?P<shared>\d+)\s+MB of\s+"
    r"(?P<shared_budget>\d+)\s+MB",
    re.IGNORECASE,
)
_PROCESS = re.compile(
    r"memory: process\s+(?P<private>\d+)\s+MB private and resident; "
    r"host copies of title memory\s+(?P<copies>\d+)\s+alive\s+"
    r"(?P<copy_mb>[\d.]+)\s+MB;.*?submissions started and not finished\s+"
    r"(?P<submissions>\d+); objects waiting for one to finish\s+(?P<waiting>\d+)",
    re.IGNORECASE,
)
_STREAM = re.compile(
    r"streamed memory:\s*(?P<refusals>[\d,]+) refusals of\s+"
    r"(?P<refused_mb>[\d.]+) MB in all for the title's budget and\s+"
    r"(?P<arena_refusals>[\d,]+) of\s+(?P<arena_mb>[\d.]+) MB for room in the arena.*?"
    r"in use\s+(?P<in_use>[\d.]+) MB of a\s+(?P<budget>[\d.]+) MB budget",
    re.IGNORECASE,
)
_PIPELINE = re.compile(r"pipeline: a draw or dispatch waited for its pipeline in play\s+ms=(?P<ms>\d+)", re.IGNORECASE)
_FG = re.compile(
    r"frame generation shown:\s*(?P<fps>[\d.]+) pictures/s "
    r"\((?P<generated>[\d,]+) generated,\s*(?P<title>[\d,]+) the title's,\s*"
    r"(?P<late>[\d,]+) late and left out\); between shown pictures median\s+"
    r"(?P<median>[\d.]+) ms,\s*95th percentile\s+(?P<p95>[\d.]+),\s*"
    r"99th percentile\s+(?P<p99>[\d.]+),\s*longest\s+(?P<longest>[\d.]+)",
    re.IGNORECASE,
)
_PREFIX = re.compile(r"^(?P<timestamp>\d{4}-\d\d-\d\dT[^\s]+)\s+")


def _number(value: str) -> int:
    return int(value.replace(",", ""))


def _read_text(path: Path) -> str:
    data = path.read_bytes()
    if data.startswith((b"\xff\xfe", b"\xfe\xff")):
        return data.decode("utf-16", errors="replace")
    if data.startswith(b"\xef\xbb\xbf"):
        return data.decode("utf-8-sig", errors="replace")
    try:
        return data.decode("utf-8")
    except UnicodeDecodeError:
        return data.decode("cp1252", errors="replace")


def parse_log(text: str) -> dict:
    host, card, process, streams, pipeline, frame_generation = [], [], [], [], [], []
    for original in text.splitlines():
        line = _ANSI.sub("", original)
        prefix = _PREFIX.match(line)
        timestamp = prefix.group("timestamp") if prefix else None
        match = _HOST.search(line)
        if match:
            values = match.groupdict()
            host.append({
                "timestamp": timestamp,
                "fps": float(values["fps"]),
                "frame_ms": float(values["frame_ms"]),
                "prepare_ms": float(values["prepare_ms"]),
                "gpu_ms": float(values["gpu_ms"]),
                "draws": _number(values["draws"]),
                "dropped_without_pipeline": _number(values["dropped"]),
                "gpu_busy_percent": float(values["busy"]),
            })
        match = _CARD.search(line)
        if match:
            values = {key: int(value) for key, value in match.groupdict().items()}
            card.append({
                "timestamp": timestamp,
                **values,
                "local_over_budget_mb": values["local"] - values["local_budget"],
                "shared_over_budget_mb": values["shared"] - values["shared_budget"],
            })
        match = _PROCESS.search(line)
        if match:
            values = match.groupdict()
            process.append({
                "timestamp": timestamp,
                "private_resident_mb": int(values["private"]),
                "host_copy_objects": int(values["copies"]),
                "host_copy_mb": float(values["copy_mb"]),
                "unfinished_submissions": int(values["submissions"]),
                "objects_waiting_for_submission": int(values["waiting"]),
            })
        match = _STREAM.search(line)
        if match:
            values = match.groupdict()
            streams.append({
                "timestamp": timestamp,
                "refusals": _number(values["refusals"]),
                "refused_mb": float(values["refused_mb"]),
                "arena_refusals": _number(values["arena_refusals"]),
                "arena_refused_mb": float(values["arena_mb"]),
                "pool_in_use_mb": float(values["in_use"]),
                "pool_budget_mb": float(values["budget"]),
            })
        match = _PIPELINE.search(line)
        if match:
            pipeline.append({"timestamp": timestamp, "wait_ms": int(match.group("ms"))})
        match = _FG.search(line)
        if match:
            values = match.groupdict()
            frame_generation.append({
                "timestamp": timestamp,
                "shown_fps": float(values["fps"]),
                "generated": _number(values["generated"]),
                "title_presents": _number(values["title"]),
                "late": _number(values["late"]),
                "interval_median_ms": float(values["median"]),
                "interval_p95_ms": float(values["p95"]),
                "interval_p99_ms": float(values["p99"]),
                "interval_longest_ms": float(values["longest"]),
            })
    if not any((host, card, process, streams, pipeline, frame_generation)):
        raise ValueError("no recognized LARP GPU-pressure samples found")
    fps = [row["fps"] for row in host]
    busy = [row["gpu_busy_percent"] for row in host]
    over = [row["local_over_budget_mb"] for row in card if row["local_over_budget_mb"] > 0]
    return {
        "schema": "larp-gpu-pressure-log@1",
        "interpretation": "These are correlated log samples, not proof that memory pressure caused a frame-time change.",
        "counts": {
            "host_samples": len(host),
            "card_memory_samples": len(card),
            "process_memory_samples": len(process),
            "stream_refusal_samples": len(streams),
            "pipeline_wait_events": len(pipeline),
            "frame_generation_samples": len(frame_generation),
        },
        "summary": {
            "host_fps_min": min(fps) if fps else None,
            "host_fps_max": max(fps) if fps else None,
            "gpu_busy_max_percent": max(busy) if busy else None,
            "local_vram_over_budget_samples": len(over),
            "local_vram_max_over_budget_mb": max(over) if over else 0,
            "process_private_resident_max_mb": max((row["private_resident_mb"] for row in process), default=None),
            "pipeline_wait_max_ms": max((row["wait_ms"] for row in pipeline), default=None),
            "stream_refusals_last": streams[-1]["refusals"] if streams else None,
            "stream_refused_mb_last": streams[-1]["refused_mb"] if streams else None,
        },
        "host_samples": host,
        "card_memory_samples": card,
        "process_memory_samples": process,
        "stream_refusal_samples": streams,
        "pipeline_wait_events": pipeline,
        "frame_generation_samples": frame_generation,
    }


def render_text(report: dict) -> str:
    summary = report["summary"]
    lines = [
        "LARP GPU-pressure timeline (correlation only)",
        f"Samples: host={report['counts']['host_samples']}, GPU memory={report['counts']['card_memory_samples']}, "
        f"process memory={report['counts']['process_memory_samples']}, pipeline waits={report['counts']['pipeline_wait_events']}",
    ]
    if summary["host_fps_min"] is not None:
        lines.append(f"Host FPS: min {summary['host_fps_min']:.1f}, max {summary['host_fps_max']:.1f}; GPU busy max {summary['gpu_busy_max_percent']:.1f}%")
    if report["card_memory_samples"]:
        worst = max(report["card_memory_samples"], key=lambda row: row["local_over_budget_mb"])
        lines.append(
            f"Local GPU memory: worst {worst['local']} / {worst['local_budget']} MB "
            f"({worst['local_over_budget_mb']:+} MB over budget) at {worst['timestamp']}"
        )
    if summary["process_private_resident_max_mb"] is not None:
        lines.append(f"Process private/resident peak: {summary['process_private_resident_max_mb']} MB")
    if summary["pipeline_wait_max_ms"] is not None:
        lines.append(f"Longest in-play pipeline wait: {summary['pipeline_wait_max_ms']} ms")
    if summary["stream_refusals_last"] is not None:
        lines.append(f"Latest stream refusals: {summary['stream_refusals_last']:,} / {summary['stream_refused_mb_last']:.1f} MB")
    lines.extend(["", "Do not infer causation from this timeline alone; compare the same route/settings with controlled A/B captures."])
    return "\n".join(lines)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log", type=Path, help="LARP play.log")
    parser.add_argument("--format", choices=("text", "json"), default="text")
    args = parser.parse_args(argv)
    try:
        report = parse_log(_read_text(args.log))
    except (OSError, ValueError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2
    if args.format == "json":
        print(json.dumps(report, indent=2, sort_keys=True))
    else:
        print(render_text(report))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
