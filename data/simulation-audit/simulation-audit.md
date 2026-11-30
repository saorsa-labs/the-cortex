# Step 3. Simulation audit

Prepared 23 November 2026. Simulation only; no figure here is a measurement on real devices.

Everything in this file is simulation. Nothing here was measured on real devices. The re-runs and the new experiments were carried out in this session with AI tooling and have not been checked by a human. Treat every new number as a lead to be confirmed.

## 1. Headline findings

1. **Every stored result reproduces exactly.** All seven result files re-ran to identical numbers. The Rust prototype's 84 tests pass.
2. **Every figure in README-FIGURES is confirmed as a number.** Several need tighter conditions than the brief gives them.
3. **The capture curve levels off, at about 48%.** A 2,000-round run (5 seeds) puts the recommended configuration at 47.7% and kernel-chosen candidates alone at 54.8%. "Still rising at 300 rounds" becomes "levels off near 48% and 55% in this toy".
4. **Those capture figures are for one fixed attacker. The worst case is much higher, and it can be written down.** For an attacker whose peers always score best, the share of honest outgoing links it holds reaches (R·f + (L − e) + e·f) / D, where D is the number of slots, R the random slots, L = D − R the learned slots, e the learned slots replaced each round and f the attacker's share of identities. For the recommended split (D = 8, R = 3, e = 1) that is **65% at a 30% share and 55% at a 10% share**. A run with such an attacker reached 64.5% and 54.5%. The formula matched the simulation within one percentage point in every case tried.
5. **More random slots cost almost no speed in this toy.** Moving from 3 to 5 random slots of 8 kept the speed gain (17.7% against 17.6%) and cut the worst case at a 30% share from 65% to 47.5%.
6. **The 3.9% band figure depends on three candidates per decision.** With four candidates, which is what the Rust prototype uses, the same margin gives 5.3% and 5.0%. With eight it gives 10.4% and 10.7%.
7. **The Python figures do not transfer to the Rust crate.** The two use different fixed rules and margin units. The Rust demo, at its own default margin, shows a worst in-band policy costing 17.2% extra on average.
8. **Experiment 16's pass rule has little power.** "At least 5 of 50 nodes" passes 57% of the time when the true share is 10%, and 10% of the time when it is 5%.

## 2. What was re-run

| Stored file | Content | Re-run result | Time on 2 cores |
|---|---|---|---|
| results_closed.json | 70 runs, recommended configuration, 40 rounds | Identical in every value | 84 s |
| results.json | 420 runs, six policies, 40 rounds | Summary identical. Per-round curves identical on the four metrics the stored file holds. | 494 s |
| results_longbait.json | 100 runs, 300 rounds | Identical in every value | 644 s |
| w8a_results.json | Search for the worst patch inside the earlier limits | Identical | 239 s |
| w8b_results.json | The band: worst and best possible policy | Identical | 7 s |
| w6_results.json | Unlike nodes, fixed margin (12 populations of 200 nodes) | Identical | 569 s |
| w6b_results.json | Self-set margins, candidate mixes, shaped evidence | Identical | 376 s |
| Rust workspace | `cargo test --workspace` on rustc 1.97.0 | 84 passed, 0 failed (policy-poc 52) | under 3 min |

Provenance notes.

- The stored results.json holds four metrics per round. The script in the pack writes six. The stored file came from a slightly earlier version of the script. No number differs.
- README-FIGURES cites `check_w6_C.log` for the 4.4% and 5.5% figures. That log holds the earlier, pre-correction figures (7.3% and 8.7%). The corrected figures are in `w6b_results.json`, which is in the public repository and was not in the pack.
- The W6 and W6b scripts were taken from the public repository at commit 0b6dc5a. Every file that is in both the pack and the repository is byte-identical.

## 3. Status of each figure

Intervals are 95% t-intervals over seeds unless stated. "Plateau" means the mean over the last 40 rounds of a 2,000-round run.

