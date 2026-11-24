#!/usr/bin/env python3
"""Allowlist Cargo manifests and toolchain files, and pin the verified crate.

Cargo.toml, Cargo.lock, .cargo, and rust-toolchain files are rejected unless
their path is listed in trusted/layout-allow.txt. A repo-root .cargo/config.toml
is not on that list, so it fails this check.
"""

from __future__ import annotations

import hashlib
import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
ALLOW = ROOT / "trusted" / "layout-allow.txt"
HASHES = ROOT / "trusted" / "verified-cargo.sha256"
TOOLCHAIN = '[toolchain]\nchannel = "1.99.1"\n'
SKIP_DIRS = {".git", ".lake", "target"}
MANIFEST_NAMES = {"Cargo.toml", "Cargo.lock", "rust-toolchain", "rust-toolchain.toml"}


def allowlist(path: pathlib.Path = ALLOW) -> set[str]:
    return {line.strip() for line in path.read_text(encoding="utf-8").splitlines() if line.strip()}


def offenders(root: pathlib.Path, allowed: set[str]) -> list[str]:
    found: list[str] = []
    for path in sorted(root.rglob("*")):
        rel = path.relative_to(root).as_posix()
        parts = rel.split("/")
        if any(part in SKIP_DIRS for part in parts):
            continue
        if path.is_dir() and path.name == ".cargo":
            found.append(rel + "/")
            continue
        if not path.is_file():
            continue
        if ".cargo" in parts or path.name in MANIFEST_NAMES:
            if rel not in allowed:
                found.append(rel)
    return found


def digest(path: pathlib.Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main() -> int:
    allowed = allowlist()
    bad = offenders(ROOT, allowed)
    if bad:
        for rel in bad:
            print(f"path is not on the layout allowlist: {rel}", file=sys.stderr)
        return 1
    for rel in sorted(allowed):
        if not (ROOT / rel).is_file():
            print(f"allowlisted path is missing: {rel}", file=sys.stderr)
            return 1
    for line in HASHES.read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        hashed, name = line.split()
        got = digest(ROOT / "verified" / name)
        if got != hashed:
            print(f"verified/{name} hash {got} != pinned {hashed}", file=sys.stderr)
            return 1
    toolchain = (ROOT / "verified" / "rust-toolchain.toml").read_text(encoding="utf-8")
    if toolchain != TOOLCHAIN:
        print("verified/rust-toolchain.toml is not the pinned channel", file=sys.stderr)
        return 1
    if (ROOT / "verified" / ".cargo").exists() or (ROOT / "verified" / "build.rs").exists():
        print("verified/.cargo or verified/build.rs is not allowed", file=sys.stderr)
        return 1
    print("layout allowlist and verified manifest hashes match")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
