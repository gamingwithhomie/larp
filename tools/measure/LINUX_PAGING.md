# Analyze Linux paging captures

The analyzer consumes the CSV produced by the Linux procfs sampler in PR #3730:

```bash
python3 tools/measure/analyze_linux_paging.py /tmp/larp-memory.csv
python3 tools/measure/analyze_linux_paging.py /tmp/larp-memory.csv --json-out /tmp/larp-paging-analysis.json
```

It distinguishes four observations:

- Swap occupancy: process VmSwap or system swap-used bytes are non-zero.
- Swap traffic: vmstat pswpin/pswpout counters show bytes moving to or from swap.
- Memory stalls: Linux PSI some/full averages are non-zero.
- Major faults: reported separately because they can be file-backed and do not prove swap I/O.

The report integrates swap rates over the elapsed interval between samples. If a rate is missing, that interval is excluded and coverage is reported; missing values are never converted to zero. A capture without enough rate coverage is marked inconclusive.

A high swap-used value by itself is not evidence of active thrashing. Correlate observed swap traffic and PSI with the time of the hitch. The tool does not infer a root cause or set performance thresholds.

The tool uses only the Python standard library and does not change game behavior or collect host identity/path information.

The CLI streams the CSV and keeps only the previous sample plus aggregate counters in memory; peak analyzer memory therefore does not grow with capture length.