| Figure | Stored value | This audit | Status | What must be said with it |
|---|---|---|---|---|
| About 15% faster | 179.4 ms against 211.9 ms: 15.3% | Paired over 10 seeds: 15.3%, interval 14.6% to 16.1% | Confirmed in the toy | 400 nodes, no hostile nodes, 40 rounds, synthetic latencies. After 300 rounds the stored gain is 18.2%. Nothing measured on a real network. |
| 88% | 0.883 | Interval 0.877 to 0.889. With the inbound cap applied to colluders too: 0.867. | Confirmed | Candidates accepted from whoever dialled in, 30% colluders, 40 rounds. |
| 37% | 0.3725 | Interval 0.369 to 0.376. Ten further seeds: 0.371. | Confirmed as a 40-round reading | Read on a steeply rising part of the curve. A transient. |
| 45% | 0.446 (5 seeds) | Interval 0.432 to 0.460. Ten further seeds: 0.448. Plateau 0.477 (interval 0.465 to 0.489). | Confirmed at 300 rounds. Challenged as an end point. | Levels off near 48% for this attacker. Worst case for this slot split is 65%. |
| 42% | 0.421 | Interval 0.416 to 0.426. Ten further seeds: 0.428. | Confirmed as a 40-round reading | Kernel-chosen candidates, no random slots. |
| 53% | 0.526 (5 seeds) | Interval 0.513 to 0.539. Ten further seeds: 0.531. Plateau 0.548 (interval 0.535 to 0.562). | Confirmed at 300 rounds. Challenged as an end point. | Levels off near 55% for this attacker. Worst case 82.5%. |
| 3.9% | 0.0393 | Bootstrap interval 3.90% to 3.97%. Ten sample pools: 3.91% to 3.97%. | Confirmed. Scope challenged. | Three candidates per decision, spread over all round-trip levels. Four candidates: 5.3%. Eight: 10.4%. |
| 3.5% | 0.0346 | Bootstrap interval 3.43% to 3.50%. | Confirmed. Scope challenged. | As above. Four candidates: 5.0%. Eight: 10.7%. |
| 62.5% | 0.6254 | Search reproduced exactly | Confirmed as a floor | A coordinate search with six restarts. The true worst case may be higher. Second world: 47.9%. |
| 24% | 0.2368 | Reproduced exactly | Confirmed | The worst of 2,400 simulated nodes at a fixed margin. At the same margin 558 of the 2,400 nodes (23%) exceeded 5%. Population means ran from 3.5% to 7.4%. |
| 4.4% | 0.0438 | Reproduced exactly | Confirmed | Self-set margin, estimate held under 4%, 20,000 decisions seen. No node over 5%. |
| 5.5% | 0.0548 | Reproduced exactly | Confirmed | As above with 2,000 decisions seen. Six of 2,400 nodes over 5%. With the estimate held under 5%: 190 nodes over, worst 6.6%. |
| 7.9% | 0.0786 | Reproduced exactly | Confirmed | Attacker supplies 10% to 20% of a node's evidence. Up to 13% of nodes over 5%. With 20,000 decisions seen: 10% of nodes over, worst 7.2%. |

No figure is wrong. Three are challenged on scope: 45% and 53% as end points, and 3.9% and 3.5% as properties of anything beyond a three-candidate world.

## 4. New experiments in this audit

Scripts: `03-scripts/sim_variants.py` (loads the original simulator unchanged and applies small named patches), `03-scripts/analyse_variants.py`, `03-scripts/analyse_stored.py`, `03-scripts/band_sensitivity.py`. Results: `03-variants-summary.csv`, `03-variants-curves.csv`, `03-variants-raw.csv`, `03-stored-figures-with-intervals.csv`, `03-band-sensitivity.csv`. The unpatched loader reproduces the stored curve exactly, which checks the harness.

### 4.1 Long horizon (E1)

2,000 rounds, 30% colluders, 5 seeds. Share of honest outgoing links held by colluders:

| Round | 40 | 100 | 200 | 300 | 500 | 1,000 | 1,500 | 2,000 |
|---|---|---|---|---|---|---|---|---|
| Recommended configuration | 0.374 | 0.405 | 0.430 | 0.448 | 0.468 | 0.466 | 0.469 | 0.475 |
| Kernel-chosen candidates alone | 0.428 | 0.476 | 0.514 | 0.530 | 0.543 | 0.549 | 0.544 | 0.549 |
| Random selection | 0.306 | 0.287 | 0.303 | 0.313 | 0.292 | 0.297 | 0.293 | 0.305 |

