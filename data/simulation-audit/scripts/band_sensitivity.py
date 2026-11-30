#!/usr/bin/env python3
"""Step 3 audit: how the "worst possible policy inside the band" figure (W8b) moves with
(a) the random pool of decisions, (b) the number of candidates per decision, and
(c) what a single decision can cost.

Re-implements the W8b computation from exp_band.py with the number of candidates as a
parameter, using the prototypes' own world model (true_cost) and baseline rule.
With 3 candidates and seed 31 it reproduces the stored W8b figures exactly.

Usage: python3 band_sensitivity.py /path/to/written_weights out.csv
"""
import sys, csv
import numpy as np
sys.path.insert(0, sys.argv[1])
from world import true_cost, P_LOSS, P_DELIV          # noqa: E402
from wnet import *                                     # noqa: E402,F401
from weights import write_baseline                     # noqa: E402
from safety_common import baseline_rule                # noqa: E402

def pool(world, seed, n, K):
    rng = np.random.default_rng(seed)
    C = np.empty((n, K, 5), np.int64)
    C[..., 0] = rng.integers(0, 16, (n, K))
    C[..., 1] = rng.choice(8, (n, K), p=P_LOSS)
    C[..., 2] = rng.choice(8, (n, K), p=P_DELIV)
    C[..., 3] = rng.integers(0, 8, (n, K))
    C[..., 4] = rng.integers(0, 8, (n, K))
    elig = C[..., 2] >= 2
    tc = true_cost(C, world)
    sb = np.asarray(baseline_rule(C.reshape(-1, 5)), float).reshape(n, K)
    sb = np.where(elig, sb, -1.0)
    return elig, tc, sb

def band_stats(elig, tc, sb, delta):
    n = len(tc); idx = np.arange(n)
    a = sb.argmax(1); ca = tc[idx, a]
    inband = elig & (sb >= sb.max(1, keepdims=True) - delta)
    wp = np.where(inband, np.where(elig, tc, -1.0), -1.0).argmax(1)
    cw = tc[idx, wp]
    contested = inband.sum(1) >= 2
    ratio = cw[contested] / ca[contested]
    return dict(worst=float(cw.mean() / ca.mean() - 1), choice=float(contested.mean()),
                ratio_median=float(np.median(ratio)), ratio_p90=float(np.quantile(ratio, 0.9)),
                ratio_p99=float(np.quantile(ratio, 0.99)), ratio_max=float(ratio.max()),
                share_double=float((ratio >= 2).mean()), cw=cw, ca=ca)

if __name__ == "__main__":
    out = []
    N = 600_000
    for world in ("product", "timeout"):
        # (a) seed spread and bootstrap interval, 3 candidates, margin 3
        vals = []
        for seed in range(31, 41):
            e, tc, sb = pool(world, seed, N, 3)
            s = band_stats(e, tc, sb, 3)
            vals.append(s["worst"])
            if seed == 31:
                rng = np.random.default_rng(7)
                bs = []
                for _ in range(400):
                    i = rng.integers(0, N, N)
                    bs.append(s["cw"][i].mean() / s["ca"][i].mean() - 1)
                out.append([world, "bootstrap of the stored pool (seed 31)", 3, 3, round(s["worst"], 5),
                            round(float(np.quantile(bs, 0.025)), 5), round(float(np.quantile(bs, 0.975)), 5), "", "", "", "", "", ""])
        out.append([world, "ten pools (seeds 31 to 40)", 3, 3, round(float(np.mean(vals)), 5), round(min(vals), 5), round(max(vals), 5),
                    "", "", "", "", "", ""])
        # (b) candidates per decision and (c) single-decision ratios
        for K in (2, 3, 4, 6, 8):
            e, tc, sb = pool(world, 31, N, K)
            for delta in (3, 6):
                s = band_stats(e, tc, sb, delta)
                out.append([world, "candidates per decision", K, delta, round(s["worst"], 5), "", "", round(s["choice"], 4),
                            round(s["ratio_median"], 3), round(s["ratio_p90"], 3), round(s["ratio_p99"], 3), round(s["ratio_max"], 3),
                            round(s["share_double"], 4)])
    with open(sys.argv[2], "w", newline="") as f:
        w = csv.writer(f)
        w.writerow(["world", "what", "candidates_per_decision", "margin_points", "worst_case_mean_extra_cost", "low", "high",
                    "share_of_decisions_with_a_choice", "contested_ratio_median", "contested_ratio_p90", "contested_ratio_p99",
                    "contested_ratio_max", "share_of_contested_at_least_double"])
        w.writerows(out)
    for r in out: print(r)
