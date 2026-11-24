#!/usr/bin/env python3
"""Require the pinned Verus count and zero errors in a verify log."""

from __future__ import annotations

import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
PIN = ROOT / "trusted" / "verus-verified.txt"
MARKER = "verification results::"


def parse_line(line: str) -> tuple[int, int] | None:
    if MARKER not in line:
        return None
    rest = line.split(MARKER, 1)[1].strip()
    verified, sep, tail = rest.partition(" verified, ")
    if sep == "":
        raise SystemExit(f"unparsed verification line: {line}")
    errors, sep, _ = tail.partition(" errors")
    if sep == "":
        raise SystemExit(f"unparsed verification line: {line}")
    return int(verified), int(errors)


def main() -> int:
    expected = int(PIN.read_text(encoding="utf-8").strip())
    path = pathlib.Path(sys.argv[1]) if len(sys.argv) == 2 else None
    text = path.read_text(encoding="utf-8") if path else sys.stdin.read()
    rows = []
    for line in text.splitlines():
        parsed = parse_line(line)
        if parsed is not None:
            rows.append(parsed)
    if not rows:
        print("no verification results in the Verus log", file=sys.stderr)
        return 1
    for verified, errors in rows:
        if errors != 0:
            print(f"Verus reported {errors} errors", file=sys.stderr)
            return 1
    if expected not in {verified for verified, _ in rows}:
        print(
            f"pinned count {expected} not in {[verified for verified, _ in rows]}",
            file=sys.stderr,
        )
        return 1
    print(f"verus count {expected} verified, 0 errors")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
