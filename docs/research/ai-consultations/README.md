# AI consultations

Outputs from AI models consulted for the research landscape and the policy-update design. They are kept as the models wrote them, apart from the header added to each file. They are advice, not evidence. Every citation they gave was looked up before it went into [../research-landscape.md](../research-landscape.md), and the results are below.

| Date | Model (exact id) | How it was run | File |
|---|---|---|---|
| 1 Dec 2026 | Claude Fable, `claude-fable-5-2` | Claude Code CLI in print mode (`claude -p --model claude-fable-5-2`), over ACP on David's Mac. No tools used. Fable says it ran no web searches. | [2026-12-01-fable.md](2026-12-01-fable.md) |
| 1 Dec 2026 | Gemini Carbon, `gemini-4-carbon-high` | Gemini app CLI (`agy --print --model gemini-4-carbon-high --mode plan --sandbox`), over ACP on David's Mac | [2026-12-01-gemini-carbon.md](2026-12-01-gemini-carbon.md) |

Both got the same prompt, [2026-12-01-brief.md](2026-12-01-brief.md). It tells them to run no commands, builds or installs.

On the model choice: David asked for "Gemini Carbon". `agy models` on 1 Dec 2026 listed `gemini-4-carbon-low`, `-medium` and `-high`, and an "Orchestrator (Carbon)" (`gemini-pro-orchestrator`). The strongest Carbon variant, `gemini-4-carbon-high`, was used. The Antigravity IDE's command line (`antigravity-ide`) only opens an editor and has no research mode, so the Gemini app CLI was the ACP route.

## Citation check (1 Dec 2026)

- **Fable:** 56 distinct arXiv ids, all of which exist with matching titles (arXiv API). Items it marked UNSURE that we couldn't confirm were left out of the landscape doc ("FedES"; "Huxley-Gödel Machine"; details of "Glia"). OpenEvolve is listed as unchecked.
- **Gemini Carbon:** 17 new arXiv ids, all of which exist with matching titles. One title was slightly wrong: 2511.05104 is "Zeroth-order Algorithms for Distributed Online Optimization against Byzantine Edge Attacks". One industry URL it gave returned HTTP 404 and is left out.
- Both outputs contain numerical estimates (false-adoption rates, check times in microseconds, constants). These are the models' estimates, not results. Where the design uses them, it says so.
