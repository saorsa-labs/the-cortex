#!/usr/bin/env python3
"""Fail if a Lean source uses a proof or trust escape hatch.

Comments and ordinary string literals are ignored. Guillemet names are kept,
with the brackets removed, so ``«debug».«skipKernelTC»`` is still visible.
Raw strings and interpolated strings are parsed, and an unclosed literal is
an error. Block comments nest. The scan covers every ``*.lean`` file outside
``.lake`` and ``.git``.

``elab``, ``macro``, and the other metaprogram keywords are rejected in every
file except ``proofs/AuditCmd.lean``, which is the audit command. The
environment walk in that file is the check of declarations; this scan is the
check of the source text.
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
META = re.compile(
    r"\b(elab_rules|elab|macro_rules|macro|syntax|builtin_initialize|initialize|"
    r"run_meta|run_elab|run_cmd|declare_syntax_cat)\b"
)
# Build-time execution. `#print` of an identifier is not one of these.
# `dbg_trace` prints during elaboration.
EXEC = re.compile(r"#eval!|#eval(?![\w])|#exit(?![\w])|\bdbg_trace\b")
IMPORT = re.compile(
    r"(?m)^[ \t]*(?:(?:public|private|protected|meta)[ \t]+)*import\s+(\S+)"
)


def _id_char(ch: str) -> bool:
    return ch.isalnum() or ch in "_'"


def strip_lean(text: str) -> str:
    """Replace comments and literals with spaces, keeping newlines.

    Guillemet brackets are removed and their contents are copied through, so
    an escaped keyword is still matched. The copy is not scanned as a string.
    """
    out: list[str] = []
    n = len(text)

    def blank(start: int, end: int) -> None:
        chunk = text[start:end]
        out.append("\n" * chunk.count("\n") + " " * (len(chunk) - chunk.count("\n")))

    def parse_raw(start: int) -> int | None:
        """Return the index after a raw string starting at ``r``, or None."""
        if start + 1 >= n or _id_char(text[start - 1] if start else " "):
            return None
        j = start + 1
        hashes = 0
        while j < n and text[j] == "#":
            hashes += 1
            j += 1
        if j >= n or text[j] != '"':
            return None
        j += 1
        while j < n:
            if text[j] != '"':
                j += 1
                continue
            if hashes == 0:
                return j + 1
            k = j + 1
            seen = 0
            while k < n and text[k] == "#" and seen < hashes:
                k += 1
                seen += 1
            if seen == hashes:
                return k
            if k < n and text[k] == '"':
                j = k
                continue
            j = k
        raise SystemExit("unclosed raw string")

    def parse_normal_string(start: int) -> int:
        j = start + 1
        while j < n:
            if text[j] == "\\":
                j += 2
                continue
            if text[j] == '"':
                return j + 1
            j += 1
        raise SystemExit("unclosed string literal")

    def parse_interpolated(start: int) -> int:
        """``start`` is the opening quote of ``s!"..."`` or ``m!"..."``."""
        j = start + 1
        while j < n:
            if text[j] == "\\":
                j += 2
                continue
            if text[j] == "{":
                blank(start, j)
                j = scan(j + 1, brace_depth=1)
                start = j
                continue
            if text[j] == '"':
                blank(start, j + 1)
                return j + 1
            j += 1
        raise SystemExit("unclosed interpolated string")

    def scan(i: int, brace_depth: int | None) -> int:
        """Scan. ``brace_depth`` counts braces inside an interpolation hole."""
        while i < n:
            if brace_depth is not None and text[i] == "{":
                brace_depth += 1
                out.append("{")
                i += 1
                continue
            if brace_depth is not None and text[i] == "}":
                brace_depth -= 1
                if brace_depth == 0:
                    return i + 1
                out.append("}")
                i += 1
                continue
            if text.startswith("--", i):
                nl = text.find("\n", i)
                if nl < 0:
                    blank(i, n)
                    return n
                blank(i, nl + 1)
                i = nl + 1
                continue
            if text.startswith("/-", i):
                depth = 1
                blank(i, i + 2)
                i += 2
                while i < n and depth:
                    if text.startswith("/-", i):
                        depth += 1
                        blank(i, i + 2)
                        i += 2
                        continue
                    if text.startswith("-/", i):
                        depth -= 1
                        blank(i, i + 2)
                        i += 2
                        continue
                    blank(i, i + 1)
                    i += 1
                if depth:
                    raise SystemExit("unclosed block comment")
                continue
            if text.startswith("«", i):
                close = text.find("»", i + 1)
                if close < 0:
                    raise SystemExit("unclosed guillemet identifier")
                out.append(text[i + 1 : close])
                i = close + 1
                continue
            if text[i] == "'":
                # A prime continues an identifier (`f'`). It is not a character literal.
                if i and _id_char(text[i - 1]):
                    out.append("'")
                    i += 1
                    continue
                end = _char_end(text, i)
                if end is not None:
                    blank(i, end)
                    i = end
                    continue
            bang = _interpolation_bang(text, i)
            if bang is not None:
                blank(i, bang + 1)
                i = parse_interpolated(bang + 1)
                continue
            if text[i] == "r":
                end = parse_raw(i)
                if end is not None:
                    blank(i, end)
                    i = end
                    continue
            if text[i] == '"':
                end = parse_normal_string(i)
                blank(i, end)
                i = end
                continue
            out.append(text[i])
            i += 1
        if brace_depth is not None:
            raise SystemExit("unclosed interpolation hole")
        return i

    scan(0, brace_depth=None)
    return "".join(out)


def _interpolation_bang(text: str, i: int) -> int | None:
    """Index of `!` if ``text[i:]`` is an identifier followed by ``!"``."""
    n = len(text)
    if i and _id_char(text[i - 1]):
        return None
    if i >= n or not (text[i].isalpha() or text[i] == "_"):
        return None
    j = i + 1
    while j < n and _id_char(text[j]):
        j += 1
    if text.startswith('!"', j):
        return j
    return None


