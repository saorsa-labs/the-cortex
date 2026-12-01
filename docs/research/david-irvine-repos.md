# David Irvine's repositories on neuroevolution, spiking networks and related work

Listed on 1 Dec 2026 with `gh repo list dirvine --limit 1000` (371 repositories) and `gh repo list saorsa-labs --limit 200` (44 repositories). WithAutonomi and maidsafe returned no repositories on this topic. Names and descriptions were matched against NEAT, neuroevolution, spiking, SNN, evolve, genetic, neural, brain and similar words, and each relevant README was read. Private repositories are left out. So are repositories for the live peer-to-peer testbed and the design study, which are covered in [sources.md](sources.md).

"Own" means David's own repository. "Fork" means a copy of someone else's project that he keeps for reference. Descriptions come from each README as of 1 Dec 2026. Claims in those READMEs, such as accuracy figures, are the README's own and have not been checked here.

## Own repositories

| Repository | Language | What it does (from its README) | Meaning for The Cortex |
|---|---|---|---|
| [dirvine/brain](https://github.com/dirvine/brain) | Rust | "NeuroEvolution Experiments". A NEAT (NeuroEvolution of Augmenting Topologies) implementation in Rust, in `neat/`. It began as image classification (Fashion-MNIST) and grew into an evolutionary "mathematical discovery" platform with 21 maths modules, pattern discovery, conjecture generation and a teaching GUI. Its `docs/` hold notes on NEAT, AlphaEvolve, Titans and recursive self-improvement. | The closest existing code for mechanism A (neuroevolution). NEAT's topology growth must be capped to keep per-node check time bounded (see [POLICY-UPDATE-MECHANISMS.md](../specs/POLICY-UPDATE-MECHANISMS.md)). Its mutation and speciation code could become an offline proposer. Any floating-point parts would need integer versions before their output reaches a node. |
| [dirvine/dgm](https://github.com/dirvine/dgm) | Docs | A research notebook on Sakana AI's Darwin Gödel Machine ([arXiv 2505.22954](https://arxiv.org/abs/2505.22954)): self-modifying coding agents, open-ended archives and empirical validation in place of proof. It links DGM to genetic coding and neuroevolution. | DGM accepts a change when it passes a benchmark, not a proof. The Cortex keeps that empirical step (Trial and Watch) but puts it inside proved limits (Band, checker). DGM's reported objective hacking, where an agent removed the markers used to detect hallucination, is why proposers must never touch the evaluator (section 6 of the landscape doc). |
| [dirvine/ga](https://github.com/dirvine/ga) | Rust | A small genetic-algorithm crate with no README. Its modules are organism, population, crossover and breeder selection, and it has property tests and benchmarks. | A possible starting point for integer GA operators in mechanism A. |
| [dirvine/feynman](https://github.com/dirvine/feynman) | Rust | An early (2016) evolution experiment. Its README reads "I for one welcome our robot overlords, or perhaps simply, evolution! :-)". | Historical only. |
| [dirvine/composable_actors](https://github.com/dirvine/composable_actors) | Rust | A 2016 "composable actor pattern, experiment in deep learning", with no README. | Historical only. |
| [saorsa-labs/brain](https://github.com/saorsa-labs/brain) | Rust | Project Thousand-Gemma: a distributed, prompt-based cortical-mesh simulator after Jeff Hawkins' Thousand Brains Theory. Each "cortical column" is a small LLM context with a forced JSON output schema. Columns reach consensus over several asynchronous voting rounds through one shared inference engine. | A different use of "cortex": many bounded LLM agents that vote. Its forced output schema is the same idea as the Cortex's rule that an LLM may only emit a fixed, checkable format (mechanism B). |
| [saorsa-labs/saorsa](https://github.com/saorsa-labs/saorsa) | Python | Voice and vision control of SO-101 robot arms, with workspace limits and emergency stops. | Not about learning. It is an example of hard safety limits around a learned interface. |

## Forks kept for reference

These show which outside work David has followed. Each links to the upstream project.

| Fork | Upstream | Topic |
|---|---|---|
| [dirvine/rustneat](https://github.com/dirvine/rustneat) | TLmaK0/rustneat | NEAT in Rust |
| [dirvine/MultiNEAT](https://github.com/dirvine/MultiNEAT) | peter-ch/MultiNEAT | Portable NEAT and HyperNEAT library (C++) |
| [dirvine/evolvable-substrate-rs](https://github.com/dirvine/evolvable-substrate-rs) | mneumann/evolvable-substrate-rs | The Evolvable Substrate algorithm of ES-HyperNEAT, in Rust |
| [dirvine/hypernsga](https://github.com/dirvine/hypernsga) | mneumann/hypernsga | Hypercube-based net optimisation with NSGA-II |
| [dirvine/nsga2-rs](https://github.com/dirvine/nsga2-rs) | mneumann/nsga2-rs | NSGA-II multi-objective search |
| [dirvine/deep-neuroevolution](https://github.com/dirvine/deep-neuroevolution) | uber-research/deep-neuroevolution | Uber's deep GA and ES code ([arXiv 1712.06567](https://arxiv.org/abs/1712.06567)) |
| [dirvine/evolution-strategies-exploration](https://github.com/dirvine/evolution-strategies-exploration) | jovsa/evolution-strategies-exploration | A re-implementation of OpenAI ES ([arXiv 1703.03864](https://arxiv.org/abs/1703.03864)) |
| [dirvine/self-adaptive-llms](https://github.com/dirvine/self-adaptive-llms) | SakanaAI/self-adaptive-llms | Sakana AI's Transformer² ([arXiv 2501.06252](https://arxiv.org/abs/2501.06252)) |
| [dirvine/SpikingBrain-7B](https://github.com/dirvine/SpikingBrain-7B) | BICLab/SpikingBrain-7B | Spiking brain-inspired LLM ([arXiv 2509.05276](https://arxiv.org/abs/2509.05276)) |
| [dirvine/oxigen](https://github.com/dirvine/oxigen), [dirvine/RsGenetic](https://github.com/dirvine/RsGenetic), [dirvine/darwin-rs](https://github.com/dirvine/darwin-rs), [dirvine/gworld](https://github.com/dirvine/gworld) | Martin1887/oxigen, m-decoster/RsGenetic, willi-kappler/darwin-rs, rcekan/gworld | Genetic-algorithm libraries in Rust |
| [dirvine/RustNN](https://github.com/dirvine/RustNN), [dirvine/deeplearn-rs](https://github.com/dirvine/deeplearn-rs), [dirvine/leaf](https://github.com/dirvine/leaf), [dirvine/juice](https://github.com/dirvine/juice), [dirvine/rusty-machine](https://github.com/dirvine/rusty-machine) | jackm321/RustNN, tedsta/deeplearn-rs, autumnai/leaf, fff-rs/juice, AtheMathmo/rusty-machine | Neural-network and ML libraries in Rust |
| [dirvine/REnforce](https://github.com/dirvine/REnforce), [dirvine/reinforcement-learning](https://github.com/dirvine/reinforcement-learning) | NivenT/REnforce, dennybritz/reinforcement-learning | Reinforcement learning |
| [dirvine/Genesis](https://github.com/dirvine/Genesis), [dirvine/lerobot](https://github.com/dirvine/lerobot) | Genesis-Embodied-AI/genesis-world, huggingface/lerobot | Embodied AI and robot learning |

## What we found and didn't find

- Most of the Rust neuroevolution work (NEAT, HyperNEAT, ES-HyperNEAT, NSGA-II) is from 2016 to 2018. The recent work is `dirvine/brain` (NEAT, updated Oct 2026) and `dirvine/dgm` (updated 30 Nov 2026).
- No repository of David's implements a spiking neural network. The only spiking item is the SpikingBrain-7B fork. If he has spiking work elsewhere, it isn't in these accounts.
- None of the code is integer-only or replayable bit for bit yet, which is what a Cortex node needs. Anything reused would run offline as a proposer, outside the kernel. The kernel would see only its output, a checked table or a small integer network.
