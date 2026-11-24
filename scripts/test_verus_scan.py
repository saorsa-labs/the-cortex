#!/usr/bin/env python3
"""The Verus scanner catches raw strings and the trust escapes they must not hide."""

import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import check_verus_sources as scan


def findings(text: str) -> list[str]:
    stripped, raw_at = scan.strip_rust(text)
    found: list[str] = []
    for start in raw_at:
        found.append("raw string")
    for match in scan.TOKEN.finditer(stripped):
        found.append(match.group(0))
    return found


def expect(label: str, text: str, needles: list[str]) -> None:
    got = findings(text)
    for needle in needles:
        if not any(needle in item for item in got):
            raise SystemExit(f"{label}: missing {needle} in {got}")


def expect_clean(label: str, text: str) -> None:
    got = findings(text)
    if got:
        raise SystemExit(f"{label}: unexpected {got}")


expect_clean("ordinary function", "fn step() -> u64 { 0 }\n")
expect_clean("ordinary string hides its text", 'fn s() { let _ = "assume"; }\n')
expect_clean("comment hides its text", "// assume\nfn step() {}\n")
expect("raw string", 'fn s() { let _ = r#"assume"#; }\n', ["raw string"])
expect("hashed raw string", 'fn s() { let _ = r##"axiom fn"##; }\n', ["raw string"])
expect(
    "raw string does not hide the next item",
    'fn s() { let _ = r#" "#; }\naxiom fn hidden();\n',
    ["raw string", "axiom"],
)
expect("paren external body", "#[verifier(external_body)]\nfn f() {}\n", ["external_body"])
expect("spaced paren external", "#[ verifier ( external ) ]\nfn f() {}\n", ["external"])
expect("colon external body", "#[verifier::external_body]\nfn f() {}\n", ["external_body"])
expect("axiom fn", "axiom fn marker();\n", ["axiom"])
expect("assume", "fn f() { assume(true); }\n", ["assume"])
expect("admit", "fn f() { admit(); }\n", ["admit"])
print("verus scan catches raw strings, external_body, and axiom")