Both learned curves flatten after about 500 rounds.

### 4.2 An attacker whose peers always score best (E2, E3b)

The simulator was patched in one line so that colluder peers always look best to an honest node. This is the strongest attacker against any rule that keeps peers by score.

| Configuration | Colluder share | Measured plateau | Formula |
|---|---|---|---|
| Recommended (3 random slots) | 10% | 0.545 | 0.550 |
| Recommended (3 random slots) | 30% | 0.645 | 0.650 |
| Kernel-chosen candidates alone | 10% | 0.770 | 0.775 |
| Kernel-chosen candidates alone | 30% | 0.820 | 0.825 |
| 0 random slots, one learned slot replaced per round | 30% | 0.910 | 0.9125 |
| 5 random slots | 30% | 0.472 | 0.475 |

The plateau is reached within 20 to 100 rounds. With this attacker, **10% of identities hold 55% of honest outgoing links under the recommended configuration.**

### 4.3 Why: the capture bound

Each round, an honest node keeps L − e learned peers because they scored well, and fills the other slots from the sampler. An attacker cannot do better than hold every kept slot. Slots filled by the sampler are attacker-held with probability f. So the expected attacker share of slots is at most

  (R·f + (L − e) + e·f) / D.

The bound holds for every attacker strategy, because it concedes every kept slot. It is reached when attacker peers always score best. It assumes the sampler is uniform over identities and that random slots are never kept for their score.

Read another way: the excess over the attacker's identity share is (L − e)(1 − f) / D. **Every slot that is kept by score is a slot that can be captured outright.** The counting step is stated and accepted in Lean in `06-lean/Cortex/Capture.lean`. The expectation step is on paper only.

This is the natural first theory result for the bid. It is simple, and it may be known to protocol designers under another name (see Step 4). It needs checking by the formal-methods lead.

### 4.4 Slot split: capture against speed (E3)

Recommended policy with 0 to 6 random slots of 8, 300 rounds, 3 seeds. Speed is the 90th-percentile delivery time with no colluders (random selection: 213 ms).

| Random slots | Capture, default attacker, 30% | Worst case at 30% (formula) | Delivery time, no colluders | Gain over random |
|---|---|---|---|---|
| 0 | 0.515 | 0.9125 | 185.9 ms | 12.8% |
| 1 | 0.495 | 0.825 | 179.1 ms | 16.0% |
| 2 | 0.466 | 0.7375 | 174.6 ms | 18.1% |
| 3 (recommended today) | 0.444 | 0.650 | 175.3 ms | 17.7% |
| 4 | 0.419 | 0.5625 | 172.9 ms | 18.9% |
| 5 | 0.387 | 0.475 | 175.5 ms | 17.6% |
| 6 | 0.346 | 0.3875 | 185.3 ms | 13.0% |

Between 2 and 5 random slots the speed gain is flat within noise (standard deviations 0.5 to 2.5 ms over 3 seeds). The worst case falls by 8.75 points per added random slot. In this toy, 5 random slots dominate 3. This needs more seeds and a pre-registered rule before it becomes a design change.

### 4.5 Attacker speed (E4)

Capture after 300 rounds at a 30% share, as the attacker's speed advantage shrinks.

| Attacker | Kernel candidates alone | Recommended |
|---|---|---|
| 1 ms processing and a 5 ms private backbone (the stored attacker) | 0.525 | 0.444 |
| 10 ms processing, no backbone | 0.373 | 0.334 |
| Same speed distribution as honest nodes | 0.276 | 0.266 |
| 40 ms processing (slower than honest nodes) | 0.089 | 0.156 |

Capture above the identity share comes entirely from looking fast. A slow attacker is avoided, as the design intends. An attacker that looks fastest to everyone reaches the bound.

### 4.6 Other checks

