# The Cortex: bid notes (draft, 23 Nov 2026)

Web check done 23 Nov 2026. "Confirmed" means an official page or document says it. Nothing was submitted, registered or sent.

These are notes as of the date shown. Funder dates and call details can change: treat every deadline and fund choice here as unconfirmed until re-checked on the funder's own page.

## ARIA

Confirmed (official):
- Scaling Trust is an ARIA programme of £49.8m ("nearly £50m") in the Trust Everything, Everywhere opportunity space; Programme Director Alex Obadia. Tracks 2 (Tooling) and 3 (Fundamental Research) are open on a rolling basis, reviewed in quarterly batches. "Dates for the next cycle will be confirmed soon." Source: https://aria.org.uk/opportunity-spaces/trust-everything-everywhere/scaling-trust/funding and https://aria.org.uk/funding-opportunities (both checked 23 Nov 2026).
- Rolling call document, v2.0, 4 Sep 2026: first rolling cycle opened 4 Sep 2026, cut-off 31 Oct 2026, review 1 to 30 Nov, notification 30 Nov 2026; "the same pattern repeats every 3 months"; ARIA "may update cut-off dates, pause the call or close it early". Source: https://aria.org.uk/media/013loxe3/scaling-trust-solicitation_rolling-applications.pdf (checked 23 Nov 2026).
- Track 2, Tooling: "Open-source agents and reusable components that enable secure requirement capture, negotiation, protocol generation, and verification in multi-agent settings"; 4 to 6 teams; £200k to £2m each (funding-opportunities page; call document).
- Track 3, Fundamental Research: "Foundational work that turns empirical security into provable guarantees"; sub-tracks 3.1 Formal AI Security, 3.2 Cyber-Physical Primitives, 3.3 Foundations of Generative Security (automated protocol generation and verification), 3.4 Bluesky; £100k to £3m per project; 3 Research Centres (about £2m to £3m) plus 4 to 12 smaller teams; exploratory projects about £100k to £300k (call document, Track 3 table).
- Eligibility: applications welcome from individuals, universities, research institutions, companies of all sizes, charities and public sector bodies. Benefit to the UK is assessed; a strong case is a UK lead spending more than 50% of project costs in the UK (call document, Section 5 and assessment criteria).
- Licence: all Track 2 and Track 3 software must be released under MIT and Apache 2.0 (call document, "IP Approach"). This matches the design-study repo's licence (MIT OR Apache-2.0).
- Separate ARIA call: Safeguarded AI: Cybersecurity, rolling, £20m, Blue Teams (3 to 6, about £2.5m to £3.5m each) building production-grade security-critical software with machine-checked proofs; Programme Director Nora Ammann; deadline "Rolling" (https://aria.org.uk/funding-opportunities, checked 23 Nov 2026).

Not confirmed:
- The next Scaling Trust cut-off. If ARIA keeps the stated three-month pattern from 31 Oct 2026, the next one would fall at the end of January 2027. That is my inference, not an ARIA statement. ARIA says the dates "will be confirmed soon".
- Project length for Track 3: the call document says "3 months - 18 months" in its summary table and "6 months – 18 months" in the Track 3 table. Unresolved.
- Naming: our brief calls it "Safeguarded AI, probably Scaling Trust / Track 3". On ARIA's pages these are two separate calls: Scaling Trust (Tracks 2 and 3) and Safeguarded AI: Cybersecurity. Which one, or both, is for David to decide.

## UK sovereign fund

Confirmed (official):
- Sovereign AI (the Sovereign AI Unit / Sovereign AI Fund) runs a Sovereign AI R&D Procurement Scheme. GOV.UK announced it on 31 Aug 2026 as a £100 million scheme with four first challenges, one being "Agent security and resilience testing" with the NCSC (https://www.gov.uk/government/news/100-million-competition-to-back-british-ai-companies-to-fix-public-services, checked 23 Nov 2026).
- Competition guidance (official PDF linked from https://www.sovereignai.gov.uk/offer-beyond-investment, checked 23 Nov 2026): contracts £250,000 to £10m, most about £1m to £3m; for UK-registered startups and SMEs; the lead must do at least 50% of the work; work must be R&D under the Procurement Act 2023, "particularly Technology Readiness Levels 4-8"; finish by 31 Mar 2030. Batch 1 closed. Batch 2 opens 7 Dec 2026; proposals by 22 Jan 2027, 17:00 GMT. First you join the Approved Supplier List by expression of interest, "at least two weeks before" the deadline. Challenge 4, "Enabling safe AI agent adoption" (NCSC): risk management for specific agents, or "reducing operational risk of specific agents through architecture, monitoring, and controls"; open-source-based solutions "will be preferred".
- The same site also offers equity (£1m to £10m cheques), compute (up to 1 million GPU hours) and a Strategic Assets programme (initial round closed) (https://www.sovereignai.gov.uk/, /offer-beyond-investment).
- National Wealth Fund: AI is one of its sectors, but its stated approach is "debt, guarantees and – as capacity allows – equity" for "enabling compute infrastructure and data centres" (https://www.nationalwealthfund.org.uk/media/ca1pvtjp/national-wealth-fund-five-year-strategic-plan.pdf, checked 23 Nov 2026). It does not look like a fit for a research programme.

Not confirmed or conflicting:
- Scheme size: the guidance PDF and GOV.UK say £100 million; the website's procurement section says "Up to £180 million available". Unresolved.
- Batch dates: some third-party listings give an earlier timetable (for example a 31 Dec 2026 deadline). The official guidance PDF, which counts, says 22 Jan 2027.
- Which body David means by "UK sovereign fund" is unconfirmed. On this check, Challenge 4 of the Sovereign AI R&D Procurement Scheme is the closest open fit. Note that TRL 4 to 8 suits a demonstrator more than research.

## Five points mapped to bid sections

| Point | Bid section |
|---|---|
| 1. Reusable open Rust/Verus/Lean building blocks, not a rebuild | Summary; Scope; Deliverables (Scaling Trust Track 2 fit); Adoption plan |
| 2. Four Laws as formal rules on authority, limits and reversible penalties | Technical approach: "Governance rules as formal properties" ([programme.md](../research/programme.md)); Track 3.1 and 3.3 framing |
| 3. Hive mind, shared brain and token/ANT market left out | Out of scope; Risks (no dependency on them) |
| 4. Lead with the design-study numbers | Opening of Summary and Preliminary results, worded exactly as in [sources.md](../research/sources.md), conditions included |
| 5. One real proof done and a formal-methods lead named first | Preliminary results (V1 in CI); Team. Gate: do not submit before both. |

## Team risk

- Funders score the team. Neon (an AI model) is the formal-methods lead by David's choice of 23 Nov 2026, but an application will probably still need a named person who is accountable for the formal-methods work alongside Neon. Check each call's team and eligibility rules before submitting.

## Agreed wording of the figures

David approved on 23 Nov 2026 that bids use the corrected wording, with conditions, everywhere: "in two test worlds, on average". The exact wording is in [sources.md](../research/sources.md), "Agreed bid wording". Never write "worst case" for the 3.9%.

## Motivation citation
- Fan et al., "Language Models Can Rewrite Their Own Weights", arXiv 2611.21885 v2, 18 Nov 2026 (UIUC, CMU, Rutgers, Princeton, Stanford, Yale), https://arxiv.org/abs/2611.21885.
- Fit: Sovereign AI Challenge 4 (safe AI agent adoption) and ARIA Safeguarded AI / Scaling Trust. Use it in the problem statement: models that rewrite their own weights now exist, and the authors themselves ask for cheap checks, rollback and a person confirming each new model. The Cortex supplies that as reusable parts: the Band bound holds for any policy (proved about the Lean model in CI), and Trial and Watch give the check and rollback.
- Keep the caveat in the bid text: our policy plane is weight tables and small nets, not large language models, and the paper's figures are about its 27B model, not about us.
- Keep framing per point 2: formal rules on authority, limits and reversible penalties, not "AI safety".

## Open questions

1. Which ARIA call: Scaling Trust Track 2, Track 3 (which sub-track), Safeguarded AI: Cybersecurity, or more than one? Undecided (23 Nov 2026).
2. Which sovereign body and scheme, and does a TRL 4 to 8 procurement fit a research programme? Under investigation: whether Sovereign AI R&D Procurement batch 2, Challenge 4 is the one (unconfirmed).
3. Formal-methods lead: David (23 Nov) chose Neon, the Gemini app's model.
4. Target cut-off: wait for ARIA's next date, and is V1 in CI realistic before then?
5. Bid size and duration: ARIA Track 3 bands are £100k to £3m; the sovereign scheme is £250k to £10m. Bid size is not set in these notes.
6. Can the testbed be described only as "a live peer-to-peer testbed" and still meet each funder's evidence needs?

- 25 Nov 2026: no official ARIA call or cut-off dates had been published since 23 Nov. The official dates above stand. The next cut-off is still unconfirmed.
