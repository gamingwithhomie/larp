#!/usr/bin/env python3
"""Measure pagefile-backed section commit modes used by XMem on Windows.

Compares a full SEC_COMMIT view with a SEC_RESERVE view where only the
configured active prefix is committed with VirtualAlloc. No page contents are
touched: this measures system commit charge, not resident working set or disk
I/O. Run on a quiet machine; the eager case temporarily reserves --size-gib
of system commit and is skipped when commit headroom is insufficient.
"""

from __future__ import annotations

import argparse
import ctypes
import os
import statistics
import sys
import time
from dataclasses import dataclass
from typing import Any

MIB = 1 << 20
GIB = 1 << 30
PAGE_READWRITE = 0x04
SEC_COMMIT = 0x08000000
SEC_RESERVE = 0x04000000
FILE_MAP_WRITE = 0x0002
MEM_COMMIT = 0x1000
INVALID_HANDLE_VALUE = ctypes.c_void_p(-1).value


class PerformanceInformation(ctypes.Structure):
    _fields_ = [
        ("cb", ctypes.c_uint32),
        ("CommitTotal", ctypes.c_size_t),
        ("CommitLimit", ctypes.c_size_t),
        ("CommitPeak", ctypes.c_size_t),
        ("PhysicalTotal", ctypes.c_size_t),
        ("PhysicalAvailable", ctypes.c_size_t),
        ("SystemCache", ctypes.c_size_t),
        ("KernelTotal", ctypes.c_size_t),
        ("KernelPaged", ctypes.c_size_t),
        ("KernelNonpaged", ctypes.c_size_t),
        ("PageSize", ctypes.c_size_t),
        ("HandleCount", ctypes.c_uint32),
        ("ProcessCount", ctypes.c_uint32),
        ("ThreadCount", ctypes.c_uint32),
    ]


@dataclass(frozen=True)
class Snapshot:
    commit_bytes: int
    commit_limit_bytes: int
    available_physical_bytes: int
    page_size: int


@dataclass(frozen=True)
class Result:
    mode: str
    status: str
    map_ms: float = 0.0
    active_commit_ms: float = 0.0
    total_ms: float = 0.0
    commit_after_map_mib: float = 0.0
    commit_after_active_mib: float = 0.0

    error: str = ""


def win_error() -> OSError:
    return ctypes.WinError(ctypes.get_last_error())


def bind_windows_api() -> tuple[Any, Any]:
    kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
    psapi = ctypes.WinDLL("psapi", use_last_error=True)

    kernel32.CreateFileMappingW.argtypes = [
        ctypes.c_void_p,
        ctypes.c_void_p,
        ctypes.c_uint32,
        ctypes.c_uint32,
        ctypes.c_uint32,
        ctypes.c_wchar_p,
    ]
    kernel32.CreateFileMappingW.restype = ctypes.c_void_p
    kernel32.MapViewOfFile.argtypes = [
        ctypes.c_void_p,
        ctypes.c_uint32,
        ctypes.c_uint32,
        ctypes.c_uint32,
        ctypes.c_size_t,
    ]
    kernel32.MapViewOfFile.restype = ctypes.c_void_p
    kernel32.VirtualAlloc.argtypes = [
        ctypes.c_void_p,
        ctypes.c_size_t,
        ctypes.c_uint32,
        ctypes.c_uint32,
    ]
    kernel32.VirtualAlloc.restype = ctypes.c_void_p
    kernel32.UnmapViewOfFile.argtypes = [ctypes.c_void_p]
    kernel32.UnmapViewOfFile.restype = ctypes.c_int
    kernel32.CloseHandle.argtypes = [ctypes.c_void_p]
    kernel32.CloseHandle.restype = ctypes.c_int

    psapi.GetPerformanceInfo.argtypes = [
        ctypes.POINTER(PerformanceInformation),
        ctypes.c_uint32,
    ]
    psapi.GetPerformanceInfo.restype = ctypes.c_int
    return kernel32, psapi


def snapshot(psapi: Any) -> Snapshot:
    info = PerformanceInformation()
    info.cb = ctypes.sizeof(info)
    if not psapi.GetPerformanceInfo(ctypes.byref(info), info.cb):
        raise win_error()
    return Snapshot(
        commit_bytes=info.CommitTotal * info.PageSize,
        commit_limit_bytes=info.CommitLimit * info.PageSize,
        available_physical_bytes=info.PhysicalAvailable * info.PageSize,
        page_size=info.PageSize,
    )


