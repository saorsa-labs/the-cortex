# Policy update mechanisms: accepted defaults for the 13 open questions

**Status: accepted defaults.** Accepted by David Irvine, 7 Dec 2026, relayed via his chief of staff. His answer: "defaults fine".

These answer the open questions in section 12 of [POLICY-UPDATE-MECHANISMS.md](POLICY-UPDATE-MECHANISMS.md#12-open-questions), drawing on Fable's and Gemini Carbon's views in [../research/ai-consultations/](../research/ai-consultations/). Drafted by Cortex on 7 Dec 2026. They are design decisions, not results: nothing here is proved or tested, and a default marked "needs simulation" may change once the numbers are computed or measured.

**How each default was chosen:** the most cautious option that keeps V1 Band soundness and the Trial and Watch rules as they are, and is cheapest to build first. Every default only adds limits; none relaxes a rule. "Needs simulation" means the default rests on numbers nobody has computed or measured yet.

The prototype build uses these as its working assumptions.

---

**1. What does the false-adoption limit apply to: each trial, each decision point per epoch, or the whole fleet?**
- Default: each decision point per epoch. A hard cap of 4 trials per point per epoch, and each later trial needs a higher z (3.09, 3.29, 3.48, 3.66; Fable's ladder). Budgets are keyed to the point, never to the proposer.
- Why: it's enforced locally with no coordination, and new identities buy nothing.
- If changed later: per trial means no ladder, but the risk grows with every proposal. Fleet-wide would need shared state across nodes, which is a much bigger build. **Needs simulation** (cap and ladder constants).

**2. What is the exact chance that the study's Trial adopts a policy with no real effect?**
- Default: work it out exactly before any constants are fixed, then confirm it by simulation. Until then, plan with Fable's upper estimate of about 0.7% per useless proposal, not the 0.4% central estimate.
- Why: it's arithmetic and cheap, and every budget depends on it.
- If changed later: skipping it leaves the budgets resting on two uncomputed estimates. **Needs simulation.**

**3. May the Trial and Watch use anytime-valid tests (statistical tests that stay valid however often you check) in V5?**
- Default: keep the study's z rules exactly as they are for the first build. Later, add an anytime-valid test as an extra condition that must also pass, never as a replacement.
- Why: it leaves the Trial rules unchanged now and only ever adds a requirement. It's also the cheapest option to build.
- If changed later: putting it in V5 now makes the false-adoption claim provable, but it means more proof and design work before the prototype.

**4. In live 1-in-10 trials, does n count only the policy's own decisions? And how is log(outcome) worked out in integers, with what floor for timeouts?**
- Default: n counts decisions the policy actually made, so reaching n = 64 takes about 640 contested decisions. Each outcome is clamped into a fixed integer range before its log is taken from a fixed-point lookup table. A timeout or zero delivery scores the worst value in that range.
- Why: this is the stricter reading of the sample count, and the clamp stops a single zero outcome from swamping the variance.
- If changed later: counting all contested decisions makes trials about 10 times faster, but leaves only about 6 policy samples at the first look. **Needs simulation** (range and floor values).

**5. Can peers tell which decisions are trial samples, or which copy is the duplicate?**
- Default: assume they can. Choose trial samples with a keyed pseudorandom function: the node commits to the key when the trial starts and reveals it in the replay log afterwards. Nothing relies on duplicates being hidden.
- Why: it plans for the worst case, it's cheap, and replay stays exact.
- If changed later: assuming peers can't tell saves the commit-and-reveal step, but leaves the "behave well only while tested" attack open.

**6. What is cooling tied to: the decision point, the policy or the proposer?**
- Default: the decision point. The removed policy's fingerprint, and anything within a small L1 distance of it, stays blocked longer, doubling with each repeat (7, 14, 28 days, capped at 180; Gemini). Cooling is never tied to the proposer.
- Why: changing one entry or using a new identity doesn't get round it.
- If changed later: tying it to the policy alone lets near-clones through, and tying it to the proposer lets new identities through. **Needs simulation** (durations).

**7. What limits apply to small nets, and does expanding one over all 65,536 points fit the check-time budget on the weakest node?**
- Default: the first build has no nets, only 44-number points tables. Nets come later, capped at 2 layers and integer weights only, and are always expanded to a table at admission.
- Why: tables are checked the way V3 checks the fixed rule, and their check time is known to be small.
- If changed later: allowing nets now means measuring the expansion time on the weakest node first. **Needs simulation** (check-time figures are estimates).

**8. Who may hold a `propose` capability: only the node's own operator, or peers too?**
- Default: only the node's own operator, for proposers running on that node. It can be revoked without touching membership.
- Why: it keeps proposal flooding and peer-written policies out of the first build.
- If changed later: letting peers propose brings in per-peer rate limits, queues and gossip rules (spec sections 4 and 11).

**9. May logs leave a node for a hosted LLM, even as integer histograms, or must mechanism B run on a local model?**
- Default: no live node data leaves the node, so in deployment B runs on a local model. In the prototype, hosted LLMs may see simulation data only.
- Why: it's the most private option, and nothing about B's safety depends on which model is used.
- If changed later: allowing hosted models means deciding what histogram detail is safe to send.

**10. How do trials at different decision points on one node affect each other, and could the Watch spot herding across the fleet?**
- Default: at most one live trial per node at a time, across all points. No fleet-level herding measure in the first build. Shared proposals are staggered by a hash offset, and herding is tested in simulation only.
- Why: one trial at a time removes the interaction question, and it's the simplest state machine.
- If changed later: parallel trials adapt faster but need a way to share the error budget across points. **Needs simulation** (herding).

**11. Should nodes that receive a proposal ever run its generator program?**
- Default: no. The proposer runs the program and ships the table, and auditors may re-run it to compare hashes (Fable's view).
- Why: it keeps arbitrary code out of every node's check path.
- If changed later: running it on the receiver (Gemini's view) needs a deterministic sandbox with fuel limits inside the check path.

**12. Does transfer between nodes through a shared representation (as in Plato's Imprint) help when every node uses the same features?**
- Default: treat it as not needed. Keep only the constrained "change these, keep those" edit, as a normal proposal. No cross-node transfer or gossip in the first build.
- Why: with identical features the mapping between nodes is trivial, and sharing policies is the source of the herding risk.
- If changed later: transfer would need the gossip rules (adopt locally first, then a hash-chosen subset of receivers), which are still open.

**13. Can a spiking policy ever pass admission?**
- Default: not in scope. One would be allowed only if reduced to a table over a fixed spike window, and then admitted like any other table. No source shows this has been done.
- Why: it adds nothing the table path doesn't already give, and it can't be checked otherwise.
- If changed later: a spiking proposer would need a way to reduce it to a table first, and that's research.

---

## At a glance

| # | Question | Default | Sim? |
|---|---|---|---|
| 1 | False-adoption limit scope | Per point per epoch; cap 4 trials; z ladder 3.09/3.29/3.48/3.66 | Yes |
| 2 | Exact null adoption chance | Compute exactly first; plan with ~0.7% until then | Yes |
| 3 | Anytime-valid tests in V5 | z rules unchanged now; add later as an extra condition only | |
| 4 | What n counts; integer log | Policy-decided samples only; clamp outcomes, timeouts score worst | Yes |
| 5 | Peers see trial samples? | Assume yes; keyed PRF sampling with commit and reveal | |
| 6 | What cooling is tied to | Decision point, plus longer fingerprint/L1 block (7/14/28 days, cap 180) | Yes |
| 7 | Net caps and check time | Tables only in first build; nets later, ≤2 layers, always expanded | Yes |
| 8 | Who may propose | Node's own operator only; revocable | |
| 9 | Logs to hosted LLM | No live data leaves the node; prototype uses simulation data only | |
| 10 | Cross-point trials, herding | One live trial per node; no fleet measure; herding by simulation | Yes |
| 11 | Receivers run generators | No; proposer runs it, auditors may re-run | |
| 12 | Cross-node representation transfer | Not needed; constrained edit only; no gossip in first build | |
| 13 | Spiking policies | Out of scope; only as a table over a fixed spike window | |
