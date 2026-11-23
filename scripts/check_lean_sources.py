#!/usr/bin/env python3
"""Fail if a Lean source uses a proof or trust escape hatch.

Comments, string literals, character literals and «...» identifiers are
ignored. Block comments nest. The scan covers every ``*.lean`` file outside
``.lake`` and ``.git``. The environment audit in ``proofs/AuditCmd.lean`` is
the check of declarations; this scan is the check of the source text.
"""

from __future__ import annotations

import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
TOKEN = re.compile(
    r"\b(sorry|sorryAx|admit|axiom|native_decide|implemented_by|extern|unsafe|"
    r"opaque|partial|ofReduceBool|trustCompiler)\b"
    r"|debug\.skipKernelTC|warningAsError|warn\.sorry"
)


def strip_lean(text: str) -> str:
    """Replace comments and literals with spaces, keeping newlines."""
    out: list[str] = []
    i = 0
    n = len(text)
    while i < n:
        if text.startswith("--", i):
            nl = text.find("\n", i)
            if nl < 0:
                out.append(" " * (n - i))
                break
            out.append(" " * (nl - i))
            out.append("\n")
            i = nl + 1
            continue
        if text.startswith("/-", i):
            depth = 1
            out.append("  ")
            i += 2
            while i < n and depth:
                if text.startswith("/-", i):
                    depth += 1
                    out.append("  ")
                    i += 2
                    continue
                if text.startswith("-/", i):
                    depth -= 1
                    out.append("  ")
                    i += 2
                    continue
                out.append("\n" if text[i] == "\n" else " ")
                i += 1
            if depth:
                raise SystemExit("unclosed block comment")
            continue
        if text.startswith("«", i):
            close = text.find("»", i + 1)
            if close < 0:
                raise SystemExit("unclosed guillemet identifier")
            chunk = text[i : close + 1]
            out.append("\n" * chunk.count("\n") + " " * (len(chunk) - chunk.count("\n")))
            i = close + 1
            continue
        if text[i] == "'":
            if i + 1 < n and text[i + 1] == "\\":
                # '\n' or '\'' or '\x..' — skip the escape and the closing quote.
                j = i + 2
                if j < n and text[j] == "x":
                    j += 3
                else:
                    j += 1
                if j < n and text[j] == "'":
                    j += 1
                out.append(" " * (j - i))
                i = j
                continue
            if i + 2 < n and text[i + 2] == "'":
                out.append("   ")
                i += 3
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
            chunk = text[i:j]
            out.append("\n" * chunk.count("\n") + " " * (len(chunk) - chunk.count("\n")))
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
        if ".lake" not in p.parts and ".git" not in p.parts
    )
    if not files:
        print("no Lean sources found", file=sys.stderr)
        return 1
    for path in files:
        stripped = strip_lean(path.read_text())
        for match in TOKEN.finditer(stripped):
            line = stripped.count("\n", 0, match.start()) + 1
            print(f"{path.relative_to(ROOT)}:{line}: forbidden {match.group(0)}")
            failed = True
    if failed:
        return 1
    print(f"checked {len(files)} Lean files; no proof or trust escape hatches")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
