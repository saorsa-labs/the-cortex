#!/usr/bin/env python3
"""The committed JSON fixtures: one good file, and three that must fail."""

from __future__ import annotations

import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
CHECK = ROOT / "scripts" / "check_verus_json.py"
FIX = ROOT / "scripts" / "fixtures" / "verus_json"


def run(name: str) -> int:
    return subprocess.call([sys.executable, str(CHECK), str(FIX / name)])


def main() -> int:
    if run("good.json") != 0:
        print("good JSON was rejected", file=sys.stderr)
        return 1
    for name in ("verified_zero.json", "missing_name.json", "extra_error.json"):
        if run(name) == 0:
            print(f"{name} was accepted", file=sys.stderr)
            return 1
    print("JSON fixtures behaved")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
