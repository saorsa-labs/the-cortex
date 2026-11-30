**1. `implemented_by`/`extern` check is dead: DISAGREE. SHOULD-FIX (fixture only).**
- Lean v4.36.0 source, fetched to scratch: `finalizeImport` calls `setImportedEntries` unconditionally (`Environment.lean:2742`). `loadExts` gates only `finalizePersistentExtensions` (`:2773-2774`).
- `getParam?` reads `ext.getModuleEntries env modIdx` for imported declarations (`Attributes.lean:313-318`), and `isExtern` uses the same path (`ExternAttr.lean:75,119`).
- So `ReplayCheck.lean:177-182` sees the entries. This is from reading; no toolchain here, so not run.
- Neon's `data.entries` check is still worth adding, since the lookup binary-searches and so trusts entry order. Keep the negative fixture.

**2. Artifact download into the checkout: AGREE. BLOCKING, merged with R1.**
- My earlier "clean download directory" was wrong: `lean.yml:85-90` is the only handling.
- `allowed` accepts any `Band/…` or `Band.*` name (`check_artifact.py:14-21`, `ReplayCheck.lean:83-85`).
- `readPart` audits only the last part (`:127`), and `.private` is read only if `.server` exists (`:118-122`).
- A committed `Band/X.olean.server` survives the download (action behaviour from memory) and replaces what is audited.
- This removes R1's precondition of code execution during the build.
- Fix: download outside the checkout, reject `.server`/`.private`, and require `parts.size = 1`.

**3. Scanner: AGREE on all three.** Scanner side run from scratch; Lean lexing not run.
- **(a) BLOCKING.** With a trailing `theorem bad : False := sorry -- "`, Neon's input returns no hits; without the comment it reports `sorry`.
- **(b) BLOCKING.** `f™'"'"` and `f™r"\""` each hide the next command; with `fa` in place of `f™`, `sorry` is reported.
- **(c) BLOCKING for `#eval«x»`**, which strips to `#evalx` with no hit and executes at build time. `axiom«x»`, `0sorry` and `«x»sorry` also return no hits, but the replay and axiom audit catch them: SHOULD-FIX.

**4. N3: upgrade to BLOCKING**, merged with 3(b). The cause is the same: `isalpha`/`isalnum` at `check_lean_sources.py:45-50`. The header symptom alone stays low impact.

**Blocking list I endorse**
1. N1: `INTERP` names that are not tokens under `Init`.
2. N2: `0x`/`0o`/`0b` literals swallow letters.
3. N4: `notation`/`infix` family not banned.
4. N5: `--` or `/-` after an operator character.
5. R1: `constNames`/`constants` consistency, and audited constants present in the replayed environment.
6. Neon 2: artifact directory and olean parts.
7. Neon 3a: comments between an interpolation macro and its string.
8. Neon 3b with N3: Lean's identifier ranges; fail closed on unknown non-ASCII.
9. Neon 3c: emit a separator around `«»` and numbers.

FINAL PR #1 MERGE-READY: NO