def run_case(
    mode: str,
    section_flag: int,
    size_bytes: int,
    active_bytes: int,
    kernel32: Any,
    psapi: Any,
) -> Result:
    before = snapshot(psapi)
    required = size_bytes + max(512 * MIB, size_bytes // 10)
    if section_flag == SEC_COMMIT and before.commit_limit_bytes - before.commit_bytes < required:
        return Result(mode, "skipped: insufficient commit headroom")

    handle = None
    view = None
    started = time.perf_counter()
    map_ms = 0.0
    active_commit_ms = 0.0
    after_map = before
    after_active = before
    try:
        started_map = time.perf_counter()
        handle = kernel32.CreateFileMappingW(
            INVALID_HANDLE_VALUE,
            None,
            PAGE_READWRITE | section_flag,
            (size_bytes >> 32) & 0xFFFFFFFF,
            size_bytes & 0xFFFFFFFF,
            None,
        )
        if not handle:
            raise win_error()
        view = kernel32.MapViewOfFile(handle, FILE_MAP_WRITE, 0, 0, size_bytes)
        if not view:
            raise win_error()
        map_ms = (time.perf_counter() - started_map) * 1000
        after_map = snapshot(psapi)

        if section_flag == SEC_RESERVE:
            started_commit = time.perf_counter()
            committed = kernel32.VirtualAlloc(view, active_bytes, MEM_COMMIT, PAGE_READWRITE)
            if not committed:
                raise win_error()
            active_commit_ms = (time.perf_counter() - started_commit) * 1000
        after_active = snapshot(psapi)
        return Result(
            mode=mode,
            status="ok",
            map_ms=map_ms,
            active_commit_ms=active_commit_ms,
            total_ms=(time.perf_counter() - started) * 1000,
            commit_after_map_mib=(after_map.commit_bytes - before.commit_bytes) / MIB,
            commit_after_active_mib=(after_active.commit_bytes - before.commit_bytes) / MIB,
        )
    except OSError as error:
        return Result(mode, "failed", error=str(error))
    finally:
        if view:
            kernel32.UnmapViewOfFile(view)
        if handle:
            kernel32.CloseHandle(handle)


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="A/B test SEC_COMMIT vs SEC_RESERVE system commit charge for XMem-sized sections."
    )
    parser.add_argument("--size-gib", type=float, default=6.1, help="section/view size (default: 6.1 GiB)")
    parser.add_argument("--active-mib", type=float, default=128.0, help="prefix committed in the reserve case (default: 128 MiB)")
    parser.add_argument("--repeat", type=int, default=3, help="runs per mode (default: 3)")
    return parser.parse_args()


def print_result(result: Result, size_mib: float, active_mib: float) -> None:
    if result.status != "ok":
        suffix = f" ({result.error})" if result.error else ""
        print(f"{result.mode:12} {result.status}{suffix}")
        return
    print(
        f"{result.mode:12} "
        f"map={result.map_ms:8.2f} ms  "
        f"active_commit={result.active_commit_ms:8.2f} ms  "
        f"commit_after_map={result.commit_after_map_mib:9.1f} MiB  "
        f"commit_after_active={result.commit_after_active_mib:9.1f} MiB  "
        f"total={result.total_ms:8.2f} ms"
    )


def main() -> int:
    if os.name != "nt":
        print("This benchmark requires Windows.", file=sys.stderr)
        return 2

    args = parse_args()
    if args.size_gib <= 0 or args.active_mib <= 0 or args.repeat < 1:
        print("--size-gib, --active-mib and --repeat must be positive.", file=sys.stderr)
        return 2

    size_bytes = int(args.size_gib * GIB)
    active_bytes = int(args.active_mib * MIB)
    if active_bytes > size_bytes:
        print("--active-mib cannot exceed the section size.", file=sys.stderr)
        return 2

    try:
        kernel32, psapi = bind_windows_api()
        initial = snapshot(psapi)
    except OSError as error:
        print(f"Windows memory APIs unavailable: {error}", file=sys.stderr)
        return 2

    size_mib = size_bytes / MIB
    active_mib = active_bytes / MIB
    print(f"Section size: {size_mib:.1f} MiB; active prefix: {active_mib:.1f} MiB")
    print(
        f"Initial system commit: {initial.commit_bytes / MIB:.1f} / "
        f"{initial.commit_limit_bytes / MIB:.1f} MiB; "
        f"available physical RAM: {initial.available_physical_bytes / MIB:.1f} MiB"
    )
    print("No pages are read or written; this is commit-charge telemetry, not a RAM/IO benchmark.")

    results: dict[str, list[Result]] = {"SEC_COMMIT": [], "SEC_RESERVE": []}
    modes = [
        ("SEC_COMMIT", SEC_COMMIT),
        ("SEC_RESERVE", SEC_RESERVE),
    ]
    for run in range(args.repeat):
        ordered = modes if run % 2 == 0 else list(reversed(modes))
        for mode, flag in ordered:
            result = run_case(mode, flag, size_bytes, active_bytes, kernel32, psapi)
            results[mode].append(result)
            print(f"run {run + 1}/{args.repeat}: ", end="")
            print_result(result, size_mib, active_mib)

    successful = {
        mode: [r for r in runs if r.status == "ok"]
        for mode, runs in results.items()
    }
    print("\nMedian results:")
    for mode, runs in successful.items():
        if not runs:
            print(f"{mode:12} no successful samples")
            continue
        print(
            f"{mode:12} "
            f"commit_after_map={statistics.median(r.commit_after_map_mib for r in runs):.1f} MiB; "
            f"commit_after_active={statistics.median(r.commit_after_active_mib for r in runs):.1f} MiB; "
            f"map={statistics.median(r.map_ms for r in runs):.2f} ms; "
            f"active_commit={statistics.median(r.active_commit_ms for r in runs):.2f} ms; "
            f"total={statistics.median(r.total_ms for r in runs):.2f} ms"
        )

    eager = successful["SEC_COMMIT"]
    lazy = successful["SEC_RESERVE"]
    if eager and lazy:
        saved = statistics.median(r.commit_after_active_mib for r in eager) - statistics.median(
            r.commit_after_active_mib for r in lazy
        )
        print(f"\nObserved system-commit reduction with the active prefix: {saved:.1f} MiB")
        print(
            "Interpretation: this is the commit avoided for the uncommitted tail. "
            "Actual savings depend on how much of each XMem section the title maps."
        )
    return 0 if all(successful.values()) else 1


if __name__ == "__main__":
    raise SystemExit(main())