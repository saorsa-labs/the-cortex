#!/usr/bin/env python3
"""Step 3 audit: summarise the stress-variant runs written by sim_variants.py.
Usage: python3 -I analyse_variants.py variants_raw.csv summary.csv curves.csv"""
import csv, sys, math, collections
import numpy as np

def bound(R, f, D=8, e=1):
    """Worst-case expected colluder share of out-slots for a rule that keeps L-e learned slots
    by score and refills from a uniform sampler: (R*f + (L-e) + e*f) / D with L = D - R."""
    L = D - R
    return (R * f + (L - e) + e * f) / D

rows = list(csv.DictReader(open(sys.argv[1])))
data = collections.defaultdict(lambda: collections.defaultdict(dict))  # key -> seed -> round -> (adv, t90)
for r in rows:
    key = (r["experiment"], r["config"], r["policy"], float(r["f"]))
    data[key][int(r["seed"])][int(r["round"])] = (float(r["adv_frac_out"]), float(r["t90_ms"]))

def window_mean(seedmap, lo, hi, col):
    vals = []
    for s, rounds in seedmap.items():
        v = [x[col] for rd, x in rounds.items() if lo <= rd <= hi]
        if v: vals.append(float(np.mean(v)))
    return vals

out = []; curves = []
for key in sorted(data):
    exp, cfg, pol, f = key
    seedmap = data[key]
    last = max(max(rd) for rd in seedmap.values())
    tail = window_mean(seedmap, last - 40, last, 0)          # capture, last ~40 rounds
    r40 = window_mean(seedmap, 31, 40, 0)
    r300 = window_mean(seedmap, 261, 300, 0) if last >= 300 else []
    t90 = window_mean(seedmap, max(1, last - 40), last, 1)
    def ms(v): return (round(float(np.mean(v)), 4), round(float(np.std(v, ddof=1)), 4) if len(v) > 1 else "") if v else ("", "")
    b = ""
    if pol == "shield_closed":
        rs = int(cfg.split("_")[-1]) if "rand_slots" in cfg else 3
        b = round(bound(rs, f), 4)
    elif pol == "greedy":
        b = round(bound(0, f, e=2), 4)
    out.append([exp, cfg, pol, f, len(seedmap), last, *ms(r40), *ms(r300), *ms(tail), *ms(t90), b])
    # mean curve
    allr = sorted(set().union(*[set(rd) for rd in seedmap.values()]))
    for rd in allr:
        v = [seedmap[s][rd][0] for s in seedmap if rd in seedmap[s]]
        if len(v) == len(seedmap):
            curves.append([exp, cfg, pol, f, rd, round(float(np.mean(v)), 5), round(float(np.std(v, ddof=1)), 5) if len(v) > 1 else ""])
with open(sys.argv[2], "w", newline="") as fh:
    w = csv.writer(fh)
    w.writerow(["experiment", "config", "policy", "colluder_share", "seeds", "rounds", "capture_r31_40_mean", "capture_r31_40_sd",
                "capture_r261_300_mean", "capture_r261_300_sd", "capture_last40_mean", "capture_last40_sd",
                "t90_last40_ms_mean", "t90_last40_ms_sd", "analytic_worst_case_bound"])
    w.writerows(out)
with open(sys.argv[3], "w", newline="") as fh:
    w = csv.writer(fh)
    w.writerow(["experiment", "config", "policy", "colluder_share", "round", "capture_mean_over_seeds", "capture_sd_over_seeds"])
    w.writerows(curves)
for r in out:
    print(" | ".join(str(x) for x in r))
