#!/usr/bin/env python3
"""The source gate is Lean's parser. These inputs must not be accepted."""

from __future__ import annotations

import os
import pathlib
import subprocess
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[1]

CASES = {
    "dots raw": 'def a := 1...r"\\"" ++ "\n#eval evil\n-- "\n',
    "one dot raw": 'def a := 1.r"\\"" "\ntheorem bad : False := sorry\n-- "\n',
    "empty dots raw": 'def a := ""...r"\\"\n#eval evil\n-- "\n',
    "paren raw": 'def a := (x).r"\\""\n#eval evil\n-- "\n',
    "dots interpolation": "def a := \"\"...s!\"{ '\"' }\"\n#eval evil\n-- \"\n",
    "raw hash": 'def a := r#" " "#\n#eval evil\n',
    "superscript char": "def a := f\u00b2'\"'\n#eval evil\n",
    "superscript raw": 'def a := f\u00b2r"\\""\n#eval evil\n-- "\n',
    "superscript sorry": "def a := sorry\u00b2\n#eval evil\n",
}


def run(src: str) -> subprocess.CompletedProcess[str]:
    with tempfile.TemporaryDirectory() as tmp:
        path = pathlib.Path(tmp) / "Bad.lean"
        path.write_text(src, encoding="utf-8")
        env = os.environ.copy()
        return subprocess.run(
            ["lean", "--run", str(ROOT / "trusted" / "ParseCheck.lean"), str(path)],
            cwd=ROOT,
            env=env,
            text=True,
            capture_output=True,
            check=False,
        )


def main() -> int:
    for name, src in CASES.items():
        result = run(src)
        text = result.stdout + result.stderr
        if result.returncode == 0 or "rejected" not in text:
            print(f"{name} was accepted\n{text}", flush=True)
            return 1
    print("parser rejects the round-4 inputs")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
