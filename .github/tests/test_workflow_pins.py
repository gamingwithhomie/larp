#!/usr/bin/env python3
"""Reject mutable external action refs in .github/workflows.

A tag or branch ref (``actions/checkout@v4``) can be moved by its owner after
review. Pin third-party actions to a full 40-character commit SHA; keep the
human-readable version in a trailing comment so update PRs stay reviewable.
Local actions (``./...``) are exempt. Docker actions (``docker://...``) are
also exempt, even with mutable tags such as ``docker://alpine:latest``:
mutable Docker tags are allowed by policy.
This cannot tell whether a pin is reachable from the action's default branch;
that needs the network, and an unreachable commit can later be collected.

Detection is deliberately heuristic and fails closed for forms it cannot
verify: quoted or space-before-colon keys, compact flow mappings
(``- {uses: ...}`` / ``build: {permissions: {...}}``), anchored/tagged/alias keys, YAML merge keys,
explicit ``? uses`` / ``? permissions`` keys, and ``uses`` values that are
anchors, tags, aliases, block scalars, GitHub expressions, or otherwise not
a single verifiable token are all recognised. A leading BOM is stripped and
hex-escaped double-quoted keys (``\\uXXXX``, ``\\UXXXXXXXX``, ``\\xXX``) are
normalised before matching.

Residual limitations (a full YAML parser would be needed for these):
duplicate keys are not modelled with last-wins semantics, uppercase ``.YML``/``.YAML`` extensions are not scanned.
"""

import re
import unittest
from pathlib import Path

WORKFLOWS = Path(__file__).resolve().parents[1] / "workflows"
FULL_SHA = re.compile(r"[0-9a-f]{40}")
_HEX_ESCAPE = re.compile(r"\\(?:u([0-9a-fA-F]{4})|U([0-9a-fA-F]{8})|x([0-9a-fA-F]{2}))")

# Block-style keys at (optional list-item) line start. Keys may be singly or
# doubly quoted, may have whitespace before the colon, and may be preceded
# by any sequence of anchor/tag properties in either order.
_NODE_PROPERTIES = r"(?:(?:&\S+|!\S+)\s+)*"
USES_BLOCK = re.compile(
    r"^\s*(?:-\s*)?" + _NODE_PROPERTIES + r"[\"']?uses[\"']?\s*:\s*(.*)$"
)
USES_EXPLICIT = re.compile(
    r"^\s*(?:-\s*)?\?\s*" + _NODE_PROPERTIES + r"[\"']?uses[\"']?\s*(?:[:#\s]|$)"
)
# Compact flow mappings: the key follows ``{`` or ``,`` on the same line,
# e.g. ``- {uses: actions/checkout@v4}``.
USES_FLOW = re.compile(
    r"(?<=[{,])\s*" + _NODE_PROPERTIES + r"[\"']?uses[\"']?\s*:\s*([^,}]*)"
)

