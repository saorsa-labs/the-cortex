# Policy update mechanisms: neuroevolution (A) and LLM-written weights (B)

Status: **design only.** Drafted by Cortex on 1 Dec 2026, with design input from Claude Fable (`claude-fable-5-2`) and Gemini Carbon (`gemini-4-carbon-high`). Their outputs are in [../research/ai-consultations/](../research/ai-consultations/), and the research behind this design is in [../research/research-landscape.md](../research/research-landscape.md). There is no code yet. Nothing in this document is proved or tested. Only V1 (Band soundness) is accepted by a proof checker in this repo's CI. Every other claim here is a target, an estimate or an open question, and each one says which.

## 1. What this adds, and what it doesn't change

David asked for two new ways of producing policy updates:

- **(A) Neuroevolution-style weight perturbation.** Seeded mutation of a points table or small net, scored offline. Covers ES, GA and NEAT-like methods.
- **(B) LLM-driven direct weight coding.** An LLM writes or edits the weights, or writes a small program that emits them. This is the "written weights" of the design study, with an LLM as the writer. It also covers closed-form weight writing such as Plato's Imprint ([landscape §6.1](../research/research-landscape.md#61-closed-form-weight-writing-across-models-platos-key-and-platos-imprint)), where the "writer" is a computation rather than an LLM.

Both are **untrusted proposers that run outside the kernel.** The kernel sees only proposal bytes. Each proposal takes the existing path unchanged:

```
proposer (A or B, off-kernel)
   -> admission: size cap, signature + capability, dedup, checker (V2)
   -> shadow (decides nothing)
   -> Trial (contested decisions only; z rules of the design study)
   -> adopt
   -> Watch (for as long as it runs; removal + cooling; re-entry only by a fresh live Trial)
Band (V1) applies to every decision, whatever policy is installed.
```

Nothing below weakens the Band, the checker, the Trial or the Watch. Every addition is either a tightening (budgets, gates, deadlines) or happens outside the kernel. No rule may depend on what a proposal says about where it came from.

## 2. The guarantee that already holds

V1 (`bandPick_sound`, accepted in CI) holds for **every** policy function. So whatever A or B produces, on every decision the chosen option's rule score is at least the rule's best minus `max(margin, 0)`. This needs nothing from the proposer, the checker or the Trial. Both consultants pointed this out independently.

What V1 does not give, and what the study's own figures show:

- It bounds the rule's score, not true cost. In the study's toy worlds a fixed margin let up to 24% extra cost through on badly fitted nodes (study p7, p30; [sources.md](../research/sources.md)).
- A search inside plain weight limits found a 62.5% patch (study p53 to 54). Mechanism A is that kind of search, run continuously. So, beyond the Band, containment rests on the checker plus Trial and Watch, and those are statistical.

## 3. Proposal format (shared by A and B)

```
Proposal v1
  point     : u16                  decision point
  kind      : STEPS44 | NETCAP     NETCAP = capped small integer net (section 3.2)
  parent    : hash                 incumbent, or the fixed rule written as weights (V3)
  body      : integers only (STEPS44: base + 43 steps; NETCAP: fixed topology encoding)
  origin    : informational only   A: {algo_ver, seed, generation, member, log_hash}
                                   B: {model_id, prompt_hash, output_hash, generator_hash?}
  proposer  : node id, capability ("propose on point"), signature
  id        = hash(canonical body bytes)            # signature excluded
  behaviour = hash(dense rank vector over all 65,536 feature points)
```

### 3.1 Points tables (STEPS44)

This is the rung 1 form of the design study: a base plus 15 rtt steps and 7 steps each for loss, delivery, age and balance, so 44 numbers (V3 spec). Fable wrote it as 48 per-level values and Gemini as `[i32; 16] + 4 × [i32; 8] + base`. These are equivalent encodings.

