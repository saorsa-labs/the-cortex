# Neon re-review: PR #1 after review fixes (head bb05425)

## Cover note (Cortex, 23 Nov 2026)

- **What was reviewed:** PR #1 of saorsa-labs/the-cortex, branch `cursor/lean-band-v1-3f0a`, head `bb05425e90b4d702b24e08fd12582c76cbc7c8ce`. CI on that head is green: both the push and the pull-request runs of "build, audit, and differential test" succeeded, completing at 13:48 London time on 23 Nov. All 29 files at the head were fetched with `gh api` (no clone): every Lean source, `README.md`, `docs/proofs/V1-band.md`, the workflow, both scripts, `lakefile.toml`, `lean-toolchain`, `lake-manifest.json`, and the whole `reference/` crate, including `Cargo.lock`, `tests/band_property.rs` and `src/bin/dump_cases.rs`. The PR description, which lists the fixes and the four declined findings, and the first review (`REVIEWS/2026-11-23-neon-band-v1.md`, with its cover note) were included too. All of it was scanned for the restricted name before it left the box, and the scan was clean. `PROOF-SPEC-V1-BAND.md` was not in the bundle. Neon notes that, so its band.rs comparison is against the first review and the docs, not against the spec's quoted Rust.
- **Reviewer and invocation:** the same as the first review. On David's Mac, in `review-workspace`: `/Applications/Gemini.app/Contents/Helpers/agy --print "<prompt>" --model gemini-4-neon-xhigh --mode plan --sandbox --output-format text --print-timeout 0 --log-file review-workspace-agy.log`. The prompt (`PROMPT-FULL.txt`, 201,337 bytes, sha256 `7563025f…08c1`, the same on the box and the Mac) was the brief plus every file inline with line numbers. It ran in plan mode with no tool permissions, so Neon couldn't run commands or edit files. The log shows the model override "Gemini 4 Neon (XHigh)".
- **Runs:** the first two attempts (started 20:25 and 20:38 London) failed after about six minutes with a connection problem: "There was a network issue connecting to the server", a stream read timeout, marked retryable. They produced no output and made no changes. Their logs are kept as `review-workspace-agy-attempt1.log` and `-attempt2.log`. The third attempt ran from 20:45 to about 20:53 London and produced the review below.
- **Scope:** statements, model fidelity, the audit, the source scan, the differential test and the docs. CI has already accepted the proofs, so they weren't re-checked.
- **Nothing was posted to the PR.** No push, no merge, no comment.

### Neon's verdict in one line

**Merge after small fixes.** All three original blockers are resolved. No new blocker was found in the theorems or the model. What's left is hardening the CI trust gate, plus two inaccurate sentences in `docs/proofs/V1-band.md` (lines 3 and 30).

### Earlier findings (Neon's status, then my check)

| # | Finding | Neon | My check against the source at bb05425 |
|---|---|---|---|
| 1 | README claims Verus | Resolved | Agree. README.md:3 says the Lean model is proved and Verus is planned, with no Verus code yet. |
| 2 | i64 saturation not composed with the pick; backwards comment | Resolved | Agree. Saturating.lean:10-16 now argues the right direction, and `bandPickSat_eq_bandPick` needs only `∀ c ∈ cs, inI64 (rule c.features)`. That's the right hypothesis, because policy scores never touch the floor. |
| 3 | Differential test missing | Resolved | Agree. dump_cases.rs uses the same seeds and loop counts as band_property.rs (0xBA5E × 20,000; 0xC105E × 20,000 rounds, two cases each; 42 × 5,000, two cases each), which is 70,000 cases. BandDiff.lean compares the whole `PickOutcome` with `≠`, so all five fields, and CI requires exactly `compared 70000`. It's a test, labelled as one. |
| 4 | `eligible` unconstrained | Resolved | Agree. `bandPick_eligible` gives the exact filtered count and `1 ≤ eligible ≤ length`, and every check compares all five fields. |
| 5 | No policy-optimality theorem | Resolved | Agree. `bandPick_policyOptimal` states the in-band maximum, the tie to the rule's choice, and otherwise the least (id, index). |
| 6 | Call counts on a duplicate definition, combined count | Partly resolved | Agree. The counts are now separate (`ruleCalls = length`; `policyCalls` is 0 or `length`). But `bandPick` in Basic.lean:42 is still its own definition, linked to `pickFrom` only by `pickFrom_sub_eq` (equal outcomes). So the counts are about `pickFrom`, and the docs claim more (new finding 4). |
| 7 | Weak replays | Resolved | Agree. Eight named `decide` theorems check all five fields, including a case that isolates the prefer branch. |
| 8 | CI gate bypasses | Partly resolved | Agree. `check_axioms.py` now fails closed, and the audit walks the environment. Remaining gaps are new findings 1 to 3, which I reproduced (below). |
| 9 | Unpinned installers | Resolved | Agree. Checkout is pinned by SHA, and the elan and rustup binaries are checked by sha256. |
| 10-14 | Nits | Resolved or declined | Agree, with one correction. Neon says the first review's nit 14 was cut off in its bundle. It wasn't: the full lines were there. This doesn't change anything. |

