# Research

Background research for The Cortex. Nothing here is proved. In this repo, "proved" means a proof checker accepted it in CI ([../proofs/](../proofs/)).

| File | What it is |
|---|---|
| [research-landscape.md](research-landscape.md) | **Start here.** All the research considered so far, grouped by theme, with what each item means for The Cortex. It covers neuroevolution, weight perturbation (ES and GA), Sakana AI, LLMs as mutation operators, LLM-written and closed-form weight writing (including Plato's Key and Plato's Imprint), integer score tables, spiking networks, safety-bounded and verified learning, sequential testing, and Byzantine-robust evolution. Compiled 1 Dec 2026. |
| [david-irvine-repos.md](david-irvine-repos.md) | David Irvine's own repositories, and the forks he keeps, on NEAT, neuroevolution, genetic algorithms, spiking networks and related work |
| [ai-consultations/](ai-consultations/) | The prompt and the full outputs from Claude Fable and Gemini Carbon (1 Dec 2026), with a check of every citation they gave |
| [sources.md](sources.md) | Digest of the design study (13 Nov 2026), with page pointers for every figure |
| [prior-art.md](prior-art.md) | Prior-art survey and positioning matrix (23 Nov 2026) |
| [programme.md](programme.md) | Programme draft: goals, work packages, go/no-go points |
| [null-adoption-sim.md](null-adoption-sim.md) | Measured false-adoption rates of the policy-update crate's Trial under a null model, from its `null_sim` harness (7 Dec 2026). Simulation results, not proofs |
| [references.bib](references.bib) | BibTeX for all of the above |

The design that follows from the landscape doc is [../specs/POLICY-UPDATE-MECHANISMS.md](../specs/POLICY-UPDATE-MECHANISMS.md). It covers neuroevolution weight perturbation and LLM-written weights under Band, Trial and Watch.