- **Canonical form.** Adding a constant to every policy score changes no pick, because the policy only orders candidates inside the band. So the canonical id sets the base to 0 (both consultants proposed this). The checker's own base limit still applies to the table that runs.
- **Behaviour fingerprint.** Two scorers that induce the same weak order on all 65,536 points give the same pick on every decision, with ties broken by the same index rule. The fingerprint is a hash of that order, so two proposals with the same fingerprint count as the same policy for budgets, cooling and trial history. That makes it cheap to catch a near-clone with one entry changed. (Target lemma, section 9.)

### 3.2 Small nets (NETCAP)

- Size cap fixed in the kernel. Both consultants proposed at most 2 layers and a few dozen to a few hundred integer weights, with saturating integer arithmetic and no floats. Exact caps are an open question.
- **Expand to a table at admission.** The feature space has 65,536 points, so the node evaluates the net once on every point and stores the integer table. Every checker property (directions, tie-only roles, step limits) is then checked by enumeration, exactly as V3 checks the fixed rule. At decision time the kernel only does a lookup. Both consultants converged on this. Gemini asks whether nets are needed at runtime at all. The answer in this design is no: a net is only a compact way to write a table.
- The design study reports "9 ms for 65,536 inputs" for its rung 3 check ([sources.md](../research/sources.md)). The consultants' microsecond figures are estimates and have not been measured.

## 4. Admission (cheapest check first, each bounded)

1. Size cap and kind. Reject anything over `MAX_PROPOSAL_BYTES`.
2. Signature, and a `propose` capability on this decision point, checked by the kernel's one `decide` function. Capabilities can be revoked without touching membership (open question 10).
3. Id and behaviour fingerprint not already seen this cooling period.
4. NETCAP only: expand to a table.
5. Checker (V2). The kernel never repairs a proposal. Repair is the proposer's job (section 6). A violation means rejection.
6. Bounded queue per point (Fable suggests 4, with half reserved for proposals made on this node). Deterministic eviction. A per-peer rate limit (Fable suggests 1 per point per epoch) bounds the check-time cost of flooding.

## 5. Gates around the Trial

These come before or around the existing Trial. Its z rules stay as the design study gives them.

