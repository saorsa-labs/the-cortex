#!/usr/bin/env python3
"""Fail if a Lean source uses a proof or trust escape hatch.

The stripper follows Lean's token breaks: numbers, identifiers (including
``!``, ``?`` and primes), character literals and strings. Only the real
interpolation macros are treated as interpolated strings. Guillemet names are
kept, with the brackets removed. The scan covers every ``*.lean`` file
outside ``.lake`` and ``.git``.

The kernel replay is the check of compiled modules. This scan is a second check.
"""

from __future__ import annotations

import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
TOKEN = re.compile(
    r"\b(sorry|sorryAx|admit|axiom|native_decide|implemented_by|extern|"
    r"unsafeBaseIO|unsafeEIO|unsafeIO|unsafeCast|unsafe|"
    r"opaque|partial|ofReduceBool|reduceBool|ofReduceNat|reduceNat|trustCompiler|"
    r"dbgTraceIfShared|dbgTrace|dbgSleep|dbgStackTrace)\b"
    r"|debug\.skipKernelTC|warningAsError|warn\.sorry"
)
META = re.compile(
    r"\b(elab_rules|command_elab|term_elab|elab|macro_rules|macro|syntax|"
    r"builtin_initialize|initialize|init|run_meta|run_elab|run_cmd|run_tac|"
    r"declare_syntax_cat|tactic|notation|infixl|infixr|infix|prefix|postfix|"
    r"prelude|binder_predicate|by_elab|builtin_init)\b"
)
EXEC = re.compile(r"#eval|#exit|#guard|\bdbg_trace\b")
# Standalone Init tokens whose next string is interpolated. ``m!`` and
# ``throwError`` are not tokens in a proof file, and ``x.s!`` is one identifier.
INTERP = {"s!", "f!", "println!"}
OPERATORS = set("+-*/%<>=!&|^~@$")
# Unicode tokens already used by the proofs. Letter-like symbols (U+2100-214F)
# are identifiers in Lean and are rejected instead.
LEAN_UNICODE = set("¬·×←→↔↑∀∃∉∈∧∨≠≤≥⊢▸⟨⟩")
BODY = {
    "def", "theorem", "lemma", "example", "abbrev", "opaque", "axiom",
    "inductive", "structure", "class", "instance", "namespace", "section",
    "end", "variable", "universe", "open", "set_option", "attribute",
    "noncomputable", "mutual", "where", "deriving", "syntax", "macro",
    "elab", "elab_rules", "command_elab", "term_elab", "initialize",
    "builtin_initialize", "run_cmd", "run_meta", "run_elab", "run_tac",
    "#", "public", "private", "protected", "local", "scoped",
}


def _id_first(ch: str) -> bool:
    return ch.isalpha() or ch == "_"


def _id_rest(ch: str) -> bool:
    return ch.isalnum() or ch in "_'!?"


