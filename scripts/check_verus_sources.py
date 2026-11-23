#!/usr/bin/env python3
"""Fail if a Verus source uses a trust escape or code Verus would not check.

Comments and string literals are ignored. Block comments nest. Raw strings,
byte strings and ``\\u{...}`` character literals are parsed. An unclosed
literal or comment is an error. The scan covers every ``*.rs`` file under
``verified/``.

``cargo verus verify --no-cheating`` checks the crate Verus sees. This scan
checks the source text, including constructs that can make a normal build
compile different code, or pull in a file the scan does not read.
"""

from __future__ import annotations

import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
TOKEN = re.compile(
    r"\b(assume_specification|assume|admit)\b"
    r"|cfg\s*\(\s*verus_"
    r"|#\s*\[\s*path\b"
    r"|#\s*\[\s*verifier\s*::\s*external"
    r"|#\s*\[\s*verifier\s*\(\s*external"
    r"|\bverifier\s*::\s*external\w*"
    r"|\bexternal_(?:body|fn_specification|type_specification)\b"
    r"|\b(?:include|include_str|include_bytes)!"
)
OUTSIDE = re.compile(
    r"\A(?:\s|#!\[[^\[\]]*\])*(?:use\s+[^;]*;\s*)*\Z",
    re.MULTILINE,
)


def _ident_char(ch: str) -> bool:
    return ch.isalnum() or ch == "_"


def strip_rust(text: str) -> str:
    """Replace comments and literals with spaces, keeping newlines."""
    out: list[str] = []
    i = 0
    n = len(text)

    def blank(start: int, end: int) -> None:
        chunk = text[start:end]
        out.append("\n" * chunk.count("\n") + " " * (len(chunk) - chunk.count("\n")))

    while i < n:
        if text.startswith("//", i):
            nl = text.find("\n", i)
            if nl < 0:
                blank(i, n)
                break
            blank(i, nl)
            out.append("\n")
            i = nl + 1
            continue
        if text.startswith("/*", i):
            depth = 1
            blank(i, i + 2)
            i += 2
            while i < n and depth:
                if text.startswith("/*", i):
                    depth += 1
                    blank(i, i + 2)
                    i += 2
                    continue
                if text.startswith("*/", i):
                    depth -= 1
                    blank(i, i + 2)
                    i += 2
                    continue
                out.append("\n" if text[i] == "\n" else " ")
                i += 1
            if depth:
                raise SystemExit("unclosed block comment")
            continue
        raw = _raw_string(text, i)
        if raw is not None:
            blank(i, raw)
            i = raw
            continue
        if text[i] == "'":
            end = _char_or_lifetime(text, i)
            if end is None:
                out.append(text[i])
                i += 1
                continue
            blank(i, end)
            i = end
            continue
        if text[i] == '"':
            j = i + 1
            while j < n:
                if text[j] == "\\":
                    if j + 1 >= n:
                        raise SystemExit("unclosed string")
                    j += 2
                    continue
                if text[j] == '"':
                    j += 1
                    break
                j += 1
            else:
                raise SystemExit("unclosed string")
            blank(i, j)
            i = j
            continue
        out.append(text[i])
        i += 1
    return "".join(out)


def _raw_string(text: str, i: int) -> int | None:
    """Return the index after a raw string starting at ``i``, or None."""
    n = len(text)
    start = i
    if text[i] == "b" and i + 1 < n and text[i + 1] == "r":
        if i and _ident_char(text[i - 1]):
            return None
        i += 1
    elif text[i] != "r":
        return None
    elif i and _ident_char(text[i - 1]):
        return None
    j = i + 1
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
        k = j + 1
        seen = 0
        while k < n and text[k] == "#" and seen < hashes:
            k += 1
            seen += 1
        if seen == hashes:
            return k
        j += 1
    raise SystemExit("unclosed raw string")


def _char_or_lifetime(text: str, i: int) -> int | None:
    """Blank a character literal. Lifetimes stay visible. None means not a literal."""
    n = len(text)
    if i + 1 >= n:
        raise SystemExit("unclosed character literal")
    if text[i + 1] == "\\":
        j = i + 2
        if j < n and text.startswith("u{", j):
            end = text.find("}", j + 2)
            if end < 0 or end + 1 >= n or text[end + 1] != "'":
                raise SystemExit("unclosed character literal")
            return end + 2
        if j < n and text[j] == "x":
            j += 3
        else:
            j += 1
        if j >= n or text[j] != "'":
            raise SystemExit("unclosed character literal")
        return j + 1
    if i + 2 < n and text[i + 2] == "'":
        return i + 3
    return None


