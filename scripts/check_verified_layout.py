#!/usr/bin/env python3
"""Pin the verified crate manifests and reject toolchain overrides."""

from __future__ import annotations

import hashlib
import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
VERIFIED = ROOT / "verified"
PIN = ROOT / "trusted" / "verified-cargo.sha256"
TOOLCHAIN = '[toolchain]\nchannel = "1.99.1"\n'


def digest(path: pathlib.Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main() -> int:
    expected: dict[str, str] = {}
    for line in PIN.read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        hashed, name = line.split()
        expected[name] = hashed
    for name, hashed in expected.items():
        path = VERIFIED / name
        got = digest(path)
        if got != hashed:
            print(f"{name} hash {got} != pinned {hashed}", file=sys.stderr)
            return 1
    if (VERIFIED / ".cargo").exists():
        print("verified/.cargo is a toolchain override", file=sys.stderr)
        return 1
    if (VERIFIED / "build.rs").exists():
        print("verified/build.rs is not allowed", file=sys.stderr)
        return 1
    toolchain = VERIFIED / "rust-toolchain.toml"
    if toolchain.read_text(encoding="utf-8") != TOOLCHAIN:
        print("verified/rust-toolchain.toml is not the pinned channel", file=sys.stderr)
        return 1
    for path in VERIFIED.rglob("*"):
        if not path.is_file():
            continue
        rel = path.relative_to(VERIFIED).as_posix()
        if path.name in {"rust-toolchain", "rust-toolchain.toml"} and rel != "rust-toolchain.toml":
            print(f"toolchain override: {rel}", file=sys.stderr)
            return 1
        if path.suffix == ".rs" and not rel.startswith("src/"):
            print(f"Rust source outside verified/src: {rel}", file=sys.stderr)
            return 1
    print("verified crate layout and manifest hashes match")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
