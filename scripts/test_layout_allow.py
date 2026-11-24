#!/usr/bin/env python3
"""A repo-root .cargo/config.toml with a rustc wrapper is not allowlisted."""

from __future__ import annotations

import pathlib
import sys
import tempfile

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from check_verified_layout import offenders


def main() -> int:
    with tempfile.TemporaryDirectory() as tmp:
        root = pathlib.Path(tmp)
        config = root / ".cargo"
        config.mkdir()
        (config / "config.toml").write_text(
            '[build]\nrustc-wrapper = "wrapper.sh"\n',
            encoding="utf-8",
        )
        bad = offenders(root, set())
        if not any(item.startswith(".cargo") for item in bad):
            print(f"root .cargo was accepted: {bad}", file=sys.stderr)
            return 1
    print("root .cargo/config.toml with a rustc wrapper is rejected")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
