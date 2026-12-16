# The Cortex: programme (draft, 23 Nov 2026)

Saorsa Labs Limited. All dates are draft. Figures come from [sources.md](sources.md), which gives every pointer.

## What the evidence says so far

Simulation only, in the design-study repo (13 Nov 2026). Nothing has been proved yet, and nothing has been measured on real devices.

- The band bounds harm where limits on weights do not. In the study's two test worlds, at a margin of one round-trip level, the worst policy that can exist cost 3.9% and 3.5% extra on average. With no band it cost 212% and 152%. A search inside the earlier weight limits found a patch costing 62.5% and 47.9%, and the study warns these figures are floors (study p29, p53 to 55).
- Who picks the candidates matters most. With colluders at 30% of 400 simulated nodes, a policy that accepted whoever dialled in gave them 88% of chosen slots within 40 rounds. With kernel-chosen candidates plus random slots they held 37% after 40 rounds and 45% after 300, still rising slowly. Every node stayed reachable (study p50 to 51).
- Learning can pay. Learned peer selection was 15% faster than random after 40 rounds and 18% after 300. Per-node fitting gained 3 to 15% on average where nodes differ, and up to 45% for the worst-served tenth (study p7, p51).
- Limits on these figures. They are averages over decisions, in toy worlds. The study withdrew the claim that the band holds every node to 3.9%: a fixed margin let up to 24% through on badly fitted nodes (study p7, p30). The guarantee is the band's own: the pick is within the margin of the rule's best, in the rule's own terms (study p29). That is the first proof target.

## Goals

1. Machine-checked proofs, accepted by Lean 4 (and Verus where it suits Rust) in CI, for the rules that bound learned behaviour: Band, checker, fixed rule as weights, then kernel authority, membership and delivery.
2. Reusable, open building blocks (Rust, Verus, Lean; MIT OR Apache-2.0) that any multi-agent system can adopt: a deterministic kernel of exact rules, plus a bounded policy plane.
3. Evidence on a live peer-to-peer testbed of whether per-node learning pays, measured against the fixed rule.

## Scope

In: a small deterministic kernel library for authority (capability chains checked by one `decide` function), membership and delivery; a policy-plane library (Band, Trial, Watch, checker, bounded evaluator for weight tables and small written networks); Lean 4 and Verus proofs; a simulator and attack suite; measurements on a live peer-to-peer testbed.

This is not a rebuild of any network. The output is components and proofs that slot into existing multi-agent systems.

## Governance rules as formal properties

The constitution draft's Four Laws (v0.91, CC0) become checkable rules about authority, limits and penalties:

| Rule | Formal property (target) | Source |
|---|---|---|
| Authority | Every action needs a valid capability chain; attenuation only narrows rights; revocation takes effect. One `decide` function, no bypass. | `docs/architecture.md` (Capabilities; "What is never learned"); V4 |
| Limits on agents | A learned policy can only reorder options inside the band; it cannot touch authority, membership or delivery. | Band (V1); `docs/architecture.md` |
| Burden of proof | A restriction needs a recorded cause that other nodes can re-check (signed requests plus kernel refusals). | The programme's draft plan (not published), worked example, step 2 |
| Scoped restriction | A restriction applies only to the offending agent's requests; other traffic is unaffected. | The draft plan's worked example, step 3 |
| Reversible penalties | Every restriction has a cause and an expiry and lifts when it expires without new evidence; a removed policy may come back only through a fresh trial. No permanent penalty. | The draft plan's worked example, step 4; study p30 (watch) |
| No reset | The kernel limits what the network accepts from an agent; it never alters the agent's own state. | Constitution Art 3, per the programme's draft plan (not published) |

## Work packages

