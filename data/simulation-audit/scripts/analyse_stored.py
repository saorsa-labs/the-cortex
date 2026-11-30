#!/usr/bin/env python3
"""Step 3 audit: statistics on the stored peer selection results.

Reads results.json, results_closed.json and results_longbait.json (or re-run copies) and prints,
for the headline figures: per-seed values, mean, standard deviation, a 95% t-interval and a
95% bootstrap interval over seeds, and the slope of the capture curve over the last 100 rounds.
Usage: python3 -I analyse_stored.py DIR_WITH_JSON out.csv
"""
import json, sys, csv, math
import numpy as np
from scipy import stats

def load(d, name):
    with open(d + "/" + name) as f:
        return json.load(f)

def curves(res, policy, f, attacks=("blackhole", "censor", "none")):
    out = {}
    for k, v in res["curves"].items():
        p, ff, atk, seed = k.split("|")
        if p == policy and abs(float(ff) - f) < 1e-9 and atk in attacks:
            out[(atk, int(seed))] = np.array([[np.nan if x is None else x for x in row] for row in v], float)
    return out

def tail_mean(c, bait, col):
    return float(np.mean(c[bait - 10:bait, col]))

def ci(vals, rng):
    v = np.asarray(vals, float); n = len(v); m = v.mean(); sd = v.std(ddof=1) if n > 1 else float("nan")
    t = stats.t.ppf(0.975, n - 1) * sd / math.sqrt(n) if n > 1 else float("nan")
    bs = np.array([rng.choice(v, n).mean() for _ in range(20000)])
    return m, sd, m - t, m + t, float(np.quantile(bs, 0.025)), float(np.quantile(bs, 0.975)), n

if __name__ == "__main__":
    d, outp = sys.argv[1], sys.argv[2]
    rng = np.random.default_rng(12345)
    main = load(d, "results.json"); closed = load(d, "results_closed.json"); longb = load(d, "results_longbait.json")
    rows = []
    def add(label, res, policy, f, bait, col, scale=1.0, unit=""):
        cs = curves(res, policy, f)
        # one value per run (attack type and seed); bait-phase values are the same process for both attacks
        per_run = {k: tail_mean(c, bait, col) * scale for k, c in cs.items()}
        per_seed = {}
        for (atk, s), v in per_run.items():
            per_seed.setdefault(s, []).append(v)
        seedvals = [float(np.mean(v)) for s, v in sorted(per_seed.items())]
        m, sd, lo, hi, blo, bhi, n = ci(seedvals, rng)
        rows.append([label, policy, f, bait, n, round(m, 4), round(sd, 4), round(lo, 4), round(hi, 4), round(blo, 4), round(bhi, 4),
                     round(min(seedvals), 4), round(max(seedvals), 4), unit])
    # speed (t90, ms) with no colluders
    add("speed: learned selection", main, "greedy", 0.0, 40, 1, 1000, "ms")
    add("speed: random selection", main, "random", 0.0, 40, 1, 1000, "ms")
    add("speed: recommended configuration", closed, "shield_closed", 0.0, 40, 1, 1000, "ms")
    # capture
    add("capture 88%: open candidates", main, "greedy_open", 0.3, 40, 2, 1, "share")
    add("capture 37%: recommended, 40 rounds", closed, "shield_closed", 0.3, 40, 2, 1, "share")
    add("capture 42%: kernel candidates alone, 40 rounds", main, "greedy", 0.3, 40, 2, 1, "share")
    add("capture baseline: random, 40 rounds", main, "random", 0.3, 40, 2, 1, "share")
    add("capture 45%: recommended, 300 rounds", longb, "shield_closed", 0.3, 300, 2, 1, "share")
    add("capture 53%: kernel candidates alone, 300 rounds", longb, "greedy", 0.3, 300, 2, 1, "share")
    add("capture baseline: random, 300 rounds", longb, "random", 0.3, 300, 2, 1, "share")
    add("capture: recommended, 20% colluders, 300 rounds", longb, "shield_closed", 0.2, 300, 2, 1, "share")
    add("capture: shared scores", main, "shared", 0.3, 40, 2, 1, "share")
    add("capture: shield with open candidates", main, "shield_full", 0.3, 40, 2, 1, "share")
    with open(outp, "w", newline="") as f:
        w = csv.writer(f)
        w.writerow(["figure", "policy", "colluder_share", "bait_rounds", "seeds", "mean", "sd_over_seeds", "t95_low", "t95_high",
                    "boot95_low", "boot95_high", "min_seed", "max_seed", "unit"])
        w.writerows(rows)
    for r in rows: print(r)
    # paired speed gain per seed
    g = curves(main, "greedy", 0.0); r_ = curves(main, "random", 0.0)
    gains = [1 - tail_mean(g[k], 40, 1) / tail_mean(r_[k], 40, 1) for k in sorted(g) if k in r_]
    m, sd, lo, hi, blo, bhi, n = ci(gains, rng)
    print("paired speed gain, learned vs random (per seed): mean %.4f sd %.4f t95 [%.4f, %.4f] min %.4f max %.4f n %d" % (m, sd, lo, hi, min(gains), max(gains), n))
    # slope of capture over the last 100 rounds (per 100 rounds), per seed, long runs
    for pol in ("shield_closed", "greedy"):
        cs = curves(longb, pol, 0.3)
        per_seed = {}
        for (atk, s), c in cs.items():
            y = c[200:300, 2]; x = np.arange(200, 300)
            per_seed.setdefault(s, []).append(np.polyfit(x, y, 1)[0] * 100)
        sl = [float(np.mean(v)) for v in per_seed.values()]
        m, sd, lo, hi, blo, bhi, n = ci(sl, rng)
        print("slope %s rounds 200-300 (share per 100 rounds): mean %.4f t95 [%.4f, %.4f] per-seed %s" % (pol, m, lo, hi, [round(v, 4) for v in sl]))
