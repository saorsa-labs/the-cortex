#!/usr/bin/env python3
"""Check a directory of compiled modules and print the package module names.

A file whose module is not one of this package's own modules is rejected.
The toolchain library must stay the one ``leanchecker`` loads for ``Init``.
"""

from __future__ import annotations

import pathlib
import re
import sys

SEGMENT = re.compile(r"[A-Za-z_][A-Za-z0-9_]*\Z")


def package_stem(stem: str) -> bool:
    return (
        stem in {"Band", "BandDiff", "Spec", "Weights", "WeightsDiff", "CheckDiff"}
        or stem.startswith("Band/")
        or stem.startswith("Weights/")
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


def has_newline(rel: str) -> bool:
    return "\n" in rel or "\r" in rel


def empty_segment(stem: str) -> bool:
    """`Band/.olean` has stem `Band/` and must not collapse to module `Band`."""
    return any(part == "" for part in stem.split("/"))


def dotted_segment(stem: str) -> bool:
    """`Band/A.B.olean` has stem segment `A.B`."""
    return any("." in part for part in stem.split("/"))


def bad_ident_segment(stem: str) -> bool:
    """Segments must be `[A-Za-z_][A-Za-z0-9_]*`."""
    return any(SEGMENT.fullmatch(part) is None for part in stem.split("/"))


def path_fault(rel: str) -> str | None:
    """A reason this relative path cannot name a module, if it has one."""
    if has_newline(rel):
        return f"newline in path: {rel}"
    kind = kind_of(rel)
    if not kind:
        return None
    stem = rel[: -len(kind)]
    if empty_segment(stem):
        return f"empty path segment: {rel}"
    if dotted_segment(stem):
        return f"dotted path segment: {rel}"
    if bad_ident_segment(stem):
        return f"bad path segment: {rel}"
    return None


def allowed(rel: str) -> bool:
    kind = kind_of(rel)
    if kind in {".olean.server", ".olean.private", ""}:
        return False
    if path_fault(rel):
        return False
    stem = rel[: -len(kind)]
    return package_stem(stem)


def module_of(rel: str) -> str | None:
    if not rel.endswith(".olean") or rel.endswith(".olean.hash"):
        return None
    if path_fault(rel):
        return None
    stem = rel[: -len(".olean")]
    parts = stem.split("/")
    if not parts or any(part == "" for part in parts):
        return None
    return ".".join(parts)


def problems(rels: list[str]) -> tuple[list[str], list[str]]:
    """Error lines and module names for these relative paths.

    An olean outside the package is recorded and the scan continues. A path
    fault or a duplicate module name is recorded and ends the scan.
    """
    errors: list[str] = []
    found: list[str] = []
    seen: dict[str, str] = {}
    for rel in rels:
        fault = path_fault(rel)
        if fault:
            errors.append(fault)
            return errors, found
        if not allowed(rel):
            errors.append(f"olean outside the package: {rel}")
            continue
        name = module_of(rel)
        if name is None:
            continue
        if name in seen:
            errors.append(f"duplicate module {name}")
            return errors, found
        seen[name] = rel
        found.append(name)
    if not errors and not found:
        errors.append("no package oleans in the artifact")
    return errors, found


def modules(root: pathlib.Path) -> list[str]:
    rels = []
    for path in sorted(root.rglob("*")):
        if path.is_file():
            rels.append(path.relative_to(root).as_posix())
    errors, found = problems(rels)
    if errors:
        for line in errors:
            print(line, file=sys.stderr)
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
