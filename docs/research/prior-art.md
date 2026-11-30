# Step 4. Prior art and competitive landscape

Prepared 23 November 2026. Internal working file. It informs Section 1 ("Differentiated") of the ARIA proposal.

Every work cited here was checked on 23 November 2026. DOIs and arXiv identifiers were looked up in Crossref and DataCite and the returned title and authors were compared with the citation. Other URLs were fetched and returned a page with the expected title. Full records are in `04-references.bib` (63 entries). Keys in square brackets refer to that file.

## 1. The five properties that define The Cortex

The Cortex makes five things true at once. The matrix below asks, for each body of prior work, which of the five it has.

- **A. Bounds an untrusted policy.** A policy that is learned, or written by an agent, can only choose inside limits that a small fixed mechanism enforces whatever the policy does.
- **B. Local re-check in bounded time.** Each node can check the limit itself, on its own hardware, with a known cost.
- **C. Machine-checked proofs.** The limit is a theorem accepted by a proof checker, covering the code that runs.
- **D. Open, reusable components.** The pieces are released under open licences and are usable outside the original system.
- **E. Adversarial multi-party setting.** The threat model includes hostile participants, collusion and fake identities in an open network.

## 2. Positioning matrix

"Yes" means the work clearly has the property. "Partly" means it has it in a narrower sense, explained in the note. "No" means it does not aim at it.

| Prior work | A. Bounds an untrusted policy | B. Local re-check | C. Machine-checked | D. Open components | E. Adversarial multi-party | Note |
|---|---|---|---|---|---|---|
| Shielding for reinforcement learning [alshiekh2018], [bloem2015], [jansen2018] | Yes | Partly | Partly | Partly | No | A shield built from a temporal-logic specification and a model of the environment overrides unsafe actions. One agent, one specification, and a model of the world is needed. |
| Simplex architecture [sha2001] and ModelPlex [mitsch2016] | Yes | Yes | Partly | Partly | No | A simple trusted controller takes over from a complex one. ModelPlex derives runtime monitors from machine-checked hybrid-system models. Control systems, single owner. |
| Safe policy improvement and conservative bandits [laroche2019], [thomas2015], [wu2016], [kazerouni2016] | Yes | No | No | Partly | No | A learner stays close to a baseline and is shown, with high probability, to do at least as well. The assurance lives in the training procedure. A third party cannot check it at decision time, and the learner is assumed honest. |
| Algorithms with predictions [lykouris2021], [mitzenmacher2020] | Yes | Yes | No | No | Partly | An algorithm uses a learned prediction but keeps a worst-case bound even if the prediction is adversarial. The closest idea in spirit to the band. Paper proofs, single decision maker. |
| Reference monitors and enforceable policies [anderson1972], [schneider2000] | Yes | Yes | No | No | Partly | The founding idea: a small mechanism mediates every action of untrusted code. No learned policies, no network of peers. |
| Proof-carrying code [necula1997] | Yes | Yes | Yes | Partly | Partly | Untrusted code ships with a proof that the host checks quickly. The code producer must construct the proof. The Cortex asks nothing of the policy author. |
| eBPF verifier [ebpfverifier], [vishwanathan2023] | Yes | Yes | Partly | Yes | Partly | An in-kernel checker accepts or rejects untrusted programs before they run. Parts of the checker have been machine-checked after bugs were found in it. A direct precedent for "check the checker" (our V2). |
| seL4 [klein2009] and CHERI [watson2015] | No | Yes | Yes | Yes | No | The reference points for machine-checked kernels and capability hardware. One machine. No learned policy and no open network of peers. |
| Cedar authorisation language [cutler2024], [disselkoen2024] | No | Yes | Yes | Yes | Partly | Lean models with machine-checked properties, and differential random testing of the Rust code against the models. This is the engineering method we adopt for WP1 and WP3. |
| Capability tokens: macaroons, UCAN, Biscuit, object capabilities [birgisson2014], [ucan], [biscuit], [miller2006] | No | Yes | No | Yes | Yes | Attenuable, expiring delegation that any holder can check offline. We found no machine-checked account of attenuation and revocation for these formats (UNCONFIRMED: absence is hard to show). |
| Machine-checked distributed systems: IronFleet, Verdi [hawblitzel2015], [wilcox2015]; industrial model checking [newcombe2015] | No | No | Yes | Partly | No | Full proofs of replicated systems under crash and network faults. Hostile participants and fake identities are outside their models. |
| Learned peer selection: Perigee [mao2020] | Partly | Yes | No | Partly | Partly | Nodes keep the neighbours that deliver fastest and explore a few new ones. Reports a 33% cut in broadcast latency. No bound on what a hostile fast peer group can capture. |
| Peer scoring: GossipSub v1.1 [vyzovitis2020], [gossipsubspec] and its formal analysis [kumar2022] | Partly | Yes | Partly | Yes | Yes | Hand-set score weights and thresholds, tested on more than 5,000 nodes. A later formal model found deployed score settings that break the protocol's own stated properties. The closest prior art to our checker. |
| Byzantine-resilient sampling: Brahms [bortnikov2008], [bortnikov2009] | No | Yes | No | Partly | Yes | Uniform peer sampling that tolerates a linear share of hostile nodes, with paper proofs. This is the component our "kernel-chosen candidates" assumes. |
| Eclipse and routing attacks [heilman2015], [marcus2018], [singh2006], [castro2002], [bauer2007] | No | n/a | No | n/a | Yes | Attacks on neighbour selection and the counter-measures now deployed (random eviction, feeler and anchor connections, degree bounds). Performance-weighted selection is shown to be exploitable. |
| Sybil attack and defences [douceur2002], [yu2006], [kamvar2003] | No | n/a | No | n/a | Yes | Without a trusted authority or a scarce resource, one party can present many identities. Reputation that is shared between peers can be captured by colluders. |
| Guaranteed Safe AI framework [dalrymple2024] | Yes | Partly | Partly | n/a | No | A world model, a safety specification and a verifier that outputs a checkable certificate. A framework, with no specific system. The Cortex is a small concrete instance with no world model, which is why its cost statements are conditional. |
| Agent infrastructure and capability control for LLM agents [chan2025], [south2025], [debenedetti2025] | Partly | Partly | No | Partly | Partly | Identity, delegation and capability-style isolation for agents. Design proposals and prototypes. No machine-checked core that we could find (UNCONFIRMED). |
| ARIA Scaling Trust, funded Track 3: AI-Native Proof Systems (EPFL), Advanced Cryptography for AI (Cambridge) [ariaportfolio2026] | No | Partly | Partly | Yes | Partly | Models that emit checkable proofs with their answers, and confidentiality built into AI. Both are about what a model computes. Neither is about the substrate on which agents select peers and delegate authority. Public detail is thin, so this row is an informed reading. |
| **The Cortex (target at project end)** | Yes | Yes | Yes | Yes | Yes | Today: A and B exist in a prototype, C has a first accepted proof on a model, D is planned, E is simulated only. |

