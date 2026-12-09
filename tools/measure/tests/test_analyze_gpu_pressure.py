from __future__ import annotations

import json
import sys
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

MEASURE = Path(__file__).resolve().parents[1]
if str(MEASURE) not in sys.path:
    sys.path.insert(0, str(MEASURE))

import analyze_gpu_pressure as pressure


class GpuPressureLogTests(unittest.TestCase):
    def test_extracts_host_frame_and_gpu_busy_sample(self):
        report = pressure.parse_log(
            "2026-12-09T10:43:17.725113Z INFO larp_gpu::host: "
            "12.1 fps, 82.7 ms/frame (12.2 ms preparing: copies 0.1 ms 0.2 MB; "
            "9.3 ms on the GPU; 0.1 ms copying back 0.0 MB), 7,095 draws/frame; "
            "dropped per frame: 0 without a host pipeline (0 being made), "
            "0 indirect executions; the card about 100% busy\n"
        )
        self.assertEqual(report["counts"]["host_samples"], 1)
        sample = report["host_samples"][0]
        self.assertEqual(sample["fps"], 12.1)
        self.assertEqual(sample["draws"], 7095)
        self.assertEqual(sample["gpu_busy_percent"], 100.0)

    def test_correlates_local_and_shared_budget_samples(self):
        report = pressure.parse_log(
            "2026-12-09T10:43:17Z INFO larp_gpu::host: card memory, the system's count: "
            "the card's own in use 5680 MB of a budget of 5033 MB, "
            "the PC's shared with the card in use 993 MB of 7395 MB\n"
        )
        sample = report["card_memory_samples"][0]
        self.assertEqual(sample["local_over_budget_mb"], 647)
        self.assertEqual(sample["shared_over_budget_mb"], -6402)
        self.assertEqual(report["summary"]["local_vram_max_over_budget_mb"], 647)

    def test_extracts_process_memory_and_pending_submissions(self):
        report = pressure.parse_log(
            "2026-12-09T10:43:28Z INFO larp_gpu::shadow: memory: process 6707 MB private and resident; "
            "host copies of title memory 6717 alive 835 MB; placed textures kept 12; "
            "snapshot buffers kept 0 MB; submissions started and not finished 11; "
            "objects waiting for one to finish 3291\n"
        )
        sample = report["process_memory_samples"][0]
        self.assertEqual(sample["private_resident_mb"], 6707)
        self.assertEqual(sample["unfinished_submissions"], 11)
        self.assertEqual(sample["objects_waiting_for_submission"], 3291)

    def test_extracts_stream_refusals_and_pipeline_waits(self):
        report = pressure.parse_log(
            "2026-12-09T10:43:07Z INFO larp_gpu::pager: streamed memory: 2,150 refusals of 204.2 MB "
            "in all for the title's budget and 0 of 0.0 MB for room in the arena since the start "
            "(in use 2911.9 MB of a 3000.0 MB budget)\n"
            "2026-12-09T10:43:36Z INFO larp_gpu::pipeline::make: pipeline: a draw or dispatch "
            "waited for its pipeline in play ms=3793 made_by_this_thread=true\n"
        )
        self.assertEqual(report["stream_refusal_samples"][0]["refusals"], 2150)
        self.assertEqual(report["pipeline_wait_events"][0]["wait_ms"], 3793)
        self.assertEqual(report["summary"]["pipeline_wait_max_ms"], 3793)

    def test_extracts_frame_generation_percentiles(self):
        report = pressure.parse_log(
            "2026-12-09T10:43:16Z INFO larp_gpu::dlssfg: frame generation shown: 23.9 pictures/s "
            "(60 generated, 60 the title's, 0 late and left out); between shown pictures median "
            "39.2 ms, 95th percentile 65.3, 99th percentile 128.3, longest 195.2; median into a generated one 40.6 ms\n"
        )
        sample = report["frame_generation_samples"][0]
        self.assertEqual(sample["shown_fps"], 23.9)
        self.assertEqual(sample["interval_p99_ms"], 128.3)

    def test_strips_ansi_and_requires_recognized_samples(self):
        report = pressure.parse_log(
            "\x1b[32m2026-12-09T10:43:17Z INFO larp_gpu::host: "
            "12.1 fps, 82.7 ms/frame (12.2 ms preparing: copies 0.1 ms 0.2 MB; "
            "9.3 ms on the GPU; 0.1 ms copying back 0.0 MB), 7095 draws/frame; "
            "dropped per frame: 0 without a host pipeline (0 being made), "
            "0 indirect executions; the card about 100% busy\x1b[0m\n"
        )
        self.assertEqual(report["counts"]["host_samples"], 1)
        with self.assertRaisesRegex(ValueError, "no recognized"):
            pressure.parse_log("ordinary text only\n")

    def test_json_cli_emits_stable_schema(self):
        with TemporaryDirectory() as directory:
            path = Path(directory) / "play.log"
            path.write_text(
                "2026-12-09T10:43:17Z INFO larp_gpu::host: "
                "12.1 fps, 82.7 ms/frame (12.2 ms preparing: copies 0.1 ms 0.2 MB; "
                "9.3 ms on the GPU; 0.1 ms copying back 0.0 MB), 7095 draws/frame; "
                "dropped per frame: 0 without a host pipeline (0 being made), "
                "0 indirect executions; the card about 100% busy\n",
                encoding="utf-8",
            )
            self.assertEqual(pressure.main([str(path), "--format", "json"]), 0)


if __name__ == "__main__":
    unittest.main()
