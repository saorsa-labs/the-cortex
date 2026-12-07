# Documents

Research, specs, reviews and bid notes for The Cortex. Nothing in these documents counts as proved unless the proof checker accepts it in this repo's CI. Simulation figures are from toy worlds and are not measurements on real devices.

| Folder | What is in it |
|---|---|
| [research/](research/) | The research landscape (all research considered, 1 Dec 2026), David Irvine's related repositories, AI consultations, the programme draft, the source digest of the design study, and a prior-art survey with its BibTeX |
| [specs/](specs/) | Proof specs V1 (Band), V2 (checker), V3 (fixed rule as weights) and V5 (Trial and Watch), as drafted 23 Nov 2026, and the design for two policy-update mechanisms (neuroevolution and LLM-written weights, 1 Dec 2026), and the [accepted defaults](specs/POLICY-UPDATE-DEFAULTS.md) for its 13 open questions (7 Dec 2026) |
| [proofs/](proofs/) | Notes on proofs that CI accepts |
| [reviews/](reviews/) | Consolidated reviews of the PRs by two independent AI reviewers, Fable and Neon. `raw/` holds each reviewer's own output per round, with local paths replaced by `review-workspace/` |
| [bid/](bid/) | Funding notes as of 23 to 25 Nov 2026. All deadlines and fund choices there are unconfirmed until re-checked with the funder |

Simulation data and the scripts that produced it are in [../data/simulation-audit/](../data/simulation-audit/).

The design study is described here only as "the design study". Any field testbed is "a live peer-to-peer testbed".
