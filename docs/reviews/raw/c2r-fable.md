**MERGE: NO**

Two blocking issues, both in what the PR claims rather than in the proofs themselves. I could not run Lean or Verus here (neither is installed), so everything below is from reading the source, plus running the Python scanner and its tests locally.

## Blocking

**1. The pinned theorem `costOutcome_eq_bandPick` does not tie the counts to the algorithm.**
- `costOutcome` (end of `trusted/Spec.lean`) is a textual copy of `bandPick` (`trusted/Spec.lean:49-65`). The proof in `proofs/Band/Compare.lean` is `unfold costOutcome bandPick; rfl`.
- `costOutcome` never mentions `selectionCounts`, so the theorem says nothing about the counters. The cost model has no outcome.
- README and `docs/proofs/V1-band.md` present it as the link ("shows the model's outcome is `bandPick`"). That is misleading, and it is pinned in `Statements.lean` and `required.txt` as if it carried weight.
- The only real ties are `maxCount_spec`, `filterCount_spec` and `argminCount_spec`, and they are in neither `required.txt` nor `Statements.lean`.
- No theorem shows that the `idx`/`tied`/`best` inside `ruleSelectCounts` and `policySelectCounts` are the ones `bestIndex` computes. By reading, they do mirror `bestIndex` (`trusted/Spec.lean:36-47`), including the prefer guard order.
- Fix: either define one instrumented function returning `(PickOutcome × Nat × Nat)`, prove its first component equals `bandPick`, and define the counts as its projections; or drop `costOutcome` and its pin and say plainly that the correspondence is by inspection.

On whether the bounds are vacuous: they are not defined from the bound, but they are shallow. `filterCount` always returns `l.length`, and `maxCount` and `argminCount` return `length - 1`, so the `3n`/`6n`/`4n+1`/`8n+1` theorems are arithmetic over list lengths. The arithmetic checks out, and `scoreComparisons_two = 5` matches 1 + 2 + 2. The bounds say nothing about the Rust `best_index`; the docs do state this.

**2. The Verus source scan misses escapes the docs say it rejects, and CI never checks that Verus proved anything.**
- I ran `scan_text` on hostile inputs. It accepts:
  - `#![cfg(not(verus_keep_ghost))]` as a crate attribute. The `TOKEN` regex only matches `cfg(` immediately followed by `verus_`, and `OUTSIDE` allows any inner attribute.
  - `#[cfg(any(verus_keep_ghost))]` on an item inside `verus!`.
  - `axiom fn bad() ensures false;`. I could not confirm whether `--no-cheating` rejects this in the pinned release.
  - `#[verifier::exec_allows_no_decreases_clause]`.
- The first one would, as far as I can tell, hide the whole crate from Verus while a normal build still compiles it. The CI step only checks the exit code, so a run that checked zero functions would pass.
- `docs/proofs/V1-verus.md` says the scan rejects `cfg(verus_...)` and that no escape is allowed. That overstates what the scanner does.
- Fix: reject any `verus_` identifier inside any `cfg`/`cfg_attr`, reject `axiom`, add these as test cases, and have CI assert the expected "N verified, 0 errors" line.

The current `verified/src/lib.rs` is clean: the scan passes, and I see no `assume`, `admit`, `external_body` or cfg tricks in the diff.

## Central questions

**Q1 (cost model):** covered in blocking item 1. The 13 new definitions enlarge `trusted/Spec.lean`, but none of them changes `bandPick`. The `argminStep` hoist is the same term moved from `Sound.lean`.

**Q2 (Verus ties Rust to spec):** partly.
- `reference::band_pick` now delegates to `band_core::band_pick`. The old loops are deleted, so there is no gap between a proved copy and a shipped copy.
- The contract on `band_pick` is substantive: range, argmax with tie-break, saturating floor, eligible count, policy optimum and prefer rule.
- `ScoreAdapter` (`reference/src/band.rs`) implements `band_core::Scorer` outside Verus, so the `score == spec_score` obligation is assumed for every scorer. That includes `FixedRule` and `PointsTable`: their score functions are Verus-checked individually, but no checked `Scorer` impl connects them to `band_pick`. The docs disclose this for closures, less clearly for the fixed rule.
- The Verus spec and the Lean `bandPick` are linked only by the differential test, not by proof.
- `points_table_score` keeps the old fold order (`Feature::ALL`, `reference/src/features.rs:46`), which matters under saturation.

**Q3 (gates weakened):** none found.
- `ParseCheck.lean` only adds `Band.Compare` to the import allowlist.
- `ReplayCheck.lean`, `check_lean_sources.py` and `syntax-kinds.txt` are untouched.
- `Statements.lean` and `required.txt` only gain entries.
- The workflow only adds steps and bumps Rust from 1.83.0 to 1.99.1; the kernel-replay job is unchanged.

## Non-blocking

- **`replay_cases` is close to a self-comparison.** `cases.band` is produced by `dump_cases`, which calls `policy_poc::band_pick` and therefore `band_core::band_pick`. The second `compared 70011` adds almost no evidence, and the README row "The Verus replay of those same cases" should say so.
- **The original selector from the design study is gone.** Nothing tests `band_core` against it any more; the Lean differential test is the only independent check. Consider keeping the old loops as a `#[cfg(test)]` oracle.
- **Leftover `check-cfg` entry.** `verified/Cargo.toml` declares `cfg(verus_only)` with a comment about ghost imports, but the source uses no such cfg and the scanner forbids it. Remove it.
- **Arrow style.** The new `Statements.lean` entries use `↦` where the existing ones use `=>`. This is harmless because the strings are elaborated, not compared as text.
