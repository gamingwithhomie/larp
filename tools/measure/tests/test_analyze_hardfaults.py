from __future__ import annotations

import csv
import sys
import tempfile
import tracemalloc
import unittest
from pathlib import Path

MEASURE_DIR = Path(__file__).resolve().parents[1]
if str(MEASURE_DIR) not in sys.path:
    sys.path.insert(0, str(MEASURE_DIR))

import analyze_hardfaults as hardfaults  # noqa: E402


class AnalyzeHardFaultsTests(unittest.TestCase):
    def write_csv(self, directory: str, name: str, text: str) -> Path:
        path = Path(directory) / name
        path.write_text(text, encoding="utf-8-sig", newline="")
        return path

    def test_attributes_pagefile_driver_cache_and_other_file_faults(self):
        with tempfile.TemporaryDirectory() as directory:
            path = self.write_csv(
                directory,
                "hard-faults.csv",
                "Time,Process,File Name,I/O Size,I/O Time\n"
                "1.0,larp.exe,C:\\Windows\\pagefile.sys,4096 bytes,1.25 ms\n"
                '2.0,larp.exe,"C:\\Users\\alice\\AppData\\Local\\NVIDIA\\DXCache\\scene.nvph",16 KiB,8.5 ms\n'
                "3.0,other.exe,C:\\Games\\content.rpf,8192 bytes,2 ms\n"
                "4.0,larp.exe,,1024 bytes,0.5 ms\n",
            )
            report = hardfaults.analyze_csv(path)

        self.assertEqual(report["total"]["faults"], 4)
        self.assertEqual(report["total"]["io_bytes"], 29_696)
        self.assertAlmostEqual(report["total"]["io_time_ms"], 12.25)
        self.assertEqual(
            {name: counts["faults"] for name, counts in report["by_backing"].items()},
            {"pagefile": 1, "driver_cache": 1, "other_file": 1, "unknown": 1},
        )
        self.assertIn("pagefile.sys", {item["name"] for item in report["top_files"]})
        self.assertNotIn("path", report["top_files"][0])
        summary = hardfaults.render_text(report)
        self.assertIn("Top processes:", summary)
        self.assertIn("larp.exe", summary)

    def test_semicolon_csv_header_units_and_process_filter(self):
        with tempfile.TemporaryDirectory() as directory:
            path = self.write_csv(
                directory,
                "hard-faults.csv",
                "Process;File Name;I/O Size (KB);I/O Time (s)\n"
                "larp.exe;C:\\Windows\\pagefile.sys;1,5;0,002\n"
                "other.exe;C:\\NVIDIA\\DXCache\\other.nvph;2.0;0.003\n",
            )
            report = hardfaults.analyze_csv(path, process_filter="LARP.EXE", show_paths=True)

        self.assertEqual(report["total"]["faults"], 1)
        self.assertEqual(report["total"]["io_bytes"], 1536)
        self.assertAlmostEqual(report["total"]["io_time_ms"], 2.0)
        self.assertEqual(report["top_files"][0]["path"], "C:\\Windows\\pagefile.sys")
        self.assertEqual(report["by_backing"]["driver_cache"]["faults"], 0)

    def test_utf16_bom_export_is_read(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "hard-faults.csv"
            path.write_text(
                "Process,File Name\nlarp.exe,C:\\Windows\\pagefile.sys\n",
                encoding="utf-16",
                newline="",
            )
            report = hardfaults.analyze_csv(path)
        self.assertEqual(report["by_backing"]["pagefile"]["faults"], 1)

    def test_missing_required_columns_and_nonpositive_top_are_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            path = self.write_csv(directory, "bad.csv", "Process,Time\nlarp.exe,1\n")
            with self.assertRaisesRegex(ValueError, "missing required WPA column"):
                hardfaults.analyze_csv(path)
            with self.assertRaisesRegex(ValueError, "top must be at least 1"):
                hardfaults.analyze_csv(path, top=0)

    def test_streaming_parser_uses_less_peak_memory_than_materializing_rows(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "large.csv"
            with path.open("w", encoding="utf-8", newline="") as handle:
                writer = csv.writer(handle)
                writer.writerow(("Process", "File Name", "I/O Size", "I/O Time"))
                for index in range(30_000):
                    writer.writerow(("larp.exe", f"C:\\DXCache\\{index % 4}.nvph", "4096 bytes", "0.5 ms"))

            def peak_bytes(action) -> int:
                tracemalloc.start()
                try:
                    result = action()
                    _, peak = tracemalloc.get_traced_memory()
                    del result
                    return peak
                finally:
                    tracemalloc.stop()

            streaming_peak = peak_bytes(lambda: hardfaults.analyze_csv(path, top=4))

            def materialize():
                with path.open("r", encoding="utf-8", newline="") as handle:
                    return list(csv.DictReader(handle))

            materialized_peak = peak_bytes(materialize)

        self.assertGreater(materialized_peak, 0)
        self.assertLess(
            streaming_peak,
            materialized_peak * 0.5,
            f"streaming peak {streaming_peak:,} B vs materialized {materialized_peak:,} B",
        )


if __name__ == "__main__":
    unittest.main()