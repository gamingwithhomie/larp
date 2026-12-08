from __future__ import annotations

import contextlib
import csv
import datetime as dt
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import analyze_texevents as analyzer


def make_line(
    timestamp: str = "2026-12-08T21:40:00.123456Z",
    *,
    entries: int = 8,
    slots: int = 9,
    alive: int = 10,
    alive_mb: float = 11.0,
    waiting: int = 20,
    waiting_mb: float = 21.0,
    made: str = "22/23/24/25",
    retired: str = "26/27/28/29",
    made_by: str = "30/31/32",
    not_made: int = 33,
    made_unlike: int = 34,
) -> str:
    sizes = ", ".join(f"{index} ({index / 10:.1f} MB)" for index in range(1, 9))
    return (
        f"{timestamp} DEBUG larp_gpu::texevents: texture events per frame, releases: "
        "chunk releases 1.0, pager unmaps 2.0, mip handles released 3.0; "
        "entries removed by all 4.00, entries meeting a released range from before it left 5.00, "
        "queued uploads dropped 6.00, slots made null 7.00; "
        f"now {entries} entries (mip handles' among them), {slots} slots showing entries, "
        f"{alive} host textures alive ({alive_mb:.1f} MB; "
        "by what each takes of its heap, up to 16/32/64/128/256 KiB/1/4 MiB/more: "
        f"{sizes}), {waiting} uploads waiting ({waiting_mb:.1f} MB); "
        "since the start host textures made by new address/other levels/another texture/a mip handle "
        f"{made}, retired {retired}; "
        "made by who needed them first, the texture thread/a drain/a bind or copy making a slot "
        f"{made_by}, the host had no memory for {not_made}, "
        f"made with another description than their footprints' {made_unlike} (expected 0)"
    )


class ParseLineTests(unittest.TestCase):
    def test_extracts_counters_and_size_buckets(self) -> None:
        sample = analyzer.parse_line(make_line())
        self.assertIsNotNone(sample)
        assert sample is not None
        self.assertEqual(sample["timestamp_utc"], dt.datetime(2026, 12, 8, 21, 40, 0, 123456, tzinfo=dt.timezone.utc))
        self.assertEqual(sample["entries"], 8)
        self.assertEqual(sample["slots"], 9)
        self.assertEqual(sample["alive_textures"], 10)
        self.assertEqual(sample["alive_mb"], 11.0)
        self.assertEqual(sample["waiting_uploads"], 20)
        self.assertEqual(sample["waiting_mb"], 21.0)
        self.assertEqual(sample["made_total"], 94)
        self.assertEqual(sample["retired_total"], 110)
        self.assertEqual(sample["made_by_texture_thread"], 30)
        self.assertEqual(sample["made_by_drain"], 31)
        self.assertEqual(sample["made_by_slot_bind_or_copy"], 32)
        self.assertEqual(sample["alive_counter_balance"], 26)
        self.assertEqual(sample["not_made"], 33)
        self.assertEqual(sample["made_unlike"], 34)
        self.assertEqual(len(sample["alive_by_size"]), 8)
        self.assertEqual(sample["alive_by_size"][0], {"bucket": "<=16 KiB", "count": 1, "mb": 0.1})
        self.assertEqual(sample["alive_by_size"][-1]["bucket"], ">4 MiB")

    def test_ignores_unrelated_lines(self) -> None:
        self.assertIsNone(analyzer.parse_line("2026-12-08T21:40:00Z INFO larp_gpu::host: frame presented"))

    def test_strips_ansi_color_codes(self) -> None:
        line = make_line()
        sample = analyzer.parse_line(f"\x1b[32m{line}\x1b[0m")
        self.assertIsNotNone(sample)
        self.assertEqual(sample["alive_textures"], 10)

    def test_timestamp_is_optional(self) -> None:
        line = make_line(timestamp="")
        sample = analyzer.parse_line(line)
        self.assertIsNotNone(sample)
        self.assertIsNone(sample["timestamp_utc"])