PERM_FLOW_START = re.compile(
    r"^(\s*)(?:-\s*)?" + _NODE_PROPERTIES + r"[\"']?permissions[\"']?\s*:\s*\{(.*)\}\s*(?:#.*)?$"
)
PERM_INLINE = re.compile(
    r"^(\s*)(?:-\s*)?" + _NODE_PROPERTIES + r"[\"']?permissions[\"']?\s*:\s*([^#]*?)\s*(?:#.*)?$"
)
PERM_BLOCK = re.compile(
    r"^(\s*)(?:-\s*)?" + _NODE_PROPERTIES + r"[\"']?permissions[\"']?\s*:\s*(?:#.*)?$"
)
PERM_EXPLICIT = re.compile(
    r"^(\s*)(?:-\s*)?\?\s*" + _NODE_PROPERTIES + r"[\"']?permissions[\"']?\s*(?:[:#\s]|$)"
)
PERM_FLOW_TOKEN = re.compile(
    r"(?<=[{,])\s*" + _NODE_PROPERTIES + r"[\"']?permissions[\"']?\s*:\s*"
)
ALIAS_KEY = re.compile(
    r"^\s*(?:-\s*)?(?:\?\s*)?\*[^\s,{}\[\]]+\s*:"
    r"|(?<=[{,])\s*(?:\?\s*)?\*[^\s,{}\[\]]+\s*:"
)
ALIAS_EXPLICIT_KEY = re.compile(r"^\s*(?:-\s*)?\?\s*\*[^\s,{}\[\]]+\s*$")
ALIAS_EXPLICIT_CONTINUATION = re.compile(r"^\s*\*[^\s,{}\[\]]+\s*(?:#.*)?$")
MERGE_KEY = re.compile(
    r"^\s*(?:-\s*)?" + _NODE_PROPERTIES + r"<<\s*:"
    r"|(?<=[{,])\s*" + _NODE_PROPERTIES + r"<<\s*:"
)
MERGE_EXPLICIT_KEY = re.compile(
    r"^\s*(?:-\s*)?\?\s*" + _NODE_PROPERTIES + r"<<\s*(?:[:#\s]|$)"
    r"|(?<=[{,])\s*\?\s*" + _NODE_PROPERTIES + r"<<\s*(?:[:#\s]|$)"
)
_MERGE_TAG = r"(?:!!merge|!\S*!merge|!<tag:yaml\.org,2002:merge>)"
MERGE_TAGGED_QUOTED_KEY = re.compile(
    r"(?:&\S+\s+)*" + _MERGE_TAG + r"(?:\s+&\S+)*\s+[\"']<<[\"']\s*(?:[:#]|$)"
)
USES_EXPLICIT_FLOW = re.compile(r"(?<=[{,])\s*\?\s*" + _NODE_PROPERTIES + r"[\"']?uses[\"']?\s*(?:[:#\s]|$)")
PERM_EXPLICIT_FLOW = re.compile(r"(?<=[{,])\s*\?\s*" + _NODE_PROPERTIES + r"[\"']?permissions[\"']?\s*(?:[:#\s]|$)")
# Explicit-key indicators can carry node properties before a scalar key on a later line.
_EXPLICIT_NODE_PROPERTIES = r"(?:(?:&\S+|!\S+)(?:\s+|$))*"
EXPLICIT_KEY_START = re.compile(
    r"^\s*(?:-\s*)?\?\s*" + _EXPLICIT_NODE_PROPERTIES + r"(?:#.*)?$"
)
EXPLICIT_FLOW_KEY_START = re.compile(
    r"(?<=[{,])\s*\?\s*" + _EXPLICIT_NODE_PROPERTIES + r"(?:#.*)?$"
)
EXPLICIT_KEY_CONTINUATION = re.compile(
    r"^\s*(?:(?:&\S+|!\S+)\s+)*[\"']?(uses|permissions|<<)[\"']?\s*(?:[:#\s]|$)"
)
# A tag property is a YAML token followed by whitespace/end. Requiring that
# boundary avoids mistaking GitHub's folded-expression negation (`!contains`)
# for a standalone YAML tag.
_NODE_PROPERTY_TOKEN = r"(?:&[^\s{}\[\],]+|!(?:[A-Za-z0-9_.-]+|<[^>\s]+>))"
NODE_PROPERTY_ONLY = re.compile(
    r"^\s*(?:-\s*)?(?:[{},]\s*)?(?:" + _NODE_PROPERTY_TOKEN + r"\s*)+(?:#.*)?$"
)
PERM_SCOPE = re.compile(
    r"^(\s*)[\"']?([A-Za-z0-9_-]+)[\"']?\s*:\s*([^#\s,}]+)[,\}]?\s*(?:#.*)?$"
)


# YAML allows both chomping and indentation indicators, in either order.
_BLOCK_SCALAR_HEADER = re.compile(
    r"^(\s*)(?:-\s*)?.+?:\s*(?:(?:&\S+|!\S+)\s+)*[>|](?:[1-9][+-]?|[+-][1-9]?)?\s*(?:#.*)?$"
)


def _block_scalar_content(lines: list[str]) -> list[bool]:
    """Mark block-scalar body lines so YAML-looking script/if text is ignored."""
    result: list[bool] = []
    header_indent: int | None = None
    for line in lines:
        indent = len(line) - len(line.lstrip())
        if header_indent is not None:
            if not line.strip() or indent > header_indent:
                result.append(True)
                continue
            header_indent = None
        result.append(False)
        if _BLOCK_SCALAR_HEADER.match(line):
            header_indent = indent
    return result


def _normalise(text: str) -> list[str]:
    """Split into lines, stripping a leading BOM and decoding hex escapes."""
    if text.startswith("\ufeff"):
        text = text[1:]

    def decode(match: re.Match[str]) -> str:
        digits = next(group for group in match.groups() if group is not None)
        try:
            return chr(int(digits, 16))
        except (ValueError, OverflowError):
            return match.group(0)

    return [_HEX_ESCAPE.sub(decode, line) for line in text.splitlines()]


def _has_explicit_key_continuation(lines: list[str], index: int, key: str) -> bool:
    line = lines[index]
    block_start = EXPLICIT_KEY_START.match(line)
    flow_start = EXPLICIT_FLOW_KEY_START.search(line)
    if not block_start and not flow_start:
        return False
    base_indent = len(line) - len(line.lstrip())
    for candidate in lines[index + 1 :]:
        if not candidate.strip() or candidate.lstrip().startswith("#"):
            continue
        stripped = candidate.lstrip()
        if stripped.startswith(":") or (flow_start and stripped.startswith(("}", ","))):
            return False
        indent = len(candidate) - len(stripped)
        if block_start and indent <= base_indent:
            return False
        match = EXPLICIT_KEY_CONTINUATION.match(candidate)
        if match and match.group(1) == key:
            return True
    return False


