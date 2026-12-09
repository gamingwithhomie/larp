import csv
import gc
import json
import subprocess
import sys
import tempfile
import tracemalloc
import unittest
from pathlib import Path

import frame_report
import frame_report_stream


class StreamingFrameTests(unittest.TestCase):
    def test_streaming_summary_matches_the_existing_materialized_summary(self):
        lines = [
            "2026-01-01T00:00:00Z times between presents over 60 frames: median 16, 95th percentile 20, longest 24",
            "60 fps, 16.7 ms/frame, 4000 draws/frame; dropped per frame: 0",
            "card memory, the system's count: the card's own in use 4096 MB of a budget of 8192 MB, the PC's shared with the card in use 512 MB of 16384 MB",
            "2026-01-01T00:00:02Z times between presents over 60 frames: median 17, 95th percentile 21, longest 25",
            "59 fps, 16.9 ms/frame, 4100 draws/frame; dropped per frame: 0",
        ]
        rows = list(frame_report.windows(lines))
        expected = frame_report.summarize(rows)
        actual = frame_report_stream.summarize_iter(iter(rows))
        self.assertEqual(actual, expected)

    def test_streaming_summary_uses_less_peak_memory_than_materialized_ab(self):
        def synthetic_rows():
            for index in range(10_000):
                yield {
                    "utc": f"2026-01-01T00:00:{index % 60:02d}Z",
                    "frames": 60,
                    "p50": 16.0,
                    "p95": 18.0 + index % 5,
                    "worst": 24.0 + index % 7,
                    "ms": 16.0 + index % 3,
                    "prep": 2.0,
                    "draws": 4000 + index % 11,
                    "dropped": 0.0,
                    "gpu": 6.0,
                    "unsent": None,
                    "queued": None,
                    "copy_wait": None,
                    "bvh": None,
                    "vram_used_mb": 4096.0 + index % 128,
                    "vram_budget_mb": 8192.0,
                    "shared_used_mb": 512.0 + index % 32,
                    "shared_budget_mb": 16384.0,
                }

        tracemalloc.start()
        materialized = list(synthetic_rows())
        expected = frame_report.summarize(materialized)
        _, materialized_peak = tracemalloc.get_traced_memory()
        tracemalloc.stop()
        del materialized
        gc.collect()

        tracemalloc.start()
        actual = frame_report_stream.summarize_iter(synthetic_rows())
        _, streaming_peak = tracemalloc.get_traced_memory()
        tracemalloc.stop()

        self.assertEqual(actual, expected)
        self.assertLess(streaming_peak, materialized_peak)

    def test_cli_streams_csv_and_emits_the_same_summary(self):
        lines = [
            "2026-01-01T00:00:00Z times between presents over 60 frames: median 16, 95th percentile 20, longest 24",
            "60 fps, 16.7 ms/frame, 4000 draws/frame; dropped per frame: 0",
            "card memory, the system's count: the card's own in use 4096 MB of a budget of 8192 MB, the PC's shared with the card in use 512 MB of 16384 MB",
            "2026-01-01T00:00:02Z times between presents over 60 frames: median 17, 95th percentile 21, longest 25",
            "59 fps, 16.9 ms/frame, 4100 draws/frame; dropped per frame: 0",
        ]
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            log = root / "run.log"
            stem = root / "streamed"
            log.write_text("\n".join(lines) + "\n", encoding="utf-8")
            result = subprocess.run(
                [sys.executable, frame_report_stream.__file__, str(log),
                 "2026-01-01T00:00:00Z", "2026-01-01T00:01:00Z", str(stem)],
                capture_output=True, text=True,
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(json.loads(result.stdout), frame_report.summarize(list(frame_report.windows(lines))))
            with (root / "streamed.csv").open(newline="", encoding="utf-8") as source:
                rows = list(csv.DictReader(source))
            self.assertEqual(len(rows), 2)
            self.assertEqual(float(rows[0]["vram_used_mb"]), 4096.0)
            self.assertEqual(rows[1]["vram_used_mb"], "")

    def test_cli_does_not_leave_outputs_when_no_complete_window_matches(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            log = root / "empty.log"
            stem = root / "empty-report"
            log.write_text("", encoding="utf-8")
            result = subprocess.run(
                [sys.executable, frame_report_stream.__file__, str(log),
                 "2026-01-01T00:00:00Z", "2026-01-01T00:01:00Z", str(stem)],
                capture_output=True, text=True,
            )
            self.assertEqual(result.returncode, 2)
            self.assertIn("No matching complete windows", result.stderr)
            self.assertEqual(list(root.iterdir()), [log])


if __name__ == "__main__":
    unittest.main()
