#!/usr/bin/env python3
"""The module list must fail closed, including on extra olean parts."""

from __future__ import annotations

import pathlib
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
import check_artifact
SCRIPT = ROOT / "scripts" / "check_artifact.py"


def run(root: pathlib.Path) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [sys.executable, str(SCRIPT), str(root)],
        text=True,
        capture_output=True,
        check=False,
    )


def main() -> int:
    with tempfile.TemporaryDirectory() as tmp:
        base = pathlib.Path(tmp)
        planted = base / "planted"
        (planted / "Init").mkdir(parents=True)
        (planted / "Init" / "Backdoor.olean").write_bytes(b"")
        rejected = run(planted)
        if rejected.returncode == 0:
            print("planted Init olean was accepted", file=sys.stderr)
            return 1
        part = base / "part"
        (part / "Band").mkdir(parents=True)
        (part / "Band" / "X.olean.server").write_bytes(b"")
        (part / "Band" / "X.olean.private").write_bytes(b"")
        rejected = run(part)
        if rejected.returncode == 0 or "outside the package" not in rejected.stderr:
            print(rejected.stderr, file=sys.stderr)
            print("extra olean part was accepted", file=sys.stderr)
            return 1
        plain = base / "plain"
        (plain / "Band").mkdir(parents=True)
        (plain / "Band.olean").write_bytes(b"")
        (plain / "Band.ilean").write_bytes(b"")
        (plain / "Band.olean.hash").write_bytes(b"")
        (plain / "Band.trace").write_bytes(b"")
        accepted = run(plain)
        if accepted.returncode != 0 or accepted.stdout.strip() != "Band":
            print(accepted.stdout, accepted.stderr, file=sys.stderr)
            print("a plain package olean was rejected", file=sys.stderr)
            return 1
        dotted = base / "dotted"
        (dotted / "Band").mkdir(parents=True)
        (dotted / "Band.olean").write_bytes(b"")
        (dotted / "Band" / ".olean").write_bytes(b"")
        rejected = run(dotted)
        if rejected.returncode == 0 or "empty path segment: Band/.olean" not in rejected.stderr:
            print(rejected.stdout, rejected.stderr, file=sys.stderr)
            print("empty path segment was accepted", file=sys.stderr)
            return 1
        dot = base / "dotname"
        (dot / "Band").mkdir(parents=True)
        (dot / "Band.olean").write_bytes(b"")
        (dot / "Band" / "A.B.olean").write_bytes(b"")
        rejected = run(dot)
        if rejected.returncode == 0 or "dotted path segment: Band/A.B.olean" not in rejected.stderr:
            print(rejected.stdout, rejected.stderr, file=sys.stderr)
            print("dotted path segment was accepted", file=sys.stderr)
            return 1
        newline = base / "newline"
        (newline / "Band").mkdir(parents=True)
        (newline / "Band.olean").write_bytes(b"")
        (newline / "Band" / "a\nb.olean").write_bytes(b"")
        rejected = run(newline)
        if rejected.returncode == 0 or "newline in path:" not in rejected.stderr:
            print(rejected.stdout, rejected.stderr, file=sys.stderr)
            print("newline in a filename was accepted", file=sys.stderr)
            return 1
        errors, _found = check_artifact.problems(
            ["Band.olean", "Band/Dup.olean", "Band/Dup.olean"]
        )
        if errors != ["duplicate module Band.Dup"]:
            print(errors, file=sys.stderr)
            print("duplicate module name was accepted", file=sys.stderr)
            return 1
        for label, name, message in (
            ("space", "foo bar.olean", "bad path segment: Band/foo bar.olean"),
            ("tab", "a\tb.olean", "bad path segment: Band/a\tb.olean"),
            ("guillemet", "«x».olean", "bad path segment: Band/«x».olean"),
            ("backslash", "a\\b.olean", "bad path segment: Band/a\\b.olean"),
            ("leading hyphen", "-x.olean", "bad path segment: Band/-x.olean"),
        ):
            here = base / label
            (here / "Band").mkdir(parents=True)
            (here / "Band.olean").write_bytes(b"")
            (here / "Band" / name).write_bytes(b"")
            rejected = run(here)
            if rejected.returncode == 0 or message not in rejected.stderr:
                print(rejected.stdout, rejected.stderr, file=sys.stderr)
                print(f"{label} path segment was accepted", file=sys.stderr)
                return 1
    print("artifact module list rejects planted and extra parts")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
