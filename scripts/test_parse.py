#!/usr/bin/env python3
"""The source gate is Lean's parser. Each case must be rejected for the named reason."""

from __future__ import annotations

import os
import pathlib
import subprocess
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[1]

# (name, source, reason that must appear after "rejected")
CASES = [
    ("dots raw", 'def a := 1...r"\\"" ++ "\n#eval evil\n-- "\n', "parse error"),
    ("one dot raw", 'def a := 1.r"\\"" "\ntheorem bad : False := sorry\n-- "\n', "parse error"),
    ("empty dots raw", 'def a := ""...r"\\"\n#eval evil\n-- "\n', "Lean.Parser.Command.eval"),
    ("paren raw", 'def a := (x).r"\\""\n#eval evil\n-- "\n', "parse error"),
    ("dots interpolation", "def a := \"\"...s!\"{ '\"' }\"\n#eval evil\n-- \"\n", "Lean.Parser.Command.eval"),
    ("raw hash", 'def a := r#" " "#\n#eval evil\n', "Lean.Parser.Command.eval"),
    ("superscript char", "def a := f\u00b2'\"'\n#eval evil\n", "parse error"),
    ("superscript raw", 'def a := f\u00b2r"\\""\n#eval evil\n-- "\n', "parse error"),
    ("superscript sorry", "def a := sorry\u00b2\n#eval evil\n", "parse error"),
    (
        "where attribute",
        "import Init\n"
        "def f : Nat :=\n"
        "  let rec\n"
        "    @[implemented_by Nat.succ]\n"
        "    g : Nat → Nat\n"
        "    | n => n\n"
        "  g 0\n",
        "attribute",
    ),
    (
        "extern attribute",
        "import Init\n"
        "def f : Nat :=\n"
        "  let rec\n"
        '    @[extern "c_g"]\n'
        "    g : Nat → Nat\n"
        "    | n => n\n"
        "  g 0\n",
        "attribute",
    ),
    (
        "structure field attribute",
        "import Init\nstructure S where\n  @[inline] x : Nat\n",
        "attribute",
    ),
    (
        "unsafe field",
        "import Init\nstructure S where\n  unsafe x : Nat\n",
        "unsafe",
    ),
    (
        "unsafe term",
        "import Init\ndef f : Nat := unsafe Nat.succ 0\n",
        "unsafe",
    ),
    (
        "partial",
        "import Init\npartial def f : Nat := f\n",
        "partial",
    ),
    (
        "native_decide",
        "import Init\ntheorem t : True := by native_decide\n",
        "native_decide",
    ),
    (
        "decide native",
        "import Init\ntheorem t : True := by decide +native\n",
        "tactic config",
    ),
    (
        "decide config",
        "import Init\ntheorem t : True := by decide (config := {})\n",
        "tactic config",
    ),
    (
        "run_tac",
        "import Init\ntheorem t : True := by run_tac pure ()\n",
        "run_tac",
    ),
    (
        "by_elab",
        "import Init\ndef f : Nat := by_elab do pure (Lean.mkNatLit 0)\n",
        "by_elab",
    ),
    (
        "include_str",
        'import Init\ndef f : String := include_str "README.md"\n',
        "include_str",
    ),
    (
        "set_option in",
        "import Init\ndef f : Nat := set_option pp.all true in 0\n",
        "set_option",
    ),
    (
        "open in",
        "import Init\ndef f : Nat := open Nat in 0\n",
        "open in",
    ),
    (
        "open scoped",
        "import Init\nopen scoped Int\n",
        "open scoped",
    ),
    (
        "variable tactic",
        "import Init\nvariable (h : True := by native_decide)\n",
        "native_decide",
    ),
    (
        "guillemet import",
        "import Init.«Data»\ndef f : Nat := 0\n",
        "guillemet",
    ),
    (
        "open other namespace",
        "import Init\nopen Nat\ndef f : Nat := 0\n",
        "open Nat",
    ),
    (
        "banned identifier",
        "import Init\ndef f : Nat := unsafeIO (pure 0)\n",
        "unsafeIO",
    ),
    ("unsafeEIO", "import Init\ndef f := unsafeEIO\n", "unsafeEIO"),
    ("unsafeBaseIO", "import Init\ndef f := unsafeBaseIO\n", "unsafeBaseIO"),
    ("unsafeCast", "import Init\ndef f := unsafeCast\n", "unsafeCast"),
    ("reduceBool", "import Init\ndef f := Lean.reduceBool\n", "Lean.reduceBool"),
    ("ofReduceBool", "import Init\ndef f := Lean.ofReduceBool\n", "Lean.ofReduceBool"),
    ("reduceNat", "import Init\ndef f := Lean.reduceNat\n", "Lean.reduceNat"),
    ("ofReduceNat", "import Init\ndef f := Lean.ofReduceNat\n", "Lean.ofReduceNat"),
    ("trustCompiler", "import Init\ndef f := Lean.trustCompiler\n", "Lean.trustCompiler"),
    ("sorryAx", "import Init\ndef f := sorryAx\n", "sorryAx"),
    ("dbgTrace", "import Init\ndef f := dbgTrace\n", "dbgTrace"),
    ("dbgTraceIfShared", "import Init\ndef f := dbgTraceIfShared\n", "dbgTraceIfShared"),
    ("dbgSleep", "import Init\ndef f := dbgSleep\n", "dbgSleep"),
    ("dbgStackTrace", "import Init\ndef f := dbgStackTrace\n", "dbgStackTrace"),
    (
        "def where attribute",
        "import Init\n"
        "def f (n : Nat) : Nat :=\n"
        "  g n\n"
        "where\n"
        "  @[inline] g : Nat → Nat\n"
        "  | m => m\n",
        "attribute",
    ),
    (
        "bare where",
        "import Init\n"
        "def f (n : Nat) : Nat :=\n"
        "  g n\n"
        "where\n"
        "  g (m : Nat) : Nat := m\n",
        "Lean.Parser.Term.whereDecls",
    ),
    (
        "deriving TypeName",
        "import Init\nstructure S where\n  x : Nat\n  deriving TypeName\n",
        "deriving TypeName",
    ),
    (
        "deriving BEq",
        "import Init\nstructure S where\n  x : Nat\n  deriving BEq\n",
        "deriving BEq",
    ),
    (
        "unknown kind in body",
        "import Init\ntheorem t : True := by\n  repeat trivial\n",
        "Lean.Parser.Tactic.tacticRepeat_",
    ),
    (
        "tactic set_option",
        "import Init\ntheorem t : True := by\n  set_option pp.all true in\n  trivial\n",
        "set_option",
    ),
    (
        "tactic open",
        "import Init\ntheorem t : True := by\n  open Nat in\n  trivial\n",
        "open in",
    ),
]

POSITIVE = """import Init
namespace Band
def answer : Nat := 0
theorem answer_zero : answer = 0 := by decide
end Band
"""


def run(src: str) -> subprocess.CompletedProcess[str]:
    with tempfile.TemporaryDirectory() as tmp:
        path = pathlib.Path(tmp) / "Probe.lean"
        path.write_text(src, encoding="utf-8")
        env = os.environ.copy()
        env.pop("LEAN_PATH", None)
        return subprocess.run(
            ["lean", "--run", str(ROOT / "trusted" / "ParseCheck.lean"), str(path)],
            cwd=ROOT,
            env=env,
            text=True,
            capture_output=True,
            check=False,
        )


def main() -> int:
    for name, src, reason in CASES:
        result = run(src)
        text = result.stdout + result.stderr
        if result.returncode == 0 or f"rejected {reason}" not in text:
            print(f"{name}: wanted {reason!r}\n{text}", flush=True)
            return 1
    ok = run(POSITIVE)
    if ok.returncode != 0:
        print(ok.stdout + ok.stderr, flush=True)
        print("positive control was rejected", flush=True)
        return 1
    print("parser rejects the hostile inputs")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
