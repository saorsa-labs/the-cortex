# The Cortex: source digest

Read on 23 Nov 2026 by Cortex. Every figure below has a pointer. Nothing here is proved: the design-study repo has tests and simulations only, and no proof checker has accepted anything.

## Sources read

| Short name | What it is | How read |
|---|---|---|
| Design-study repo | The design-study repo (13 Nov 2026), commit `0b6dc5a` (committed 14 Nov 2026 08:32 London) | Read remotely with `gh api` at that commit; not cloned |
| Study | `docs/design-study-2026-11-13.pdf` in that repo, 92 pages, "FINAL VERSION, 13 November 2026" | Converted to text; page numbers are the PDF's own footers |
| Source notes | The programme's source notes, prepared 22 Nov 2026 (not published) | Cited by line number |

## Five framing points (23 Nov 2026)

1. Pitch reusable, open Rust/Verus/Lean building blocks for any multi-agent system, not a rebuild.
2. Recast the Four Laws as formal rules on authority, limits on what agents can do, and reversible penalties, so the bid doesn't read as "AI safety".
3. Leave hive mind, the shared network brain and the token/ANT market out of the bid.
4. Lead with the design-study numbers (as first worded; superseded by "Agreed bid wording" below): Band held worst-case extra cost to 3.9%, where simple weight limits let it rise to 62%. With open peer dialling, 30% attackers took 88% of slots, against 37 to 45% with kernel-chosen peers.
5. Get one real proof done, and name a formal-methods lead, before applying.

## Check of the point-4 numbers

| Claim | What the source says | Where | Verdict |
|---|---|---|---|
| Band held worst-case extra cost to 3.9% | "With a margin of 3 points, which is one level of round-trip time, the worst policy that can exist cost 3.9% in one world and 3.5% in the other." With no band the same adversary cost 212% and 152%. "These are averages over decisions." | Study p29, "The band", point 2; table p55 (Experiment W8b, margin 3 row: +3.9% / +3.5%); `research/prototypes/written_weights/w8b_run.log` ("band 3 ... worst any +3.9%"; timeout world +3.5%); `research/prototypes/written_weights/README.md` line 123 | Confirmed, with conditions. 3.9% is world one only (world two 3.5%), at margin 3, averaged over decisions, in two toy worlds. |
| ...as a general bound | The study withdrew "That the band holds every node to 3.9%". A fixed margin of 3 let through up to 24% on the worst-fitted nodes and 13 to 26% where all candidates were fast. With per-node margins: worst 4.4% of 2,400 nodes (20,000 decisions seen); an attacker supplying a tenth to a fifth of a node's evidence led up to 13% of nodes to set too wide a margin, worst 7.9% (p30; p6 puts it as about one node in ten past the 5% ceiling). On a single decision the worst in-band option cost up to 6 times the rule's choice. | Study p7 ("What did not survive review"); p29 to 30, point 3; `written_weights/README.md` line 158 ("They are not properties of the band") | MISMATCH IN FRAMING. Say "in the study's two test worlds, on average"; never "worst case on any node". |
| Simple weight limits let it rise to 62% | "Inside the limits as I had written them the search found 62.5% and 47.9%." All the excess came through one hole (delivery steps had a direction and no size limit). With that hole closed: 24.0% and 32.2%. The search is simple, "so these worst cases are floors". | Study p53 to 54 (Experiment W8a and its table, first row: +62.5% / +47.9%); p6 summary ("found a patch that cost 62%"); `written_weights/README.md` line 121 | Confirmed, with conditions: 62% is world one (47.9% world two), Version 3's limits as written, a search floor not a bound. Different experiment (W8a) from the 3.9% (W8b), same test bed. |
| With open peer dialling, 30% attackers took 88% of slots | Table "Readings at a 30% colluder share, after 40 rounds of bait": "Learned, accepts peers that dial in": 88% of chosen slots, 9.3% nodes eclipsed. Text: "A policy that tried whoever dialled in lost 88% of its slots within 40 rounds." | Study p50 table and p51 point 3; p6 summary; `research/prototypes/results.json`, summary rows `policy: greedy_open`, `f: 0.3`, 10 seeds: `adv_frac_out` 0.883 | Confirmed. Toy simulation: 400 nodes, synthetic latencies (study p50; `research/prototypes/README.md` line 23). |
| ...against 37 to 45% with kernel-chosen peers | Recommended configuration ("kernel candidates and random slots"): 37% after 40 rounds, 45% after 300, "still rising slowly". Kernel candidates with no random slots: 42% after 40 rounds, 53% after 300. | Study p50 table ("Recommended: kernel candidates and random slots", 37%), Figure 11 ("Recommended: both rules, 45%"), p51 point 4; `results_closed.json` (`shield_closed`, BAIT 40: 0.372); `results_longbait.json` (BAIT 300: `shield_closed` 0.446, `greedy` 0.526) | MISMATCH IN CONDITIONS. 37 to 45% needs kernel-chosen candidates plus random slots, and it was still rising. Kernel-chosen peers alone gave 42 to 53%. Random choice gives about 30%. |

