#!/usr/bin/env python3
"""Hostile inputs for the Verus source scan. This file is a test."""

from __future__ import annotations

import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))

import check_verus_sources as scan


def fails(text: str) -> bool:
    return bool(scan.scan_text(text, "hostile.rs"))


def ok(text: str) -> bool:
    return scan.scan_text(text, "hostile.rs") == []


def main() -> int:
    cases = [
        (
            "raw string does not hide a later escape",
            fails('verus! { fn f() {} }\nr#"""#; assume(false); // "'),
        ),
        (
            "nested block comment does not hide a later escape",
            fails('verus! { fn f() {} }\n/* /* */ " */ assume(false); // "'),
        ),
        (
            "an escape inside a nested comment is not code",
            ok("verus! {\nfn f() {\n/* outer /* inner assume(false); */ still */\n}\n}\n"),
        ),
        (
            "verus_cfg is rejected",
            fails('#[cfg(verus_only)]\nverus! { fn f() {} }\n'),
        ),
        (
            "verus_keep_ghost is rejected",
            fails('#[cfg(verus_keep_ghost)]\nfn hidden() {}\nverus! { fn f() {} }\n'),
        ),
        (
            "external_body is rejected",
            fails('verus! {\n#[verifier::external_body]\nfn f() {}\n}\n'),
        ),
        (
            "parenthesised external is rejected",
            fails('verus! {\n#[verifier(external)]\nfn f() {}\n}\n'),
        ),
        (
            "external_fn_specification is rejected",
            fails("verus! {\nfn f() { let _ = external_fn_specification; }\n}\n"),
        ),
        (
            "external_type_specification is rejected",
            fails("verus! {\n#[verifier::external_type_specification]\nfn f() {}\n}\n"),
        ),
        (
            "include! is rejected",
            fails('verus! { fn f() { include!("other.rs"); } }\n'),
        ),
        (
            "include_str! is rejected",
            fails('verus! { fn f() { let _ = include_str!("other.rs"); } }\n'),
        ),
        (
            "path attribute is rejected",
            fails('#[path = "hidden.rs"]\nmod hidden;\nverus! { fn f() {} }\n'),
        ),
        (
            "a function outside verus! is rejected",
            fails("fn cheat() { let _ = 1; }\nverus! { fn f() {} }\n"),
        ),
        (
            "an escape inside an ordinary string is not code",
            ok('verus! {\nfn f() {\nlet _ = "assume(false)";\n}\n}\n'),
        ),
        (
            "a unicode character literal does not swallow the next line",
            fails('verus! {\nfn f() {\nlet _ = \'\\u{61}\';\nassume(false);\n}\n}\n'),
        ),
        (
            "an unclosed string is an error",
            fails('verus! { fn f() { let _ = "oops; } }\n'),
        ),
        (
            "an unclosed block comment is an error",
            fails("verus! { fn f() { /* never closed } }\n"),
        ),
    ]
    failed = False
    for name, passed in cases:
        if not passed:
            print(f"failed: {name}")
            failed = True
    root = scan.ROOT / "verified"
    for path in sorted(root.rglob("*.rs")):
        failures = scan.scan_text(path.read_text(), str(path.relative_to(scan.ROOT)))
        if failures:
            print("real source failed the scan:")
            print("\n".join(failures))
            failed = True
    if failed:
        return 1
    print(f"hostile Verus scan tests passed ({len(cases)} cases)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
