#!/usr/bin/env python3
"""Check Verus JSON from its own file.

Requires verification-results.success, errors == 0, and verified equal to
trusted/verus-verified-count.txt. The band_core names that are exec or proof
functions with bodies must equal trusted/verus-functions.txt. Spec functions,
constants, and bodiless trait methods are listed in trusted/verus-nonproof.txt
and are not part of that set. Any other band_core name fails.
"""

from __future__ import annotations

import json
import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
PROOF = ROOT / "trusted" / "verus-functions.txt"
NONPROOF = ROOT / "trusted" / "verus-nonproof.txt"
COUNT = ROOT / "trusted" / "verus-verified-count.txt"


def names(path: pathlib.Path) -> list[str]:
    return [line for line in path.read_text(encoding="utf-8").splitlines() if line.strip()]


def load(path: pathlib.Path) -> dict:
    text = path.read_text(encoding="utf-8")
    start = text.find("{")
    if start < 0:
        raise ValueError("no JSON object in the Verus output file")
    for line in text[:start].splitlines():
        if "errors" in line and "0 errors" not in line:
            raise ValueError(f"dependency reported errors: {line}")
    data, end = json.JSONDecoder().raw_decode(text[start:])
    if text[start + end :].strip():
        raise ValueError("extra data after the Verus JSON object")
    return data


def check(data: dict) -> None:
    results = data["verification-results"]
    if results.get("success") is not True:
        raise ValueError(f"success is {results.get('success')!r}")
    if results.get("errors") != 0:
        raise ValueError(f"errors is {results.get('errors')!r}")
    expected_count = int(COUNT.read_text(encoding="utf-8").strip())
    if results.get("verified") != expected_count:
        raise ValueError(f"verified is {results.get('verified')!r}, pinned {expected_count}")
    if results.get("encountered-error") or results.get("encountered-vir-error"):
        raise ValueError(f"verification-results {results}")
    if results.get("is-verifying-entire-crate") is not True:
        raise ValueError("Verus did not verify the entire crate")
    details = data["func-details"]
    found = {name for name in details if name.startswith("band_core::")}
    for name in found:
        notes = details[name].get("failed_proof_notes") or []
        if notes:
            raise ValueError(f"{name} has failed proof notes")
    proof = set(names(PROOF))
    nonproof = set(names(NONPROOF))
    if found & proof != proof:
        raise ValueError(f"missing proof names {sorted(proof - found)}")
    extra = found - proof - nonproof
    if extra:
        raise ValueError(f"unexpected band_core names {sorted(extra)}")
    if proof & nonproof:
        raise ValueError(f"name is both proof and nonproof {sorted(proof & nonproof)}")


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: check_verus_json.py <results.json>", file=sys.stderr)
        return 2
    try:
        check(load(pathlib.Path(sys.argv[1])))
    except (OSError, ValueError, KeyError, json.JSONDecodeError) as err:
        print(err, file=sys.stderr)
        return 1
    print(f"verus json matched {len(names(PROOF))} proof functions, verified {COUNT.read_text().strip()}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