def _char_end(text: str, i: int) -> int | None:
    """Index after a character literal at ``i``, or None if this is not one."""
    n = len(text)
    if i + 1 >= n or text[i + 1] == "'":
        return None
    if text[i + 1] != "\\":
        if i + 2 < n and text[i + 2] == "'":
            return i + 3
        return None
    j = i + 2
    if j >= n:
        return None
    if text[j] == "x":
        j += 3
    elif text[j] == "u":
        j += 5
    else:
        j += 1
    if j < n and text[j] == "'":
        return j + 1
    return None


def allowed_import(rel: pathlib.Path, module: str) -> bool:
    """Proofs may import Init and this package. The replay checker may import Lean."""
    root = module.split(".", 1)[0]
    if rel.parts[:1] == ("trusted",):
        return root in {"Init", "Lean"}
    return root in {"Init", "Band"} or module == "BandDiff" or module.startswith("BandDiff.")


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
        rel = path.relative_to(ROOT)
        try:
            stripped = strip_lean(path.read_text(encoding="utf-8"))
        except SystemExit as exc:
            print(f"{rel}: {exc}", file=sys.stderr)
            return 1
        for pattern, kind in ((TOKEN, "forbidden"), (EXEC, "executes"), (META, "metaprogram")):
            for match in pattern.finditer(stripped):
                if match.group(0) == "unsafe" and rel.parts[:1] == ("trusted",):
                    continue
                line = stripped.count("\n", 0, match.start()) + 1
                print(f"{rel}:{line}: {kind} {match.group(0)}")
                failed = True
        for match in IMPORT.finditer(stripped):
            module = match.group(1)
            if not allowed_import(rel, module):
                line = stripped.count("\n", 0, match.start()) + 1
                print(f"{rel}:{line}: import {module}")
                failed = True
    if failed:
        return 1
    print(f"checked {len(files)} Lean files; no proof or trust escape hatches")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
