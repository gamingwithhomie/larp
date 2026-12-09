#!/usr/bin/env python3
"""Generate a sha256sum-compatible manifest for flat GitHub release assets."""

import argparse
from hashlib import sha256
from pathlib import Path
import sys


MANIFEST_NAME = "SHA256SUMS.txt"
CHUNK_SIZE = 1024 * 1024
WINDOWS_INVALID_CHARS = frozenset('<>:"/\\|?*')
WINDOWS_RESERVED_NAMES = {"CON", "PRN", "AUX", "NUL"} | {
    f"{prefix}{number}"
    for prefix in ("COM", "LPT")
    for number in range(1, 10)
}


def is_safe_asset_name(name: str) -> bool:
    """Only accept flat filenames that are safe to verify in Windows PowerShell."""
    if not name or name in {".", ".."} or name != name.rstrip(" ."):
        return False
    if any(ord(char) < 32 or char in WINDOWS_INVALID_CHARS for char in name):
        return False
    return name.split(".", 1)[0].upper() not in WINDOWS_RESERVED_NAMES


def generate_manifest(asset_directory: Path) -> Path:
    root = asset_directory.resolve(strict=True)
    if not root.is_dir():
        raise ValueError(f"Asset directory is not a directory: {root}")

    assets = sorted(
        path for path in root.iterdir()
        if path.is_file() and path.name.casefold() != MANIFEST_NAME.casefold()
    )
    if not assets:
        raise ValueError(f"No release assets found in {root}")

    lines = []
    for path in assets:
        name = path.name
        if path.is_symlink():
            raise ValueError(f"Symlink release asset is not supported: {name!r}")
        if not is_safe_asset_name(name):
            raise ValueError(f"Unsupported release asset filename: {name!r}")

        digest = sha256()
        with path.open("rb") as stream:
            for chunk in iter(lambda: stream.read(CHUNK_SIZE), b""):
                digest.update(chunk)
        lines.append(f"{digest.hexdigest()}  {name}")

    manifest = root / MANIFEST_NAME
    with manifest.open("w", encoding="utf-8", newline="\n") as stream:
        stream.write("\n".join(lines) + "\n")
    return manifest


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("asset_directory", type=Path, help="directory containing downloaded release assets")
    args = parser.parse_args(argv)

    try:
        manifest = generate_manifest(args.asset_directory)
    except (OSError, ValueError) as error:
        print(f"::error::{error}", file=sys.stderr)
        return 1

    entries = sum(1 for line in manifest.read_text(encoding="utf-8").splitlines() if line)
    print(f"Generated {manifest.name} for {entries} release asset(s).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())