# analyze.py: a redacted report of one measurement run

`analyze.py` reads the files one `tools/measure/Measure-Scene.ps1` run writes (`<tag>.summary.json`,
`<tag>.presentmon.csv`, `<tag>.log`; the scripts are in #664) and needs nothing else: Python 3.10+, standard
library only, no title, GPU or PresentMon.

`analyze.py` (optional, Python 3.10+, standard library only) checks one run's evidence and writes a redacted
`<tag>.report.json` (schema `larp-measure-report@1`, see `report.schema.json`) plus a short `<tag>.summary.md`
that is safe to review before attaching. It never starts the title and never parses or runs a game file. The
identity hashes (`--game`, `--save`, ...) read the whole files you name, locally; only their SHA-256 digests go into
the report.

```powershell
python tools\measure\analyze.py --summary measure-out\main-1.summary.json `
  --scene-id town --measure-sec 300 --presentmon-exit 0 `
  --game D:\game\<title>.exe --save D:\larp-measure\data\<title id>\saves\<save> `
  --presentmon C:\tools\PresentMon.exe
```

The CSV and log are inferred beside the summary (`--csv` / `--log` override). PresentMon v2 (`TimeInMs` /
`CPUStartTimeInMs` / `CPUStartTime`), v1 (`TimeInSeconds`) and older CSVs are all read; without a usable time
column the duration is the sum of the frame gaps. Exit code and `status`:

- **pass (0)** — summary `valid`, usable PresentMon capture, recognized log, no crash or device removal,
  log not stale, full timing versus `--measure-sec`.
- **fail (1)** — a confirmed crash or GPU device removal in the log or exit code.
- **inconclusive (2)** — the evidence does not support a verdict: unreadable/invalid summary, black/menu
  run, missing or unusable CSV/log, unknown or stale log, incomplete timing, non-zero PresentMon exit.

Usernames, absolute paths, hostnames, e-mails and IPs are stripped from the report; version fields and
hashes are kept. Metrics are observations, not gates. Tests: `python -m unittest discover -s tools/measure/tests -v`.


## Texture-event lifetime diagnostics

A diagnostics-enabled LARP log can be summarized without loading the entire log into memory:

```powershell
python tools/measure/analyze_texevents.py path\to\larp.log --csv out\texevents.csv --json out\texevents-summary.json
```

The CSV contains one row per `texture events per frame, releases` sample. The JSON summary compares the first and last samples and reports changes in registry entries, slots, live host textures, live texture MB, queued uploads, and cumulative made/retired counts. It also reports the balance between the live count and cumulative creation/retirement counters.

- `alive_mb` and `waiting_mb` are decimal megabytes, matching the runtime diagnostic output.
- `entries`, `slots`, `alive_textures`, and `waiting_uploads` are current gauges; the `made_*` and `retired_*` fields are cumulative counters since process start.
- Growth rates are omitted when timestamps are missing/non-monotonic or cumulative counters reset. A concatenated log from multiple runs should be split before comparing rates.
- The parser reports counters; it does not infer a leak or identify the allocation caller. Compare these values with host-memory and driver/GEM samples from the same time window.
- Only numeric counters and timestamps are exported. Raw log lines and local file paths are not copied to the CSV or JSON output.
