# Null-adoption simulation: measured false-adoption rates of the Trial

Produced by `cargo run --release --locked --manifest-path policy-update/Cargo.toml --bin null_sim -- --preset` on 7 December 2026 (harness: `policy-update/src/bin/null_sim/`). The run was made at commit b4c1aa1 (the harness code in this file's commit is the same) and took 233 s of wall time; its output is byte-identical to an earlier run at ee5f12a, with its work spread over every core of the machine that produced it. A laptop with fewer cores will take longer in proportion. Everything below the line is the program's standard output, copied unedited. No figure in it was edited by hand.

**What these numbers are.** They are measured results of this harness under the stated null model. They are not proofs, and they are not measurements of real traffic. The null model gives both arms the same integer outcome distribution. Each trial runs through the crate's own `Trial` (the exact integer z tests, the looks, stop before adopt, n ≥ 64, the arm caps), `TrialBudget` slots and `TrialDeadline`. Only three distributions were tried, all decisions in the trial window were contested, and the live cells ran 20,000 trials each, so their intervals are wide. Another outcome distribution can give a different rate: across the three tried here, the paired rate at z 3.09 ranges from 0.13% to 0.32%, and the live rate from 0.045% to 0.95%.

**Which rows apply to the node.** The node runs live trials only: trials on copies are not built at node level (see [policy-update/README.md](../../policy-update/README.md)). So the live rows are the ones that apply to the node today, and they are also the rows with the wider intervals (20,000 trials per cell, against 50,000 to 200,000 on copies).

**Comparison with the design text's estimates for one null trial** (spec §8: Fable about 0.4% central and at most about 0.7% by a union bound, Gemini about 0.45%). Each estimate is placed against the 95% Wilson interval of the measured ordinal 0 rate (adoption at z ≥ 3.09), as printed in the table below:

| mode | dist | measured interval | ~0.4% (Fable, central) | ~0.45% (Gemini) | ~0.7% (Fable, upper) |
|---|---|---|---|---|---|
| paired | uniform | [0.2367%, 0.2812%] | above the interval | above the interval | above the interval |
| paired | heavy | [0.1128%, 0.1441%] | above the interval | above the interval | above the interval |
| paired | timeouts | [0.2981%, 0.3478%] | above the interval | above the interval | above the interval |
| live | uniform | [0.3082%, 0.4809%] | inside the interval | inside the interval | above the interval |
| live | heavy | [0.0237%, 0.0855%] | above the interval | above the interval | above the interval |
| live | timeouts | [0.8247%, 1.0942%] | **below the interval** | **below the interval** | **below the interval** |

So in four of the six cells the measured rate was under all three estimates. Live `uniform` is not distinguishable from the ~0.4% and ~0.45% estimates: its interval contains them. In the sixth (live trials with 15% of outcomes at the timeout floor), the measured rate of 0.95% per null trial lies **above the ~0.7% upper estimate**, whose whole interval it clears. The per point per epoch rate in that cell, 1.99% [1.73%, 2.28%], is also above Fable's claimed ~1.4% per point per epoch for the ladder. Live `uniform` measured 0.9700% [0.7958%, 1.1818%] per point per epoch, while the product derived from its per-trial rows is 0.7581%, outside that interval. This is likely sampling noise at 20,000-trial cells (not tested); more live trials would settle it. In the `timeouts` cell, then, planning with the ~0.7% upper figure (D2) would understate the measured rate. The likely cause (not tested here) is the split test's normal approximation on a bimodal outcome with unequal arms, about nine rule samples per policy sample. Note too that at ordinal 0 live `heavy` stops 6,293 of 20,000 null trials (about 31%) as "worse", against 27,325 of 200,000 (about 14%) on copies. That asymmetry also points to the split z statistic departing from normal on skewed data. Heavier timeout penalties in live trials are not an obvious fix: they increase the skew of costs, and can worsen false adoption when the smaller policy arm draws fewer timeouts. Raising the first-rung z threshold is the other option. Neither is decided here.

The analytical reference at the end (1 − Φ(3.09) ≈ 0.1001% for one look on one measure) is a reference point, not a result. The paired rates at ordinal 0 sit 1.3 to 3.2 times it.

---

# Null-proposal simulation of the Trial

## Reproduce

- Command: `cargo run --release --locked --manifest-path policy-update/Cargo.toml --bin null_sim -- --preset`
- Seed: 20261207
- Crate: cortex-policy-update 0.1.0
- The report depends only on the arguments: each trial's randomness is the crate PRF (SHA-256 counter mode) keyed by a domain hash of (seed, mode, distribution, effect, contest rate, trial or epoch index, ladder ordinal), so the thread count does not change it.

## Parameters (crate constants)

- Looks at counted n = 8, 16, 32, 64, 128, 256, 512, 1024, 2048, 4096
- Stop: z <= -2.33 on either measure (checked first at every look)
- Adopt: z >= ladder threshold on both measures (typical = log2, total = raw) and n >= 64; ladder by ordinal 0..3: 3.09, 3.29, 3.48, 3.66
- Budget: at most 4 trials per point per epoch (`TrialBudget::try_start`)
- Sampling: copies one contested decision in 5, live one in 10; live looks need >= 8 rule-arm samples; other arm capped at 32768
- Deadline: 65536 decisions at the point from the trial's start, then not adopted (`TrialDeadline`, `Trial::expire`)
- Outcomes clamped to [1, 65536], timeout and zero score 1; log2 with 8 fraction bits (`outcome::costs`)

## Null model

Every sample's policy-arm outcome and rule-arm outcome are drawn independently from the same integer distribution, so the policy has no real effect. Paired: each sampled contested decision gives a pair (policy copy, rule). Live: the policy decides one sampled contested decision in ten (a counted sample) and the rule the other contested ones (the rule arm). Every trial runs through the crate's `Trial` (`observe_paired` / `observe_live`); no z statistic is computed outside it. Sample flags are drawn from the trial's PRF stream at the sampler's rate (not through `Sampler`'s keyed hash; under the null the outcomes do not depend on which decisions are sampled).

- `uniform`: uniform integer on 1..=65,536 (the whole clamp range)
- `heavy`: log-normal-like: L = 11*256 + (sum of 4 uniform 0..1,024) - 2,046 in 1/256 doublings (mean 11, sd about 2.3 doublings); value = ((256 + L mod 256) << (L / 256)) >> 8 (piecewise-linear 2^x); median about 2,048; values above 65,536 clamp to 65,536
- `timeouts`: 10% Timeout, 5% Value(0) (both clamp to OUTCOME_MIN = 1, the worst), 85% uniform on 30,000..=60,000
- Contested share of decisions: 100%; effect added to policy-arm values: 0

## Per-trial results (measured)

| mode | dist | ordinal (adopt z) | trials | adopted | adoption rate | 95% Wilson interval | stopped worse | not adopted | of which deadline | mean n at verdict |
|---|---|---|---:|---:|---:|---|---:|---:|---:|---:|
| paired | uniform | 0 (3.09) | 200000 | 516 | 0.2580% | [0.2367%, 0.2812%] | 25884 | 173600 | 0 | 3629.4 |
| paired | uniform | 1 (3.29) | 50000 | 68 | 0.1360% | [0.1073%, 0.1724%] | 6482 | 43450 | 0 | 3630.6 |
| paired | uniform | 2 (3.48) | 50000 | 41 | 0.0820% | [0.0605%, 0.1112%] | 6397 | 43562 | 0 | 3639.6 |
| paired | uniform | 3 (3.66) | 50000 | 23 | 0.0460% | [0.0307%, 0.0690%] | 6388 | 43589 | 0 | 3640.3 |
| paired | heavy | 0 (3.09) | 200000 | 255 | 0.1275% | [0.1128%, 0.1441%] | 27325 | 172420 | 0 | 3610.8 |
| paired | heavy | 1 (3.29) | 50000 | 34 | 0.0680% | [0.0487%, 0.0950%] | 6811 | 43155 | 0 | 3615.8 |
| paired | heavy | 2 (3.48) | 50000 | 5 | 0.0100% | [0.0043%, 0.0234%] | 6682 | 43313 | 0 | 3628.1 |
| paired | heavy | 3 (3.66) | 50000 | 3 | 0.0060% | [0.0020%, 0.0176%] | 6814 | 43183 | 0 | 3615.8 |
| paired | timeouts | 0 (3.09) | 200000 | 644 | 0.3220% | [0.2981%, 0.3478%] | 23832 | 175524 | 0 | 3663.6 |
| paired | timeouts | 1 (3.29) | 50000 | 108 | 0.2160% | [0.1790%, 0.2607%] | 5992 | 43900 | 0 | 3664.4 |
| paired | timeouts | 2 (3.48) | 50000 | 40 | 0.0800% | [0.0588%, 0.1089%] | 5907 | 44053 | 0 | 3675.2 |
| paired | timeouts | 3 (3.66) | 50000 | 20 | 0.0400% | [0.0259%, 0.0618%] | 5855 | 44125 | 0 | 3680.3 |
| live | uniform | 0 (3.09) | 20000 | 77 | 0.3850% | [0.3082%, 0.4809%] | 2138 | 17785 | 0 | 3718.2 |
| live | uniform | 1 (3.29) | 20000 | 39 | 0.1950% | [0.1427%, 0.2664%] | 2112 | 17849 | 0 | 3721.7 |
| live | uniform | 2 (3.48) | 20000 | 23 | 0.1150% | [0.0766%, 0.1725%] | 2014 | 17963 | 0 | 3742.6 |
| live | uniform | 3 (3.66) | 20000 | 13 | 0.0650% | [0.0380%, 0.1112%] | 2186 | 17801 | 0 | 3712.1 |
| live | heavy | 0 (3.09) | 20000 | 9 | 0.0450% | [0.0237%, 0.0855%] | 6293 | 13698 | 0 | 2875.5 |
| live | heavy | 1 (3.29) | 20000 | 4 | 0.0200% | [0.0078%, 0.0514%] | 6248 | 13748 | 0 | 2883.1 |
| live | heavy | 2 (3.48) | 20000 | 2 | 0.0100% | [0.0027%, 0.0365%] | 6348 | 13650 | 0 | 2877.2 |
| live | heavy | 3 (3.66) | 20000 | 1 | 0.0050% | [0.0009%, 0.0283%] | 6314 | 13685 | 0 | 2874.1 |
| live | timeouts | 0 (3.09) | 20000 | 190 | 0.9500% | [0.8247%, 1.0942%] | 1340 | 18470 | 0 | 3845.9 |
| live | timeouts | 1 (3.29) | 20000 | 117 | 0.5850% | [0.4884%, 0.7006%] | 1318 | 18565 | 0 | 3870.4 |
| live | timeouts | 2 (3.48) | 20000 | 65 | 0.3250% | [0.2551%, 0.4140%] | 1351 | 18584 | 0 | 3871.1 |
| live | timeouts | 3 (3.66) | 20000 | 48 | 0.2400% | [0.1811%, 0.3180%] | 1357 | 18595 | 0 | 3876.1 |

## Per point per epoch (measured)

Each epoch takes slots from a fresh epoch of the crate's `TrialBudget` until it refuses (4 slots, thresholds 3.09, 3.29, 3.48, 3.66) and runs a null trial in each. An epoch stops at its first adoption, since the event "at least one false adoption" has then happened.

| mode | dist | epochs | epochs with >= 1 adoption | rate per point per epoch | 95% Wilson interval | trials run | derived: 1 - prod(1 - p_k) from the per-trial table |
|---|---|---:|---:|---:|---|---:|---:|
| paired | uniform | 50000 | 244 | 0.4880% | [0.4306%, 0.5530%] | 199450 | 0.5211% |
| paired | heavy | 50000 | 113 | 0.2260% | [0.1880%, 0.2716%] | 199748 | 0.2114% |
| paired | timeouts | 50000 | 330 | 0.6600% | [0.5927%, 0.7349%] | 199252 | 0.6566% |
| live | uniform | 10000 | 97 | 0.9700% | [0.7958%, 1.1818%] | 39787 | 0.7581% |
| live | heavy | 10000 | 7 | 0.0700% | [0.0339%, 0.1444%] | 39979 | 0.0800% |
| live | timeouts | 10000 | 199 | 1.9900% | [1.7341%, 2.2827%] | 39578 | 2.0850% |

## Derived: null proposals for a 50% chance of at least one false adoption

Derived, not measured: the smallest N, the ceiling of ln(0.5) / ln(1 - p) (at least 1), of independent tries at the measured rate p giving at least a 50% chance of one success, and the same at each end of its 95% Wilson interval (a higher rate gives a smaller N).

| basis | mode | dist | measured p | N at p | N at interval [high p, low p] |
|---|---|---|---:|---:|---|
| null proposals, each a trial at ordinal 0 (z 3.09) | paired | uniform | 0.2580% | 269 | [247, 293] |
| null proposals, each a trial at ordinal 0 (z 3.09) | paired | heavy | 0.1275% | 544 | [481, 615] |
| null proposals, each a trial at ordinal 0 (z 3.09) | paired | timeouts | 0.3220% | 215 | [199, 233] |
| null proposals, each a trial at ordinal 0 (z 3.09) | live | uniform | 0.3850% | 180 | [144, 225] |
| null proposals, each a trial at ordinal 0 (z 3.09) | live | heavy | 0.0450% | 1540 | [811, 2928] |
| null proposals, each a trial at ordinal 0 (z 3.09) | live | timeouts | 0.9500% | 73 | [64, 84] |
| point-epochs at the full budget of 4 trials | paired | uniform | 0.4880% | 142 | [125, 161] |
| point-epochs at the full budget of 4 trials | paired | heavy | 0.2260% | 307 | [255, 369] |
| point-epochs at the full budget of 4 trials | paired | timeouts | 0.6600% | 105 | [94, 117] |
| point-epochs at the full budget of 4 trials | live | uniform | 0.9700% | 72 | [59, 87] |
| point-epochs at the full budget of 4 trials | live | heavy | 0.0700% | 990 | [480, 2044] |
| point-epochs at the full budget of 4 trials | live | timeouts | 1.9900% | 35 | [31, 40] |

## Analytical reference (not a result of this run)

1 - Phi(3.09) = 0.1001% for one look on one measure under a normal model (computed with the Numerical Recipes `erfcc` fit, fractional error below 1.2e-7). The Trial instead adopts at any of 7 looks (n = 64 ... 4,096) and needs both measures; compare the ordinal 0 paired rows above with this figure. The design text's estimates for one null trial are about 0.4% (Fable, central), at most about 0.7% (Fable, union bound over 7 looks) and about 0.45% (Gemini).
