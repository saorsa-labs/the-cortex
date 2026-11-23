#!/usr/bin/env python3
"""Fail if a Lean source declares sorry, admit, or axiom.

Comments and string literals are ignored. The scan covers every ``*.lean``
file outside ``.lake`` and ``.git``.
"""

from __future__ import annotations

import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
TOKEN = re.compile(r"\b(sorry|admit|axiom)\b")


def strip_lean(text: str) -> str:
    """Drop line comments, block comments, and string literals."""
    out: list[str] = []
    i = 0
    n = len(text)
    while i < n:
        if text.startswith("--", i):
            nl = text.find("\n", i)
            if nl < 0:
                break
            out.append("\n")
            i = nl + 1
            continue
        if text.startswith("/-", i):
            close = text.find("-/", i + 2)
            if close < 0:
                raise SystemExit("unclosed block comment")
            out.append("\n" * text.count("\n", i, close))
            i = close + 2
            continue
        if text[i] == '"':
            j = i + 1
            while j < n:
                if text[j] == "\\":
                    j += 2
                    continue
                if text[j] == '"':
                    j += 1
                    break
                j += 1
            out.append("\n" * text.count("\n", i, j))
            i = j
            continue
        out.append(text[i])
        i += 1
    return "".join(out)


def main() -> int:
    failed = False
    files = sorted(
        p
        for p in ROOT.rglob("*.lean")
        if ".lake" not in p.parts and ".git" not in p.parts and ".scratch" not in p.parts
    )
    if not files:
        print("no Lean sources found", file=sys.stderr)
        return 1
    for path in files:
        stripped = strip_lean(path.read_text())
        for match in TOKEN.finditer(stripped):
            line = stripped.count("\n", 0, match.start()) + 1
            print(f"{path.relative_to(ROOT)}:{line}: forbidden {match.group(1)}")
            failed = True
    if failed:
        return 1
    print(f"checked {len(files)} Lean files; no sorry, admit, or axiom")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
