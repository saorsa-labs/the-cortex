#!/usr/bin/env python3
"""Require the pinned Verus count and the pinned trial_watch names.

The verifier writes a JSON object. Cargo prints lines around it. This reads
that object and compares it with ``verified-trial/proved.txt``.
"""

from __future__ import annotations

import json
import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
PIN = ROOT / "verified-trial" / "proved.txt"


def load_pin() -> tuple[int, list[str]]:
    lines = [line.strip() for line in PIN.read_text(encoding="utf-8").splitlines() if line.strip()]
    if not lines or not lines[0].startswith("verified "):
        raise SystemExit(f"{PIN}: first line must be 'verified N'")
    count = int(lines[0].split()[1])
    names = lines[1:]
    if names != sorted(names):
        raise SystemExit(f"{PIN}: names are not sorted")
    return count, names


def load_report(path: pathlib.Path) -> dict:
    text = path.read_text(encoding="utf-8", errors="replace")
    start = text.find("{")
    end = text.rfind("}")
    if start < 0 or end < start:
        raise SystemExit(f"{path}: no verification JSON")
    return json.loads(text[start : end + 1])


def main() -> int:
    if len(sys.argv) != 2:
        raise SystemExit("usage: check_verus_proved.py <verus-output>")
    expected_count, expected_names = load_pin()
    report = load_report(pathlib.Path(sys.argv[1]))
    results = report.get("verification-results")
    if not isinstance(results, dict):
        raise SystemExit("verification JSON has no verification-results")
    verified = results.get("verified")
    errors = results.get("errors")
    if verified != expected_count or errors != 0 or results.get("success") is not True:
        raise SystemExit(
            f"Verus reported verified {verified}, errors {errors}; pinned verified {expected_count}, errors 0"
        )
    details = report.get("func-details")
    if not isinstance(details, dict):
        raise SystemExit("verification JSON has no func-details")
    got = sorted(name for name in details if name.startswith("trial_watch::"))
    if got != expected_names:
        missing = [name for name in expected_names if name not in got]
        extra = [name for name in got if name not in expected_names]
        raise SystemExit(f"trial_watch names differ; missing {missing}; extra {extra}")
    print(f"Verus verified {verified} items; pinned trial_watch names match")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