def strip_lean(text: str) -> str:
    """Replace comments and literals with spaces, keeping newlines."""
    out: list[str] = []
    n = len(text)
    i = 0

    def blank(start: int, end: int) -> None:
        chunk = text[start:end]
        out.append("\n" * chunk.count("\n") + " " * (len(chunk) - chunk.count("\n")))

    def opens_comment(j: int, marker: str) -> bool:
        if not text.startswith(marker, j):
            return False
        if j > 0 and text[j - 1] in OPERATORS:
            raise SystemExit("comment after an operator")
        return True

    def skip_gap(j: int) -> int:
        while True:
            while j < n and text[j] in " \t\r\n":
                j += 1
            if opens_comment(j, "--"):
                nl = text.find("\n", j)
                j = n if nl < 0 else nl + 1
                continue
            if opens_comment(j, "/-") and not text.startswith("/--", j) and not text.startswith("/-!", j):
                depth = 1
                j += 2
                while j < n and depth:
                    if text.startswith("/-", j):
                        depth += 1
                        j += 2
                        continue
                    if text.startswith("-/", j):
                        depth -= 1
                        j += 2
                        continue
                    j += 1
                continue
            return j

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

    def parse_raw(start: int) -> int:
        j = start + 1
        hashes = 0
        while j < n and text[j] == "#":
            hashes += 1
            j += 1
        if j >= n or text[j] != '"':
            raise SystemExit("bad raw string")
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

    def scan_number(start: int) -> int:
        def take(j: int, ok) -> int:
            while j < n and ok(text[j]):
                j += 1
            return j

        j = start
        if text[j] == "0" and j + 1 < n and text[j + 1] in "xX":
            return take(j + 2, lambda c: c in "0123456789abcdefABCDEF")
        if text[j] == "0" and j + 1 < n and text[j + 1] in "oO":
            return take(j + 2, lambda c: c in "01234567")
        if text[j] == "0" and j + 1 < n and text[j + 1] in "bB":
            return take(j + 2, lambda c: c in "01")
        while j < n and text[j].isdigit():
            j += 1
        if j < n and text[j] == "." and j + 1 < n and text[j + 1].isdigit():
            j += 1
            while j < n and text[j].isdigit():
                j += 1
        if j < n and text[j] in "eE":
            k = j + 1
            if k < n and text[k] in "+-":
                k += 1
            if k < n and text[k].isdigit():
                while k < n and text[k].isdigit():
                    k += 1
                j = k
        return j

    def scan_ident(start: int) -> int:
        j = start + 1
        while j < n and _id_rest(text[j]):
            ch = text[j]
            if ch in "λΠΣ" or 0x2100 <= ord(ch) <= 0x214F:
                raise SystemExit("non-ascii or guillemet outside a comment or string")
            j += 1
        return j

    def char_end(start: int) -> int | None:
        if start + 1 >= n or text[start + 1] == "'":
            return None
        if text[start + 1] != "\\":
            if start + 2 < n and text[start + 2] == "'":
                return start + 3
            return None
        j = start + 2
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

    def parse_interpolated(start: int) -> int:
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
            ch = text[i]
            if ch in " \t\r":
                out.append(ch)
                i += 1
                continue
            if ch == "\n":
                out.append("\n")
                i += 1
                continue
            if ord(ch) > 127:
                if ch in "«»λΠΣ" or 0x2100 <= ord(ch) <= 0x214F or (
                    ch not in LEAN_UNICODE and not ch.isalnum()
                ):
                    raise SystemExit("non-ascii or guillemet outside a comment or string")
            if opens_comment(i, "--"):
                nl = text.find("\n", i)
                if nl < 0:
                    blank(i, n)
                    return n
                blank(i, nl + 1)
                i = nl + 1
                continue
            if opens_comment(i, "/-"):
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
            if ch == "'" and (i + 1 >= n or text[i + 1] != "'"):
                end = char_end(i)
                if end is not None:
                    blank(i, end)
                    i = end
                    continue
            if ch == '"':
                end = parse_normal_string(i)
                blank(i, end)
                i = end
                continue
            if ch.isdigit():
                end = scan_number(i)
                out.append(text[i:end])
                i = end
                continue
            if ch == "r" and _raw_at(text, i):
                end = parse_raw(i)
                blank(i, end)
                i = end
                continue
            if _id_first(ch):
                end = scan_ident(i)
                word = text[i:end]
                if out and out[-1][-1:].isalnum():
                    out.append(" ")
                out.append(word)
                i = end
                if word in INTERP and (i == end and (end == 0 or text[end - len(word) - 1 : end - len(word)] != ".")):
                    start = end - len(word)
                    if start == 0 or text[start - 1] != ".":
                        nxt = skip_gap(i)
                        if nxt < n and text[nxt] == '"':
                            blank(i, nxt)
                            i = parse_interpolated(nxt)
                continue
            out.append(ch)
            i += 1
        if brace_depth is not None:
            raise SystemExit("unclosed interpolation hole")
        return i

    scan(0, brace_depth=None)
    return "".join(out)


def _raw_at(text: str, i: int) -> bool:
    if i > 0 and text[i - 1] == ".":
        return False
    j = i + 1
    n = len(text)
    hashes = 0
    while j < n and text[j] == "#":
        hashes += 1
        j += 1
    return j < n and text[j] == '"' and (hashes > 0 or text[i + 1] == '"')