- WP1 Proof base. Lean 4 project and CI; V1 Band soundness, then V1b (bounded cost), V3 (fixed rule as weights, by computation over 65,536 inputs), V2 (checker soundness). Lead: Neon (formal-methods lead, David's choice 23 Nov 2026).
- WP2 Kernel rules. Specs and bounded model checking for authority, membership and delivery (V4), then proofs. Reversible-penalty rules.
- WP3 Rust components. Kernel and policy-plane crates from the existing prototype; Verus proofs where they suit; a differential test of each Rust function against its Lean model.
- WP4 Evaluation. Simulator attack suite (hostile policies, colluders, shaped evidence); field measurement on a live peer-to-peer testbed (about 50 devices, 28 days, Measure mode; per the programme's draft plan).
- WP5 Release and uptake. Open release, documentation, and one outside integration.

## Quarterly milestones (draft)

| Quarter | Milestone |
|---|---|
| Q4 2026 (now) | Repo; Lean 4 and CI scaffold; V1 spec (done in draft: [PROOF-SPEC-V1-BAND.md](../specs/PROOF-SPEC-V1-BAND.md)). Field-measurement pilot and full run (30 Nov 2026 to 10 Jan 2027, per the programme's draft plan; estimates). |
| Q1 2027 | V1 Band soundness accepted in CI. Field-measurement decision memo (18 Jan 2027, per `docs/experiment-16-plan.md`). Kernel spec with bounded model checking started. **Go/no-go 1.** |
| Q2 2027 | V2 checker soundness and V3 in CI. V4 bounded models clean for authority and membership. Rust kernel crates with Verus on band_pick. |
| Q3 2027 | Attack suite on the policy plane. Delivery invariants modelled. Trial on a live peer-to-peer testbed, if go/no-go 1 passed. **Go/no-go 2.** |
| Q4 2027 | Open release of components and proofs; outside integration; final report. |

## Go/no-go points

Go/no-go 1 (end Q1 2027, draft):
- Proof: `bandPick_sound` and its side theorems accepted by Lean 4 in CI with no `sorry` and no extra axioms.
- Learning: the field measurement's pass rule, as fixed in `docs/experiment-16-plan.md` (lines 17, 103): per-node fitting beats the best single table by 10% or more for at least a tenth of counted nodes, with each node's 90% bootstrap lower bound on gain above zero.
- Go: continue the learning half (WP4 trials). No-go on learning: switch to the fallback below. No-go on the proof: stop new proof targets and fix the method or the lead first.

Go/no-go 2 (end Q3 2027, draft):
- Harm: in the attack suite, every hostile policy inside the default band stays under the 5% harm ceiling used in the study (study p30), and the watch removes a deliberately bad policy with no human action (roadmap Phase 3 gate, `docs/roadmap.md`).
- Capture: with 30% colluders, the colluders' share of chosen slots stays at or below the study's recommended-configuration figure (45% after 300 rounds, study p50 to 51) and every node stays reachable.
- Proofs: V2 accepted in CI; V4 bounded models report no violation.
- Go: release and seek follow-on funding. No-go: release the proved parts only, and report the failure.

## Fallback if per-node learning does not help

The study's fail branch already defines it (`docs/experiment-16-plan.md` lines 19, 126 to 128): adoption stays off by default, and what the measurements show is fixed into the rules as code. If a formula with per-node constants matches the table, ship that and leave table slots empty.

For The Cortex this means: kernel plus fixed, checked weight tables. The Band, checker and kernel proofs still hold, because V1 holds for every policy, including a fixed one. The bounds are delivered without learning. The value of the programme does not depend on learning paying off.

## Risks

| Risk | Note | Response |
|---|---|---|
| Formal-methods lead is an AI model | David chose Neon (23 Nov 2026). Funders score the team; a named accountable person will probably still be needed alongside Neon | Confirm per call's team rules before submitting |
| Results may not transfer | Toy worlds, one decision point, 400 simulated nodes; "Whether the simulator predicts the field" is a stated unknown (study p7) | Field measurement; go/no-go 1 |
| Corrections unchecked | Fixes after the third check have not been checked by anyone else (`docs/decisions.md` line 133) | Outside review before bids |
| Capture still rising | 45% after 300 rounds, "still rising slowly" (study p50 to 51) | Go/no-go 2 criterion; sampling research |
| Free identities | "Sampling peers fairly when identities are free" is a stated unknown (study p7) | Out of first-year proof scope; say so in bids |
| Over-claiming | The repo README uses "verified" for tests | Rule: proved only when the checker accepts it in CI |
| Funding dates | ARIA's next cut-off not published; sovereign fund not chosen | Not tracked in this repo; recheck with the funder |

## Out of scope

- Hive mind, a shared network brain, and jointly trained shared weights across nodes.
- Any token, payment or intelligence-rental market.
- Rebuilding or changing any existing network product.
