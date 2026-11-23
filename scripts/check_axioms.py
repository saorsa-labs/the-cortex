#!/usr/bin/env python3
"""Accept only Lean's standard axioms in a ``#print axioms`` log."""

from __future__ import annotations

import re
import sys

ALLOWED = {"propext", "Classical.choice", "Quot.sound"}
REQUIRED = [
    "Band.bandPick_sound",
    "Band.bandPick_nil",
    "Band.bandPick_fields",
    "Band.bandPick_noPolicy",
    "Band.bandPick_flatPolicy",
    "Band.bandPick_ruleChoice",
    "Band.bandPick_negMargin",
    "Band.bandPickCounted_eq",
    "Band.bandPickCounted_calls_none",
    "Band.bandPickCounted_calls_some",
    "Band.sub_le_saturatingSub",
    "Band.i64_eligible_iff",
]
LINE = re.compile(
    r"^'(?P<name>[^']+)' (?P<body>depends on axioms: \[(?P<axioms>.*)\]|does not depend on any axioms)\s*$"
)


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: check_axioms.py <log>", file=sys.stderr)
        return 2
    text = open(sys.argv[1], encoding="utf-8").read()
    found: dict[str, set[str]] = {}
    for raw in text.splitlines():
        match = LINE.match(raw.strip())
        if not match:
            continue
        name = match.group("name")
        if match.group("axioms") is None:
            found[name] = set()
        else:
            inner = match.group("axioms").strip()
            found[name] = set() if not inner else {part.strip() for part in inner.split(",")}
    missing = [name for name in REQUIRED if name not in found]
    if missing:
        print("missing axiom reports:", ", ".join(missing), file=sys.stderr)
        return 1
    failed = False
    for name in REQUIRED:
        extra = found[name] - ALLOWED
        print(f"{name}: {sorted(found[name]) if found[name] else 'none'}")
        if extra:
            print(f"  unexpected axioms: {sorted(extra)}", file=sys.stderr)
            failed = True
    return 1 if failed else 0


if __name__ == "__main__":
    raise SystemExit(main())
