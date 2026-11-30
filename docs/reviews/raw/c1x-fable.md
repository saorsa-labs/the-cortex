**Not run: no `lean`/`lake` on this machine, so all four are from reading the code.**

**1. Duplicate-name skip — AGREE, upgrade to BLOCKING (with one caveat on Neon's exploit).**
- **Build accepts it:** the `Band` lib has no globs and `BandDiff` imports only `Band.Basic`, so `Band.A` and `Band.Sound` never share an environment. `lake build` emits both oleans, and `isPackage` accepts `Band.A`.
- **Audit passes:** `Band.A` sorts first, so the real `Band.bandPick_sound` hits `continue` at `:137` and its axioms are never computed. `required` passes, and the skip also suppresses the duplicate line that `check_axioms.py` would reject. `leanchecker` does not object to `sorryAx`.
- **Caveat:** a literal `sorry` does not get through as written. `TOKEN` matches `sorry`/`sorryAx`, and `warningAsError = true` turns "declaration uses sorry" into a build error. The exploit needs a scanner bypass (G2–G5 or item 2) to hide the `sorry` and a `set_option warningAsError false`.
- **Why blocking anyway:** the trusted checker should not depend on the regex scanner we both agree is broken. The fix is to fail on any duplicate name.

**2. Extra scanner bypasses — AGREE, BLOCKING (same class as G2–G5).**
- **`f!'"'"`:** Lean's identifier-rest characters include `!` and `?`, so Lean reads ident `f!'` plus string `"'"`. The scanner reads char literal `'"'` and then an open string.
- **`f!r"\""`:** `parse_raw` sees `!` as a non-identifier character, consumes `r"\"`, and leaves a stray `"` that opens a string.
- **`s! "{ '"' }"`:** `:214` requires `!"` with no space, so the scanner uses normal-string parsing and ends at the inner quote. This relies on Lean allowing whitespace after the `s!` token, which I believe but could not test.
- **`panic!"{/-"`:** `_interpolation_bang` accepts any identifier, so a plain string opens a fake hole and block comment. A later `-- -/}"` closes it, with everything between blanked.

**3. Planted `Lean/Replay.olean` — AGREE, BLOCKING, but as an instance of the agreed LEAN_PATH finding.**
- The artifact directory precedes the toolchain libdir (workflow `:97`), so `import Lean.Replay` resolves to the planted file. That replaces `Kernel.Environment.replay`, and its `initialize` declarations would run at import.
- Planting it needs build-job code execution (G6, a `lakefile.lean`). Plain sources cannot do it, because `Lean.Replay` is outside the `Band` roots.

**4. Allowlist discrepancy — AGREE, MINOR (non-blocking).**
- The mismatch is real, but it fails closed: any package module importing `BandDiff.X` trips `:116`. Align the two lists.

FINAL PR #1 MERGE-READY: NO