#!/usr/bin/env python3
"""Fail if a Verus source uses a trust escape.

Comments, string literals and character literals are ignored. Block comments
do not nest. The scan covers every ``*.rs`` file under ``verified/`` and under
``verified-trial/`` when that directory is present. The
``verus --no-cheating`` run is the check the verifier itself performs; this
scan is the check of the source text.

No escape is allowed. ``vstd`` is the Verus standard library and is not part
of this scan.
"""

from __future__ import annotations

import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
TOKEN = re.compile(
    r"\b(assume_specification|assume|admit)\b"
    r"|#\[verifier::external_body\]"
    r"|#\[verifier::external_fn_specification\]"
    r"|#\[verifier::external_type_specification\]"
    r"|#\[verifier::external\]"
    r"|verifier::external_body"
    r"|verifier::external_fn_specification"
    r"|verifier::external_type_specification"
    r"|verifier::external\b"
)


def strip_rust(text: str) -> str:
    """Replace comments and literals with spaces, keeping newlines."""
    out: list[str] = []
    i = 0
    n = len(text)
    while i < n:
        if text.startswith("//", i):
            nl = text.find("\n", i)
            if nl < 0:
                out.append(" " * (n - i))
                break
            out.append(" " * (nl - i))
            out.append("\n")
            i = nl + 1
            continue
        if text.startswith("/*", i):
            close = text.find("*/", i + 2)
            if close < 0:
                raise SystemExit("unclosed block comment")
            chunk = text[i : close + 2]
            out.append("\n" * chunk.count("\n") + " " * (len(chunk) - chunk.count("\n")))
            i = close + 2
            continue
        if text[i] == "'":
            if i + 1 < n and text[i + 1] == "\\":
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
    files: list[pathlib.Path] = []
    for name in ("verified", "verified-trial"):
        root = ROOT / name
        if root.is_dir():
            files.extend(p for p in root.rglob("*.rs") if p.is_file())
    files = sorted(files)
    if not files:
        print("no Verus sources found", file=sys.stderr)
        return 1
    failed = False
    for path in files:
        stripped = strip_rust(path.read_text())
        for match in TOKEN.finditer(stripped):
            line = stripped.count("\n", 0, match.start()) + 1
            print(f"{path.relative_to(ROOT)}:{line}: forbidden {match.group(0)}")
            failed = True
    if failed:
        return 1
    print(f"checked {len(files)} Verus files; no trust escapes")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