def _has_explicit_alias_key_continuation(lines: list[str], index: int) -> bool:
    line = lines[index]
    block_start = EXPLICIT_KEY_START.match(line)
    flow_start = EXPLICIT_FLOW_KEY_START.search(line)
    if not block_start and not flow_start:
        return False

    base_indent = len(line) - len(line.lstrip())
    for candidate in lines[index + 1 :]:
        if not candidate.strip() or candidate.lstrip().startswith("#"):
            continue
        stripped = candidate.lstrip()
        if stripped.startswith(":") or (flow_start and stripped.startswith(("}", ","))):
            return False
        indent = len(candidate) - len(stripped)
        if block_start and indent <= base_indent:
            return False
        if ALIAS_EXPLICIT_CONTINUATION.match(candidate):
            return True
    return False


def _uses_problem(name: str, number: int, raw: str) -> str | None:
    value = raw.strip()
    if value.startswith("#"):
        value = ""
    elif " #" in value:
        value = value.split(" #", 1)[0].rstrip()
    if not value:
        return f"{name}:{number}: uses has no verifiable value"
    # Anchors, tags, aliases, block scalars and expressions cannot be
    # verified as a single pinned ref from this line; fail closed.
    if "${{" in value or value[0] in "&!|>*":
        return f"{name}:{number}: {value} is not a verifiable single-token ref"
    # A value on a flow-continuation line may carry the flow punctuation.
    while value.endswith(("}", ",")):
        value = value[:-1].rstrip()
    if not value:
        return f"{name}:{number}: uses has no verifiable value"
    if any(char.isspace() for char in value) or any(
        char in value for char in "{},"
    ):
        return f"{name}:{number}: {value} is not a verifiable single-token ref"
    ref = value.strip("'\"")
    if ref.startswith("./") or ref.startswith("docker://"):
        return None
    if "@" not in ref:
        return f"{name}:{number}: {ref} has no ref"
    _, revision = ref.rsplit("@", 1)
    if not FULL_SHA.fullmatch(revision):
        return f"{name}:{number}: {ref} is not a full commit SHA"
    return None


def find_unpinned(name: str, text: str) -> list[str]:
    problems: list[str] = []
    lines = _normalise(text)
    scalar_content = _block_scalar_content(lines)
    for number, line in enumerate(lines, 1):
        if scalar_content[number - 1]:
            continue
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        if (
            ALIAS_KEY.search(line)
            or ALIAS_EXPLICIT_KEY.match(line)
            or _has_explicit_alias_key_continuation(lines, number - 1)
        ):
            problems.append(f"{name}:{number}: alias mapping key is unverifiable")
            continue
        if (
            MERGE_KEY.search(line)
            or MERGE_EXPLICIT_KEY.search(line)
            or MERGE_TAGGED_QUOTED_KEY.search(line)
            or _has_explicit_key_continuation(lines, number - 1, "<<")
        ):
            problems.append(f"{name}:{number}: YAML merge key is unverifiable")
            continue
        if (
            USES_EXPLICIT.match(line)
            or USES_EXPLICIT_FLOW.search(line)
            or _has_explicit_key_continuation(lines, number - 1, "uses")
        ):
            problems.append(f"{name}:{number}: explicit uses key is unverifiable")
            continue
        if NODE_PROPERTY_ONLY.match(line):
            problems.append(f"{name}:{number}: standalone YAML node property is unverifiable")
            continue
        block = USES_BLOCK.match(line)
        if block:
            problem = _uses_problem(name, number, block.group(1))
            if problem:
                problems.append(problem)
            continue
        for flow in USES_FLOW.finditer(line):
            problem = _uses_problem(name, number, flow.group(1))
            if problem:
                problems.append(problem)
    return problems


def _flow_permission_writes(inner: str, indent: int) -> list[str]:
    writes: list[str] = []
    for item in filter(str.strip, inner.split(",")):
        if ":" not in item:
            writes.append(f"unrecognized permissions entry: {item}")
            continue
        scope_name, value = item.split(":", 1)
        scope_name = scope_name.strip().strip("'\"")
        value = value.strip().strip("'\"")
        if value not in ("read", "none"):
            writes.append(f"{indent}: {scope_name}: {value}")
    return writes


def _matching_brace(line: str, start: int) -> int | None:
    depth = 0
    quote: str | None = None
    for position in range(start, len(line)):
        char = line[position]
        if quote is not None:
            if char == quote:
                quote = None
            continue
        if char in "'\"":
            quote = char
        elif char == "{":
            depth += 1
        elif char == "}":
            depth -= 1
            if depth == 0:
                return position
    return None