def _verus_span(text: str, start: int) -> int:
    """Return the index after the ``verus! { ... }`` block that starts at ``start``."""
    n = len(text)
    i = start + len("verus!")
    while i < n and text[i].isspace():
        i += 1
    if i >= n or text[i] != "{":
        raise SystemExit("verus! is not followed by a block")
    depth = 0
    while i < n:
        if text.startswith("//", i):
            nl = text.find("\n", i)
            i = n if nl < 0 else nl + 1
            continue
        if text.startswith("/*", i):
            depth_c = 1
            i += 2
            while i < n and depth_c:
                if text.startswith("/*", i):
                    depth_c += 1
                    i += 2
                    continue
                if text.startswith("*/", i):
                    depth_c -= 1
                    i += 2
                    continue
                i += 1
            if depth_c:
                raise SystemExit("unclosed block comment")
            continue
        raw = _raw_string(text, i)
        if raw is not None:
            i = raw
            continue
        if text[i] == "'":
            end = _char_or_lifetime(text, i)
            i = i + 1 if end is None else end
            continue
        if text[i] == '"':
            j = i + 1
            while j < n:
                if text[j] == "\\":
                    if j + 1 >= n:
                        raise SystemExit("unclosed string")
                    j += 2
                    continue
                if text[j] == '"':
                    j += 1
                    break
                j += 1
            else:
                raise SystemExit("unclosed string")
            i = j
            continue
        if text[i] == "{":
            depth += 1
        elif text[i] == "}":
            depth -= 1
            if depth == 0:
                return i + 1
        i += 1
    raise SystemExit("unclosed verus! block")


def outside_verus(text: str) -> str:
    """Return the file with every ``verus!`` block replaced by spaces.

    ``verus!`` inside a comment or a string is left as text, so a trailing
    ``// verus!`` marker is not treated as a block.
    """
    out: list[str] = []
    i = 0
    n = len(text)
    while i < n:
        if text.startswith("//", i):
            nl = text.find("\n", i)
            end = n if nl < 0 else nl + 1
            out.append(text[i:end])
            i = end
            continue
        if text.startswith("/*", i):
            depth = 1
            start = i
            i += 2
            while i < n and depth:
                if text.startswith("/*", i):
                    depth += 1
                    i += 2
                    continue
                if text.startswith("*/", i):
                    depth -= 1
                    i += 2
                    continue
                i += 1
            if depth:
                raise SystemExit("unclosed block comment")
            out.append(text[start:i])
            continue
        raw = _raw_string(text, i)
        if raw is not None:
            out.append(text[i:raw])
            i = raw
            continue
        if text[i] == "'":
            end = _char_or_lifetime(text, i)
            end = i + 1 if end is None else end
            out.append(text[i:end])
            i = end
            continue
        if text[i] == '"':
            j = i + 1
            while j < n:
                if text[j] == "\\":
                    if j + 1 >= n:
                        raise SystemExit("unclosed string")
                    j += 2
                    continue
                if text[j] == '"':
                    j += 1
                    break
                j += 1
            else:
                raise SystemExit("unclosed string")
            out.append(text[i:j])
            i = j
            continue
        if text.startswith("verus!", i) and (i == 0 or not _ident_char(text[i - 1])):
            end = _verus_span(text, i)
            chunk = text[i:end]
            out.append("\n" * chunk.count("\n") + " " * (len(chunk) - chunk.count("\n")))
            i = end
            continue
        out.append(text[i])
        i += 1
    return "".join(out)


def trivial_outside(text: str) -> bool:
    """True when the text outside ``verus!`` is only attributes and ``use`` items."""
    kept = []
    i = 0
    n = len(text)
    while i < n:
        if text.startswith("//", i):
            nl = text.find("\n", i)
            if nl < 0:
                break
            kept.append("\n")
            i = nl + 1
            continue
        if text.startswith("/*", i):
            depth = 1
            i += 2
            while i < n and depth:
                if text.startswith("/*", i):
                    depth += 1
                    i += 2
                    continue
                if text.startswith("*/", i):
                    depth -= 1
                    i += 2
                    continue
                if text[i] == "\n":
                    kept.append("\n")
                i += 1
            continue
        kept.append(text[i])
        i += 1
    return OUTSIDE.match("".join(kept)) is not None


def scan_text(text: str, name: str) -> list[str]:
    """Return human-readable failures for one source. Empty means clean."""
    failures: list[str] = []
    try:
        stripped = strip_rust(text)
    except SystemExit as exc:
        return [f"{name}: {exc}"]
    for match in TOKEN.finditer(stripped):
        line = stripped.count("\n", 0, match.start()) + 1
        failures.append(f"{name}:{line}: forbidden {match.group(0)}")
    try:
        if not trivial_outside(outside_verus(text)):
            failures.append(f"{name}: non-trivial code outside verus!")
    except SystemExit as exc:
        failures.append(f"{name}: {exc}")
    return failures


def main() -> int:
    root = ROOT / "verified"
    files = sorted(p for p in root.rglob("*.rs") if p.is_file())
    if not files:
        print("no Verus sources found", file=sys.stderr)
        return 1
    failed = False
    for path in files:
        for failure in scan_text(path.read_text(), str(path.relative_to(ROOT))):
            print(failure)
            failed = True
    if failed:
        return 1
    print(f"checked {len(files)} Verus files; no trust escapes")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
