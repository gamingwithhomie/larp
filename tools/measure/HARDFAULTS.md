# WPA Hard Faults analysis

`analyze_hardfaults.py` separates hard faults backed by `pagefile.sys` from faults backed by mapped files such as NVIDIA's DXCache. A hard fault is a page-in, not proof that Windows read from the page file.

## Export from WPA

1. Open the ETL trace in Windows Performance Analyzer (WPA).
2. In **Graph Explorer**, add the **Memory → Hard Faults** table to the analysis view.
3. Keep the **Process** and **File Name** columns. **Grouped view:** leave groups collapsed and retain **Count**. **Expanded view:** expand to leaf event rows and export those rows without group totals. Do not include both a group row and its expanded children. **I/O Size** and **I/O Time** are optional.
4. Export the visible **Hard Faults** table as CSV. Keep the `Count` column in the export if the rows are grouped. Do not export a summary graph that has already discarded the backing-file column.

The analyzer accepts comma- or semicolon-delimited CSV and UTF-8/UTF-16 exports. It recognizes the WPA column names `Process`, `File Name`, `Count`, `I/O Size`, and `I/O Time` (unit-bearing variants are also accepted).

### Grouped and ungrouped rows

- If a `Count` column is present, its positive integer value is the number of hard-fault events represented by that grouped row. The analyzer sums it instead of counting the CSV row as one event. Standard thousands separators (`1,234` or `1.234`) are accepted. If `Count` is absent, export fully expanded leaf rows.
- If `Count` is absent, each data row represents one event.
- Invalid, zero, or negative `Count` values are rejected. They are never silently treated as one fault.
- `I/O Size` and `I/O Time` are summed as exported by WPA; they are not multiplied by `Count` again.

## Run

```powershell
py tools\measure\analyze_hardfaults.py hard-faults.csv --process larp.exe
py tools\measure\analyze_hardfaults.py hard-faults.csv --process larp.exe --show-paths
py tools\measure\analyze_hardfaults.py hard-faults.csv --process larp.exe --json
```

Full backing paths are hidden by default because they can contain usernames and profile directories. Use `--show-paths` only when the paths are needed for local diagnosis and should not be pasted into a public report.

The output reports counts by backing class (`pagefile`, `driver_cache`, `other_file`, and `unknown`), process, and backing file. It does not parse ETL directly: export the WPA table to CSV first. For system-wide commit, available RAM, page-read counters, and pagefile occupancy, see the companion [PerfMon paging analyzer PR #4049](https://github.com/larpcity/larp/pull/4049).