def permission_writes(text: str) -> list[str]:
    """Flag write-capable scopes and permissions we cannot verify as read-only.

    Handles workflow-level and job-level blocks, inline comments, quoted
    keys/values, space before the colon, compact flow mappings, anchored, tagged and alias
    keys, explicit keys and the ``permissions: write-all`` shorthand. An
    absent block returns [].
    """
    lines = _normalise(text)
    scalar_content = _block_scalar_content(lines)
    writes: list[str] = []
    index = 0
    while index < len(lines):
        line = lines[index]
        if scalar_content[index]:
            index += 1
            continue
        if not line.strip() or line.lstrip().startswith("#"):
            # Blank/comment lines; inside a block they are skipped below.
            index += 1
            continue
        if (
            ALIAS_KEY.search(line)
            or ALIAS_EXPLICIT_KEY.match(line)
            or _has_explicit_alias_key_continuation(lines, index)
        ):
            writes.append(
                f"{len(line) - len(line.lstrip())}: alias mapping key is unverifiable"
            )
            index += 1
            continue
        if (
            MERGE_KEY.search(line)
            or MERGE_EXPLICIT_KEY.search(line)
            or MERGE_TAGGED_QUOTED_KEY.search(line)
            or _has_explicit_key_continuation(lines, index, "<<")
        ):
            writes.append(
                f"{len(line) - len(line.lstrip())}: YAML merge key is unverifiable"
            )
            index += 1
            continue

        explicit = PERM_EXPLICIT.match(line)
        if explicit:
            writes.append(
                f"{len(explicit.group(1))}: ? permissions: unverifiable explicit key"
            )
            index += 1
            continue
        if (
            PERM_EXPLICIT_FLOW.search(line)
            or _has_explicit_key_continuation(lines, index, "permissions")
        ):
            writes.append(
                f"{len(line) - len(line.lstrip())}: explicit permissions key is unverifiable"
            )
            index += 1
            continue
        if NODE_PROPERTY_ONLY.match(line):
            writes.append(f"{len(line) - len(line.lstrip())}: standalone YAML node property is unverifiable")
            index += 1
            continue

        # Single-line flow mappings, e.g. `permissions: { contents: write }`.
        flow = PERM_FLOW_START.match(line)
        if flow:
            writes.extend(_flow_permission_writes(flow.group(2), len(flow.group(1))))
            index += 1
            continue

        inline = PERM_INLINE.match(line)
        block = PERM_BLOCK.match(line)
        if inline and not block:
            value = inline.group(2).strip()
            # Tolerate trailing flow punctuation on continuation lines;
            # an unclosed flow value still fails closed via != read-all.
            while value.endswith(("}", ",")):
                value = value[:-1].rstrip()
            value = value.strip("'\"")
            if value != "read-all":
                writes.append(f"{len(inline.group(1))}: permissions: {value}")
            index += 1
            continue

        if block:
            key_indent = len(block.group(1))
            index += 1
            while index < len(lines):
                child = lines[index]
                if not child.strip() or child.lstrip().startswith("#"):
                    index += 1
                    continue
                child_indent = len(child) - len(child.lstrip())
                if child_indent <= key_indent:
                    break
                scope = PERM_SCOPE.match(child)
                if not scope or scope.group(3).strip("'\"") not in ("read", "none"):
                    writes.append(child.strip())
                index += 1
            continue

        # Compact flow mappings where `permissions:` is not at line start,
        # e.g. `build: {permissions: {contents: write}, runs-on: ...}`.
        indent = len(line) - len(line.lstrip())
        for token in PERM_FLOW_TOKEN.finditer(line):
            rest = line[token.end() :]
            stripped = rest.lstrip()
            if stripped.startswith("{"):
                brace = token.end() + (len(rest) - len(stripped))
                end = _matching_brace(line, brace)
                if end is None:
                    writes.append(f"{indent}: permissions: unverifiable flow mapping")
                    continue
                writes.extend(
                    _flow_permission_writes(line[brace + 1 : end], indent)
                )
                continue
            scalar = re.match(r"([^\s,}#]+)", stripped)
            if not scalar:
                writes.append(f"{indent}: permissions: unverifiable empty value")
                continue
            value = scalar.group(1).strip("'\"")
            if value != "read-all":
                writes.append(f"{indent}: permissions: {value}")
        index += 1
    return writes


