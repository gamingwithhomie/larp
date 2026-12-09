"""Summarize D3D12 DRED crash records without mistaking GPU VA faults for host paging."""
import argparse
import json
from pathlib import Path
import re


PAGE_FAULT = re.compile(
    r"page fault at (?P<raw>0x[0-9a-f]+)"
    r"(?: \(read as (?P<normalized>0x[0-9a-f]+):[^)]*\))?",
    re.IGNORECASE,
)
FREED = re.compile(r"inside freed \[([^\]]*)\]", re.IGNORECASE)
EXISTING = re.compile(r"(?<!freed )inside \[([^\]]*)\]", re.IGNORECASE)
HEAP_OVERRUN = re.compile(
    r"(?P<kind>view|sampler) heap (?P<base>0x[0-9a-f]+)"
    r"\+(?P<size>0x[0-9a-f]+):\s*(?P<address>0x[0-9a-f]+)"
    r" past its end \(slot (?P<slot>\d+)\)",
    re.IGNORECASE,
)
STOPPED = re.compile(
    r"a list stopped at command (?P<command>\d+) of (?P<count>\d+)"
    r" \(op (?P<op>\d+)\)",
    re.IGNORECASE,
)
BREADCRUMBS = re.compile(r"breadcrumbs \(done/count, list\) \[([^\]]*)\]", re.IGNORECASE)
BREADCRUMB_PROGRESS = re.compile(r"(?<!\d)(\d+)/(\d+)(?:\s+([^,\]]+))?")
DEVICE_REMOVED = re.compile(r"\b0x887a[0-9a-f]{4}\b", re.IGNORECASE)
HOST_PAGING = re.compile(
    r"Pages Input/sec|Page Reads/sec|Pages Output/sec|Page Writes/sec",
    re.IGNORECASE,
)
HOST_COMMIT = re.compile(r"Committed Bytes|Commit Limit|Available MBytes", re.IGNORECASE)


def log_encoding(path):
    """Match the UTF-16 PowerShell logs and UTF-8 logs used by the tools."""
    with path.open("rb") as source:
        mark = source.read(2)
    return "utf-16" if mark in (b"\xff\xfe", b"\xfe\xff") else "utf-8-sig"


def summarize_breadcrumbs(raw):
    """Reduce a potentially huge breadcrumb array to bounded progress counters."""
    progress = [
        (int(match.group(1)), int(match.group(2)),
         match.group(3).strip().strip('"') if match.group(3) else None)
        for match in BREADCRUMB_PROGRESS.finditer(raw)
    ]
    incomplete = next(
        (
            {"done": done, "count": count, "list": list_id, "index": index}
            for index, (done, count, list_id) in enumerate(progress)
            if done < count
        ),
        None,
    )
    return {
        "entries": len(progress),
        "completed": sum(done >= count for done, count, _ in progress),
        "incomplete": sum(done < count for done, count, _ in progress),
        "first_incomplete": incomplete,
    }


def summarize(lines):
    """Stream DRED records and retain only compact diagnostic findings."""
    result = {
        "lines": 0,
        "page_faults": [],
        "freed_allocation_hits": [],
        "existing_allocation_hits": [],
        "descriptor_heap_overruns": [],
        "stopped_commands": [],
        "breadcrumbs": [],
        "device_removed_codes": [],
        "host_paging_counters_present": False,
        "host_commit_counters_present": False,
    }
    removed_codes = set()

    for line_number, line in enumerate(lines, 1):
        result["lines"] = line_number
        lower = line.lower()

        if "page fault at " in lower:
            for match in PAGE_FAULT.finditer(line):
                result["page_faults"].append({
                    "line": line_number,
                    "raw_address": match.group("raw").lower(),
                    "normalized_address": (
                        match.group("normalized").lower()
                        if match.group("normalized") else None
                    ),
                })
        if "inside freed [" in lower:
            for match in FREED.finditer(line):
                result["freed_allocation_hits"].append({
                    "line": line_number,
                    "allocations": match.group(1).strip(),
                })
        if "inside [" in lower:
            for match in EXISTING.finditer(line):
                result["existing_allocation_hits"].append({
                    "line": line_number,
                    "allocations": match.group(1).strip(),
                })
        if "heap " in lower and "past its end" in lower:
            for match in HEAP_OVERRUN.finditer(line):
                result["descriptor_heap_overruns"].append({
                    "line": line_number,
                    "heap": match.group("kind").lower(),
                    "base": match.group("base").lower(),
                    "size": match.group("size").lower(),
                    "address": match.group("address").lower(),
                    "slot": int(match.group("slot")),
                })
        if "a list stopped at command " in lower:
            for match in STOPPED.finditer(line):
                result["stopped_commands"].append({
                    "line": line_number,
                    "command": int(match.group("command")),
                    "count": int(match.group("count")),
                    "operation": int(match.group("op")),
                })
        if "breadcrumbs (done/count, list)" in lower:
            for match in BREADCRUMBS.finditer(line):
                result["breadcrumbs"].append({
                    "line": line_number,
                    **summarize_breadcrumbs(match.group(1)),
                })
        if "0x887a" in lower:
            removed_codes.update(code.lower() for code in DEVICE_REMOVED.findall(line))
        if any(marker in lower for marker in (
            "pages input/sec", "page reads/sec", "pages output/sec", "page writes/sec"
        )):
            result["host_paging_counters_present"] = True
        if any(marker in lower for marker in (
            "committed bytes", "commit limit", "available mbytes"
        )):
            result["host_commit_counters_present"] = True

    result["device_removed_codes"] = sorted(removed_codes)
    notes = []
    if result["page_faults"]:
        notes.append(
            "DRED page-fault addresses are GPU virtual addresses; they do not by themselves prove host pagefile activity."
        )
    if result["freed_allocation_hits"]:
        notes.append("DRED matched at least one fault to a recently freed GPU allocation.")
    if result["descriptor_heap_overruns"]:
        notes.append("DRED reported at least one descriptor handle beyond its heap bounds.")
    if not result["host_paging_counters_present"]:
        notes.append("Host paging activity is unmeasured: no Pages Input/sec or Page Reads/sec counters were found.")
    if not result["host_commit_counters_present"]:
        notes.append("System commit/available-memory counters were not present in this crash log.")
    result["notes"] = notes
    return result


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log", type=Path, help="crashes.log from zip-logs")
    parser.add_argument("--json", action="store_true", help="print the structured report as JSON")
    args = parser.parse_args(argv)

    try:
        with args.log.open(encoding=log_encoding(args.log), errors="replace") as source:
            report = summarize(source)
    except OSError as exc:
        parser.error(str(exc))

    if args.json:
        print(json.dumps(report, indent=2))
        return 0

    print(f"DRED page faults: {len(report['page_faults'])}")
    print(f"Freed-allocation hits: {len(report['freed_allocation_hits'])}")
    print(f"Descriptor heap overruns: {len(report['descriptor_heap_overruns'])}")
    print(f"Stopped command lists: {len(report['stopped_commands'])}")
    print(f"Breadcrumb entries: {sum(item['entries'] for item in report['breadcrumbs'])}")
    print("Device-removal codes: " + (", ".join(report["device_removed_codes"]) or "none found"))
    print("Host paging counters: " + ("present" if report["host_paging_counters_present"] else "not present"))
    for note in report["notes"]:
        print(f"Note: {note}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())