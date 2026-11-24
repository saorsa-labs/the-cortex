#!/usr/bin/env python3
"""Require the pinned band_core function names in Verus's JSON output."""

from __future__ import annotations

import json
import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
PIN = ROOT / "trusted" / "verus-functions.txt"


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: check_verus_json.py <results.json>", file=sys.stderr)
        return 2
    text = pathlib.Path(sys.argv[1]).read_text(encoding="utf-8")
    start = text.find("{")
    if start < 0:
        print("no JSON object in the Verus output file", file=sys.stderr)
        return 1
    for line in text[:start].splitlines():
        if "errors" in line and "0 errors" not in line:
            print(f"dependency reported errors: {line}", file=sys.stderr)
            return 1
    try:
        data, end = json.JSONDecoder().raw_decode(text[start:])
    except json.JSONDecodeError as err:
        print(f"Verus JSON did not parse: {err}", file=sys.stderr)
        return 1
    if text[start + end :].strip():
        print("extra data after the Verus JSON object", file=sys.stderr)
        return 1
    results = data["verification-results"]
    if results.get("success") is not True or results.get("errors") != 0:
        print(f"verification-results {results}", file=sys.stderr)
        return 1
    if results.get("encountered-error") or results.get("encountered-vir-error"):
        print(f"verification-results {results}", file=sys.stderr)
        return 1
    if results.get("is-verifying-entire-crate") is not True:
        print("Verus did not verify the entire crate", file=sys.stderr)
        return 1
    details = data["func-details"]
    found = sorted(name for name in details if name.startswith("band_core::"))
    for name in found:
        notes = details[name].get("failed_proof_notes") or []
        if notes:
            print(f"{name} has failed proof notes", file=sys.stderr)
            return 1
    expected = [line for line in PIN.read_text(encoding="utf-8").splitlines() if line.strip()]
    if found != expected:
        missing = sorted(set(expected) - set(found))
        extra = sorted(set(found) - set(expected))
        print(f"missing {missing}", file=sys.stderr)
        print(f"extra {extra}", file=sys.stderr)
        return 1
    print(f"verus json matched {len(found)} band_core functions")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