class WorkflowPinTest(unittest.TestCase):
    def test_external_actions_use_full_commit_shas(self) -> None:
        problems: list[str] = []
        # Scan both workflow extensions: a future .yaml file must not bypass
        # the pin check.
        paths = sorted([*WORKFLOWS.glob("*.yml"), *WORKFLOWS.glob("*.yaml")])
        for path in paths:
            problems.extend(find_unpinned(path.name, path.read_text(encoding="utf-8")))
        self.assertEqual(problems, [], "\n".join(problems))

    def test_ci_pr_build_permissions_are_read_only(self) -> None:
        text = (WORKFLOWS / "ci.yml").read_text(encoding="utf-8")
        self.assertIn("permissions:", text, "ci.yml has no permissions block")
        writes = permission_writes(text)
        self.assertEqual(writes, [], f"ci.yml grants write access: {writes}")

    def test_permission_parser(self) -> None:
        self.assertEqual(
            permission_writes("permissions:\n  contents: read\njobs:\n"), []
        )
        self.assertTrue(
            permission_writes("permissions:\n  contents: write # comment\n")
        )
        self.assertTrue(
            permission_writes(
                "jobs:\n  build:\n    permissions:\n      contents: write\n"
            )
        )
        self.assertTrue(permission_writes("permissions: write-all\n"))
        for quote in ('"', "'"):
            self.assertTrue(permission_writes(f"permissions: {quote}write-all{quote}"))
            self.assertEqual(permission_writes(f"permissions: {quote}read-all{quote}"), [])
        self.assertTrue(permission_writes(
            "permissions: {contents: read,\n  pull-requests: write}"
        ))
        self.assertEqual(permission_writes("permissions: read-all\n"), [])
        self.assertEqual(permission_writes("permissions: {}\n"), [])
        self.assertEqual(
            permission_writes("steps:\n  - run: |\n      permissions: write\n"),
            [],
        )
        # Flow-style mappings are valid YAML and must be covered.
        self.assertTrue(permission_writes("permissions: { contents: write }\n"))
        self.assertTrue(
            permission_writes(
                "jobs:\n  build:\n    permissions: { contents: write, issues: read }\n"
            )
        )
        self.assertTrue(
            permission_writes("permissions: { contents: write } # comment\n")
        )
        self.assertEqual(permission_writes("permissions: { contents: read }\n"), [])
        self.assertEqual(permission_writes("permissions: {contents: read, issues: read}\n"), [])
        # Quoted keys, in block and flow form (finding 1).
        self.assertTrue(
            permission_writes(
                'jobs:\n  build:\n    "permissions":\n      contents: write\n'
            )
        )
        self.assertTrue(permission_writes("'permissions': {contents: write}\n"))
        self.assertTrue(permission_writes('"permissions": {contents: write}\n'))
        self.assertTrue(permission_writes('"permissions": write-all\n'))
        self.assertEqual(
            permission_writes(
                'jobs:\n  build:\n    "permissions":\n      contents: read\n'
            ),
            [],
        )
        self.assertEqual(permission_writes("'permissions': {contents: read}\n"), [])
        # Compact flow mappings where the key is not at line start (finding 2).
        self.assertTrue(
            permission_writes(
                "jobs:\n  build: {permissions: {contents: write}, runs-on: ubuntu-latest}\n"
            )
        )
        self.assertTrue(permission_writes("x: {permissions: write-all}\n"))
        self.assertEqual(
            permission_writes(
                "jobs:\n  build: {permissions: {contents: read}, runs-on: ubuntu-latest}\n"
            ),
            [],
        )
        self.assertEqual(permission_writes("x: {permissions: read-all}\n"), [])
        # Space before the colon (finding 3).
        self.assertTrue(permission_writes("permissions : write-all\n"))
        self.assertTrue(
            permission_writes("permissions :\n  contents: write\n")
        )
        self.assertEqual(
            permission_writes("permissions :\n  contents: read\n"), []
        )
        # Anchored keys, explicit keys, BOM and hex-escaped keys (finding 5).
        self.assertTrue(
            permission_writes("&p permissions:\n  contents: write\n")
        )
        self.assertTrue(permission_writes("&p permissions: write-all\n"))
        self.assertTrue(permission_writes("? permissions\n"))
        self.assertTrue(permission_writes("\ufeffpermissions: write-all\n"))
        self.assertEqual(permission_writes("\ufeffpermissions: read-all\n"), [])
        self.assertTrue(permission_writes(r'"per\u006dissions": write-all' + "\n"))

    def test_anchor_and_tag_properties_before_keys_in_either_order(self) -> None:
        pinned = "a" * 40
        for properties in ("&a !!str", "!!str &a"):
            with self.subTest(properties=properties):
                # Block-style action keys and flow-style action keys.
                self.assertTrue(
                    find_unpinned(
                        "x.yml",
                        f"      - {properties} uses: actions/checkout@v4\n",
                    )
                )
                self.assertFalse(
                    find_unpinned(
                        "x.yml",
                        f"      - {properties} uses: actions/checkout@{pinned}\n",
                    )
                )
                self.assertTrue(
                    find_unpinned(
                        "x.yml",
                        f"      - {{{properties} uses: actions/checkout@v4}}\n",
                    )
                )

                # PERM_INLINE, PERM_BLOCK, PERM_FLOW_START and PERM_FLOW_TOKEN.
                self.assertTrue(permission_writes(f"{properties} permissions: write-all\n"))
                self.assertTrue(
                    permission_writes(
                        f"{properties} permissions:\n  contents: write\n"
                    )
                )
                self.assertEqual(
                    permission_writes(
                        f"{properties} permissions:\n  contents: read\n"
                    ),
                    [],
                )
                self.assertTrue(
                    permission_writes(
                        f"{properties} permissions: {{contents: write}}\n"
                    )
                )
                self.assertTrue(
                    permission_writes(
                        f"x: {{{properties} permissions: {{contents: write}}}}\n"
                    )
                )

    def test_detector(self) -> None:
        pinned = "a" * 40
        # `!` is also the GitHub expression negation operator in folded YAML
        # scalars, not necessarily a YAML tag property.
        for expression in (
            "if: >-\n  !contains(fromJSON('[\"OWNER\"]'), github.actor)\n",
            "if: >-\n  !github.event.issue.pull_request &&\n  contains(github.event.issue.labels.*.name, 'needs-logs')\n",
        ):
            self.assertFalse(find_unpinned("x.yml", expression), expression)
        self.assertFalse(
            find_unpinned("x.yml", "steps:\n  - run: |\n      uses: actions/checkout@v4\n")
        )
        self.assertTrue(find_unpinned("x.yml", "      - uses: actions/checkout@v4\n"))
        self.assertTrue(find_unpinned("x.yml", "      - uses: actions/checkout\n"))
        self.assertFalse(
            find_unpinned("x.yml", f"      - uses: actions/checkout@{pinned} # v4\n")
        )
        self.assertFalse(find_unpinned("x.yml", "      - uses: ./local-action\n"))
        self.assertFalse(
            find_unpinned("x.yml", "      - uses: docker://alpine:3.20\n")
        )
        # Quoted keys, both quote styles (finding 1).
        for quote in ('"', "'"):
            self.assertTrue(
                find_unpinned(
                    "x.yml", f"      - {quote}uses{quote}: actions/checkout@v4\n"
                )
            )
            self.assertFalse(
                find_unpinned(
                    "x.yml", f"      - {quote}uses{quote}: actions/checkout@{pinned}\n"
                )
            )
        # Compact flow mappings (finding 2).
        self.assertTrue(
            find_unpinned("x.yml", "      - {uses: actions/checkout@v4}\n")
        )
        self.assertTrue(
            find_unpinned(
                "x.yml", "      - {uses: actions/checkout@v4, with: {x: y}}\n"
            )
        )
        self.assertFalse(
            find_unpinned("x.yml", f"      - {{uses: actions/checkout@{pinned}}}\n")
        )
        self.assertFalse(
            find_unpinned("x.yml", "      - {uses: docker://alpine:latest}\n")
        )
        # Space before the colon (finding 3).
        self.assertTrue(
            find_unpinned("x.yml", "      - uses : actions/checkout@v4\n")
        )
        self.assertFalse(
            find_unpinned("x.yml", f"      - uses : owner/repo@{pinned}\n")
        )
        self.assertFalse(
            find_unpinned("x.yml", f'      - "uses" : owner/repo@{pinned}\n')
        )
        # Non-single-token values fail closed (finding 4).
        self.assertTrue(
            find_unpinned("x.yml", "      - uses: &a actions/checkout@v4\n")
        )
        self.assertTrue(
            find_unpinned("x.yml", f"      - uses: &a actions/checkout@{pinned}\n")
        )
        self.assertTrue(
            find_unpinned("x.yml", "      - uses: !!str actions/checkout@v4\n")
        )
        self.assertTrue(
            find_unpinned("x.yml", "      - uses: ${{ matrix.action }}\n")
        )
        self.assertTrue(
            find_unpinned("x.yml", "      - uses: ${{matrix.action}}\n")
        )
        self.assertTrue(find_unpinned("x.yml", "      - uses: *a\n"))
        self.assertTrue(find_unpinned("x.yml", "      - uses:\n"))
        self.assertTrue(
            find_unpinned("x.yml", "      - uses: |\n          actions/checkout@v4\n")
        )
        # Anchored keys, explicit keys, BOM and hex-escaped keys (finding 5).
        self.assertTrue(
            find_unpinned("x.yml", "      - &a uses: actions/checkout@v4\n")
        )
        self.assertTrue(find_unpinned("x.yml", "      - ? uses\n"))
        self.assertTrue(
            find_unpinned("x.yml", "\ufeff      - uses: actions/checkout@v4\n")
        )
        self.assertFalse(
            find_unpinned("x.yml", f"\ufeff      - uses: owner/repo@{pinned}\n")
        )
        self.assertTrue(
            find_unpinned("x.yml", r'      - "\u0075ses": actions/checkout@v4' + "\n")
        )


    def test_block_scalar_indicators_are_skipped(self) -> None:
        for header in ("|2-", "|-2", ">2+", ">+2", "&script |2-", "!!str >+2"):
            with self.subTest(header=header):
                action = f"steps:\n  - run: {header}\n      uses: actions/checkout@v4\n"
                self.assertFalse(find_unpinned("x.yml", action))
                permissions = f"run: {header}\n  permissions: write\n"
                self.assertEqual(permission_writes(permissions), [])

    def test_alias_mapping_keys_fail_closed(self) -> None:
        pinned = "a" * 40
        for action in (
            "key: &a uses\nsteps:\n  - *a: actions/checkout@v4\n",
            "steps:\n  - {*a: actions/checkout@v4}\n",
            f"steps:\n  - *a: actions/checkout@{pinned}\n",
        ):
            with self.subTest(action=action):
                self.assertTrue(find_unpinned("x.yml", action))

        for permissions in (
            "key: &p permissions\njobs:\n  build:\n    *p:\n      contents: write\n",
            "jobs:\n  build: {*p: {contents: write}}\n",
            "jobs:\n  build: {*p: {contents: read}}\n",
        ):
            with self.subTest(permissions=permissions):
                self.assertTrue(permission_writes(permissions))

        self.assertTrue(
            find_unpinned(
                "x.yml",
                "key: &a uses\nsteps:\n  - ?\n    *a\n    : actions/checkout@v4\n",
            )
        )
        self.assertTrue(
            find_unpinned(
                "x.yml",
                "key: &a uses\nsteps: [{?\n  *a\n  : actions/checkout@v4\n}]\n",
            )
        )
        self.assertTrue(
            find_unpinned(
                "x.yml",
                f"key: &a uses\nsteps:\n  - ?\n    *a\n    : actions/checkout@{pinned}\n",
            )
        )
        self.assertFalse(find_unpinned("x.yml", "steps:\n  - *action\n"))
        self.assertEqual(permission_writes("defaults: *p\n"), [])
        self.assertTrue(
            permission_writes(
                "key: &p permissions\njobs:\n  build:\n    ?\n      *p\n      :\n        contents: write\n"
            )
        )
        self.assertTrue(
            permission_writes(
                "key: &p permissions\njobs: {build: {?\n  *p\n  : {contents: write}}}\n"
            )
        )
        self.assertTrue(
            find_unpinned("x.yml", "steps:\n  - ? *a\n    : actions/checkout@v4\n")
        )
        self.assertTrue(
            permission_writes("jobs:\n  build:\n    ? *p\n    :\n      contents: write\n")
        )
        for properties in ("!!str", "&a !!str", "!!str &a"):
            self.assertTrue(
                find_unpinned(
                    "x.yml",
                    f"steps:\n  - ? {properties} uses\n    : actions/checkout@v4\n",
                )
            )
            self.assertTrue(
                permission_writes(f"? {properties} permissions\n: write-all\n")
            )

        # Ordinary block and flow mapping keys also accept repeated node properties.
        # Exercise both anchor/tag orders on the actual workflow keys, not only the
        # explicit-key form above.
        for properties in ("&a !!str", "!!str &a"):
            with self.subTest(properties=properties):
                self.assertTrue(
                    find_unpinned(
                        "x.yml",
                        f"steps:\n  - {properties} uses: actions/checkout@v4\n",
                    )
                )
                self.assertTrue(
                    permission_writes(
                        f"{properties} permissions:\n  contents: write\n"
                    )
                )
                self.assertTrue(
                    find_unpinned(
                        "x.yml",
                        f"steps: [{{{properties} uses: actions/checkout@v4}}]\n",
                    )
                )
                self.assertTrue(
                    permission_writes(
                        f"jobs: {{build: {{{properties} permissions: write-all}}}}\n"
                    )
                )
        self.assertTrue(
            find_unpinned(
                "x.yml", "steps:\n  - ?\n    !!str uses\n    : actions/checkout@v4\n"
            )
        )
        self.assertTrue(
            permission_writes("?\n  !!str permissions\n: write-all\n")
        )
        self.assertTrue(
            find_unpinned(
                "x.yml", "steps:\n  - &a\n    !!str\n    uses: actions/checkout@v4\n"
            )
        )
        self.assertTrue(
            permission_writes("permissions:\n  &p\n  !!str\n  contents: write\n")
        )
        self.assertTrue(
            find_unpinned("x.yml", "steps: [{? !!str uses : actions/checkout@v4}]\n")
        )
        self.assertTrue(
            permission_writes("jobs: {build: {? !!str permissions : write-all}}\n")
        )

    def test_quoted_explicit_keys_fail_closed(self) -> None:
        for quote in ('"', "'"):
            for properties in ("", "!!str "):
                with self.subTest(quote=quote, properties=properties):
                    self.assertTrue(
                        find_unpinned(
                            "x.yml",
                            f"steps:\n  - ? {properties}{quote}uses{quote}\n    : actions/checkout@v4\n",
                        )
                    )
                    self.assertTrue(
                        find_unpinned(
                            "x.yml",
                            f"steps: [{{? {properties}{quote}uses{quote} : actions/checkout@v4}}]\n",
                        )
                    )
                    self.assertTrue(
                        permission_writes(f"? {properties}{quote}permissions{quote}\n: write-all\n")
                    )
                    self.assertTrue(
                        permission_writes(
                            f"jobs: {{build: {{? {properties}{quote}permissions{quote} : write-all}}}}\n"
                        )
                    )

    def test_yaml_merge_keys_fail_closed(self) -> None:
        action_examples = (
            "steps:\n  - <<: *base\n",
            "steps: [{<<: *base}]\n",
            "steps:\n  - ? <<\n    : *base\n",
            "steps:\n  - !!merge <<: *base\n",
            "steps:\n  - !!merge '<<': *base\n",
            'steps: [{!!merge "<<" : *base}]\n',
            "steps:\n  - ? !!merge '<<' : *base\n",
            'steps: [{? !!merge "<<" : *base}]\n',
            "steps:\n  - ?\n    <<\n    : *base\n",
        )
        for workflow in action_examples:
            with self.subTest(workflow=workflow):
                self.assertTrue(find_unpinned("x.yml", workflow))

        permission_examples = (
            "jobs:\n  build:\n    <<: *base\n",
            "jobs: {build: {<<: *base}}\n",
            "jobs:\n  build:\n    ? <<\n    : *base\n",
            "jobs:\n  build:\n    !!merge <<: *base\n",
            "jobs:\n  build:\n    !!merge '<<': *base\n",
            'jobs: {build: {!!merge "<<" : *base}}\n',
            "jobs:\n  build:\n    ? !!merge '<<' : *base\n",
            'jobs: {build: {? !!merge "<<" : *base}}\n',
            "jobs:\n  build:\n    ?\n      <<\n    : *base\n",
        )
        for workflow in permission_examples:
            with self.subTest(workflow=workflow):
                self.assertTrue(permission_writes(workflow))

        self.assertFalse(find_unpinned("x.yml", "# <<: *base\n"))
        self.assertEqual(permission_writes("# <<: *base\n"), [])
        self.assertEqual(find_unpinned("x.yml", 'steps: [{"<<": *base}]\n'), [])
        self.assertEqual(
            permission_writes('jobs: {build: {"<<": *base}}\n'),
            [],
        )


    def test_explicit_key_properties_can_precede_the_key_on_a_new_line(self) -> None:
        action_examples = (
            "steps:\n  - ? !!str\n      uses\n    : actions/checkout@v4\n",
            "steps: [{? !!str\n  uses\n  : actions/checkout@v4}]\n",
        )
        for workflow in action_examples:
            with self.subTest(workflow=workflow):
                self.assertTrue(find_unpinned("x.yml", workflow))

        permission_examples = (
            "? !!str\n  permissions\n: write-all\n",
            "jobs: {build: {? !!str\n  permissions\n  : write-all}}\n",
        )
        for workflow in permission_examples:
            with self.subTest(workflow=workflow):
                self.assertTrue(permission_writes(workflow))

        merge_examples = (
            "steps:\n  - ? !!merge\n      <<\n    : *base\n",
            "steps: [{? !!merge\n  <<\n  : *base}]\n",
            "? !!merge\n  <<\n: *base\n",
            "jobs: {build: {? !!merge\n  <<\n  : *base}}\n",
        )
        for workflow in merge_examples:
            with self.subTest(workflow=workflow):
                self.assertTrue(find_unpinned("x.yml", workflow))
                self.assertTrue(permission_writes(workflow))


    def test_rust_cache_v2_uses_the_peeled_commit_sha(self) -> None:
        text = (WORKFLOWS / "ci.yml").read_text(encoding="utf-8")
        pinned = "uses: Swatinem/rust-cache@d1527c8f67ef9af357290475d4af4b0fab8f12e0 # v2"
        self.assertEqual(text.count(pinned), 2)
        self.assertNotIn(
            "Swatinem/rust-cache@e9d7b9f1e587218970671bac74e5511ed9506e6a",
            text,
        )


if __name__ == "__main__":
    unittest.main()