class SummaryTests(unittest.TestCase):
    def test_computes_growth_and_rates(self) -> None:
        first = analyzer.parse_line(
            make_line(
                "2026-12-08T21:00:00Z",
                entries=200,
                slots=300,
                alive=100,
                alive_mb=50.0,
                waiting=4,
                waiting_mb=10.0,
                made="1000/0/0/0",
                retired="900/0/0/0",
                made_by="100/20/5",
            )
        )
        last = analyzer.parse_line(
            make_line(
                "2026-12-08T21:05:00Z",
                entries=250,
                slots=350,
                alive=175,
                alive_mb=60.0,
                waiting=8,
                waiting_mb=15.0,
                made="1100/0/0/0",
                retired="950/0/0/0",
                made_by="130/25/10",
            )
        )
        assert first is not None and last is not None
        summary = analyzer.summarize(first, last, 2, [])
        growth = summary["growth"]
        self.assertEqual(summary["elapsed_seconds"], 300.0)
        self.assertEqual(growth["alive_textures_delta"], 75)
        self.assertEqual(growth["alive_textures_per_min"], 15.0)
        self.assertEqual(growth["alive_mb_delta"], 10.0)
        self.assertEqual(growth["alive_mb_per_min"], 2.0)
        self.assertEqual(growth["entries_delta"], 50)
        self.assertEqual(growth["waiting_uploads_delta"], 4)
        self.assertEqual(growth["made_total_delta"], 100)
        self.assertEqual(growth["retired_total_delta"], 50)
        self.assertEqual(growth["net_created_delta"], 50)
        self.assertEqual(growth["alive_delta_minus_net_created"], 25)
        self.assertEqual(
            growth["made_by_delta"],
            {"texture_thread": 30, "drain": 5, "slot_bind_or_copy": 5},
        )

    def test_counter_reset_disables_growth_rates(self) -> None:
        first = analyzer.parse_line(make_line("2026-12-08T21:00:00Z", alive=100))
        last = analyzer.parse_line(make_line("2026-12-08T21:05:00Z", alive=175))
        assert first is not None and last is not None
        summary = analyzer.summarize(first, last, 2, ["cumulative_counters_reset"])
        self.assertIsNone(summary["elapsed_seconds"])
        self.assertIsNone(summary["growth"]["alive_textures_per_min"])
        self.assertIsNone(summary["growth"]["entries_delta"])
        self.assertIsNone(summary["growth"]["made_total_delta"])

    def test_non_monotonic_timestamps_disable_growth_rates(self) -> None:
        first = analyzer.parse_line(make_line("2026-12-08T21:05:00Z", alive=100))
        last = analyzer.parse_line(make_line("2026-12-08T21:00:00Z", alive=175))
        assert first is not None and last is not None
        summary = analyzer.summarize(first, last, 2, ["timestamps_not_monotonic"])
        self.assertIsNone(summary["elapsed_seconds"])
        self.assertIsNone(summary["growth"]["alive_textures_per_min"])


class CliTests(unittest.TestCase):
    def test_streams_csv_and_writes_summary_json(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            log = root / "run.log"
            csv_path = root / "samples.csv"
            json_path = root / "summary.json"
            log.write_text(
                "unrelated line\n"
                + make_line("2026-12-08T21:00:00Z", alive=100)
                + "\n"
                + make_line("2026-12-08T21:05:00Z", alive=175)
                + "\n",
                encoding="utf-8",
            )
            stdout = io.StringIO()
            with contextlib.redirect_stdout(stdout):
                result = analyzer.main([str(log), "--csv", str(csv_path), "--json", str(json_path)])
            self.assertEqual(result, 0)
            with csv_path.open(encoding="utf-8", newline="") as handle:
                reader = csv.DictReader(handle)
                self.assertEqual(len(reader.fieldnames), len(set(reader.fieldnames)))
                rows = list(reader)
            self.assertEqual(len(rows), 2)
            self.assertEqual(rows[-1]["alive_textures"], "175")
            summary = json.loads(json_path.read_text(encoding="utf-8"))
            self.assertEqual(summary["sample_count"], 2)
            self.assertEqual(summary["growth"]["alive_textures_delta"], 75)
            self.assertNotIn(str(log), json_path.read_text(encoding="utf-8"))

    def test_reads_utf16_logs(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            log = Path(directory) / "run.log"
            log.write_text(make_line(), encoding="utf-16")
            with contextlib.redirect_stdout(io.StringIO()):
                result = analyzer.main([str(log)])
            self.assertEqual(result, 0)

    def test_returns_two_when_no_samples_exist(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            log = Path(directory) / "run.log"
            log.write_text("no diagnostics here\n", encoding="utf-8")
            stderr = io.StringIO()
            with contextlib.redirect_stderr(stderr):
                result = analyzer.main([str(log)])
            self.assertEqual(result, 2)
            self.assertIn("no texture-event", stderr.getvalue())

    def test_refuses_to_overwrite_input(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            log = Path(directory) / "run.log"
            log.write_text(make_line(), encoding="utf-8")
            stderr = io.StringIO()
            with contextlib.redirect_stderr(stderr):
                result = analyzer.main([str(log), "--csv", str(log)])
            self.assertEqual(result, 2)
            self.assertIn("must not overwrite", stderr.getvalue())


if __name__ == "__main__":
    unittest.main()