- **Larger network (E5).** With 1,000 nodes the recommended configuration read 0.370 at round 40 and 0.430 at round 200. The 400-node values are 0.372 and 0.430. No size effect between 400 and 1,000.
- **Inbound cap on colluders (E6).** In the simulator, colluders accept unlimited inbound links. Applying the honest cap of 20 to them changed 88% to 86.7% and left the recommended configuration unchanged (0.443). The exemption is realistic and not material here.
- **Smaller colluder shares (E8).** Recommended configuration, default attacker, 600 rounds: a 5% share held 15.5% of links (still rising), a 10% share 23.0%, a 20% share 36.8%. Worst cases by the formula: 52.5%, 55%, 60%.
- **More seeds (E7).** Ten further seeds at 300 rounds gave 0.448 (standard deviation 0.012) and 0.531 (0.017). The stored five-seed means sit inside those ranges.

### 4.7 The band figure against candidate count and on single decisions

`band_sensitivity.py` re-implements the W8b computation with the number of candidates as a parameter. With three candidates and the stored seed it returns the stored figures exactly.

| Candidates per decision | Decisions where the band offers a choice | Worst possible policy, margin 3 (first world, second world) | At margin 6 |
|---|---|---|---|
| 2 | 10.8% | 2.1%, 1.7% | 5.0%, 4.0% |
| 3 (the stored setting) | 17.0% | 3.9%, 3.5% | 9.5%, 8.1% |
| 4 (the Rust prototype's setting) | 21.6% | 5.3%, 5.0% | 13.0%, 11.8% |
| 6 | 28.6% | 7.8%, 7.8% | 19.6%, 18.8% |
| 8 | 34.7% | 10.4%, 10.7% | 26.5%, 25.8% |

The more candidates a decision offers, the more often the band contains a poor one. A real node with eight slots and many candidates sits near the bottom of this table. The stored figure describes the second row.

On single decisions (three candidates, margin 3): in 10.8% of decisions in the first world and 10.4% in the second, the band lets a hostile policy pick something worse than the rule's own pick. In those, the cost is 1.29 times the rule's pick at the median, at least double in about one in ten, 3.4 and 2.9 times at the 99th percentile, and 6.2 and 4.1 times at worst. These match the third check's figures and were computed with a separate re-implementation.

Candidate mix (stored W6b data): at the same margin the figure is 3.8% and 3.4% for the stored mix, 13.2% and 12.8% when all candidates are fast, and 25.5% and 26.0% when all are fast and clean.

### 4.8 The Rust prototype's own band figure

The Rust demo (four candidates, its own fixed rule, default margin of 40 quanta, 20,000 decisions) reports a mean expected cost of 131.48 ms for the fixed rule, 154.07 ms for the worst policy inside the band (17.2% more), and 776.54 ms with no band. Its worst single decision inside the band cost 7.44 times the rule's pick. The band works as designed there. The 3.9% figure simply does not describe that crate.

## 5. Weak spots

| # | Weak spot | Severity | Fix |
|---|---|---|---|
| 1 | Capture figures describe one fixed, non-adaptive attacker. The worst case under the recommended split is 65% at a 30% share and 55% at a 10% share. | High | Quote the bound with every capture figure. Choose the slot split from the bound. Add adaptive attackers (section 6). |
| 2 | The attacker's identity share is an input. Identities are free in the simulator, and nothing limits a real attacker to 30%. | High | State it as an assumption. Study admission separately. Never write "Sybil resistance". |
| 3 | The sampler is assumed uniform over all nodes and impossible to bias. A real network needs a Byzantine-resilient sampler and has partial views. | High | Model a sampler with partial views. Measure its bias under attack. Name the sampler as a dependency in the bid. |
| 4 | The 3.9% and 3.5% figures hold for three candidates per decision. Four candidates give 5.3% and 5.0%. | High | State the candidate count. Make the margin, or the size of the band, depend on it. |
| 5 | The quoted figures come from a Python rule in points. The proof target is a Rust rule in quanta, with four candidates and a different default margin. | High | One rule and one unit. Regenerate every figure from the Rust crate. |
| 6 | 37%, 42% and 15% are read at round 40, while the curves are still moving. | Medium | Report plateaus with intervals. |
| 7 | A "round" has no physical duration. Two of eight peers are replaced every round. No node joins or leaves. | Medium | Map rounds to time. Add churn. Vary replacement rate. |
| 8 | The attack model is narrow: fast processing and a private backbone. An attacker could be fast only towards chosen victims, deliver early to game the score, or slow honest peers down. The stored "censor" attack already drops 2 messages in 30 without the score noticing. | Medium | The attacker suite in section 6. |
| 9 | Band worlds draw each candidate feature separately and evenly. Real candidates are correlated and skew fast, where the figure is 13% to 26%. | Medium | Use measured candidate sets from Experiment 16. |
| 10 | "True cost" comes from a formula that the fixed rule was designed around. On a real device the rule's fit is unknown. | Medium | Measure each node's calibration constant in Experiment 16 (section 7). |
| 11 | Only 5 seeds for the 300-round runs, and no intervals in the study. | Medium | Done here for the headline figures. Make intervals standard. |
| 12 | Trial and Watch use repeated looks, are calibrated on the same toy worlds, and can be gamed through copies (worst policy adopted in 56% and 75% of trials when copies were served 30% faster). Mild harm of +0.6% lasted 20,000 to 64,000 decisions. | Medium | Replace with always-valid sequential tests. Re-measure. |
| 13 | Capture is reported as a mean over nodes. The tail (how many honest nodes have most of their links captured) is not reported. | Medium | Report the distribution over nodes and the share of nodes above a threshold. |
| 14 | Experiment 16's pass rule (5 of 50 nodes) cannot tell a 5% share from a 20% share with confidence. | Medium | Section 7. |
| 15 | No human outside the team has re-derived any figure. The three earlier checks and this audit all used AI tooling. | Medium | A named person re-implements the simulator from its description (section 6, experiment 8). |
| 16 | Small provenance gaps: an older script version behind one result file, one wrong log reference, one result file missing from the pack. | Low | Fix the references. Tag the commit that produced each file. |

## 6. Proposed experiments, with thresholds

| # | Experiment | Design | Threshold |
|---|---|---|---|
| 1 | Plateau with intervals | 2,000 or more rounds, 10 seeds, shares of 5%, 10%, 20%, 30% | Report plateau and 95% interval. Must not exceed the bound. |
| 2 | Attacker suite | Always-best attacker; fast only towards victims; early delivery; sleeper that turns fast after T rounds; attacker that slows honest peers | In every case capture stays within 2 points of the bound. An excess means an assumption of the bound is false and must be found. |
| 3 | Slot split and replacement rate | R from 0 to 6, e of 1 or 2, D of 8, 12, 16, 10 seeds | Pre-registered choice rule: the split with the largest speed gain among those whose worst case at a 30% share is at most 50%. |
| 4 | Scale and churn | 1,000, 5,000 and 20,000 nodes; 1% to 5% of nodes replaced per round; sampler with partial views | Plateau within 3 points of the 400-node value. Sampler bias under 2 points. |
| 5 | Growing identity share | Attacker share rises from 10% to 50% over the run, with and without a join-rate limit | Capture tracks the bound at the current share. Report the share at which honest reach falls below 99%. |
| 6 | Band with realistic candidates | 2 to 16 candidates, correlated features, measured mixes; margin or band size set from the candidate count | Worst possible policy costs at most 5% on at least 95% of simulated nodes. Otherwise change the rule that sets the band. |
| 7 | One rule, one unit | Regenerate all band figures from the Rust crate. Run the same world in Python. | Python and Rust agree within 0.2 points. |
| 8 | Human replication | A person who has not seen the code re-implements the peer selection toy from the written description | 15%, 88% and both plateaus reproduced within 2 points. |
| 9 | Sequential tests | Always-valid tests in Trial and Watch, same worlds | False adoption of a policy with true harm of 1% or more in at most 1% of trials. A +0.6% harm removed within 10,000 decisions. |

## 7. Additions to Experiment 16, to fix before the schema freezes

These are proposed as written pre-commitments, recorded on the day the schema freezes (planned 7 to 11 December 2026).

1. **Fix the unit.** State whether margins are in points of the Python rule or quanta of the Rust rule, and which fixed rule the agent runs. Record it in the schema.
2. **Log the candidate count** of every decision, and the number of candidates inside the band at each margin tested.
3. **Estimate each node's calibration.** For each device, compute from its own logs the worst cost a policy could have incurred inside the band at each margin, by inverse-propensity weighting on the explored decisions. Report it per device with a bootstrap interval. Pre-commit the reading: the default margin is acceptable if at least 90% of devices have an upper interval bound under 5%.
4. **Log the candidate mix:** the share of decisions in which every candidate is at round-trip levels 0 to 3.
5. **Replace the bare count in the pass rule with an interval.** Keep "10% better on at least a tenth of nodes", and add: report the 90% interval for the share of nodes that gain. With 50 nodes, 5 gaining nodes give an interval of 4% to 20%. Pre-commit three outcomes: pass (lower bound of the interval at or above 5%, which needs 6 or more of 50), fail (upper bound under 10%, which means 1 or 0 of 50), and inconclusive in between, which triggers a longer or larger run and is reported as inconclusive.
6. **Say what the sample is.** 35 of 50 devices are cloud machines with public addresses. Report results separately for cloud machines, lab machines, single-board computers and phones.
7. **One gaming test at the Saorsa Labs Field Test Facility.** Configure one device to answer probes faster than it forwards traffic. Measure how far its score moves. This is the cheapest real-device check of weak spot 8.
8. **Freeze the analysis code.** Record the commit hash of the analysis crate with the thresholds. Report every device, including those that drop out.

## 8. Safe wording for each figure

Use these sentences, or shorter ones that keep every condition.

- **15%.** In a 400-node synthetic simulation with no hostile nodes, learned peer selection delivered about 15% faster than random selection after 40 rounds (15.3%, interval 14.6% to 16.1%). Nothing has been measured on a real network.
- **88%.** In the same toy simulation, when candidates were accepted from whoever dialled in, colluders holding 30% of identities held 88% of honest nodes' outgoing links after 40 rounds.
- **37% to 45%.** With kernel-chosen candidates and three random slots, the same colluders held about 37% after 40 rounds and 45% after 300 rounds. In a 2,000-round re-run the share levelled off near 48%. This is for one fixed attacker. For an attacker whose peers always score best, the share reaches 65%, which is the worst case for this slot split.
- **42% to 53%.** With kernel-chosen candidates alone: 42% after 40 rounds, 53% after 300, levelling off near 55%. Worst case 82.5%.
- **3.9% and 3.5%.** In two test worlds, on average, the worst possible policy inside the band cost 3.9% extra in one world and 3.5% in the other. Those worlds offer three candidates per decision, spread evenly over all round-trip levels. With four candidates the same margin gave 5.3% and 5.0%.
- **62.5%.** A floor. A search inside the earlier weight limits found a patch costing at least 62.5% extra.
- **24%.** At a fixed margin, the worst possible policy cost up to 24% extra on the worst-fitted of 2,400 simulated nodes, and more than 5% on 558 of them.
- **4.4% and 5.5%.** When each node set its own margin from its own evidence, with its estimate held under 4%, no node exceeded 5% after 20,000 observed decisions (worst 4.4%), and 6 of 2,400 did after 2,000 (worst 5.5%).
- **7.9%.** When an attacker supplied 10% to 20% of a node's evidence, up to 13% of nodes exceeded 5% and the worst reached 7.9%.
- **The capture bound.** For any attacker, with a uniform sampler, the expected share of an honest node's outgoing links held by the attacker is at most (R·f + (L − e) + e·f) / D. Counting step accepted in Lean. Expectation step on paper. Not yet reviewed by a human.

## 9. What this changes in the bid

1. The second go/no-go gate can now be written against the bound, with a number that is derived and falsifiable, in place of "at or below 45%".
2. The bid has a first theory result of its own, and a design consequence (more random slots) that the funded work can test.
3. The harm gate must be stated per node and per candidate count, or the band rule must change so that the candidate count stops mattering.
4. The unit and rule mismatch between the Python figures and the Rust crate has to be closed before any figure is attached to the crate.
5. Experiment 16 should be reported with intervals and an explicit inconclusive outcome.

## Step 3 done

- Produced: outputs/03-simulation-audit.md, outputs/03-scripts/ (four scripts and a README; the simulator itself is the pack's own file, passed by path), and five CSV result files.
- Could not confirm: anything about real devices. Whether the capture bound is already in the literature. The new experiments used 2 to 10 seeds and one toy model.
- To improve it: a human to re-derive the bound and repeat two of the new runs, David Irvine's answer on the rule and unit mismatch, and the first Experiment 16 pilot logs.
