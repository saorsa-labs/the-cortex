#!/usr/bin/env python3
"""The Verus escape fixtures live in tools/verus_scan. This runs them."""

from __future__ import annotations

import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]


def main() -> int:
    return subprocess.call(
        [
            "cargo",
            "test",
            "--manifest-path",
            str(ROOT / "tools" / "verus_scan" / "Cargo.toml"),
            "--locked",
        ]
    )


if __name__ == "__main__":
    raise SystemExit(main())
