#!/usr/bin/env python3
"""Check a directory of compiled modules and print the package module names.

A file whose module is not one of this package's own modules is rejected.
The toolchain library must stay the one ``leanchecker`` loads for ``Init``.
"""

from __future__ import annotations

import pathlib
import sys


def package_stem(stem: str) -> bool:
    return (
        stem in {"Band", "BandDiff", "TrialWatch", "TrialWatchDiff", "Spec"}
        or stem.startswith("Band/")
        or stem.startswith("TrialWatch/")
    )


def kind_of(rel: str) -> str:
    """Lake writes one `.olean` plus these siblings. Extra parts are rejected."""
    for suffix in (
        ".olean.server",
        ".olean.private",
        ".olean.hash",
        ".ilean.hash",
        ".trace",
        ".ilean",
        ".olean",
    ):
        if rel.endswith(suffix):
            return suffix
    return ""


def empty_segment(stem: str) -> bool:
    """`Band/.olean` has stem `Band/` and must not collapse to module `Band`."""
    return any(part == "" for part in stem.split("/"))


def allowed(rel: str) -> bool:
    kind = kind_of(rel)
    if kind in {".olean.server", ".olean.private", ""}:
        return False
    stem = rel[: -len(kind)]
    if empty_segment(stem):
        return False
    return package_stem(stem)


def module_of(rel: str) -> str | None:
    if not rel.endswith(".olean") or rel.endswith(".olean.hash"):
        return None
    stem = rel[: -len(".olean")]
    parts = stem.split("/")
    if not parts or any(part == "" for part in parts):
        return None
    return ".".join(parts)


def modules(root: pathlib.Path) -> list[str]:
    bad: list[str] = []
    found: list[str] = []
    for path in sorted(root.rglob("*")):
        if not path.is_file():
            continue
        rel = path.relative_to(root).as_posix()
        kind = kind_of(rel)
        stem = rel[: -len(kind)] if kind else rel
        if kind and empty_segment(stem):
            print(f"empty path segment: {rel}", file=sys.stderr)
            raise SystemExit(1)
        if not allowed(rel):
            bad.append(rel)
            continue
        name = module_of(rel)
        if name is not None:
            found.append(name)
    if bad:
        for rel in bad:
            print(f"olean outside the package: {rel}", file=sys.stderr)
        raise SystemExit(1)
    if not found:
        print("no package oleans in the artifact", file=sys.stderr)
        raise SystemExit(1)
    return found


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: check_artifact.py <directory>", file=sys.stderr)
        return 2
    for name in modules(pathlib.Path(sys.argv[1])):
        print(name)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
