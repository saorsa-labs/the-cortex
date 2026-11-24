#!/usr/bin/env python3
"""Hostile inputs for the Lean source scan. These strings are not project files."""

from __future__ import annotations

import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import check_lean_sources as scan


def hits(src: str) -> list[str]:
    stripped = scan.strip_lean(src)
    found = [m.group(0) for m in scan.TOKEN.finditer(stripped)]
    found += [m.group(0) for m in scan.EXEC.finditer(stripped)]
    found += [m.group(0) for m in scan.META.finditer(stripped)]
    return found


def expect(name: str, src: str, needles: list[str]) -> None:
    got = hits(src)
    missing = [n for n in needles if n not in got]
    if missing:
        raise SystemExit(f"{name}: missing {missing} in {got}\n---\n{scan.strip_lean(src)}")


def expect_clean(name: str, src: str) -> None:
    got = hits(src)
    if got:
        raise SystemExit(f"{name}: unexpected {got}")


def main() -> None:
    expect(
        "nested braces",
        'def s := s!"{ let _ : Nat := { id := 0 }; let _ := \'"\'; 0 }"\n'
        "theorem bad : False := sorry\n",
        ["sorry"],
    )
    expect(
        "prime then quote",
        "def g : Nat := f'\"'\"\nset_option debug.skipKernelTC true in\ntheorem bad : False := sorry\n",
        ["debug.skipKernelTC", "sorry"],
    )
    expect(
        "f interpolation",
        'def s := f!"{ \'"\' }"\ntheorem bad : False := sorry\n',
        ["sorry"],
    )
    expect_clean("m string hides its contents", 'def s := m!"{ sorry }"\n')
    expect(
        "raw string does not hide the next command",
        'def s := r#"a"b"#\ntheorem bad : False := sorry\n',
        ["sorry"],
    )
    expect_clean("raw string hides its own text", 'def s := r#"sorry"#\ndef ok := 1\n')
    try:
        scan.strip_lean('@[\u00abimplemented_by\u00bb realImpl]\ndef ok := 1\n')
    except SystemExit:
        pass
    else:
        raise SystemExit("guillemet attribute was accepted")
    expect("eval", "def ok := 1\n#eval ok\n", ["#eval"])
    expect("eval bang", "#eval! id 1\n", ["#eval"])
    expect("exit", "#exit\n", ["#exit"])
    expect("trace", "def ok := dbg_trace \"hi\"; 1\n", ["dbg_trace"])
    expect_clean("character quote", "def ch := '\"'\ndef ok := 1\n")
    expect_clean("print axioms is not execution", "#print axioms Band.bandPick_sound\n")
    for module in ("Lake", "Std", "Std.Tactic.BVDecide", "Lean"):
        if scan.allowed_import(pathlib.Path("proofs/Band/Basic.lean"), module):
            raise SystemExit(f"proofs accepted import {module}")
    for module in ("Init", "Init.Data.Nat", "Band", "Band.Basic", "BandDiff", "Spec"):
        if not scan.allowed_import(pathlib.Path("proofs/Band/Basic.lean"), module):
            raise SystemExit(f"proofs rejected import {module}")
    if scan.allowed_import(pathlib.Path("trusted/ReplayCheck.lean"), "Lake"):
        raise SystemExit("trusted checker accepted Lake")
    if scan.allowed_import(pathlib.Path("trusted/ReplayCheck.lean"), "Std"):
        raise SystemExit("trusted checker accepted Std")
    if not scan.allowed_import(pathlib.Path("trusted/ReplayCheck.lean"), "Lean.Replay"):
        raise SystemExit("trusted checker rejected Lean.Replay")
    if not scan.allowed_import(pathlib.Path("trusted/ReplayCheck.lean"), "trusted.Statements"):
        raise SystemExit("trusted checker rejected the pinned statements")
    if not scan.allowed_import(pathlib.Path("trusted/Statements.lean"), "Lean"):
        raise SystemExit("statement file rejected Lean")
    if scan.allowed_import(pathlib.Path("trusted/Statements.lean"), "Lean.Elab"):
        raise SystemExit("statement file accepted an elaborator import")
    if scan.allowed_import(pathlib.Path("trusted/Other.lean"), "Lean"):
        raise SystemExit("a second trusted file was exempted")
    expect(
        "prime after a number",
        "def g := f 2'\"'\ntheorem bad : False := sorry\n",
        ["sorry"],
    )
    expect(
        "prime after a character",
        "def g := h 'a''\"'\ntheorem bad : False := sorry\n",
        ["sorry"],
    )
    expect(
        "prime after bang",
        "def g := f!'\"'\"\ntheorem bad : False := sorry\n",
        ["sorry"],
    )
    expect(
        "prime after question",
        "def g := f?'\"'\"\ntheorem bad : False := sorry\n",
        ["sorry"],
    )
    expect(
        "bang raw is an identifier",
        'def g := f!r"\\""\ntheorem bad : False := sorry\n',
        ["sorry"],
    )
    expect(
        "spaced interpolation",
        'def s := s! "{ sorry }"\n',
        ["sorry"],
    )
    expect(
        "panic is not interpolated",
        'def s := panic!"{/-"\ntheorem bad : False := sorry\n',
        ["sorry"],
    )
    for word in (
        "command_elab", "term_elab", "tactic", "macro", "init", "builtin_initialize",
        "run_tac", "notation", "infix", "infixl", "infixr", "prefix", "postfix", "syntax",
        "macro_rules",
    ):
        expect(f"meta {word}", f"def ok := 1\n{word} x\n", [word])
    expect(
        "m is not a proof-file interpolator",
        'def a := m!"{"\ntheorem bad : False := sorry\n',
        ["sorry"],
    )
    expect(
        "dotted s is one identifier",
        'def a := x.s!"{"\ntheorem bad : False := sorry\n',
        ["sorry"],
    )
    expect(
        "hex literal stops",
        'def a := 0x1r"\\""\n"\ntheorem bad : False := sorry\n',
        ["sorry"],
    )
    expect(
        "hex then interpolation",
        'def a := 0x1s!"{ let _ := \'"\'; 0 }"\ntheorem bad : False := sorry\n',
        ["sorry"],
    )
    for name, src in (
        ("comment after an operator", "def a := 1+-- \"\n#eval evil\n-- \"\n"),
        ("block comment after an operator", "def a := 1+/- \" -/ 2\n#eval evil\n-- \"\n"),
        ("dash comment after an operator", "def a := 1 <-- sorry\n"),
        ("slash comment after an operator", "def a := { x : Int //-x = 0 }\n"),
        ("interpolation stuck to a comment", "def a := s!/- -/\"{ let _ := '\"'; 0 }\"\n"),
    ):
        try:
            scan.strip_lean(src)
        except SystemExit:
            continue
        raise SystemExit(f"{name} was accepted")
    expect(
        "comment between interpolation and its string",
        "def a := s! /- -/ \"{ let _ := '\"'; 0 }\"\ntheorem bad : False := sorry\n",
        ["sorry"],
    )
    for name, src in (
        ("letterlike identifier", "def a := f\u2122'\"'\"\ntheorem bad : False := sorry\n"),
        ("letterlike raw", "def a := f\u2122r\"\\\"\"\ntheorem bad : False := sorry\n"),
        ("guillemet hides eval", "#eval\u00abx\u00bb\n"),
    ):
        try:
            scan.strip_lean(src)
        except SystemExit:
            continue
        raise SystemExit(f"{name} was accepted")
    expect("number does not swallow sorry", "def a := 0sorry\n", ["sorry"])
    expect("eval prefix", "def a := 1\n#evalgo\n", ["#eval"])
    expect("guard", "#guard True\n", ["#guard"])
    expect(
        "dotted raw string",
        'def a := x.r"\\""\n#eval evil\n',
        ["#eval"],
    )
    for name, src in (
        ("lambda identifier", "def a := sorryλ(x : Nat) => x\n"),
        ("pi identifier", "def a := #evalΠ\n"),
        ("sigma identifier", "def a := #evalΣ\n"),
    ):
        try:
            scan.strip_lean(src)
        except SystemExit:
            continue
        raise SystemExit(f"{name} was accepted")
    for name, src in (
        ("prelude header", "prelude\ndef a := 1\n"),
        ("module header", "module\ndef a := 1\n"),
    ):
        try:
            scan.header_imports(src)
        except SystemExit:
            continue
        raise SystemExit(f"{name} was accepted")
    for src, banned in (
        ("import Init import Lean\n", "Lean"),
        ("import Init import Lake\n", "Lake"),
        ("import Band.Basic import Std.Tactic.BVDecide\n", "Std.Tactic.BVDecide"),
    ):
        got = scan.header_imports(src)
        if banned not in got:
            raise SystemExit(f"header missed {banned} in {got} from {src!r}")
    for word in (
        "sorryAx",
        "ofReduceBool",
        "reduceBool",
        "ofReduceNat",
        "reduceNat",
        "trustCompiler",
        "dbgTraceIfShared",
        "dbgTrace",
        "dbgSleep",
        "dbgStackTrace",
        "unsafeBaseIO",
        "unsafeEIO",
        "unsafeIO",
        "unsafeCast",
    ):
        expect(f"banned {word}", f"def f := {word}\n", [word])
    print("hostile scan inputs passed")


if __name__ == "__main__":
    main()
