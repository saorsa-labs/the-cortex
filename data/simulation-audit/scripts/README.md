# Scripts for the Step 3 simulation audit

These four scripts re-run and stress the peer selection simulator from the pack. The simulator itself is not copied here. Use the pack's own file:

    sources/04-simulation-results/peer_selection_sim.py

and pass its path with `--sim`.

| Script | What it does | What it needs |
|---|---|---|
| `sim_variants.py` | Loads the simulator unchanged, applies small named patches, and runs experiments E1 to E8. Usage: `python3 sim_variants.py --sim /path/to/peer_selection_sim.py --out results.csv [--only E1,E2] [--procs 1]` | The pack's simulator |
| `analyse_variants.py` | Summarises the output of `sim_variants.py`. Usage: `python3 analyse_variants.py 03-variants-raw.csv summary.csv curves.csv` | No file from the pack |
| `analyse_stored.py` | Recomputes the stored figures with confidence intervals. Usage: `python3 analyse_stored.py /path/to/sources/04-simulation-results out.csv` | The pack's three stored result files |
| `band_sensitivity.py` | Shows how the band figures move with the number of options per decision. Usage: `python3 band_sensitivity.py /path/to/written_weights out.csv` | The study's `written_weights` folder, and one file that the pack's copy of it lacks |

The one missing file. `band_sensitivity.py` imports the study's own modules from the `written_weights` folder. One of them, `safety_common.py`, imports `exp_refine_vs_train.py`. That file is in the same folder of the study's public repository, at commit 0b6dc5a, which is the commit the audit used. It is missing from the pack's copy of the folder. Put it beside the others, or point the script at the repository's folder.

The stored results are `03-variants-raw.csv`, `03-variants-summary.csv`, `03-variants-curves.csv`, `03-stored-figures-with-intervals.csv` and `03-band-sensitivity.csv`. On 23 November 2026 the three shorter scripts were run again and gave the stored files byte for byte. One experiment of `sim_variants.py`, E6, was run again and gave the stored rows exactly. The full set of experiments takes about 40 minutes on two cores. The scripts need Python 3 with numpy and scipy.

The isolation check added in Step 14 is `14-scripts/eclipse_check.py`. It takes this folder and the simulator's path as arguments. The check of the idealised model, `14-scripts/ideal_model_check.py`, needs nothing else. Both were run again on the same day and gave their stored files.

All results are simulation. None is a measurement on real devices.