def allowed_import(rel: pathlib.Path, module: str) -> bool:
    """Proofs may import Init and this package. Only the replay file may import Lean."""
    root = module.split(".", 1)[0]
    if rel.as_posix() == "trusted/ReplayCheck.lean":
        return root in {"Init", "Lean"} or module == "trusted.Statements"
    if rel.as_posix() == "trusted/ParseCheck.lean":
        return root in {"Init", "Lean"}
    if rel.as_posix() == "trusted/Statements.lean":
        return module == "Lean"
    return (
        root == "Init"
        or root == "Band"
        or root == "TrialWatch"
        or module in {"BandDiff", "TrialWatch", "TrialWatchDiff", "Spec"}
    )


def header_imports(text: str) -> list[str]:
    """Modules imported by the header, using Lean's token breaks.

    ``import`` is recognised after other header words on the same line.
    A header token that is not an import keyword is an error. A declaration
    ends the header.
    """
    n = len(text)
    i = 0
    found: list[str] = []

    def skip(j: int) -> int:
        while j < n:
            if text[j] in " \t\r\n":
                j += 1
                continue
            if text.startswith("--", j):
                nl = text.find("\n", j)
                j = n if nl < 0 else nl + 1
                continue
            if text.startswith("/-", j) and not text.startswith("/--", j) and not text.startswith("/-!", j):
                depth = 1
                j += 2
                while j < n and depth:
                    if text.startswith("/-", j):
                        depth += 1
                        j += 2
                        continue
                    if text.startswith("-/", j):
                        depth -= 1
                        j += 2
                        continue
                    j += 1
                if depth:
                    raise SystemExit("unclosed block comment")
                continue
            break
        return j

    def keyword(j: int, word: str) -> int | None:
        if text.startswith(word, j) and (j + len(word) >= n or not _id_rest(text[j + len(word)])):
            return j + len(word)
        return None

    def ident(j: int) -> tuple[str, int] | None:
        if j >= n or not _id_first(text[j]):
            return None
        k = j + 1
        while k < n and _id_rest(text[k]):
            k += 1
        return text[j:k], k

    i = skip(i)
    if (got := keyword(i, "module")) is not None:
        raise SystemExit("module header")
    if (got := keyword(i, "prelude")) is not None:
        raise SystemExit("prelude header")
    while i < n:
        start = i
        j = i
        for mod in ("public", "private", "protected", "meta"):
            got = keyword(j, mod)
            if got is not None:
                j = skip(got)
        got = keyword(j, "import")
        if got is None:
            peeked = ident(start)
            if peeked is None or peeked[0] in BODY or peeked[0].startswith("#"):
                break
            raise SystemExit(f"unrecognised header token {peeked[0]}")
        j = skip(got)
        if (got_all := keyword(j, "all")) is not None:
            j = skip(got_all)
        parts: list[str] = []
        while True:
            piece = ident(j)
            if piece is None:
                raise SystemExit("import without a module name")
            parts.append(piece[0])
            j = piece[1]
            if j < n and text[j] == ".":
                j += 1
                continue
            break
        found.append(".".join(parts))
        i = skip(j)
    return found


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
    trusted = {
        pathlib.Path("trusted/ReplayCheck.lean"),
        pathlib.Path("trusted/ParseCheck.lean"),
    }
    for path in files:
        rel = path.relative_to(ROOT)
        source = path.read_text(encoding="utf-8")
        try:
            stripped = strip_lean(source)
            imports = header_imports(source)
        except SystemExit as exc:
            print(f"{rel}: {exc}", file=sys.stderr)
            return 1
        for pattern, kind in ((TOKEN, "forbidden"), (EXEC, "executes"), (META, "metaprogram")):
            for match in pattern.finditer(stripped):
                # ReplayCheck reads the opaque implemented_by entries out of the
                # artifact olean. That cast is the check, and it stays in this file.
                if rel == pathlib.Path("trusted/ReplayCheck.lean") and match.group(0) in {
                    "unsafe",
                    "extern",
                    "opaque",
                    "unsafeCast",
                }:
                    continue
                if rel in trusted and match.group(0) in {"unsafe", "extern", "opaque"}:
                    continue
                line = stripped.count("\n", 0, match.start()) + 1
                print(f"{rel}:{line}: {kind} {match.group(0)}")
                failed = True
        for module in imports:
            if not allowed_import(rel, module):
                print(f"{rel}: import {module}")
                failed = True
    if failed:
        return 1
    print(f"checked {len(files)} Lean files; no proof or trust escape hatches")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
