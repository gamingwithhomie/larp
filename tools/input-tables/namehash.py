"""The title's hash of a name, shared by the scripts of this folder.

The same hash as ``crates/larp-hle/src/namehash.rs``: ``joaat`` folds the name to lower case
first (``namehash::joaat``), ``ignore_case=False`` hashes it as written
(``namehash::joaat_as_written``).
"""

from __future__ import annotations


def joaat(name: str, ignore_case: bool = True) -> int:
    """The title's hash of a name (``namehash::joaat`` / ``joaat_as_written``)."""
    h = 0
    for b in (name.lower() if ignore_case else name).encode("utf-8"):
        h = (h + b) & 0xFFFFFFFF
        h = (h + (h << 10)) & 0xFFFFFFFF
        h ^= h >> 6
    h = (h + (h << 3)) & 0xFFFFFFFF
    h ^= h >> 11
    return (h + (h << 15)) & 0xFFFFFFFF