- **Shadow gate.** In shadow the proposal decides nothing. Count its contest rate over a fixed window, and drop a proposal that would contest too rarely to reach n = 64 before the deadline. Gemini suggests a window of 4,096 decisions and at least 32 contests. This stops "slot squatting" by near-clones that hold the one trial slot while contesting almost nothing (both consultants).
- **Fresh samples.** The Trial uses only samples collected after the shadow window, so shadow selection can't bias the Trial's statistics (Gemini).
- **Trial deadline.** A fixed number of decisions. On expiry the result is "not adopted". The design study has no deadline. This adds one.
- **Unpredictable sampling.** Which contested decisions are trial samples is decided by a keyed PRF over (node secret, point, decision counter). The node commits to the key's hash when the trial starts and reveals the key in the replay log afterwards. Peers can't predict which decisions are samples, yet replay is exact (Fable). Gemini raises the same attack ("honeypotting"), where a peer behaves well only while it is being tested.
- **Successor rule.** When a policy is already adopted, a new candidate must still pass the Trial against the fixed rule. It must also not be clearly worse than the incumbent on decisions where the two differ (z > −2.33 on both measures). Without this, a candidate that beats the rule but is worse than the incumbent could replace it (Fable).
  - *Decision, 8 Dec 2026: the build refuses successor trials.* The offline prototype in `policy-update/`, built after this design was drafted (PR #17), starts a Trial only at a point with no adopted policy, and refuses a candidate at a point that has one. The reason: beside an incumbent, the rule decides only the Watch's control samples, so the rule arm, the candidate arm and the incumbent arm would come from different decision populations, and the comparison would be confounded. A sound successor trial needs both arms of each comparison drawn from one population by keyed randomisation. That is future work. Until then an adopted policy is retired only by a Watch removal. This departs from the successor rule above, and was signed off by David Irvine, 8 Dec 2026. The rule above stays as the design for when same-population sampling is built.
- **Coverage clamp (option, needs simulation).** Record which feature levels the Trial saw at least k times. After adoption, use the policy's pick only when the deciding candidates lie in covered levels, and otherwise use the rule's pick. This targets "sleeper" proposals that copy the rule on common cells and differ on rare ones (Fable). Gemini calls these "Trojan cliffs" and notes that additive monotone tables leave little room for them, while nets leave more. This only narrows what the policy may do, but it changes what the Watch sees, so it must be simulated before it is adopted.

## 6. Mechanism A: seeded integer neuroevolution

- **Where it runs.** Outside the kernel, on the node's own logs. It never evaluates population members live. Live exposure happens only through the Trial.
- **Search space.** The 43 steps of STEPS44 (or NETCAP weights inside the cap), starting from the parent.
- **Perturbation.** Antithetic integer steps. Fable proposes {−QUANT, 0, +QUANT} per entry. Gemini proposes {−2…+2} QUANT units on a sparse random mask, 32 children per generation, and EGGROLL-style rank-1 integer updates for nets. Both are integer-only. Which works better is an open question for simulation.
- **Randomness.** A counter-based PRNG (Gemini proposes ChaCha8) seeded by `hash("cortex-evo-v1" ‖ parent_id ‖ epoch ‖ node_id ‖ generation)`. This follows the deterministic, rebuilt-on-demand noise of OpenAI ES and EGGROLL.
- **Repair.** An off-kernel projection onto the checker's constraints: running max or min per feature for directions, rounding to QUANT, clamping to limits, and scaling the tie spread down. Every child is then checker-valid by construction, and the kernel still re-checks. Both consultants proposed this. It is a target lemma: "repair output always passes the checker" (section 9).
- **Fitness.** Integer sums over logged paired samples (copies and Watch rule-arm data). Gemini proposes scoring each child by the worse of its two-measure lower bounds. This is off-policy and will overfit the log. That is safe, because the Trial decides, but it wastes trial budget, so shadow and budgets matter.
- **Output.** At most one proposal per point per epoch from local evolution.
- **Replay.** `(algo_ver, seed inputs, parent_id, log_hash)` rebuilds the proposal bytes exactly. A mismatch only shows that the origin claim was false. It is logged, and nothing depends on it.
- **NEAT-style growth** is allowed only inside the NETCAP cap. David's `dirvine/brain` (Rust NEAT) could serve as an offline proposer once its output is integer ([david-irvine-repos.md](../research/david-irvine-repos.md)).
- **Across nodes.** Nodes may share `(seed, member, integer fitness)`, as in FedKSeed and EvoFed, and combine them with an integer median or trimmed mean. The result is only another proposal, and every node still runs its own Trial. Byzantine-robust aggregation fails against small coordinated shifts ([landscape §11](../research/research-landscape.md#11-byzantine-robust-and-federated-evolution)). Shared fitness may suggest a proposal. It may never replace a Trial.

## 7. Mechanism B: LLM-written weights

- **Where it runs.** In a separate process outside the kernel, holding only a `propose` capability for named points.
- **Input is integers only.** The current table, quantised histograms per feature level (or per cell), and coarse past verdicts. No peer ids, no strings from peers and no raw logs. This stops peers from steering the proposer through prompt injection. Both consultants proposed it, independently, and EvoLLM (Lange et al.) shows an LLM can search from discretised numbers alone. The canonical prompt bytes are hashed.
- **Output, one of three:**
  1. A STEPS44 or NETCAP body directly. The harness repairs it, signs it and submits it.
  2. A generator program in a restricted integer language (no floats, no I/O, no clock, fuel-limited) that emits the body. **Consultants disagree here** (section 11). Fable says receivers never run it: the proposer runs it and ships the table, and auditors can re-run it. Gemini says receivers run it once at check time in a deterministic Wasm subset (fuel capped, no float opcodes) and assert that the bytes match. This design takes Fable's position by default, because it keeps arbitrary code out of every node's check path. Running it on the receiver stays an open question.
  3. A closed-form edit, as in Plato's Imprint: a computed weight change that moves this table towards a donor's adopted table through a shared representation. For our 44-number tables the "rotation" is trivial, because every node uses the same features, so the useful part is the constrained update ("change these cells, leave those"). It is the same proposal and takes the same path.
- **Replay starts at the proposal bytes.** LLM output can't be reproduced bit for bit, even at temperature 0, across versions or hardware. So `(model_id, prompt_hash, output_hash)` is kept for audit only, and no rule depends on it.
- **Rate.** At most one LLM-origin proposal per point per epoch from this node. Origin is self-declared, so the real limit is the per-point budget in section 8. Gemini also proposes that LLM or gossiped proposals take at most 40% of trial entries in a rolling window, so a burst of LLM proposals can't starve local evolution.
- **The LLM is not an auditor.** The Turing replication found LLM audits of weights "possible but shallow": a poisoned model was flagged, but the trigger was never found. Plato's Imprint reports about 5% loss of prior knowledge, measured on held-out probes. A Cortex node measures regression on its own live contested decisions instead, through the Trial and Watch.

## 8. Budgets and error spending (the main new risk)

The Trial is a statistical test, so each proposal with no real effect has a small chance of being adopted. A and B can make proposals without limit. Both consultants raised this unprompted.

- Fable estimates a null proposal's adoption probability at about 0.4% in practice (at most about 0.7% by a union bound over 7 looks), so about 173 null proposals would give a 50% chance of at least one false adoption.
- Gemini estimates about 0.45% per null trial, because the two measures are strongly correlated, so requiring both doesn't square the rate. That gives 50% after about 155 null proposals.
- **Both figures are estimates under a normal approximation. They are not computed and not measured.** Computing the exact figure for the study's rule is an action (section 12).

All budgets are keyed by **decision point**, never by proposer or proposal, so new identities buy nothing. The two consultants proposed different budgets.

| | Fable: threshold ladder | Gemini: α-wealth bucket |
|---|---|---|
| Trial rules | Later trials in an epoch need stricter adoption: z ≥ 3.09, 3.29, 3.48, 3.66, then 3.84 and up (one-sided levels of 1000, 500, 250, 125 ppm, then halving). Stop at −2.33 and n ≥ 64 unchanged. | z rules unchanged. Each trial costs 5,000 μα from a per-point bucket: start 15,000, earn 4,000 per 30 days, cap 25,000. At most about 10 trials per point per year, and at most 1 every 7 days. |
| Earn-back | None | +5,000 μα after an adopted policy survives 4 clean Watch periods (Foster–Stine α-investing) |
| Claimed bound | About 1.4% false adoption per point per epoch (union bound) | About 5% per point per year |

Both only make the rules stricter. This design adopts **both together, as the target**: a hard cap of T trials per point per epoch, Fable's rising thresholds within the epoch, and Gemini's earn-back as the only way to raise the cap. The constants are open until they are simulated. The longer-term fix, which both consultants and the earlier prior-art survey recommend, is to restate the Trial and Watch as anytime-valid tests (e-processes or confidence sequences for bounded integer outcomes). Then "false adoption ≤ α" becomes a theorem instead of an approximation ([landscape §10](../research/research-landscape.md#10-sequential-testing-when-there-are-many-proposals)).

- **Coarse feedback only.** A proposer learns only `{stopped-worse, not adopted, adopted}` and n, and only after the trial ends. Running z values are never exposed. An optimiser that sees test results overfits the test (reusable holdout; DGM's objective hacking).
- **Cooling.** After a Watch removal, cooling applies to the decision point. The removed fingerprint, and anything within a small L1 distance of it, stays blocked for longer, doubling on each repeat removal (Gemini proposes 7, 14, then 28 days, capped at 180). This closes the gap where changing one entry evades cooling (both consultants).

## 9. What can be machine-checked later, and what stays tested only

"Target" means a statement we expect to be able to prove. None of these is written, and none is accepted by a checker.

| Claim | Status |
|---|---|
| Every decision stays in Band, whatever A or B propose | **Proved** for every policy function by V1 (`bandPick_sound`, Lean 4, accepted in CI). Nothing new is needed. |
| Any adopted policy satisfies the checker | Target: a pipeline invariant in V5, using V2 for what "satisfies" means. V2 and V5 are spec only. |
| A NETCAP net's expanded table equals the net on all 65,536 inputs, and its direction and role properties hold | Target: proof by computation, as in V3 (V3 is spec only; a feasibility run outside CI took 3 min 35 s). |
| Same behaviour fingerprint ⇒ same pick on every decision; canonical base shift changes no pick | Target: Lean lemmas on `bandPick`. |
| Repair output always passes the checker; repair is idempotent | Target: integer lemma. It saves budget and isn't needed for safety. |
| At most T trials per point per epoch; α-wealth never goes negative; deadlines and cooling expire | Target: state-machine and arithmetic lemmas in V5. |
| Proposal bytes are a pure function of (seed inputs, parent, log hash) | Target: Verus on the generator, or tested by differential replay. |
| False adoption ≤ α per point per epoch | Provable only under a stated null model, and only if the Trial moves to an anytime-valid test. The z approximation itself is not a theorem. |
| Gains in true cost, absence of Goodhart effects, small-n heavy tails, herding across nodes, attacker timing, LLM quality, value of cross-model transfer | **Tested only**: simulation, red-team search (evolution run against the checker and Trial, as in Digital Red Queen), staged rollout on a live peer-to-peer testbed. |

## 10. Attack surface

| Threat | Where it bites | Containment in this design |
|---|---|---|
| Many null proposals (p-hacking by volume) | Trial | Per-point budget and ladder (section 8). Coarse feedback. Anytime-valid tests later. |
| Malicious LLM writes a worst-in-band table | Band gap on badly fitted nodes | Band (proved) bounds the rule-score loss. Trial and Watch catch true-cost loss, statistically. Coverage clamp is an option. |
| Sleeper or "Trojan cliff" proposals | Trial sees only common cells | Coverage clamp (option). Nets expanded and checked by enumeration. Additive form preferred. |
| Peers behave well only when tested | Trial and Watch | Keyed PRF sampling with commit and reveal. Watch runs for as long as the policy runs. |
| Prompt injection through logs | Mechanism B | Integers-only input. No peer strings. |
| Proposal flooding (check-time DoS) | Admission | Size cap, per-peer rate limit, bounded queue, cheapest checks first, signature before the checker. |
| Slot squatting | Trial | Shadow contest-rate gate. Trial deadline. |
| Evading cooling by changing one entry | Cooling | Fingerprint and L1-neighbourhood blocks. |
| Poisoned shared fitness or gossiped policies | Mechanism A across nodes | Shared data only suggests proposals. Every node runs its own Trial. Gemini: gossip only after local adoption plus 2 clean Watch periods, and only a hash-chosen eighth of receivers try it each epoch. |
| Herding: every node adopts the same preference | Across nodes | Not contained by Band, which is per node. Staggered trials, by a hash offset (Fable) or the cohort rule (Gemini). Tested by simulation only. |
| Heavy tails or variance jamming at small n | z statistics | Open. Clamp the log of zero outcomes. Move to tests for bounded outcomes. |
| Generator program as arbitrary code | Mechanism B | Receivers don't run it by default (section 7). |
| Covert channel through gossiped tables | Privacy | The capacity of 44 quantised entries is small. Nets carry more. Open. |

## 11. Where Fable and Gemini agreed and disagreed

**Agreed:**

- V1 already covers A and B.
- Many proposals inflating false adoption is the main gap, with similar estimates (about 0.4% versus 0.45% per null trial).
- Both proposers stay outside the kernel. Replay starts at the bytes, and LLMs are never replayed.
- LLM input is integers only.
- Canonical form with base 0, and fingerprint or semantic dedup.
- Expand nets to tables over 65,536 points.
- Off-kernel repair; the kernel only rejects.
- A shadow contest-rate gate and a trial deadline.
- Per-node Trial always, and shared fitness is never trusted.
- Unpredictable trial sampling.
- Move towards anytime-valid tests.
- Herding is real and untested.

**Disagreed or differed:**

1. *Budget form.* Fable wants rising z thresholds within an epoch. Gemini wants unchanged z rules plus an α-wealth bucket with earn-back. This design combines them (section 8).
2. *Generator programs.* Fable says receivers never run them. Gemini says receivers run deterministic Wasm once at check time. Fable's view is the default here.
3. *Net form.* Gemini proposes a "split thermometer" net (separate subnets for primary and tie features, non-negative weights so it is monotone by construction) with an optional exhaustive check. Fable proposes always checking by exhaustive expansion. This design always expands. Gemini's construction can be a way to write nets that pass.
4. *Gossip.* Gemini allows gossip only after adoption plus 2 clean Watch periods, to a hash-chosen eighth of receivers. Fable allows signed trial receipts only to order the queue, plus a stagger by hash offset. Both are open.
5. *Watch failure mode.* Fable stresses false removals of honest policies, of order 5 to 10% per period by its estimate. The study itself reports up to 6% (p31). Gemini stresses a "dead zone" in which mildly harmful policies survive many periods (the study reports removal in only 67 to 78% of periods at 0.05% extra cost, p31). Both are consistent with the study, and both argue for anytime-valid tests.
6. *Extra gates.* Fable adds the coverage clamp and the successor rule. Gemini adds an "abruptness" limit on how many cells may flip preference against the incumbent, and fresh post-shadow samples. All are included above as tightenings, with the coverage clamp marked as needing simulation.

## 12. Open questions

**Status: answered, 7 Dec 2026.** David Irvine accepted working defaults for all 13 questions below ("defaults fine"). The answers are in [POLICY-UPDATE-DEFAULTS.md](POLICY-UPDATE-DEFAULTS.md). The questions stay here as they were asked, for the record. Defaults marked "needs simulation" may change once the numbers are computed or measured.

1. Is the false-adoption target per trial, per point per epoch, or across the fleet? The constants follow from this (Fable Q1).
2. What is the exact null adoption probability of the study's Trial rule with 7 looks, two correlated measures and n ≥ 64? Compute it exactly, then confirm it by simulation.
3. May the Trial and Watch use anytime-valid tests for bounded integer outcomes in V5, keeping the study's error levels? V5 is still spec only (Fable Q4, Gemini Q5).
4. In live (1-in-10) trials, does n count policy-decided samples or all contested decisions (Gemini Q2)? How is log(outcome) computed in integers, and where is it floored for timeouts (Gemini Q3; Fable Q5)?
5. Can peers tell which decisions are trial samples, or which copy is the duplicate (Fable Q6; Gemini Q4)?
6. Is cooling keyed to the point, the policy or the proposer (Fable Q7)?
7. What caps apply to NETCAP, and does expansion over 65,536 points fit the check-time budget on the weakest node we support (Fable Q8)?
8. Who may hold a `propose` capability: only the node's operator, or peers too (Fable Q10; Gemini Q7)?
9. May logs ever leave a node for a hosted LLM, even as integer histograms, or must B run on a local model (Fable Q11)?
10. How do Trials at different decision points on one node interact (Gemini Q6)? Is there a fleet-level measure that the Watch could use to detect herding (Fable Q12)?
11. Should receivers ever run generator programs (section 11, item 2)?
12. Does cross-node transfer through a shared representation, as in Plato's Imprint, help when every node already uses the same features? Or is the useful part only the constrained "change these, keep those" update?
13. Can a spiking policy ever meet the admission rule? Only if it is reduced to a table over a fixed spike window. No source shows this has been done.

## 13. Next steps (proposed, not started)

1. Compute the exact null adoption probability of the current Trial (question 2). This needs only arithmetic.
2. Simulate mechanism A in the existing simulation set-up ([../../data/simulation-audit/](../../data/simulation-audit/)), against the fixed rule, with the budgets of section 8.
3. Write the V2 and V5 lemmas listed in section 9 as Lean statements, `sorry` first, as was done for V5.
4. Only after 1 to 3: an optional Rust prototype of the off-kernel proposers, written over ACP on David's Mac and kept outside `trusted/` and the proof gate.
