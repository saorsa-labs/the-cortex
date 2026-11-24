#!/usr/bin/env python3
"""Reject a lakefile that is not the expected package shape.

Extra targets, scripts, plugins, and compiler arguments are rejected.
The build must not be able to grow a kernel-skip flag or another root.
"""

from __future__ import annotations

import json
import pathlib
import subprocess
import sys
import tomllib

ROOT = pathlib.Path(__file__).resolve().parents[1]
EXPECTED = {
    "name": "cortex",
    "version": "0.1.0",
    "defaultTargets": ["Band", "banddiff", "Weights", "weightdiff", "checkdiff"],
    "leanOptions": {
        "pp": {"unicode": {"fun": True}},
        "relaxedAutoImplicit": False,
        "warningAsError": True,
    },
    "lean_lib": [
        {"name": "Spec", "srcDir": "trusted", "roots": ["Spec"]},
        {"name": "Band", "srcDir": "proofs"},
        {"name": "Weights", "srcDir": "proofs", "roots": ["Weights", "Weights.Checker", "Weights.CheckSound"]},
    ],
    "lean_exe": [
        {"name": "banddiff", "srcDir": "proofs", "root": "BandDiff"},
        {"name": "weightdiff", "srcDir": "proofs", "root": "WeightsDiff"},
        {"name": "checkdiff", "srcDir": "proofs", "root": "CheckDiff"},
    ],
}


def main() -> int:
    path = ROOT / "lakefile.toml"
    data = tomllib.loads(path.read_text(encoding="utf-8"))
    if data != EXPECTED:
        print("lakefile.toml is not the expected shape", file=sys.stderr)
        print(f"got: {data}", file=sys.stderr)
        return 1
    toolchain = (ROOT / "lean-toolchain").read_text(encoding="utf-8").strip()
    if toolchain != "leanprover/lean4:v4.36.0":
        print(f"lean-toolchain is {toolchain!r}", file=sys.stderr)
        return 1
    if (ROOT / "lakefile.lean").exists():
        print("lakefile.lean is not allowed", file=sys.stderr)
        return 1
    manifest = json.loads((ROOT / "lake-manifest.json").read_text(encoding="utf-8"))
    expected_manifest = {
        "version": "1.3.0",
        "packagesDir": ".lake/packages",
        "packages": [],
        "name": "cortex",
        "lakeDir": ".lake",
        "fixedToolchain": False,
    }
    if manifest != expected_manifest:
        print("lake-manifest.json is not the expected pin", file=sys.stderr)
        print(f"got: {manifest}", file=sys.stderr)
        return 1
    tracked = subprocess.check_output(["git", "ls-files"], cwd=ROOT, text=True)
    compiled = [
        line
        for line in tracked.splitlines()
        if line.endswith(".olean")
        or line.endswith(".ilean")
        or line == ".lake"
        or line.startswith(".lake/")
    ]
    if compiled:
        print("compiled files are tracked:", file=sys.stderr)
        for line in compiled:
            print(line, file=sys.stderr)
        return 1
    print("lakefile.toml matches the expected shape")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
