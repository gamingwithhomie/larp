from __future__ import annotations

import csv
import json
import tempfile
import unittest
from pathlib import Path

from tools.measure.analyze_linux_paging import analyze_rows, load_capture, main

MIB = 1024 * 1024
FIELDS = [
    "timestamp_utc",
    "elapsed_sec",
    "pid",
    "process_rss_bytes",
    "process_rss_anon_bytes",
    "process_rss_file_bytes",
    "process_swap_bytes",
    "system_mem_available_bytes",
    "system_commit_headroom_bytes",
    "system_swap_used_bytes",
    "pswpin_bytes_per_sec",
    "pswpout_bytes_per_sec",
    "pgmajfault_per_sec",
    "psi_some_avg10_percent",
    "psi_full_avg10_percent",
]


def sample(
    elapsed: float,
    *,
    process_swap: float = 0,
    system_swap: float = 0,
    available: float = 4 * 1024 * MIB,
    swap_in: float | None = 0,
    swap_out: float | None = 0,
    psi_some: float | None = 0,
    psi_full: float | None = 0,
    major_faults: float | None = 0,
) -> dict[str, str]:
    return {
        "timestamp_utc": f"2026-12-08T20:00:{int(elapsed):02d}Z",
        "elapsed_sec": str(elapsed),
        "pid": "4242",
        "process_rss_bytes": str(900 * MIB),
        "process_rss_anon_bytes": str(700 * MIB),
        "process_rss_file_bytes": str(200 * MIB),
        "process_swap_bytes": str(process_swap),
        "system_mem_available_bytes": str(available),
        "system_commit_headroom_bytes": str(2 * 1024 * MIB),
        "system_swap_used_bytes": str(system_swap),
        "pswpin_bytes_per_sec": "" if swap_in is None else str(swap_in),
        "pswpout_bytes_per_sec": "" if swap_out is None else str(swap_out),
        "pgmajfault_per_sec": "" if major_faults is None else str(major_faults),
        "psi_some_avg10_percent": "" if psi_some is None else str(psi_some),
        "psi_full_avg10_percent": "" if psi_full is None else str(psi_full),
    }


def write_capture(path: Path, rows: list[dict[str, str]]) -> None:
    with path.open("w", encoding="utf-8", newline="") as stream:
        writer = csv.DictWriter(stream, fieldnames=FIELDS)
        writer.writeheader()
        writer.writerows(rows)


def parse_rows(rows: list[dict[str, str]]) -> list[dict[str, object]]:
    with tempfile.TemporaryDirectory() as temp:
        path = Path(temp) / "capture.csv"
        write_capture(path, rows)
        parsed, _, _, _ = load_capture(path)
        return parsed


class LinuxPagingAnalysisTests(unittest.TestCase):
    def test_swap_occupancy_without_io_is_not_reported_as_active_paging(self) -> None:
        rows = [
            sample(0, process_swap=128 * MIB, system_swap=512 * MIB),
            sample(1, process_swap=128 * MIB, system_swap=512 * MIB),
            sample(2, process_swap=128 * MIB, system_swap=512 * MIB),
        ]
        report = analyze_rows(parse_rows(rows), 4242)
        self.assertEqual(report["assessment"], "swap_occupied_without_traffic")
        self.assertTrue(report["signals"]["swap_occupied"])
        self.assertFalse(report["signals"]["swap_traffic_observed"])
        self.assertEqual(report["metrics"]["observed_swap_in_mib"], 0)
        self.assertEqual(report["metrics"]["observed_swap_out_mib"], 0)
        self.assertEqual(report["coverage"]["swap_in_percent"], 100.0)

    def test_swap_traffic_and_psi_are_reported_as_separate_signals(self) -> None:
        rows = [
            sample(0, process_swap=128 * MIB, system_swap=512 * MIB, swap_in=None, swap_out=None),
            sample(1, process_swap=160 * MIB, system_swap=544 * MIB, swap_in=2 * MIB, swap_out=3 * MIB, psi_some=8.5, psi_full=1.5, major_faults=4),
            sample(3, process_swap=192 * MIB, system_swap=576 * MIB, swap_in=1 * MIB, swap_out=2 * MIB, psi_some=12.0, psi_full=2.0, major_faults=6),
        ]
        report = analyze_rows(parse_rows(rows), 4242)
        self.assertEqual(report["assessment"], "swap_traffic_with_memory_stalls")
        self.assertTrue(report["signals"]["swap_traffic_observed"])
        self.assertTrue(report["signals"]["memory_psi_observed"])
        self.assertTrue(report["signals"]["major_faults_observed"])
        self.assertEqual(report["metrics"]["observed_swap_in_mib"], 4)
        self.assertEqual(report["metrics"]["observed_swap_out_mib"], 7)
        self.assertEqual(report["metrics"]["peak_psi_full_avg10_percent"], 2.0)

    def test_missing_swap_rates_are_inconclusive_not_zero(self) -> None:
        rows = [sample(0, swap_in=None, swap_out=None), sample(1, swap_in=None, swap_out=None)]
        report = analyze_rows(parse_rows(rows), 4242)
        self.assertEqual(report["assessment"], "inconclusive")
        self.assertIsNone(report["metrics"]["observed_swap_in_mib"])
        self.assertEqual(report["coverage"]["swap_in_percent"], 0.0)

    def test_load_capture_rejects_non_monotonic_time(self) -> None:
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "capture.csv"
            write_capture(path, [sample(1), sample(1)])
            with self.assertRaisesRegex(ValueError, "elapsed_sec must increase strictly"):
                load_capture(path)

    def test_load_capture_rejects_negative_rates(self) -> None:
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "capture.csv"
            write_capture(path, [sample(0), sample(1, swap_in=-1)])
            with self.assertRaisesRegex(ValueError, "finite and non-negative"):
                load_capture(path)

    def test_cli_writes_new_json_without_overwriting(self) -> None:
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            capture = root / "capture.csv"
            output = root / "analysis.json"
            write_capture(capture, [sample(0), sample(1)])
            self.assertEqual(main([str(capture), "--json-out", str(output)]), 0)
            report = json.loads(output.read_text(encoding="utf-8"))
            self.assertEqual(report["schema"], "larp-linux-paging-analysis@1")
            self.assertEqual(report["assessment"], "no_swap_or_psi_signal")
            self.assertEqual(main([str(capture), "--json-out", str(output)]), 2)


if __name__ == "__main__":
    unittest.main()