## 3. What each cluster means for us

### 3.1 Runtime assurance for learned controllers

Shielding and Simplex established that a small trusted mechanism can bound a learned component. They need a model of the environment and a single owner who writes the specification. The band needs neither. It bounds the policy relative to a fixed public rule and says nothing about the world. That makes its claim weaker and its assumptions far lighter. The honest way to say this in the bid: the band is a shield whose specification is "stay within a margin of a fixed rule", chosen because every node can check it with no world model.

Safe policy improvement and conservative bandits give a statistical promise that a new policy is no worse than a baseline. That is what our Trial and Watch try to do. This literature is ahead of us in rigour. Our Trial uses repeated tests at fixed looks. Always-valid sequential methods exist for this exact problem [wald1945], [howard2021], [johari2022], and off-policy estimation has standard tools [dudik2011]. WP4 should adopt them. We should present the Trial and Watch as applications of known statistics, and never as new statistics.

Algorithms with predictions are the closest theoretical relative. Their "robustness" is our band and their "consistency" is our measured gain. The difference is the setting: many mutually distrusting nodes, a policy that may be written by an adversary, and a machine-checked statement.

### 3.2 Checking untrusted code

Proof-carrying code and the eBPF verifier show the pattern of a fast local check on untrusted input. Two lessons transfer. First, the checker becomes the thing attackers study, so it needs its own proof (our V2). The eBPF range analysis was machine-checked only after bugs were found. Second, a check that needs no cooperation from the author scales better than one that needs a proof from the author. The band is of the second kind.

### 3.3 Machine-checked kernels and the Cedar method

seL4 is the standard for what "machine-checked kernel" means and for what it costs. The Safeguarded AI call quotes about 27 person-years for 9,300 lines. We must never invite that comparison by calling The Cortex a verified kernel. Our proof targets are far smaller (one selection function, one checker, one decision function).

Cedar is the method to copy. Its authors write an executable model in Lean, prove properties of the model, and use differential random testing to tie the Rust code to the model. They report that proofs found 4 bugs and that differential and property testing found 21 more [disselkoen2024]. This is direct evidence that the approach in WP1 and WP3 works at production scale, and it supports the choice of Lean for models with Verus for the Rust that suits it [lattuada2023], [moura2021], [ho2022], [kani].

The limits of AI assistance are also documented. A recent benchmark reports that AI tools completed 82% of Dafny tasks, 44% of Verus tasks and 27% of Lean tasks [bursuc2025]. That is the evidence behind our rule that a human formal-methods lead owns every proof.

### 3.4 Capabilities

Macaroons, UCAN and Biscuit give attenuable, expiring, offline-checkable delegation. The Cortex kernel uses the same idea. We do not claim a new capability model. The gap we can fill is a machine-checked statement of attenuation, expiry and revocation for a decision function that agents and nodes share, with the proof artefacts open for others to reuse.

### 3.5 Peer selection, eclipse and Sybil attacks