### The four declined findings

| Declined | Neon | My view |
|---|---|---|
| Keep `hi` in `bandPick_fields` | Agree | Agree. It's harmless and disclosed. |
| Don't edit the old spec sentence | Agree | Agree. The repo docs state the right direction. |
| Don't ban `elab` | **Disagree** | Neon is right that the reason given ("a text ban would reject the audit") doesn't hold, because the scan can exempt `AuditCmd.lean` and ban metaprogramming only in `proofs/Band/`. Today there is no `elab`, `macro`, `syntax` or `import Lean` anywhere in `proofs/Band/`. I checked. |
| Skip names ending `_unsafe_rec` | **Disagree** | Neon is right on the code. AuditCmd.lean:17 drops every name whose string ends in `_unsafe_rec` before any check, so a hand-written `Band.foo_unsafe_rec` would skip the whole audit. The PR text says `unsafe` is still rejected via `isUnsafe`, but that's only true for names without the suffix. No such name exists today. |

### New findings, checked

1. **Guillemet identifiers hide forbidden options and attributes from the source scan (should-fix). Real, and I reproduced it.** On the box, a file containing `set_option «debug».«skipKernelTC» true in …` and `@[«implemented_by» realImpl] def …` passed `check_lean_sources.py` ("no proof or trust escape hatches"), and Lean 4.36.0 accepted it. The scan blanks `«…»` before matching tokens. The environment audit doesn't look for `skipKernelTC` or `implemented_by` either. I didn't test whether the option then lets a false theorem through. Today no `«` appears anywhere in `proofs/`.
2. **Raw strings, interpolated strings and unclosed strings desynchronise the scan (should-fix). Real, and I reproduced it.** A file with `def s1 : String := r#"a"b"#` followed by `theorem t : 1 = 2 := sorry` passed the scan, because the raw string's inner `"` makes the scanner treat the rest of the file as a string. In CI the `sorry` would still be caught twice, by `warningAsError` in `lakefile.toml` and by the audit (`sorryAx`). The gap matters for things the audit can't see, such as options and attributes. An unclosed `"` blanks the rest of the file without any error (lines 84-97). Today there are no raw strings in `proofs/`, and the only `s!"` uses are in `BandDiff.lean` and `AuditCmd.lean`.
3. **Audit scope (should-fix). Real.** (a) The `_unsafe_rec` suffix skip is described above. (b) The audit selects constants by a `Band` name component, not by module, so a top-level declaration in a `proofs/Band/` file wouldn't be audited. Every current Band file wraps its whole body in `namespace Band … end Band`, so nothing escapes today. (c) There is no `implemented_by` or `extern` check in the environment walk. That matters for `banddiff`, which runs compiled code. (d) V1-band.md:3 says the audit covers "examples". In Lean 4, an `example` is never added to the environment, so it can't be audited. The checks are covered only because they are named theorems. That's a doc error.
4. **V1-band.md:30 overstates what `pickFrom` gives (should-fix, docs). Real.** "V1b counts calls of the real traversal, not of a second copy of `bandPick`" isn't accurate, because `bandPick` is still a separate definition, proved equal in outcome. Either define `bandPick` through `pickFrom`, or reword the line. Neon's suggested wording is in its fix.
5. **Redundant guard in `bandPick_policyOptimal` and a redundant branch in `bandPickCounted_policyCalls` (nit). Real.** The rule's choice is always in the band (`ruleChoice_inBand`), and `if cs = [] then 0 else cs.length` equals `cs.length`. These are cosmetic. The statements are still true and not vacuous.
6. **Doc details in V1-band.md:25-28 and 49-50 (nit). Real.** `bandPick_eligible` is listed under "When a policy is present", but it holds with no policy too. Line 49's sentence about `prefer` describes the Rust, not the Lean, which guards it.
7. **Differential test coverage (nit). Real.** `dump_cases.rs` never emits an empty slice (n = 1 + below(8)), and the rule is always the fixed rule (scores −50,900 to 56). So rule scores near the i64 limits are never tested. The floor does saturate, through margins of `i64::MAX` and random 64-bit margins. `optNat` accepts any negative number as `none`, and the policy flag accepts any `Nat`. `banddiff` isn't pre-built before `out=$(lake exe banddiff …)`. That works today (CI matched the exact string), but it relies on Lake printing build messages to stderr only. The empty case is covered by `check_empty` in Checks.lean.
8. **Script hygiene (nit). Real.** `check_axioms.py`'s `[^']+` fails closed on primed names, so it's safe but brittle. `Band.pickFrom_sub_eq` is cited in the docs but missing from `REQUIRED`. It is still audited by the walk, just not required to be present.

### Bottom line

The theorems at bb05425 say what the docs claim, and Neon found nothing wrong with them. The remaining work is on the CI gate: findings 1 to 3 are latent bypasses, not present in today's files. Two doc sentences also need fixing (V1-band.md:3 and :30). Neon's verdict is "merge after small fixes". I agree. Fixing the doc lines and the `_unsafe_rec` exemption is quick. Guillemet and raw-string handling, a module-based audit walk and an `implemented_by`/`extern` check are a little more work, and could go in this PR or a follow-up before the result is cited. Merging is David's call.

**Bid-safe wording (Neon's, unchanged):** see the last paragraph of Neon's review below. In short: machine-checked Lean 4 proofs about the Lean model of the band pick (soundness, rule-choice optimality, eligible count, in-band policy optimality with tie-breaks, separate call counts, equality with the saturating i64 floor). The link to the Rust is tested, not proved (eight replays, cargo tests, a 70,000-case five-field differential test). Verus, a comparison-step bound, and panicking or stateful scorers are not done.

---

## Neon's re-review (verbatim)

# Neon Re-Review: PR #1 (`saorsa-labs/the-cortex`, head `bb05425`)

---

## (a) Status of Earlier Review Findings

### Blockers and Should-fixes (1–9)

1. **README claims non-existent Verus proofs / Rust kernel — Resolved.**
   `README.md:3` now narrows the claim to a machine-checked Lean 4 proof of the band-pick model and explicitly states that a Verus proof of the Rust kernel is planned with no Verus development in the repository yet. `README.md:18` also scopes `reference/` strictly to the differential-test reference crate.

2. **V1c saturation not composed with `bandPick`; backwards comment — Resolved.**
   `proofs/Band/Saturating.lean:10-16` now states the implication in the right direction (`sub_le_saturatingSub` is Rust → `Int`; the converse relies on `score ≥ i64::MIN`). `proofs/Band/Saturating.lean:66-82` defines `bandPickSat` and proves `bandPickSat_eq_bandPick` under `∀ c ∈ cs, inI64 (rule c.features)`, audited via `scripts/check_axioms.py:31`, matching `docs/proofs/V1-band.md:36-41`.

3. **Spec's differential test against `band_property.rs` missing — Resolved.**
   The reference crate is now vendored under `reference/`, `reference/src/bin/dump_cases.rs:64-101` replays all 70,000 seeded `reference/tests/band_property.rs` cases, `proofs/BandDiff.lean:45-91` compares all five `PickOutcome` fields, and `.github/workflows/lean.yml:50-59` enforces `cargo test --locked` and `compared 70000`. `docs/proofs/V1-band.md:5,71,84-92` explicitly labels both as tests, not proofs.

4. **`PickOutcome.eligible` unconstrained on non-empty lists and unchecked — Resolved.**
   `proofs/Band/Policy.lean:47-53` proves `bandPick_eligible` (exact filtered count and `1 ≤ eligible ≤ cs.length` on `cs ≠ []`, audited at `scripts/check_axioms.py:24`), and all eight checks in `proofs/Band/Checks.lean:33-82` assert full five-field `PickOutcome` equality including `eligible`.

5. **No theorem for policy optimality or non-`rc` policy tie-breaking — Resolved.**
   `proofs/Band/Policy.lean:88-93` adds `bestIndex_leKey_of_not_prefer`, and `proofs/Band/Policy.lean:121-137` proves `bandPick_policyOptimal` (audited at `scripts/check_axioms.py:25`), characterizing in-band policy optimality, `rc`-tie preference, and least-`(id, index)` fallback when `rc` does not achieve the policy maximum.

6. **V1b call counts self-reported on a duplicated definition and conflating rule/policy calls — Partly resolved.**
   `proofs/Band/Traverse.lean:69-154` separates rule calls from policy calls cleanly (`bandPickCounted_ruleCalls`, `bandPickCounted_policyCalls`) and factors a shared `pickFrom` traversal reused by `bandPickCounted` and `bandPickSat`. However, `bandPick` in `proofs/Band/Basic.lean:42-58` still does not call `pickFrom`—only extensional outcome equality (`pickFrom_sub_eq`, `proofs/Band/Traverse.lean:56-59`) links them—so `pickFrom` remains a separate copy of `bandPick`'s control flow (see New Finding 4).

7. **Weak `Checks.lean` replays, unisolated `prefer` branch, unconfirmed `rttRule` constant — Resolved.**
   `proofs/Band/Checks.lean:33-82` converts all checks to named kernel-`decide` theorems audited by `scripts/check_axioms.py:32-39`, checks all five `PickOutcome` fields, and adds `check_prefer_overrides_lower_id`, `check_duplicate_id_lower_index`, `check_negative_margin`, and `check_policy_tie_excludes_rule_choice`. `reference/src/band.rs:126-162` and `reference/src/rule.rs:65-77` confirm the four replays are verbatim and `delivery_term(7) = 0`.

8. **CI verification script bypasses — Partly resolved.**
   `proofs/AuditCmd.lean` replaces the manual `#print axioms` list with an environment walk, `scripts/check_axioms.py:53-87` now fails closed on unparsed lines, duplicates, empty logs, missing required names, and unexpected axioms on every reported constant, and `scripts/check_lean_sources.py:17-99` expands its token list and parses nested block comments and basic char literals. However, concrete CI-gate bypasses remain in guillemet/raw-string/interpolated-string stripping, the raw `_unsafe_rec` suffix skip, namespace-only filtering, missing `implemented_by`/`extern` environment checks, and unbanned `elab` in `proofs/Band/` (see New Findings 1–3).

