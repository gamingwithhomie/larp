import csv
import io
import sys
import tempfile
import tracemalloc
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import gpu_memory


CAPTURE = r'''"(PDH-CSV 4.0) (UTC)(1000)","\\HOST\GPU Process Memory(pid_1111_luid_0x00000000_0x0000ABCD_phys_0)\Dedicated Usage","\\HOST\GPU Process Memory(pid_1111_luid_0x00000000_0x0000ABCD_phys_0)\Shared Usage","\\HOST\GPU Process Memory(pid_2222_luid_0x00000000_0x0000ABCD_phys_0)\Dedicated Usage","\\HOST\GPU Process Memory(pid_2222_luid_0x00000000_0x0000ABCD_phys_0)\Shared Usage","\\HOST\GPU Adapter Memory(luid_0x00000000_0x0000ABCD_phys_0)\Dedicated Usage","\\HOST\GPU Adapter Memory(luid_0x00000000_0x0000ABCD_phys_0)\Shared Usage"
"12/08/2026 10:00:00.000","104857600","20971520","52428800","15728640","209715200","41943040"
"12/08/2026 10:00:01.000","125829120","31457280","62914560","26214400","230686720","94371840"
"12/08/2026 10:00:02.000","N/A","N/A","67108864","26214400","241172480","83886080"
'''


class GpuMemoryTests(unittest.TestCase):
    def test_process_and_adapter_counters_stay_separate(self):
        report = gpu_memory.summarize_capture(CAPTURE)
        self.assertEqual(report["schema"], "larp-gpu-memory-capture@1")
        self.assertEqual(report["sample_count"], 3)
        self.assertEqual(report["first_timestamp"], "12/08/2026 10:00:00.000")
        self.assertEqual(report["last_timestamp"], "12/08/2026 10:00:02.000")

        self.assertEqual(len(report["processes"]), 2)
        first, second = report["processes"]
        self.assertEqual(first["pid"], 1111)
        self.assertEqual(first["luid"], "0x00000000_0x0000abcd")
        self.assertEqual(first["dedicated_peak_bytes"], 125829120)
        self.assertEqual(first["shared_peak_bytes"], 31457280)
        self.assertEqual(first["dedicated_samples"], 2)

        self.assertEqual(second["pid"], 2222)
        self.assertEqual(second["dedicated_peak_bytes"], 67108864)
        self.assertEqual(second["shared_peak_bytes"], 26214400)

        self.assertEqual(len(report["adapters"]), 1)
        adapter = report["adapters"][0]
        self.assertEqual(adapter["dedicated_peak_bytes"], 241172480)
        self.assertEqual(adapter["shared_peak_bytes"], 94371840)
        self.assertNotIn("total_shared_bytes", report)

    def test_pid_filter_keeps_matching_process_and_adapter(self):
        report = gpu_memory.summarize_capture(CAPTURE, pid=1111)
        self.assertEqual([row["pid"] for row in report["processes"]], [1111])
        self.assertEqual(len(report["adapters"]), 1)

    def test_pid_filter_rejects_missing_process(self):
        with self.assertRaisesRegex(ValueError, "PID 9999"):
            gpu_memory.summarize_capture(CAPTURE, pid=9999)

    def test_numeric_parser_handles_perfmon_values_and_missing_samples(self):
        self.assertEqual(gpu_memory._parse_bytes("1,234"), 1234)
        self.assertEqual(gpu_memory._parse_bytes("1,234.5"), 1235)
        self.assertEqual(gpu_memory._parse_bytes("1,5"), 2)
        self.assertIsNone(gpu_memory._parse_bytes("N/A"))
        self.assertIsNone(gpu_memory._parse_bytes(""))

    def test_capture_without_supported_gpu_counters_is_rejected(self):
        with self.assertRaisesRegex(ValueError, "no supported GPU"):
            gpu_memory.summarize_capture('"Time","\\\\HOST\Processor(_Total)\\% Processor Time"\n"t0","20"\n')

    def test_header_only_capture_is_rejected(self):
        header = CAPTURE.splitlines()[0] + "\n"
        with self.assertRaisesRegex(ValueError, "no data rows"):
            gpu_memory.summarize_capture(header)

    def test_utf16_perfmon_capture_is_read(self):
        with tempfile.TemporaryDirectory() as temp_dir:
            path = Path(temp_dir) / "gpu-memory.csv"
            path.write_bytes(CAPTURE.encode("utf-16"))
            report = gpu_memory.summarize_file(path)
            self.assertEqual(report["sample_count"], 3)

    def test_parser_peak_memory_is_bounded_by_instance_count_not_sample_count(self):
        header = CAPTURE.splitlines()[0]
        row = '"t","104857600","20971520","52428800","15728640","209715200","41943040"'
        small = io.StringIO(header + "\n" + (row + "\n") * 100)
        large = io.StringIO(header + "\n" + (row + "\n") * 5000)

        def peak_bytes(stream):
            tracemalloc.start()
            gpu_memory.summarize_capture(stream)
            _, peak = tracemalloc.get_traced_memory()
            tracemalloc.stop()
            return peak

        small_peak = peak_bytes(small)
        large_peak = peak_bytes(large)
        self.assertLess(large_peak, small_peak + 512 * 1024)


    def test_streaming_parser_uses_less_peak_memory_than_list_baseline(self):
        header = CAPTURE.splitlines()[0]
        row = '"t","104857600","20971520","52428800","15728640","209715200","41943040"'
        capture = header + "\n" + (row + "\n") * 5000

        def peak_bytes(action):
            tracemalloc.start()
            action()
            _, peak = tracemalloc.get_traced_memory()
            tracemalloc.stop()
            return peak

        streaming_stream = io.StringIO(capture)
        baseline_stream = io.StringIO(capture)

        def streaming():
            gpu_memory.summarize_capture(streaming_stream)

        def list_baseline():
            reader = csv.reader(baseline_stream)
            next(reader)
            timestamps = []
            values = [[] for _ in range(6)]
            for sample in reader:
                timestamps.append(sample[0])
                for index in range(6):
                    values[index].append(sample[index + 1])

        streaming_peak = peak_bytes(streaming)
        baseline_peak = peak_bytes(list_baseline)
        self.assertLess(streaming_peak, baseline_peak // 10)

if __name__ == "__main__":
    unittest.main()
