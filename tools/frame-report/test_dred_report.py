import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

import dred_report


class DredReportTests(unittest.TestCase):
    def test_sign_extended_fault_and_freed_allocation_are_preserved(self):
        lines = [
            "DRED; page fault at 0xb80210040000 (read as 0xffffb80210040000: the runtime gave the address without its sign-extended top 16 bits); inside freed [\"alias heap (type 25)\"]",
        ]
        report = dred_report.summarize(lines)
        self.assertEqual(report["page_faults"], [{
            "line": 1,
            "raw_address": "0xb80210040000",
            "normalized_address": "0xffffb80210040000",
        }])
        self.assertEqual(report["freed_allocation_hits"][0]["allocations"], '"alias heap (type 25)"')
        self.assertFalse(report["host_paging_counters_present"])
        self.assertTrue(any("do not by themselves prove host pagefile" in note for note in report["notes"]))

    def test_descriptor_heap_overruns_capture_bounds_and_slot(self):
        report = dred_report.summarize([
            "view heap 0x1006b5000+0x1e84800: 0x568c22800 past its end (slot 727012224); sampler heap 0x10253a000+0x8000: 0x568c1a000 past its end (slot 1452024320)",
        ])
        self.assertEqual(len(report["descriptor_heap_overruns"]), 2)
        view, sampler = report["descriptor_heap_overruns"]
        self.assertEqual(view["heap"], "view")
        self.assertEqual(view["slot"], 727012224)
        self.assertEqual(sampler["heap"], "sampler")
        self.assertEqual(sampler["slot"], 1452024320)

    def test_breadcrumbs_are_summarized_without_retaining_the_full_array(self):
        report = dred_report.summarize([
            'breadcrumbs (done/count, list) ["2/2 None", "480/1485 Some(13)", "0/2 Some(14)"]',
        ])
        self.assertEqual(report["breadcrumbs"], [{
            "line": 1,
            "entries": 3,
            "completed": 1,
            "incomplete": 2,
            "first_incomplete": {
                "done": 480, "count": 1485, "list": "Some(13)", "index": 1,
            },
        }])

    def test_breadcrumb_summary_handles_empty_array(self):
        self.assertEqual(dred_report.summarize_breadcrumbs(""), {
            "entries": 0, "completed": 0, "incomplete": 0, "first_incomplete": None,
        })

    def test_breadcrumbs_and_device_removal_codes(self):
        report = dred_report.summarize([
            "device removed reason 0x887A0005; another device removal 0x887A0006",
            "a list stopped at command 2 of 14 (op 25); breadcrumbs (done/count, list) [2/14 0]",
        ])
        self.assertEqual(report["device_removed_codes"], ["0x887a0005", "0x887a0006"])
        self.assertEqual(report["stopped_commands"], [{
            "line": 2, "command": 2, "count": 14, "operation": 25,
        }])
        self.assertEqual(report["breadcrumbs"][0]["first_incomplete"]["done"], 2)

    def test_empty_log_does_not_infer_paging(self):
        report = dred_report.summarize([])
        self.assertEqual(report["page_faults"], [])
        self.assertEqual(report["descriptor_heap_overruns"], [])
        self.assertFalse(report["host_paging_counters_present"])
        self.assertFalse(report["host_commit_counters_present"])

    def test_cli_json_reads_utf16_power_shell_logs(self):
        content = (
            "device removed reason 0x887A0005\n"
            "page fault at 0x80005b0ef000 (read as 0xffff80005b0ef000: "
            "the runtime gave the address without its sign-extended top 16 bits)\n"
            "Pages Input/sec 12\n"
        )
        with tempfile.TemporaryDirectory() as folder:
            log = Path(folder) / "crashes.log"
            log.write_bytes(b"\xff\xfe" + content.encode("utf-16-le"))
            result = subprocess.run(
                [sys.executable, dred_report.__file__, log, "--json"],
                check=True, capture_output=True, text=True,
            )
            report = json.loads(result.stdout)
        self.assertEqual(report["device_removed_codes"], ["0x887a0005"])
        self.assertTrue(report["host_paging_counters_present"])
        self.assertEqual(report["page_faults"][0]["normalized_address"], "0xffff80005b0ef000")


if __name__ == "__main__":
    unittest.main()