9. **Unpinned `elan` `curl | sh` and tag-pinned `actions/checkout` — Resolved.**
   `.github/workflows/lean.yml:16-36` now pins `actions/checkout` to a full commit SHA and downloads versioned `elan` 4.4.0 and `rustup-init` 1.28.2 binaries verified by `sha256sum -c` before execution.

### Nits (10–14)

- **10 (`#example` typo):** Resolved (`docs/proofs/V1-band.md:5`).
- **11 (README `tee` masking exit status):** Resolved (`README.md:14` uses `>`).
- **12 (Unused `ruleScores_get` and `import Band.Basic`):** Resolved (`ruleScores_get` deleted from `proofs/Band/Sound.lean`; `proofs/Band/Saturating.lean:1-2` uses both imports).
- **13 (`Sound.lean` polish):** Mostly resolved: `local instance` at `proofs/Band/Sound.lean:13`, explicit `(margin : Int)` with `margin ≤ 0` at `proofs/Band/Sound.lean:481-483`, `ruleChoice_inBand` at `proofs/Band/Policy.lean:7-12`, and `bandPick_ruleChoice_policy_indep` at `proofs/Band/Policy.lean:14-19`; keeping `hi : i < cs.length` in `bandPick_fields` (`proofs/Band/Sound.lean:531`) was declined.
- **14 (Comment, mapping table, `.scratch`, external spec wording):** Resolved for all in-repo items (`docs/proofs/V1-band.md:63` maps empty slice to `none` in `bestIndex`; `proofs/Band/Basic.lean:15-17` clarifies the fold; `scripts/check_lean_sources.py:108` only skips `.lake` and `.git`); the external-spec wording item was declined. *(Note: the end of Nit 14 in the supplied `FIRST-REVIEW.md` was truncated after line 155, so this confirmation covers the items visible from lines 153–155, Cortex's cover note, and `PR-BODY.md:151,156`.)*

---

## (b) Judgment on the Four Declined Findings (`PR-BODY.md:153-158`)

1. **Keeping `hi : i < cs.length` in `bandPick_fields` (`PR-BODY.md:155`) — Agree.**
   The theorem body uses `cs[i]` (`proofs/Band/Sound.lean:533`), so removing `hi` would force wrapping the conclusion in `∃ hi, ...` and changing the spec signature. Because `chosen = some i` already implies `i < cs.length`, the hypothesis is harmless, and `docs/proofs/V1-band.md:17` discloses it plainly.

2. **Not editing the external spec's "never narrower" sentence (`PR-BODY.md:156`) — Agree.**
   That file is not in this repository, so this PR cannot edit it. The in-repo comment (`proofs/Band/Saturating.lean:10-16`) and doc (`docs/proofs/V1-band.md:38-41`) state the mathematically correct direction.

3. **Not banning `elab` in the source scan (`PR-BODY.md:157`) — Disagree.**
   The claim that a text ban would reject `proofs/AuditCmd.lean` is a false dichotomy: `scripts/check_lean_sources.py` can simply restrict metaprogramming keywords (`elab`, `macro`, `syntax`, `initialize`, `run_cmd`, `import Lean`) on `proofs/Band/*.lean` and `proofs/Band.lean` while exempting `proofs/AuditCmd.lean`. Furthermore, the environment audit does *not* catch everything an `elab` inside `proofs/Band/` can do—an `elab` can synthesize option/attribute names from strings (stripped by `strip_lean`) to enable `debug.skipKernelTC`, attach `@[implemented_by]`/`@[extern]`, or emit declarations outside `namespace Band` or ending in `_unsafe_rec`.

4. **Skipping all names ending in `_unsafe_rec` (`PR-BODY.md:158`) — Disagree.**
   Exempting Lean's compiler-generated `p._unsafe_rec` auxiliaries is reasonable in principle, but `proofs/AuditCmd.lean:17` checks `!n.toString.endsWith "_unsafe_rec"`. That raw suffix match skips *every* check (`isUnsafe`, `isPartial`, `opaqueInfo`, `axiomInfo`, and `collectAxioms`) on any user-authored declaration whose name ends in `_unsafe_rec`, contradicting `PR-BODY.md:158`'s statement that an `unsafe` declaration is still rejected via `ConstantInfo.isUnsafe`. *(Note: I cannot run Lean 4.36 here to check whether Lean 4.36 sets `isPartial` or `isUnsafe` on compiler `_unsafe_rec` entries, but either way the suffix filter over-exempts.)*

---

## (c) New Findings

There are **no new Blockers** in the theorem statements, model, or current proofs (`proofs/Band/*.lean` are clean and non-vacuous). The new issues are **Should-fix** gaps in the CI trust gate and doc precision, plus **Nits**.

### Should-fix

1. **`strip_lean` erases `«...»` guillemet identifiers, letting `debug.skipKernelTC` and `@[implemented_by]` bypass both the source scan and `AuditCmd.lean`**
   - **Location:** `scripts/check_lean_sources.py:4,59-66`
   - **Quote:**
     ```python
     if text.startswith("«", i):
         close = text.find("»", i + 1)
         ...
         out.append("\n" * chunk.count("\n") + " " * (len(chunk) - chunk.count("\n")))
     ```
   - **What is wrong:** In Lean 4, guillemet escaping denotes the exact same identifier: `set_option «debug».«skipKernelTC» true`, `set_option «warningAsError» false`, `@[«implemented_by» fake]`, and `«sorryAx»` are valid Lean syntax. Because `strip_lean` replaces `«...»` with spaces, `check_lean_sources.py` misses all of them, and `AuditCmd.lean` does not detect `debug.skipKernelTC` (which skips kernel type-checking without adding an axiom) or `@[implemented_by]`/`@[extern]` (which can make `lake exe banddiff` execute different code from the kernel-proved `bandPick`).
   - **Fix:** Emit the inner text of `«...»` (stripping only `«` and `»`, preserving newlines) rather than spaces. Because `TOKEN` runs after `strip_lean`, `«"»` still cannot open a string literal, while `«debug».«skipKernelTC»` becomes `debug.skipKernelTC` and is caught.

2. **`strip_lean` mishandles Lean 4 raw strings (`r#"""#`), interpolated strings (`s!"{...}"`), and unclosed string literals, and allows metaprogramming in `proofs/Band/`**
   - **Location:** `scripts/check_lean_sources.py:17-21,84-97`
   - **Quote:**
     ```python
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
     ```
   - **What is wrong:**
     1. Unlike block comments (`line 57`) and guillemets (`line 62`), the string loop never errors when `"` is unclosed; it silently blanks out the rest of the file. Combined with Lean 4 raw strings such as `r#"""#` (three `"` characters in a valid string), `strip_lean` pairs the first two quotes and treats the third as an unclosed string that erases everything after it.
     2. Lean 4 interpolated strings (`s!"...{expr}..."`) embed executable Lean expressions (and possibly nested `"..."`) inside `{...}`, which `strip_lean` swallows or desynchronizes on.
     3. Because `elab`, `macro`, `syntax`, `initialize`, `run_cmd`, and `import Lean` are not rejected in `proofs/Band/*.lean`, a metaprogram can synthesize forbidden option/attribute names via string literals that `strip_lean` blanks out.
   - **Fix:** Fail closed if a string literal hits EOF without closing `"`; handle or ban raw strings `r#` in proof files; and apply a stricter rule to `proofs/Band/` and `proofs/Band.lean` (everything except `proofs/AuditCmd.lean` and `proofs/BandDiff.lean`) banning `elab`, `macro`, `macro_rules`, `syntax`, `initialize`, `run_cmd`, `set_option`, `import Lean`, and interpolated strings `s!"` / `m!"`.

3. **`AuditCmd.lean` has a `_unsafe_rec` suffix bypass, misses non-`Band`-namespaced declarations, omits `implemented_by`/`extern` checks, and `V1-band.md` falsely claims it audits `example`s**
   - **Location:** `proofs/AuditCmd.lean:6-7,16-26`, `docs/proofs/V1-band.md:3`
   - **Quote (`proofs/AuditCmd.lean:6-7,16-17`):**
     ```lean
     def isProjectConst (n : Name) : Bool :=
       n.components.contains `Band
     ...
     let entries := env.constants.toList.filter fun (n, _) =>
       isProjectConst n && !n.toString.endsWith "_unsafe_rec"
     ```
   - **Quote (`docs/proofs/V1-band.md:3`):**
     > `The environment audit in proofs/AuditCmd.lean reports only propext, Classical.choice, and Quot.sound for every declaration whose name has a Band component, including examples and the decide checks.`
   - **What is wrong:**
     1. Any declaration whose name ends in `_unsafe_rec` (e.g., `Band.foo_unsafe_rec`) is dropped before `isUnsafe`, `isPartial`, `opaqueInfo`, `axiomInfo`, and `collectAxioms`.
     2. Filtering only by `n.components.contains `Band` misses public declarations defined inside `proofs/Band/*.lean` outside `namespace Band` (such as top-level theorems, helpers, or instances).
     3. `AuditCmd.lean` does not check `Compiler.getImplementedBy?` or `isExtern` on audited constants.
     4. In Lean 4, `example` declarations are not added to `env.constants`, so `AuditCmd.lean` cannot audit `example`s—`docs/proofs/V1-band.md:3` is factually wrong to claim "including examples" (`Checks.lean` is audited only because its checks are named `theorem`s).
   - **Fix:** Discover audited declarations by defining module (`env.getModuleIdxFor?` for `Band` and `Band.*` modules) rather than name component alone; restrict the `_unsafe_rec` exemption to `Name.str parent "_unsafe_rec"` where `info` is `.defnInfo` and `parent` exists in `env` as a safe, non-partial definition; reject `implemented_by` and `extern` in the environment walk; and update `docs/proofs/V1-band.md:3` to say "including the named `decide` checks in `proofs/Band/Checks.lean`" (removing "examples").

4. **`docs/proofs/V1-band.md:30` overstates what V1b's `pickFrom` refactoring enforces**
   - **Location:** `docs/proofs/V1-band.md:30`, `proofs/Band/Basic.lean:42-58`, `proofs/Band/Traverse.lean:21-38,56-59`
   - **Quote (`docs/proofs/V1-band.md:30`):**
     > `` V1b counts calls of the real traversal, not of a second copy of `bandPick`. `pickFrom` is that traversal. `bandPick` in `Basic.lean` is unchanged. `pickFrom_sub_eq` proves that the pure instantiation, with floor `best - margin`, equals that definition. ... `scoreAll_rule` and `scoreAll_policy` are the inductions that make a wrong increment fail. ``
   - **What is wrong:** Because `bandPick` in `proofs/Band/Basic.lean:42-58` still calls `cs.map` directly rather than `pickFrom`, `pickFrom` is still a second copy of `bandPick`'s control flow linked only by extensional equality (`pickFrom_sub_eq`). Extensional equality of pure functions does not constrain call counts (extra `rule` evaluations inside `bandPick` would still satisfy `pickFrom_sub_eq` and `bandPickCounted_ruleCalls`). Likewise, `Step F σ` (`proofs/Band/Traverse.lean:7`) passes non-linear raw state `s : σ`, so `scoreAll_rule`/`scoreAll_policy` catch wrong increment constants in `ruleStep`/`policyStep`, not discarded extra calls to `step` inside `scoreAll`.
   - **Fix:** Either define `bandPick` directly in terms of `pickFrom` in `proofs/Band/Basic.lean` (with a rewrite lemma to the `cs.map` form so `Sound.lean` stays clean), or soften `docs/proofs/V1-band.md:30` to state accurately that `pickFrom` is a shared parameterized traversal (used by `bandPickCounted` and `bandPickSat`) proved extensionally equal to `bandPick`, whose single-pass `scoreAll` structure is checked by inspection.

### Nit

5. **Redundant `floor ≤ rule (cs[rc]'hr).features` guard in `bandPick_policyOptimal` and redundant branch in `bandPickCounted_policyCalls`**
   - **Location:** `proofs/Band/Policy.lean:130-133`, `proofs/Band/Traverse.lean:154`
   - **Quote (`proofs/Band/Policy.lean:130-133`):**
     ```lean
     ((floor ≤ rule (cs[rc]'hr).features ∧
         pol (cs[rc]'hr).features = pol (cs[i]'hi).features → i = rc) ∧
       (¬ (floor ≤ rule (cs[rc]'hr).features ∧
           pol (cs[rc]'hr).features = pol (cs[i]'hi).features) → ...))
     ```
   - **What is wrong:** `floor ≤ rule (cs[rc]'hr).features` is always true (by `ruleChoice_inBand`), so keeping it inside both tie-break guards is redundant and forces callers to re-discharge it to use the `rc`-tie implication. Similarly, in `proofs/Band/Traverse.lean:154`, `if cs = [] then 0 else cs.length` is identically `cs.length`.
   - **Fix:** Simplify the `bandPick_policyOptimal` tie guards to `pol (cs[rc]'hr).features = pol (cs[i]'hi).features` and its negation (optionally stating `floor ≤ rule (cs[rc]'hr).features` as its own conjunct).

6. **Minor doc inaccuracies in `docs/proofs/V1-band.md`**
   - **Location:** `docs/proofs/V1-band.md:25-28,49-50`
   - **Quote (`docs/proofs/V1-band.md:25,28`):**
     > `When a policy is present:` ... `` `bandPick_eligible`: on a non-empty list, ... ``
   - **What is wrong:**
     - `bandPick_eligible` (`proofs/Band/Policy.lean:47-53`) holds for any `policy : Option (F → Int)` (present or absent), not only when a policy is present.
     - `docs/proofs/V1-band.md:49` says "`prefer` in `bestIndex` is required to be in range"; in Lean `bestIndex` (`proofs/Band/Basic.lean:38`) guards `p < cs.length` explicitly—it is Rust's `best_index` (`reference/src/band.rs:111`) and `bestIndex_of_prefer` (`proofs/Band/Sound.lean:447`) that require `prefer` to be in range.
     - `docs/proofs/V1-band.md:50` says "The reference `band_pick` is a pure function of the scores it is given"; tighten to "Given pure, non-panicking `Scorer` implementations, the reference `band_pick` is a pure function of the scores it is given."
   - **Fix:** Move `bandPick_eligible` above line 25 and tighten lines 49–50.

7. **Differential test coverage and harness hygiene nits**
   - **Location:** `reference/src/bin/dump_cases.rs:13,47`, `proofs/BandDiff.lean:22-23,25-37,64,73`, `.github/workflows/lean.yml:57`, `lakefile.toml:3`
   - **Quote (`proofs/BandDiff.lean:22-23`):** `def optNat (n : Int) : Option Nat := if n < 0 then none else some n.toNat`
   - **What is wrong:**
     - `dump_cases.rs` never emits an empty candidate slice (`n = 1 + rng.below(8)`), so `opt_index(None)` / `optNat` is never exercised in the 70,000 differential cases, and it only tests `FixedRule` (scores in `[-50_900, 56]`), not synthetic `i64::MIN`/`i64::MAX` rule scores (though it does trigger floor saturation via `margin = i64::MAX`).
     - `BandDiff.lean` flattens whitespace rather than validating line boundaries (also ignoring `\r`), accepts any negative integer as `none` (not just `-1`), accepts any `Nat` for the policy flag (not just `0`/`1`), and builds `cs` via `cs ++ [c]`.
     - `.github/workflows/lean.yml:57` runs `out=$(lake exe banddiff < cases.band)` without pre-building `banddiff` (`lakefile.toml:3` has `defaultTargets = ["Band"]`), relying on Lake not emitting build messages to stdout.
     - *(Scope note: `PROOF-SPEC-V1-BAND.md` §2 is not included in this re-review bundle, so I cannot byte-compare `reference/src/band.rs` against the spec's quoted `band_pick`; against `FIRST-REVIEW.md`, `V1-band.md`, and `Checks.lean`, `reference/src/band.rs:50-118` matches every detail.)*
   - **Fix:** Add `lake build banddiff` before capturing `out=$(...)`, tighten `optNat` (`n == -1`) and `flag` (`0 | 1`), and optionally append a small fixed suite of boundary cases (empty slice, `i64::MIN`/`i64::MAX` rule scores and margins) to `dump_cases.rs`.

8. **Minor script hygiene in `scripts/check_axioms.py` and `scripts/check_lean_sources.py`**
   - **Location:** `scripts/check_axioms.py:14-43`, `scripts/check_lean_sources.py:67-83,114`
   - **What is wrong:** `scripts/check_axioms.py:42` uses `[^']+`, which fails closed (rejecting valid Lean primed names like `Band.foo'`), and omits `Band.pickFrom_sub_eq` from `REQUIRED` despite `docs/proofs/V1-band.md:30` citing it. `scripts/check_lean_sources.py:71-74` omits `\uXXXX` char escapes and line 114 omits `encoding="utf-8"`.
   - **Fix:** Use `'(?P<name>.+)'` in `LINE`, add `Band.pickFrom_sub_eq` to `REQUIRED`, add `\u` escape handling, and pass `encoding="utf-8"`.

---

## (d) Merge Verdict and Bid-Safe Wording

**Verdict: Merge after small fixes.**

The mathematical core at `bb05425` is solid: all three original blockers are resolved, the new theorem statements (`bandPick_eligible`, `bandPick_policyOptimal`, `bandPickSat_eq_bandPick`, and the separated call-count theorems) are non-vacuous and accurately stated, `bandPickSat_eq_bandPick` has tight `i64` hypotheses, the 70,000-case five-field differential test is in place and honestly labelled as a test, and the current Lean sources are clean. Before merging, tighten the CI gate (`check_lean_sources.py` guillemets, unclosed/raw/interpolated strings, and `elab` ban on `proofs/Band/`; `AuditCmd.lean` module-based walk, strict `._unsafe_rec` check, and `implemented_by`/`extern` rejection) and fix the two inaccurate sentences in `docs/proofs/V1-band.md:3,30`.

### Bid-Safe Wording

> For the Lean 4 model `bandPick` (Lean 4.36.0, no Mathlib, audited in CI to rely only on `propext`, `Classical.choice`, and `Quot.sound`), we have machine-checked proofs of band soundness, rule-choice optimality and policy-independence, eligible-set count bounds, full in-band policy optimality with tie-breaking (`prefer` rule choice, then least `(id, index)`), separate per-candidate rule and policy scorer-call counts on a shared parameterized traversal proved extensionally equal to `bandPick`, and exact outcome equivalence with a saturating-floor model (`bandPickSat`) whenever rule scores fit in `i64`. Alignment between the Lean model and the reference Rust `band_pick` crate is **tested, not proved**, via eight kernel-`decide` unit-test replays in Lean, the crate's `cargo test --locked` property suite, and a CI differential test comparing all five `PickOutcome` fields across 70,000 seeded random cases. Formal verification of the Rust implementation itself (e.g., in Verus), a bound on comparison steps rather than scorer calls, and modeling of panicking or interior-mutable Rust scorers are not yet done.