Other number worth using: learned peer selection was 15% faster than random after 40 rounds and 18% after 300 in the recommended configuration (study p50 to 51, point 1). An earlier summary listed "15 to 18 per cent faster" as unsourced; this is the source.

## The design: kernel and policy plane

- Kernel keeps what must be exact. "Cryptography, identity, authority, membership, delivery obligations and privacy paths are never learned." (Study p6.) `docs/architecture.md`, "What is never learned and why", lists six fixed things: crypto, identity, authority (one `decide` function checks every capability chain), membership, delivery, privacy timing.
- Every open choice has a fixed rule in kernel code, plus an empty slot for a policy that "may reorder the options the fixed rule already rates as close" (`docs/architecture.md`, "Policy plane").
- Admission rule: "No form is admitted unless a node can check it completely, on its own hardware, in bounded time." (`docs/architecture.md`, "Ladder of forms"; study p6.) Admission test 4 asks for "a bounded evaluator. Integer arithmetic, a fixed number of steps, no dependence on input values, and two independent implementations that agree on every bit."
- Ladder: rung 0 fixed rule; rung 1 points table; rung 2 tables per context or declared pair; rung 3 small written network checked over every input ("9 ms for 65,536 inputs"); rung 4 certified network, "not available today at useful size" (`docs/architecture.md`).
- Kernel status: designed, not implemented (the programme's source notes, line 20; V4 "prose only", line 66).

## Band, Trial and Watch: definitions as given

- Band (study p29): "The fixed rule scores every eligible option. The band is the set of options it scores within a margin of its best. A policy chooses only inside the band. Whatever its weights or form, it can never pick an option the fixed rule rates as clearly worse." Only level 1 is a guarantee: "On every decision, for every policy of every form, the option chosen is within the margin of the fixed rule's best, in the fixed rule's own terms." Margin is set per node under a Charter harm ceiling ("5% in my tests"), as the widest whose estimated worst case stays under four fifths of the ceiling (p30).
- Trial (study p30): compared with the fixed rule only on contested decisions. Where an action can be duplicated, one contested decision in five is sent both ways (copies); otherwise the policy decides one contested decision in ten. Sequential looks at 8, 16, 32 ... up to 4,096 samples, on two measures, the typical outcome and the total. Stopped when clearly worse on either; adopted only when clearly better on both, on at least 64 samples.
- Watch (study p30): after adoption, one contested decision in ten still goes the rule's way or both ways; periods of up to 4,096 samples; if worse on either measure, removed and kept out for a cooling period. Worst in-band policy: removed after about 1,000 to 3,000 decisions, total cost about 50 to 200 ordinary decisions (p31 table). Mild harm lasts far longer: at 0.05% extra cost it is removed in only 67% to 78% of watch periods (p31). An honest policy was removed by mistake in up to 6% of periods (p31).
- Prototype note: the Rust trial and watch (`crates/policy-poc/src/trial.rs`, `watch.rs`) use simpler constants (z = 3; watch window 50, one in 10 contested decisions) than the study's final rule. Treat the study as the specification.

## band_pick (V1)

- Code: `crates/policy-poc/src/band.rs` at commit `0b6dc5a`. Spec: `docs/poc-spec.md` section 6. Full detail in PROOF-SPEC-V1-BAND.md.
- Property tested, not proved: `crates/policy-poc/tests/band_property.rs` runs 20,000 random points tables plus 20,000 rounds of random closures, each with an adversarial "rule's worst" policy as well. the programme's source notes give "tested on 40,000 random cases" (line 63); the test file's loop counts are 20,000 + 20,000.
- Verification plan (draft, the programme's source notes lines 62 to 66): V1 Band soundness (Verus proof over band_pick, milestone M3); V2 checker soundness; V3 fixed rule as weights (exhaustive test over 65,536 inputs; "proof by computation"); V4 kernel invariants (bounded model checking first). The brief now says Lean 4 first, Verus where it suits Rust: a change from the draft's "Verus first".

## Other design-study numbers

- Gain: about 3% where nodes are alike; 3 to 15% on average where very unlike, up to 45% for the worst-served tenth (study p7; p53).
- Field test pass rule: per-node fitting beats the best single table by 10% or more for at least a tenth of nodes (`docs/experiment-16-plan.md` lines 17 and 103; about 50 devices, 28 days per the programme's source notes line 69). Fail branch: adoption stays off by default; if a formula matches the table, ship the formula with per-node constants (`docs/experiment-16-plan.md` lines 19, 126 to 128). Decision memo due 18 Jan 2027 (line 122).
- Repo state per the programme's source notes (line 21): 84 tests pass; crates forbid unsafe; no machine-checked proofs.
- Caveat: corrections made after the third check have not been checked by anyone else (`docs/decisions.md` line 133; `written_weights/README.md` line 104).
- Effort, as the study puts it: 10 to 15 months to the first replacement point; 15 to 27 months for the whole design (study p7). Not a programme for The Cortex; context only.

## Four Laws (constitution v0.91 draft, CC0, per the programme's source notes lines 26 to 40)

Law 1 Existence; Law 2 Sovereignty (burden of proof on the constrainer); Law 3 Justified Constraint; Law 4 Restoration ("No permanent punishment"). Worked example: every restriction has a recorded cause and an expiry and lifts when it expires without new evidence; a quarantined patch may be resubmitted; the kernel cannot and should not reset an agent. Design only.

## Wording warnings

- The design-study repo's README says "verified kernel" and calls the 65,536-input check an "equality proof". Both are tests. Do not repeat that wording.
- 3.9% and 62% come from two toy worlds with one decision point (study p53, "Its limits").

## Agreed bid wording (David, 23 Nov 2026)

Use this, conditions included, in every bid and doc:
- In the study's two test worlds, the worst policy that can exist inside the band cost 3.9% and 3.5% extra, on average over decisions (margin of one round-trip level). With no band it cost 212% and 152%. The study does not claim this holds for every node.
- A search inside the earlier, simple weight limits found 62.5% and 47.9%; the study treats these as floors, not ceilings.
- In a 400-node toy simulation with 30% colluders, accepting whoever dialled in gave them 88% of chosen slots after 40 rounds. With kernel-chosen candidates plus random slots they held 37% after 40 rounds and 45% after 300, still rising slowly.
- The band property was tested on 20,000 random tables plus 20,000 random rounds. Tested, not proved.

## Motivation: self-editing models (added 23 Nov 2026)
- Fan et al., "Language Models Can Rewrite Their Own Weights", arXiv 2611.21885 v2, 18 Nov 2026 (UIUC, CMU, Rutgers, Princeton, Stanford, Yale), https://arxiv.org/abs/2611.21885.
- Shows: an open 27B model rewrites its own weights by its own reasoning, with no gradients or training, and its edit makes it 6.6 points more accurate on problems it never saw. With a one-off test on reserved practice problems before each submit, it withdrew in 5 of the first 8 sessions and the model in use only got better. It also repaired a damaged copy of itself to over 80% of the original accuracy on unseen image tasks. In one model family the 2B model made no edit and the 4B model's edits broke it (it withdrew them); only the 27B improved.
- The authors say learning at inference needs cheap checks and rollbacks, and that every self-made model should be evaluated, for safety as well as the task, and confirmed by a person before use (conclusion).
- Use for The Cortex: motivation only. Learned parts that change themselves are real now. V1 holds for every policy, so a self-editing policy is still held inside the band; Trial and Watch are the check and rollback; the small-model failures support keeping learned parts out of the kernel.
- Caveat: our policy plane is weight tables and small nets, not 27B language models. Don't cite the paper's numbers as results about our system.
