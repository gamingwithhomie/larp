# Compare frame timing windows

Run with Python 3.9 or newer. Give the log, a start (inclusive), an end
(exclusive) and a new output stem. Use the same scene and settings for each run.

    python frame_report.py run.log 2026-01-01T09:00:00-03:00 2026-01-01T12:02:00Z sample
    python -m unittest

This example selects two minutes starting at noon UTC. Both boundaries and
the presentation summary timestamps must include `Z` or a numeric offset
such as `+05:30`. Log timestamps may have up to six fractional digits. The
start and end also accept the seven fractional digits that PowerShell writes
with `[DateTime]::UtcNow.ToString('o')`, preserving the exact boundaries. The
tool compares instants in UTC and writes UTC timestamps ending in `Z`.
It rejects missing offsets, invalid timestamps and empty or reversed intervals.

The CSV keeps individual reports, selected by the timestamp of the presentation
summary. The JSON gives FPS from frame-weighted milliseconds, the median of
window P95 values and the largest reported interval. A full-run P95 cannot be
reconstructed from window percentiles. Boundaries select whole reports.

Optional GPU columns need `LARP_CARD_TIMES=1` and a matching frame count.
The logger lists only the heaviest zones. A missing zone stays unknown and
coverage counts reports containing each metric. Queue waits may overlap.

Use a separate run with `LARP_CARD_TIMES` unset to measure normal FPS. In
one RTX 2060 SUPER test, enabling GPU timestamps in the same scene raised
frame time from about 41 ms to 61–64 ms. The cost can vary with the work
being measured. Keep the switch the same across runs when comparing FPS or
frame time. [Measurements and settings from #4172](https://github.com/larpcity/larp/issues/4172).

When the log includes the card-memory summary, the CSV also records per-window
VRAM and shared GPU-memory use and budgets. The JSON reports peak VRAM and
shared-memory use, their peak budget percentages, and per-field coverage.

## Run a paired scene comparison

On POSIX, `route_bench.py` runs a user-supplied launcher in baseline, candidate,
candidate, baseline order for each scene. Give it two executables and a new
output directory.

    python tools/frame-report/route_bench.py /outside/bench/scenes.json /outside/builds/baseline.exe /outside/builds/candidate.exe /outside/bench/results

Keep scene configurations, launcher adapters, runtime state, logs, and reports
outside the source checkout.

A minimal local configuration looks like this.

    {
      "command": ["/absolute/path/to/launch-scene", "{binary}", "{snapshot}", "{log}"],
      "scenes": [
        {
          "name": "interior",
          "snapshot": "snapshots/interior",
          "input_script": "input/interior.txt",
          "start_pattern": "checkpoint ready",
          "duration": 60,
          "settle": 5,
          "min_draws": 100
        }
      ]
    }

The launcher receives the binary and the scene's optional snapshot path.
Restore the same save, settings, and cache state in an isolated runtime before
each launch. The runner passes an optional input script through
`LARP_INPUT_SCRIPT`. Launchers that translate host paths must map it into the
runtime. The runner owns each launcher's process group. An adapter that starts
a separate scope or session must clean up that scope when the runner signals it.

The launcher can write the timestamped Larp log on stdout or to the `{log}`
path. It must emit or expose a timestamped line that matches `start_pattern`
once the scene is ready. Optional scene fields include `args` (extra arguments),
`startup_timeout` (180 s by default) and `reject_pattern` (a log event that
invalidates the run). The other argument placeholders are `{scene}`, `{output}`
(the per-run directory) and `{input_script}`. Scene file paths are relative to
the JSON file. Use `--blocks` for multiple A/B/B/A blocks per scene.

The runner waits for completed presentation reports, drops windows that
straddle the measurement boundaries, and rejects incomplete runs and
reports below the scene's draw threshold. A draw threshold cannot verify
that the camera followed the intended route. Check the same landmarks, settings,
and rendering in both builds. Each run keeps its raw log and JSON summary.
The comparison JSON records both binary hashes, all attempts, and per-arm
means. A rejected run keeps its reason and logs. The runner attempts the
remaining trials and exits with status 1 if it rejected any run. Only complete
A/B/B/A blocks contribute to the means or paired deltas. Each delta subtracts
the mean of the two baseline runs from the mean of the two candidate runs.
The report gives the minimum, maximum and count of available block deltas per
metric. Window p95 and p99 medians summarize the logged windows.
