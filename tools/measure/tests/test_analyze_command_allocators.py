from __future__ import annotations

import io
import json
import sys
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from tempfile import TemporaryDirectory

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import analyze_command_allocators as analyzer


SAMPLE = (
    "DEBUG larp_gpu::allocators: command allocators a frame: 5.0 recorded into, "
    "12.0 lists opened on them (2.4 an allocator), 4.0 reset; 9 alive, "
    "6 of them reset and free; host lists not sent as they held nothing 3.0; "
    "host lists skipped as untouched (no work or barriers) 2.0"
)


class ParseTests(unittest.TestCase):
    def test_parses_allocator_and_frame_counters(self):
        samples = analyzer.parse_text(SAMPLE)
        self.assertEqual(len(samples), 1)
        sample = samples[0]
        self.assertEqual(sample.alive, 9)
        self.assertEqual(sample.free, 6)
        self.assertEqual(sample.recorded, 5.0)
        self.assertEqual(sample.lists, 12.0)
        self.assertEqual(sample.untouched, 2.0)

    def test_parses_without_optional_diagnostics_suffix(self):
        line = SAMPLE.split("; host lists skipped as untouched")[0]
        samples = analyzer.parse_text(line)
        self.assertEqual(len(samples), 1)
        self.assertIsNone(samples[0].untouched)

    def test_ignores_unrelated_and_truncated_lines(self):
        text = "\n".join(("ordinary play log", SAMPLE[:70], "DEBUG allocator pool empty"))
        self.assertEqual(analyzer.parse_text(text), [])

    def test_summary_reports_tail_pool_retention(self):
        lines = [
            SAMPLE.replace("9 alive, 6 of them", "10 alive, 0 of them"),
            SAMPLE.replace("9 alive, 6 of them", "20 alive, 10 of them"),
            SAMPLE.replace("9 alive, 6 of them", "30 alive, 20 of them"),
        ]
        summary = analyzer.summarize(analyzer.parse_text("\n".join(lines)), tail=2)
        self.assertEqual(summary["samples"], 3)
        self.assertEqual(summary["allocators"]["free"]["last"], 20)
        self.assertEqual(summary["tail"]["alive_median"], 25)
        self.assertEqual(summary["tail"]["free_median"], 15)
        self.assertEqual(summary["allocators"]["free_fraction_last"], 0.6667)

    def test_zero_alive_has_no_free_fraction(self):
        line = SAMPLE.replace("9 alive, 6 of them", "0 alive, 0 of them")
        summary = analyzer.summarize(analyzer.parse_text(line), tail=30)
        self.assertIsNone(summary["allocators"]["free_fraction_last"])

    def test_summary_accepts_large_one_pass_stream_with_bounded_tail(self):
        def samples():
            for index in range(10_000):
                yield analyzer.Sample(
                    recorded=1.0, lists=2.0, per_allocator=2.0, resets=1.0,
                    alive=index + 1, free=index // 2, empty=0.0, untouched=None,
                )

        summary = analyzer.summarize(samples(), tail=3)
        self.assertEqual(summary["samples"], 10_000)
        self.assertEqual(summary["tail"]["samples"], 3)
        self.assertEqual(summary["allocators"]["alive"]["last"], 10_000)
        self.assertEqual(summary["tail"]["free_median"], 4_999)
    def test_cli_emits_json_and_returns_inconclusive_without_samples(self):
        with TemporaryDirectory() as directory:
            path = Path(directory) / "play.log"
            path.write_text(SAMPLE + "\n", encoding="utf-16")
            stdout = io.StringIO()
            with redirect_stdout(stdout):
                result = analyzer.main([str(path), "--tail", "1", "--json"])
            self.assertEqual(result, 0)
            self.assertEqual(json.loads(stdout.getvalue())["samples"], 1)

            path.write_text("no allocator telemetry\n", encoding="utf-8")
            stderr = io.StringIO()
            with redirect_stderr(stderr):
                result = analyzer.main([str(path)])
            self.assertEqual(result, 2)
            self.assertIn("no command-allocator samples", stderr.getvalue())


if __name__ == "__main__":
    unittest.main()
