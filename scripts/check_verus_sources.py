#!/usr/bin/env python3
"""Run the narrow scanner on verified/src. This is not a regex scan."""

from __future__ import annotations

import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]


def main() -> int:
    cmd = [
        "cargo",
        "run",
        "--quiet",
        "--manifest-path",
        str(ROOT / "tools" / "verus_scan" / "Cargo.toml"),
        "--locked",
        "--",
        str(ROOT / "verified" / "src"),
    ]
    return subprocess.call(cmd)


if __name__ == "__main__":
    raise SystemExit(main())
