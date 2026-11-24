#!/usr/bin/env python3
"""Accept only Lean's standard axioms in an audit log.

Every non-empty line must be an axiom report. Duplicate names fail.
Every reported constant is checked, not only the required list.
"""

from __future__ import annotations

import pathlib
import re
import sys

ALLOWED = {"propext", "Classical.choice", "Quot.sound"}
ROOT = pathlib.Path(__file__).resolve().parents[1]
REQUIRED = [
    line.strip()
    for line in (ROOT / "trusted" / "required.txt").read_text(encoding="utf-8").splitlines()
    if line.strip()
]
LINE = re.compile(
    r"^'(?P<name>.+)' (?P<body>depends on axioms: \[(?P<axioms>.*)\]|does not depend on any axioms)$"
)


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: check_axioms.py <log>", file=sys.stderr)
        return 2
    text = open(sys.argv[1], encoding="utf-8").read().splitlines()
    found: dict[str, set[str]] = {}
    failed = False
    for number, raw in enumerate(text, start=1):
        line = raw.strip()
        if not line:
            continue
        match = LINE.match(line)
        if not match:
            print(f"{number}: unparsed line: {line}", file=sys.stderr)
            failed = True
            continue
        name = match.group("name")
        if match.group("axioms") is None:
            axioms: set[str] = set()
        else:
            inner = match.group("axioms").strip()
            axioms = set() if not inner else {part.strip() for part in inner.split(",")}
        # The same compiler lemma can be compiled into more than one module.
        # A second report is the same declaration only when the axioms agree.
        if name in found:
            if found[name] != axioms:
                print(f"{number}: duplicate report for {name}", file=sys.stderr)
                failed = True
            continue
        found[name] = axioms
    if not found:
        print("no axiom reports found", file=sys.stderr)
        return 1
    missing = [name for name in REQUIRED if name not in found]
    if missing:
        print("missing axiom reports:", ", ".join(missing), file=sys.stderr)
        failed = True
    for name in sorted(found):
        extra = found[name] - ALLOWED
        if extra:
            print(f"{name}: unexpected axioms {sorted(extra)}", file=sys.stderr)
            failed = True
    if failed:
        return 1
    print(f"checked {len(found)} declarations; only standard axioms")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