This is where prior art constrains our claims most.

- Learned peer selection is known (Perigee). So is score-based defence (GossipSub). So are the attacks: a group that looks fast or reliable attracts connections [bauer2007], and neighbour tables can be monopolised [heilman2015], [marcus2018], [singh2006].
- Douceur's result stands. In an open network with no trusted authority and no scarce resource, identities are free. Any statement about colluders at "30% of nodes" assumes something else holds the identity share to 30%.
- A uniform sampler that hostile nodes cannot bias is itself a research result (Brahms). Our simulation assumes one. The bid must list it as an assumption and as a dependency.
- Formal analysis of GossipSub found that real deployments set score weights that break the designers' own properties [kumar2022]. This is the strongest outside evidence for our position that score rules need a checker with a proof.

What we add here is modest and specific: a bound on capture that holds for every adversary strategy, as a function of the slot split, with a matching attack (see the Step 3 audit). It is simple, and parts of it may be folklore among protocol designers. We found no statement of it for learned retention with uniform refill. The formal-methods lead should search further before the bid calls it new.

### 3.6 The ARIA programme itself

The programme thesis asks for a move "from empirical to theory-driven guarantees" [ariathesis2026]. The portfolio map shows an open Track 3 slot named "Secure agent interaction" [ariaportfolio2026]. The two funded Track 3 projects concern what a model computes. Funded Track 2 projects build protocol tools. None of the public descriptions covers the layer underneath: how agents choose whom to talk to, and what an agent-written policy is allowed to decide there. That is the gap The Cortex claims.

The related joint call with Google DeepMind, the Cooperative AI Foundation and Schmidt Sciences names "agent infrastructure" and "oversight and control" as topics. Its awards are not public yet. Some may be close to this gap. Re-check before submission.

## 4. Novelty claims we can defend

Each claim is worded so that a specialist reviewer can check it against the matrix.

1. **A policy-blind band with a machine-checkable statement.** A fixed mechanism limits what any learned or agent-written policy can choose, relative to a public rule, and each node can re-check the limit locally. To our knowledge no open peer-to-peer system offers this with a machine-checked proof of the limit.
2. **A clear line between what is stated as a theorem and what is measured.** The theorem is in the rule's own score (V1). The cost statement is a theorem with an explicit calibration assumption (V1b). Prior work on learned peer selection reports measured gains with no such separation.
3. **A capture bound that holds for every adversary strategy,** with a matching attack, for score-based retention with uniform refill. This is a candidate result from the Step 3 audit. It needs checking by the lead.
4. **The Cedar method applied to a new domain.** Lean model, Verus-checked Rust, and differential testing, for the decision kernel of an agent coordination substrate, with all proof artefacts under open licences.
5. **Negative results reported in full.** The design study withdrew one of its own claims after re-checks, found a 62.5% floor on harm under its earlier limits, and recorded a capture curve that kept rising. ARIA asks applicants to share negative results. Few proposals in this area can show them.

## 5. Claims we must not make

1. That The Cortex is a "verified kernel", or comparable to seL4. It is not, and the comparison would sink the bid.
2. That anything is proved today in the project's CI. A first proof is accepted locally on a model (Step 6). The CI count is still zero.
3. That the band bounds cost or harm. It bounds the rule's score. Cost follows only under a stated assumption, and the measured figures move with the node, the candidate mix and the number of candidates.
4. That the design resists Sybil attacks. It assumes an identity share. Douceur's result applies.
5. That capture is held to 45%, or to any figure from a 300-round simulation. The worst case under the recommended slot split is 65% at a 30% identity share.
6. That learned peer selection, peer scoring, capabilities or shielding are new.
7. That a uniform sampler exists in our system. It is assumed in simulation and is a named dependency.
8. That AI tools can be trusted to write the proofs. The published success rates say otherwise.
9. That our work is better than any ARIA-funded project. We are complementary and should say which funded outputs we expect to use.

## 6. Consequences for the proposal

- Lead the "Differentiated" paragraph with the matrix in one sentence: every one of the five properties has prior art, and no prior system has all five.
- Name Cedar as the method, seL4 as the standard we do not claim to meet, GossipSub's formal analysis as the evidence that score rules need a checker with a machine-checked proof, and Douceur and Brahms as the limits we respect.
- Offer one theory deliverable beyond proofs about our own code: the capture bound and its trade-off against learning gain, stated for a class of selection rules.
- Budget time in WP4 to replace the Trial and Watch statistics with always-valid methods.

## Step 4 done

- Produced: outputs/04-prior-art.md and outputs/04-references.bib (63 entries, each checked against Crossref, DataCite or its own page on 23 November 2026).
- Could not confirm: the detailed content of the two funded Track 3 projects and of CCTI (public pages give titles and leads only), whether any capability token format has a machine-checked account of attenuation, and whether the capture bound appears in earlier literature under another name.
- To improve it: two days of literature search by the formal-methods lead on the capture bound and on machine-checked capability models, and the award list of the joint multi-agent call when it is published.
