# Consultation: Gemini Carbon, 1 Dec 2026

Model: `gemini-4-carbon-high` (Gemini app CLI `agy`, plan mode, sandboxed, over ACP on David's Mac). Prompt: [2026-12-01-brief.md](2026-12-01-brief.md). Output below is verbatim. Its citations were checked afterwards (see [README.md](README.md)); one URL returned 404 and one title was slightly wrong. Figures in it (rates, timings, constants) are Gemini's estimates, not results.

---

# Bounded Policy-Plane Updates for "The Cortex": Research & Design Consultation

---

## (a) Research Missed (plus Verification of Section 3 List)

### Quick Check of Your Section 3 List
Your recalled citations and arXiv IDs check out cleanly, with six useful completions/clarifications:
- **"EGGROLL (2025)"** is *Evolution Strategies at the Hyperscale* — Bidipta Sarkar, Mattie Fellows, Juan Agustin Duque, ..., Shimon Whiteson, Jakob N. Foerster (Nov 2025, `arXiv:2511.16652`). Particularly relevant to Cortex: it demonstrates stable **pure-integer** ES pre-training via low-rank perturbations $AB^\top$.
- **"ES for LLM fine-tuning at scale (2025)"** is *Evolution Strategies at Scale: LLM Fine-Tuning Beyond Reinforcement Learning* — Xin Qiu et al. (Sep 2025, `arXiv:2509.24372`).
- **"LLMs as evolution strategies (Lange et al.)"** is *Large Language Models As Evolution Strategies* (EvoLLM) — Robert Tjarko Lange, Yingtao Tian, Yujin Tang (2024, `arXiv:2402.18381`).
- **"Drag-and-Drop LLMs"** is *Drag-and-Drop LLMs: Zero-Shot Prompt-to-Weights* — Zhiyuan Liang et al. (NeurIPS 2025, `arXiv:2506.16406`).
- **"SpikingBrain (2025)"** is `arXiv:2509.05276` (CAS / BICLab, Sep 2025), now followed by *SpikingBrain 2.0* (Apr 2026, `arXiv:2604.22575`) with INT8-spiking quantisation.
- **Disambiguations & milestones**: **OpenELM** refers both to CarperAI's evolutionary code library (matching Lehman et al. `2206.08896`) and Apple's unrelated small LM (`arXiv:2404.14619`); **LLMatic** is Nasir et al. (GECCO 2024, `arXiv:2306.01102`); **Mind Evolution** is Lee et al. (*Evolving Deeper LLM Thinking*, `arXiv:2501.09891`); **The Neuroevolution Book** is *Neuroevolution: Harnessing Creativity in AI Agent Design* (Risi, Tang, Ha, Miikkulainen, MIT Press); and Sakana AI's *The AI Scientist* reached print in *Nature* in 2026.

---

### Missed Research Relevant to (A), (B), and Cortex's Guarantees

#### 1. Sakana AI & LLM + Evolutionary Heuristic Discovery (2024–2026)
- **Digital Red Queen: Adversarial Program Evolution in Core War with LLMs** — Akarsh Kumar, Ryan Bahlous-Boldi, Prafull Sharma, Phillip Isola, Sebastian Risi, Yujin Tang, David Ha (2026, `arXiv:2601.03335`). *Relevance*: Models open-ended LLM co-evolution against an archive of past adversaries—directly mirrors how P2P attackers co-evolve against Cortex scorers.
- **TRINITY: An Evolved LLM Coordinator** — Jinglue Xu, Qi Sun, Peter Schwendeman, Stefan Nielsen, Edoardo Cetin, Yujin Tang (2025/2026, ICLR 2026, `arXiv:2512.04695`). *Relevance*: Evolves a tiny (<20K parameter) routing/coordination controller while treating heavy LLMs as untrusted external workers.
- **Wider or Deeper? Scaling LLM Inference-Time Compute with Adaptive Branching Tree Search (AB-MCTS)** — Yuichi Inoue, Kou Misaki, Yuki Imajuku, So Kuroki, Taishi Nakamura, Takuya Akiba (2025, NeurIPS 2025, `arXiv:2503.04412`). *Relevance*: Formalises explore-vs-refine budget allocation when an LLM proposes candidate patches under strict evaluation budgets.
- **ALE-Bench: A Benchmark for Long-Horizon Objective-Driven Algorithm Engineering** — Yuki Imajuku, Kohki Horie, Yoichi Iwata, Kensho Aoki, Naohiro Takahashi, Takuya Akiba (2025, `arXiv:2506.09050`). *Relevance*: Evaluates LLM+search agents designing bounded-time scoring heuristics for routing/scheduling problems without exact optima.
- **Evolution of Heuristics: Towards Efficient Automatic Algorithm Design Using Large Language Model (EoH)** — Fei Liu, Xialiang Tong, Mingxuan Yuan, Xi Lin, Fu Luo, Zhenkun Wang, Zhichao Lu, Qingfu Zhang (2024, ICML 2024, `arXiv:2401.02051`). *Relevance*: Co-evolves natural-language "thoughts" and compact priority-scoring functions with much higher sample efficiency than FunSearch.
- **ReEvo: Large Language Models as Hyper-Heuristics with Reflective Evolution** — Haoran Ye, Jiarui Wang, Zhiguang Cao, Federico Berto, Chuan-Bo Hua, Haeyeon Kim, Jinkyoo Park, Guojie Song (2024, NeurIPS 2024, `arXiv:2402.01145`). *Relevance*: Uses structured comparative "verbal gradients" between parent/child trial outcomes to steer heuristic mutation without raw gradient access.

#### 2. LLM-Generated Weights & Weight-Space Programming (2026)
- **Program-as-Weights: A Programming Paradigm for Fuzzy Functions** — Wentao Zhang, Liliana Hotsko, Woojeong Kim, Pengyu Nie, Stuart Shieber, Yuntian Deng (2026, NeurIPS 2026, `arXiv:2607.02512`, `https://programasweights.com`). *Relevance*: Compiles natural-language specifications into tiny, locally executed weight artifacts so the LLM sits completely off the runtime path.
- **Sparks of Weight-Space Programming** — Rikiya Takehi, Jayden Teoh, Alex Zhang, Omar Khattab (2026, MIT CSAIL report, `https://rikiyat.github.io/blog/weight-space-programming/`). *Relevance*: Shows frontier LLMs natively reading raw weight matrices and making surgical parameter edits without gradient descent—exact precedent for (B) "written weights".
- **Weights & Caches: LLMs Can Program Tabular Foundation Models** — Shi Bin Hoo, Magnus Bühler, Omar Swelam, Frank Hutter, Lennart Purucker (2026, `arXiv:2611.20174`). *Relevance*: Demonstrates LLMs directly constructing and patching tabular model weights from zero-init or failure logs without training loops.

#### 3. Evolving Tiny Integer / Quantised Nets, LUTs & Monotone Scorecards
- **EGGROLL, Unrolled: Understanding and Improving Low-Rank Evolution Strategies at Scale** — Ege C. Kaya, Abolfazl Hashemi (2026, `arXiv:2609.10980`). *Relevance*: Analyses estimation variance of rank-1/low-rank ES perturbations and introduces leave-one-out estimators (`LOO-ROLL`) that halve variance.
- **Quantized Evolution Strategies: High-precision Fine-tuning of Quantized LLMs at Low-precision Cost** — Yinggan Xu, Xin Qiu et al. (2026, `arXiv:2602.03120`). *Relevance*: Solves discrete-grid stalling when running ES directly over quantised integer weights via error-feedback/stochastic grid transitions.
- **Evolutionary fine tuning of quantized convolution-based deep learning models** — Marcin Pietroń (2026, `arXiv:2605.05228`). *Relevance*: Evolves discrete quantisation-bin shifts directly where straight-through gradients fail on coarse integer grids.
- **Deep / Convolutional Differentiable Logic Gate Networks** — Felix Petersen, Christian Borgelt, Hilde Kuehne, Oliver Deussen (NeurIPS 2022 `arXiv:2210.08277`; NeurIPS 2024 `arXiv:2411.04732`). *Relevance*: Compiles learned scorers into pure deterministic Boolean gate trees with nanosecond, zero-float CPU execution.
- **NeuraLUT-Assemble: Hardware-aware Assembling of Sub-Neural Networks for Efficient LUT Inference** — Marta Andronic, George A. Constantinides (2025, FCCM / EuroMLSys 2025, `arXiv:2504.00592`). *Relevance*: Decomposes small nets into bounded-fan-in lookup tables—directly applicable to factoring non-additive interactions over Cortex's 65,536-point space.
- **Learning Optimized Risk Scores (RiskSLIM)** — Berk Ustun, Cynthia Rudin (2019, *JMLR* 20(150):1–75, `arXiv:1610.00168`). *Relevance*: Exact mathematical foundation for learning constrained additive integer points tables with operational sign/monotonicity bounds.
- **Deep Lattice Networks and Partial Monotonic Functions** — Seungil You, David Ding, Kevin Canini, Jan Pfeifer, Maya Gupta (2017, NeurIPS 2017, `arXiv:1709.06680`). *Relevance*: Canonical parameterization for partial monotonicity (monotone in `rtt`/`loss`/`delivery`, constrained on `age`/`balance`) over interpolated/discrete tables.

#### 4. Safe / Verified Evolution, Sequential Error Spending & Kernel Policy Guards
- **Conformal Policy Control** — Drew Prinster, Clara Fannjiang, Ji Won Park, Kyunghyun Cho, Anqi Liu, Suchi Saria, Samuel Stanton (2026, ICML 2026, `arXiv:2603.02196`). *Relevance*: Distribution-free online risk regulator calibrating how far a candidate policy may deviate from a safe baseline using finite-sample guarantees.
- **ProofEvolve: Neuro-Symbolic Evolution for Formal Automated Theorem Proving** — Ye et al. (2026, `arXiv:2608.26334`). *Relevance*: Architectural pattern pairing untrusted neural evolutionary mutation operators with a Lean 4 kernel gatekeeper on every step.
- **Safe Mutations for Deep and Recurrent Neural Networks through Output Gradients (SM-G)** — Joel Lehman, Jay Chen, Jeff Clune, Kenneth O. Stanley (2018, GECCO 2018, `arXiv:1712.06563`). *Relevance*: Scales weight perturbations by output-behavioural change so mutations do not violently saturate or flip all rankings at once.
- **Game-Theoretic Statistics and Safe Anytime-Valid Inference** — Aaditya Ramdas, Peter Grünwald, Vladimir Vovk, Glenn Shafer (2023, *Statistical Science* 38(4):576–601, `arXiv:2210.01948`). *Relevance*: Exposes why fixed asymptotic Gaussian $z$-boundaries fail under optional stopping/heavy tails and formalises test martingales ($e$-processes).
- **Online Multiple Testing with e-values (`e-LOND`)** — Ziyu Xu, Aaditya Ramdas (2024, AISTATS 2024, `arXiv:2311.06412`), extending **$\alpha$-investing** — Dean P. Foster, Robert A. Stine (2008, *JRSS-B* 70(2):429–444). *Relevance*: Directly solves sequential false-adoption inflation when an unbounded stream of (A)/(B) proposals feeds repeated online Trials under arbitrary dependence.
- **LearnedCache: eBPF-Integrated Perceptron-Based Eviction Policies for the Linux Page Cache** — Zejia Qi (2026, `arXiv:2605.26168`), and **Shirudo** — Cisco/Isovalent & OpenAI (Nov 2026, `https://isovalent.com/blog/post/cisco-and-openai-introduce-shirudo/`). *Relevance*: Live production blueprints for untrusted/AI-drafted integer policies gated by an in-kernel static verifier + signed capability provenance.

#### 5. Byzantine-Robust & Federated Evolution
- **Byzantine-Resilient Learning Beyond Gradients: Distributing Evolutionary Search** — Andrei Kucharavy, Matteo Monti, Rachid Guerraoui, Ljiljana Dolamic (2023, `arXiv:2304.13540`). *Relevance*: Formalises distributed $(1,\lambda)$-ES with malicious peers via *model-consensus*, showing why fitness reports from peers cannot be trusted raw.
- **Byzantine-Resilient Zero-Order Optimization for Communication-Efficient Heterogeneous Federated Learning (CyBeR-0)** — Maximilian Egger, Mayank Bakshi, Rawad Bitar (2025, `arXiv:2502.00193`). *Relevance*: Proves convergence under adversarial fitness/perturbation poisoning in seed-shared zeroth-order updates across heterogeneous nodes.
- **A Zeroth-order Resilient Algorithm for Distributed Online Optimization against Byzantine Edge Attacks** — Yuhang Liu, Wenjun Mei (2025, `arXiv:2511.05104`). *Relevance*: Bounds dynamic regret when P2P neighbours adversarially corrupt bandit/point-evaluation feedback on time-varying network metrics.
- **EvoFed: Leveraging Evolutionary Strategies for Communication-Efficient Federated Learning** — Mohammad Mahdi Rahimi, Hasnain Irshad Bhatti, Younghyun Park, Humaira Kousar, Do-Yeon Kim, Jaekyun Moon (2023/2024, NeurIPS, `arXiv:2311.07485`). *Relevance*: Shares PRNG seeds + scalar fitness summaries rather than weight tensors—directly informs seed-replayable P2P neuroevolution.

---

## (b) Critique: How (A) and (B) Break or Bypass the Existing Guarantees

Band, Checker, Trial, and Watch were designed around **infrequent, human-curated or static patches**. Turning on automated generators (A) and (B) converts a single hypothesis test into an **open-ended adaptive search against the test itself**.

### 1. Sequential Multiple-Testing & the `$[+3.09, -2.33]$` Hysteresis Trap
- **Per-trial false-adoption rate ($\alpha_1$) is larger than $\Phi(-3.09) = 0.001$**:
  - Trial checks $z \ge 3.09$ across **7 doubling looks** ($n \in \{64, 128, 256, 512, 1024, 2048, 4096\}$). Because `mean(raw)` and `mean(log)` are computed on the *same* positive outcomes, their $z$-statistics are strongly positively correlated ($\rho \approx 0.7\text{--}0.98$), so requiring *both* does **not** square the false-positive rate to $10^{-6}$.
  - Across 7 correlated Brownian/OU looks ($r = 1/\sqrt{2}$ between $n$ and $2n$), a pure zero-effect null policy passes $z \ge 3.09$ with probability **$\alpha_1 \approx 0.004\text{--}0.005$** ($\sim 0.45\%$).
  - After $K = 155$ null proposals from (A) or (B) on one node, family-wise false adoption exceeds **$50\%$** ($1 - 0.9955^{155} = 0.503$). Across a 1,000-node network running just 10 local evolutionary trials each, ~45 nodes adopt pure noise; if peers gossip "adopted" policies, **network-wide survivorship bias** turns P2P sharing into a distributed $p$-hacking amplifier.
- **Watch does NOT quickly clean up false adoptions (the Dead-Zone Ratchet)**:
  - Trial requires $+3.09$ to enter, whereas Watch requires $-2.33$ to evict.
  - A policy that is **mildly harmful in true cost** (say $+1.5\%$ worse than the fixed rule, or $+15\%$ worse on badly fitted nodes when per-sample variance is high) and slips past Trial once by luck has $\mathbb{E}[Z]$ near $-0.5$ to $-1.2$ over 4,096 contested samples—it can survive **dozens of Watch periods** ($4,096 \times 10 = 40,960$ contested decisions *per period* since only 1-in-10 goes the rule's way!) without hitting $-2.33$.

### 2. Endogenous Contestation Conditioning & Trojan Cliffs (Especially Acute for (B) + Small Nets)
- **Trial only samples `policy_pick != rule_pick`**: The conditioning event is controlled by the candidate policy itself.
  - Both (A) and especially (B) can produce a **"surgical micro-diff"**: agree with the fixed rule on 99.5% of traffic, differ *only* on one low-variance benign cell where a tiny positive edge exists (shrinking $\hat{\sigma}_\Delta$ in the denominator of $z = \bar{\Delta}/(\hat{\sigma}_\Delta/\sqrt{n})$ so $z \ge 3.09$ triggers easily at $n = 64$), **while simultaneously packing worst-in-Band weights into high-`rtt`/high-`loss` congestion corners** rarely visited during peacetime.
  - When an attacker later induces congestion, the pre-adopted policy immediately inflicts up to the **24% Band gap** on badly fitted nodes, while Watch must wait for $10\times$ diluted rule-arm samples to accumulate to $z \le -2.33$.
- **Checker gap between additive tables and "small written neural nets"**:
  - In an **additive monotone table**, changing `w_rtt[k]` shifts all $8^4 = 4,096$ cells at `rtt = k` and is pinned between `w_rtt[k-1]` and `w_rtt[k+1]`, preventing isolated interior point-trojans.
  - In a **multi-layer neural net**, syntactic weight checks ("read off the weights") are **unsound** unless weights are sign-restricted on monotone encodings (and even then, ReLU intersections can concentrate a steep monotone cliff on a narrow conjunctive region like `rtt >= 12 && loss >= 6`, or let `age`/`balance` alter effective `rtt` slopes via shared hidden units, violating the tie-only role!). Integer MAC overflow (`i16`/`i32` wraparound) in an unchecked net silently destroys monotonicity altogether.

### 3. Goodharting & Heavy-Tail Failure of Plug-in $z$-Statistics
- **Small-$n$ heavy-tail illusion ($n = 64$)**: P2P routing outcomes have heavy bad tails (timeouts, loss bursts). If bad tail events occur with probability $p = 0.008$, $(1 - 0.008)^{64} \approx 60\%$ of 64-sample looks see **zero** tail events in the policy arm, severely underestimating $\hat{\sigma}$ and producing spurious $z \ge 3.09$ spikes (Bahadur–Savage / Studentized skew inflation).
- **Denominator jamming against Watch**: An adversary who induces a single massive raw-outcome spike during a rule-arm sample inflates $\hat{\sigma}_{\text{raw}}$, driving $|z_{\text{raw}}| \to 0$ and blinding the raw measure. Log-outcome mitigates upper-tail jamming, **unless** outcomes near zero are mapped to huge negative logs (which conversely variance-jams $\hat{\sigma}_{\text{log}}$).
- **Goodhart split**: Optimizing solely for paired single-decision outcome ignores **second-order queue/balance depletion**: a policy can win 1-in-10 live contested picks by greedily draining the fastest peer while leaving slightly worse state for the 9-in-10 rule picks (contaminating the control arm in unpaired live trials!).

### 4. Trial-Slot Denial of Service & Exploration Tax ("Proposal Flooding")
- **"One trial at a time per decision point"** creates two opposing DoS vectors if (A) or (B) submits freely:
  1. **Near-clone slot-squatting**: A checker-valid patch that contests only $1$ in $5,000$ decisions neither fails nor adopts until $n = 4,096$ contested events ($\approx 2 \times 10^7$ decisions), locking out all legitimate updates for weeks.
  2. **Continuous exploration bleed**: Flooding mediocre patches keeps Trial permanently active, so 1-in-10 contested live traffic (or 1-in-5 duplicated bandwidth) is *perpetually* taxed by untrusted candidates even when zero patches ever pass $+3.09$.

### 5. Adversarial Honeypotting, LLM Poisoning, Replay & Cross-Node Drift
- **Peer honeypotting of contested picks**: Because the fixed rule is deterministic and public, a colluding peer can often infer when it was chosen *against* the fixed rule's preference, serve fast responses during the brief 64-sample Trial, and degrade/drop traffic afterward.
- **LLM non-determinism & prompt poisoning (B)**: LLM APIs/models are non-deterministic across hardware, batching, and versions—**prompts cannot be replayed**. If an LLM reads raw logs containing peer-influenced timings or metadata, remote peers can poison logs to steer weight synthesis; if the LLM outputs an unrestricted generator script, float rounding or loops break deterministic check-time bounds.
- **Cross-node ecological drift (A & B)**: Independent per-node evolution shifts traffic across peers, mutating neighbours' `rtt`/`loss`/`balance` distributions and risking synchronized Braess-paradox herding (nodes simultaneously evolve toward the same low-RTT peer, saturate it, and trigger synchronized Watch rollbacks).

---

## (c) Concrete Design for (A) and (B) Under Checker $\to$ Band $\to$ Trial $\to$ Watch

**Core architectural invariant**: The kernel pipeline (`checker -> shadow -> Trial -> adopt -> Watch`) is **untouched**. Neither neuroevolution nor an LLM ever enters the kernel TCB. Both compile *off-kernel* into the **same canonical, zero-float, content-addressed integer patch envelope**, gated upstream before `Trial` by a deterministic local budget and shadow filter.

```
 (A) Seeded Integer ES  ──┐                                       ┌─> Shadow Gate ─> Budget Gate ─> [Kernel: Trial -> Adopt -> Watch]
                          ├─> Π_C (Clamp) ─> Canonical Patch Blob ┼─> Kernel Checker (V2)
 (B) Untrusted LLM/Wasm ──┘                  + Cap-Chain Sig      └─> Semantic Dedup / Cooldown
```

### 1. Canonical Proposal Format & Deterministic Check-Time Bounds
Every proposal is a fixed-size CBOR/binary struct (`MAX_PATCH_BYTES = 4096`) with `kind ∈ {0, 1}`:

1. **`kind = 0`: `ADDITIVE_TABLE_V1` (Default for both A and B — 256 bytes)**
   - Weights: `w_rtt: [i32; 16]`, `w_loss: [i32; 8]`, `w_delivery: [i32; 8]`, `w_age: [i32; 8]`, `w_balance: [i32; 8]`, `base: i32`.
   - **Canonical zero-pinning** (eliminates shift-equivalent proposal clones): Checker requires `base == 0` and `w_f[0] == 0` for all 5 features. Every distinct scoring preference over `ADDITIVE_TABLE_V1` has a **unique** byte representation and hash.
   - **Check time**: Exact static check in **48 integer comparisons + 4 additions** ($< 1\;\mu\text{s}$).

2. **`kind = 1`: `SPLIT_THERM_NET_V1` (Bounded Integer Net — $\le 2\text{ KiB}$)**
   - To make Checker **exact, fast, and immune to role-leakage** on neural nets, forbid shared hidden units between primary features and tie-breakers:
     $$\text{score}(x) = \text{QUANT} \cdot N_{\text{pri}}\!\left(\tau(x_{\text{rtt}}, x_{\text{loss}}, x_{\text{del}})\right) + N_{\text{tie}}\!\left(\tau(x_{\text{age}}, x_{\text{bal}})\right)$$
   - Inputs $\tau(\cdot) \in \{0,1\}^{43}$ are **monotone thermometer encodings** (`rtt` inverted so "better" = more `1`s; `loss` inverted; `delivery` direct).
   - Topology cap: $L \le 2$ layers, width $H \le 16$, weights `i16`, biases `i32`, `i64` saturating MAC with fixed shift `>> 8` and clamped activation `[0, 4096]`.
   - **Dual-tier Checker (bounded time)**:
     - *Fast syntactic check* ($O(|W|) \le 1,024$ ops, $< 5\;\mu\text{s}$): non-negative primary hidden weights (`W >= 0` on oriented thermometer bits $\implies$ partial monotonicity by construction) and `output_range(N_tie) < QUANT` (tie-only role by construction).
     - *Optional exact semantic check* (`V3`-style exhaustive sweep when negative weights are permitted in $N_{\text{pri}}$): evaluate `score(x)` over all **$65,536$ inputs** and check all $65,536 \times 5$ lattice edges + per-step limits in pure integer arithmetic ($\approx 0.8\text{--}2\text{ ms}$ worst-case, strictly bounded).

3. **Envelope & Provenance Header**
   - `patch_id = BLAKE3("cortex-patch-v1" || decision_point_id || kind || canonical_weights)`
   - `semantic_id`: for `kind=0`, equals `patch_id`; for `kind=1`, `BLAKE3` of the normalized `i32[65536]` score table (shifted so `score(0)=0`), catching functionally identical nets.
   - `parent_id`: 32-byte `patch_id` (`0x00..00` = fixed rule).
   - `origin`: `{0: NEUROEVO_ES_V1, 1: LLM_WEIGHTS_V1, 2: LLM_WASM_EMIT_V1}` + provenance tuple (see below).
   - `auth`: proposer capability-chain + `Ed25519` signature.

---

### 2. Clamping Operator $\Pi_{\mathcal{C}}$ (Checker + Band Enforcement)
- **Upstream clamping ($\Pi_{\mathcal{C}}$, off-kernel helper for A & B)**: Projects any raw integer proposal onto the Checker polytope in monotone step-delta space:
  1. Convert primary tables to step differences $\delta_{f,k} = |w_f[k] - w_f[k-1]|$; round to nearest multiple of `QUANT`: $\delta'_{f,k} = \text{clamp}(\text{round\_div}(\delta_{f,k}, \text{QUANT}), 0, \text{STEP\_MAX}_f) \times \text{QUANT}$; reconstruct monotone cumulative sums from `w_f[0] = 0` with `|w_f[k]| <= BASE_MAX`.
  2. Re-zero `w_age[0] = w_balance[0] = 0`; if $\text{spread}(w_{\text{age}}) + \text{spread}(w_{\text{balance}}) \ge \text{QUANT}$, integer-scale both down via `(w * (QUANT - 1)) / current_spread`.
- **In-kernel enforcement**: Receiving kernel **never calls $\Pi_{\mathcal{C}}$** (no silent mutation of signed bytes); it runs `Checker(patch)` and hard-rejects on any violation. At runtime, every decision executes `bandPick(patch, candidates, margin)` unchanged, clamping candidate selection to $\{c \mid s_{\text{rule}}(c) \ge s^*_{\text{rule}} - \max(\text{margin}, 0)\}$ with deterministic candidate-ID tie-break.

---

### 3. Mechanism (A): Seeded Deterministic Integer Neuroevolution
- **Coordinates**: Evolve directly over the **43 integer step-deltas** (`15 rtt + 7 loss + 7 delivery` in units of `QUANT`, plus `7 age + 7 balance` in units of `1`), starting from `parent_id` (initially the fixed rule's V3 weight representation).
- **PRNG & Replay**: `ChaCha8` (fixed 8 rounds, RFC-compatible integer state, zero floats) seeded with:
  $$\text{seed}_{256} = \text{BLAKE3}(\text{"cortex-evo-v1"} \parallel \text{parent\_id} \parallel \text{epoch\_u64} \parallel \text{node\_or\_island\_id} \parallel \text{gen\_u32})$$
- **Antithetic Integer `(1 + 2k)`-ES Step** ($k = 16$, so 32 candidates per generation):
  - Draw sparse integer perturbation $u_i \in \{-2, -1, 0, +1, +2\}^{43}$ (with per-coordinate mutation mask probability $p = 8/43$ in integer threshold arithmetic; for `SPLIT_THERM_NET_V1`, use EGGROLL-style rank-1 integer updates $\Delta W = a b^\top$, $a, b \in \{-1,0,+1\}^H$).
  - Form antithetic pair $w^{\pm}_i = \Pi_{\mathcal{C}}(w_{\text{parent}} \pm u_i)$.
- **Fitness Evaluation (Strictly Off-Policy in Shadow — Zero Trial Burn!)**:
  - Evaluate all 32 children **offline** against the node's local **logged Watch/exploration replay ring** (the 1-in-10 rule-vs-policy or paired-copy decisions already collected by Cortex!).
  - Score each child by the conservative lower bound $\min(\hat{z}_{\text{raw}}^{\text{DR}}, \hat{z}_{\text{log}}^{\text{DR}})$ using integer fixed-point (`Q32.32`) paired/IPS differences.
  - Only **1 winner per epoch** (if it clears the Shadow Gate below) is emitted as a candidate patch with provenance `(parent_id, epoch_u64, node_id, gen_u32, child_idx_u8)`. Any node can regenerate the exact child bytes from those 5 integers in $< 20\;\mu\text{s}$ and verify `patch_id`.

---

### 4. Mechanism (B): Replayable Untrusted LLM Weight Coding
- **Principle**: **Never replay the LLM; replay only the emitted artifact.**
- **Sanitized Context Builder (Defeats Log/Prompt Poisoning)**:
  - The off-kernel LLM harness receives **only** fixed-schema integer aggregates: (i) current/parent weights, (ii) $48$-marginal or sparse $65,536$-cell integer histograms of traffic counts + quantised outcome deciles, and (iii) up to 8 past Trial summary rows `(patch_id, stop_n, z_raw_q16, z_log_q16, contested_ppm)`. **Zero peer IDs, zero network strings, zero raw packet traces.**
- **Two Replayable Output Modes**:
  1. **`LLM_WEIGHTS_V1` (Direct Weights)**: LLM outputs JSON weights $\to$ local harness applies $\Pi_{\mathcal{C}}$ (giving up to 3 local Checker-feedback repair turns if raw output violated monotonicity/tie-spread) $\to$ canonicalizes and signs `ADDITIVE_TABLE_V1` / `SPLIT_THERM_NET_V1`. Replay = `BLAKE3` + `Checker` ($< 5\;\mu\text{s}$).
  2. **`LLM_WASM_EMIT_V1` ("Written Weights Program")**: LLM writes a compact generator program (e.g. piecewise-convex penalty curve over `rtt`×`loss`). Local harness compiles it to **`Wasm-Det-Int`**: a deterministic Wasm subset (**no `f32`/`f64` opcodes, no host imports, 1 memory page = 64 KiB, fuel hard-capped at `100,000` instructions**, signature `fn emit() -> [u8; N]`).
     - The envelope ships `(wasm_bytes <= 2048B, canonical_weights, prompt_bundle_hash)`.
     - Receiving nodes run `Wasm-Det-Int(wasm_bytes)` **once at patch check-time** ($\le 200\;\mu\text{s}$), assert byte-equality with `canonical_weights`, and **discard the Wasm from the hot path**—runtime scoring uses only the static integer weights.

---

### 5. Budgets, Error Spending, Shadow Clamping & Gossip Rate Limits

#### A. Integer Alpha-Wealth Budget (Bounds Multiple-Testing Without Touching `Trial`)
Keep Trial's $z \ge 3.09$ / $z \le -2.33$ rules **identical**, and cap family-wise false adoptions via a per-decision-point integer **$\alpha$-wealth bucket** (units = micro-alpha, $10^{-6}$):
- Calibrate single-trial null error conservatively at $c_{\text{trial}} = 5,000\;\mu\alpha$ ($0.005$).
- Target false-adoption ceiling $\le 5\%/\text{year}$ ($50,000\;\mu\alpha/\text{year}$):
  - Initial wealth $W_0 = 15,000\;\mu\alpha$ (allows 3 initial trials); passive accrual $+4,000\;\mu\alpha\text{/30 days}$, capped at $W_{\max} = 25,000\;\mu\alpha$ (**hard ceiling: $\le 10$ Trials/year per decision point**, $\le 1$ Trial per 7-day min-interval).
  - **Foster–Stine wealth earn-back**: An adopted patch earns back $+5,000\;\mu\alpha$ **only after surviving 4 consecutive full 4,096-sample Watch periods** without revert (preventing luck-adopted patches from minting wealth!).
  - **Source split**: At most $40\%$ of Trial entries in any rolling 90-day window may come from (B) LLM or foreign gossip, preventing bursty LLM campaigns from starving steady local (A) adaptation.

#### B. Mandatory Shadow Gate & Anti-Squatting Wall-Clock Bound
Before a proposal may spend $5,000\;\mu\alpha$ to enter `Trial`, it must run in `shadow` for $N_{\text{sh}} = 4,096$ local decisions and pass four integer gates:
1. **Minimum contestation floor**: `contested_count >= 32` ($\ge 0.78\%$ of decisions). Rejects near-clone slot-squatters and single-cell $z$-denominator gamers.
2. **Maximum abruptness / SM-G step guard**: At most `2,048` of the `65,536` grid cells ($\le 3.1\%$) may flip pairwise preference relative to the currently active policy on observed candidate pairs, or `L1_step_diff(w, w_active) <= K_STEP_BUDGET`—forcing gradual, safe mutations.
3. **Positive off-policy shadow score**: On paired-copy / 1-in-10 exploration events observed during `shadow`, empirical difference must be $> 0$ on both raw and log measures (screens out obvious losers for free; `Trial` then tests on **strictly fresh** post-shadow samples so shadow selection cannot bias Trial's $z$-statistics).
4. **Trial wall-clock expiry**: Any live `Trial` that fails to accumulate $n = 64$ contested samples within `T_TRIAL_MAX` (e.g. 24h or `262,144` total decisions) aborts as *not adopted* and forfeits its $5,000\;\mu\alpha$ ticket.

#### C. Semantic Deduplication, Cooling & Per-Node vs Shared Discipline
- **Cooldown table**: Store `(semantic_id, l1_sketch_64b, cause, expiry_epoch)` for the last 256 failed-Trial or Watch-reverted patches. Reject any new (A) or (B) proposal whose `semantic_id` matches, or whose zero-pinned weight vector satisfies $\|w - w_{\text{failed}}\|_1 \le 2 \cdot \text{QUANT}$, until cooling expires (doubling per repeat revert: $7\text{d} \to 14\text{d} \to 28\text{d}$, capped at $180\text{d}$, with explicit cause code).
- **Per-node vs Shared**:
  - **Strictly per-node**: `shadow`, `Trial`, `Watch`, `alpha_wealth`, and cooldown tables. **Never share fitness votes or adopt by quorum.**
  - **Shared (candidate gossip only)**: A node may gossip a patch **only after local Adoption + $\ge 2$ clean 4,096-sample Watch periods**, signed under a rate-limited proposer capability (`<= 1` gossiped patch / 30 days / capability chain). Receiving peers hash `H(local_node_id || patch_id) mod 8`: only `== 0` ($12.5\%$ cohort) schedules it for Shadow in the current epoch, preventing synchronized network-wide Trial/herding oscillations.

---

### 6. Formal Verification Boundary: Machine-Checkable vs Empirical Only

| Property | Status | How Checked |
| :--- | :--- | :--- |
| **Band containment for any (A)/(B) patch** (`adopt(p) -> bandPick(p,C) ∈ Band(C)`) | **Machine-checkable** | Follows directly from **V1 (`bandPick_sound`)**; holds even if Checker has bugs or LLM is malicious. |
| **Checker soundness (`V2`)**: monotonicity, tie-only `age`/`balance`, `i32` overflow-freedom | **Machine-checkable** | Prove in Lean 4 / Verus for `ADDITIVE_TABLE_V1` ($O(48)$ proof) and `SPLIT_THERM_NET_V1` (syntactic `W >= 0` + tie-bound theorem, or **V3-style verified exhaustive `65,536`-point evaluator**). |
| **Projector soundness**: `∀ w, Checker(Π_C(w)) = true` & idempotence | **Machine-checkable** | Pure integer arithmetic theorem in Lean 4 / Verus. |
| **Deterministic bounded replay**: `ChaCha8` ES step & `Wasm-Det-Int` fuel termination | **Machine-checkable** | Fuel-monotone step counter in Verus; zero-float opcode validator guarantees bit-identical cross-CPU execution. |
| **Pipeline & $\alpha$-budget safety (`V5+`)**: $\le 1$ active Trial, cooling expiry, $\le K_{\max}$ Trials/year | **Machine-checkable** | Finite-state machine + integer conservation invariant on `alpha_wealth` in Lean 4 / Verus. |
| **True cost vs Fixed-Rule score** (the 24% misfit node gap) | **Testable only** | Depends on unknown external network environment; test via replay traces & adversarial node-misfit simulations. |
| **Finite-sample Type-I error of plug-in $z$ under heavy tails / autocorrelation** | **Testable only** | Gaussian $z \ge 3.09$ is asymptotic, not distribution-free at $n=64$; stress-test with Pareto/bursty packet-loss worlds. |
| **Multi-node routing ecology (Braess herding) & peer honeypotting** | **Testable only** | Emergent P2P game dynamics; evaluate via multi-agent network simulation + canary cohorts. |

---

## (d) Open Questions for the Designers

1. **Do you actually need runtime neural nets given $|X| = 65,536$?**
   Since $16 \times 8^4 = 65,536$ fits in a **128 KiB `i16` lookup table** (or a rank-$r$ integer table), why execute neural net layers in the kernel at all rather than compiling *every* evolved net (A) or LLM-written net/program (B) into an exhaustively V3-checked `i16[65536]` LUT—or will future Cortex versions add features that push $|X| \gg 2^{16}$?
2. **Exact sample accounting in unpaired live Trial/Watch (1-in-10 split)**:
   When copies are impossible and policy decides 1 in 10 contested events, does "$n = 64 \dots 4,096$ samples" mean 64 *policy-decided* events ($\approx 640$ contested events, paired against local blocks of 9 rule events) or 64 *total* contested events ($\approx 6\text{--}7$ policy events, which makes $z$-variance unstable at early looks)?
3. **Floor/clamping of the `mean log outcome` measure**:
   How does the kernel represent `log(outcome)` in deterministic integer arithmetic (`Q16.16` LUT / integer `ilog2` + polynomial?), and where is the floor clamped on timeouts/zero-delivery outcomes so a single `0` outcome cannot dominate $\hat{\sigma}_{\text{log}}$ and variance-jam Watch?
4. **Adversarial observability of `policy_pick != rule_pick`**:
   In your P2P protocol, can a remote peer observe or infer enough of a node's candidate table (`rtt`, `delivery`, `balance`) to tell when it won *only* via a policy override—enabling "behave nicely for 64 Trial picks, defect after adoption" honeypotting?
5. **Is Gaussian $z$ frozen before V5 is proved, or can V5 use bounded integer martingales?**
   Since V5 (Trial/Watch state machines) is still *spec-only*, is the plug-in Gaussian $z$ (`+3.09` / `-2.33`) a hard commitment from the 13 Nov 2026 study, or could V5 replace plug-in $\hat{\sigma}$ with bounded-range integer **empirical-Bernstein / betting $e$-processes** (keeping the exact same one-sided $0.001$ / $0.01$ error levels while becoming provably anytime-valid and immune to heavy-tail $n=64$ skew)?
6. **Interaction across multiple decision points on one node**:
   How many distinct decision points coexist per node, and if decision point $D_1$ enters a Trial (or adopts a patch), can its altered peer traffic invalidate the stationarity of an ongoing Trial or Watch window at decision point $D_2$?
7. **Authority model for Mechanism (B)**:
   Who holds capability chains permitted to submit LLM-coded patches—only the local node operator running a local/trusted harness for their own node, or third-party P2P peers publishing candidate patches onto the network?
