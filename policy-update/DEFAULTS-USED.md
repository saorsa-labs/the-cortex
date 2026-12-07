# Defaults used in this crate

The owner confirmed these defaults on 7 Dec 2026 ("defaults fine"). They answer the open questions in [docs/specs/POLICY-UPDATE-MECHANISMS.md](../docs/specs/POLICY-UPDATE-MECHANISMS.md), section 12. This file records each one and where this crate applies it. Where this crate does not cover that part of the pipeline yet, the entry says so.

| Id | Spec §12 question | Choice | Where in code |
|---|---|---|---|
| D1 | Q1 false-adoption target | Per decision point per epoch; at most 4 trials per point per epoch, later trials need z ≥ 3.09, 3.29, 3.48, 3.66. Budgets keyed to the point, never the proposer. | Not in this crate yet (no Trial). Admission state is already keyed by point: `admission::SeenSet`, the per-point queue in `admission::Admission`. |
| D2 | Q2 exact null adoption probability | Plan with the ~0.7% upper estimate until it is computed. | Not used here (no Trial). |
| D3 | Q3 anytime-valid tests | The study's z rules unchanged (stop at z ≤ −2.33, n ≥ 64, 7 looks per V5). | Not used here (no Trial). |
| D4 | Q4 what n counts; integer log of outcomes | n counts policy-decided contested samples only; outcomes clamped to a fixed integer range, log by fixed-point lookup; timeout or zero delivery scores worst. | Only the clamp: `evolve::OUTCOME_CLAMP`, applied in `evolve::score_child`. The rest needs the Trial. |
| D5 | Q5 can peers tell trial samples | Assume yes: keyed PRF sampling, key hash committed at trial start, key revealed in the replay log. | Not used here (no Trial). The PRF it would use is `prf::Prf`. |
| D6 | Q6 what cooling is keyed to | The decision point; removed fingerprint and small-L1 neighbours blocked 7, 14, 28 days doubling, cap 180; never the proposer. | Dedup is keyed by point: `admission::SeenSet` (ids and fingerprints), cooling `admission::DEFAULT_COOLING_EPOCHS` = 7 epochs. The Watch-removal back-off and L1 neighbourhood are not in this crate yet. |
| D7 | Q7 NETCAP caps | Tables only (STEPS44) in this build; no nets, no netcap module. `Kind::Netcap` is reserved and rejected. | `proposal::Kind::Netcap`; rejected with reason code `kind_not_supported` in `admission::Admission::admit`. |
| D8 | Q8 who holds `propose` | Only the node's own operator; revocable. | `admission::CapabilityCheck` (injected); the test stub `admission::StubCapability` has `grant` and `revoke`. Real signatures and capabilities are the kernel's job. |
| D9 | Q9 may logs leave the node | No live node data leaves the node; mechanism B uses a local, stub or file source; nothing makes network calls. | No network code anywhere in the crate. Mechanism B is not in this crate yet; `proposal::Origin::B` is only the record format. |
| D10 | Q10 trials across points | At most one live trial per node at a time across all points; no fleet herding measure. | Not used here (no Trial). |
| D11 | Q11 receivers run generator programs | Never; only table bytes are admitted. | `admission::Admission::admit` admits only STEPS44 bytes; `Origin::B::generator_hash` is informational. |
| D12 | Q12 cross-node transfer | No gossip or cross-node transfer. | Nothing in the crate sends or receives proposals. |
| D13 | Q13 spiking policies | Out of scope. | Not used. |
| D14 | PRF (spec §6 "Randomness") | SHA-256 in counter mode, in-crate, with FIPS 180-4 test vectors, instead of ChaCha8. **Deviation** from the design text's suggestion: zero new dependencies, easy to test. | `hash` (SHA-256), `prf::Prf`, seeded by `evolve::evo_seed`. |
