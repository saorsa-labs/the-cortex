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
        "def g : Nat := f'\"'\"\n"
        "set_option «debug».«skipKernelTC» true in\n"
        "theorem bad : False := sorry\n",
        ["debug.skipKernelTC", "sorry"],
    )
    expect(
        "f interpolation",
        'def s := f!"{ \'"\' }"\ntheorem bad : False := sorry\n',
        ["sorry"],
    )
    expect(
        "m interpolation",
        'def s := m!"{ sorry }"\n',
        ["sorry"],
    )
    expect(
        "raw string does not hide the next command",
        'def s := r#"a"b"#\ntheorem bad : False := sorry\n',
        ["sorry"],
    )
    expect_clean("raw string hides its own text", 'def s := r#"sorry"#\ndef ok := 1\n')
    expect(
        "guillemet attribute",
        '@[«implemented_by» realImpl]\ndef ok := 1\n',
        ["implemented_by"],
    )
    expect("eval", "def ok := 1\n#eval ok\n", ["#eval"])
    expect("eval bang", "#eval! id 1\n", ["#eval!"])
    expect("exit", "#exit\n", ["#exit"])
    expect("trace", "def ok := dbg_trace \"hi\"; 1\n", ["dbg_trace"])
    expect_clean("character quote", "def ch := '\"'\ndef ok := 1\n")
    expect_clean("print axioms is not execution", "#print axioms Band.bandPick_sound\n")
    print("hostile scan inputs passed")


if __name__ == "__main__":
    main()
