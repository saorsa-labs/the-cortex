#!/usr/bin/env python3
"""Step 3 audit: stress variants of peer_selection_sim.py.

The original simulator is loaded from its source file and run unchanged, except for
the small named text patches below. Each patch replaces exactly one line (the script
stops if the line is not found exactly once). Module-level parameters (N, RAND_SLOTS,
BAIT, ATK) are set before worker processes are forked.

Everything here is a toy simulation. It tests directions and bounds. It says nothing
about a real network.

Usage:
  python3 -I sim_variants.py --sim /path/to/peer_selection_sim.py --out results.csv [--only E1,E2] [--procs 1]
"""
import argparse, csv, sys, time, types
from multiprocessing import Pool

PATCHES = {
    # Colluder peers always look best to an honest node (score -1 beats any real lateness).
    # This is the strongest possible attacker against score-based retention.
    "ideal_adversary": (
        "            score[v] = dict(zip(nb.tolist(), sc.tolist()))\n",
        "            sc = np.where(adv[nb], -1.0, sc)\n"
        "            score[v] = dict(zip(nb.tolist(), sc.tolist()))\n",
    ),
    # Apply the inbound cap to colluders as well as to honest nodes.
    "cap_colluders": (
        "        return w != v and w not in out[v] and v not in out[w] and (adv[w] or indeg[w] < IN_CAP)\n",
        "        return w != v and w not in out[v] and v not in out[w] and (indeg[w] < IN_CAP)\n",
    ),
    # Make the colluders' processing time a parameter (None keeps their honest-like draw).
    "adv_proc": (
        "    proc[adv] = 0.001\n",
        "    if ADV_PROC is not None:\n        proc[adv] = ADV_PROC\n",
    ),
    # Make the colluders' private link latency a parameter (None keeps geographic latency).
    "adv_link": (
        "        L[np.ix_(adv, adv)] = 0.005\n",
        "        if ADV_LINK is not None:\n            L[np.ix_(adv, adv)] = ADV_LINK\n",
    ),
}


def load_sim(path, patches=(), **params):
    src = open(path, encoding="utf-8").read()
    for name in patches:
        old, new = PATCHES[name]
        if src.count(old) != 1:
            raise SystemExit("patch %s: expected exactly one match, found %d" % (name, src.count(old)))
        src = src.replace(old, new)
    mod = types.ModuleType("sim_variant")
    mod.__dict__["ADV_PROC"] = 0.001
    mod.__dict__["ADV_LINK"] = 0.005
    exec(compile(src, path, "exec"), mod.__dict__)
    for k, v in params.items():
        setattr(mod, k, v)
    return mod


_MOD = None


def _job(args):
    return _MOD.run(args)


def run_config(sim_path, label, patches, params, jobs, procs, writer, exp, every=10):
    """jobs: list of (policy, f, attack, seed). Writes one row per sampled round."""
    global _MOD
    _MOD = load_sim(sim_path, patches, **params)
    t0 = time.time()
    with Pool(procs) as pool:
        for r in pool.imap_unordered(_job, jobs, chunksize=1):
            hist = r["hist"]
            n = len(hist)
            for i, x in enumerate(hist):
                if i % every == every - 1 or i == n - 1 or i < 3:
                    writer.writerow([exp, label, r["policy"], r["f"], r["seed"], i + 1,
                                     "%.6f" % x["adv_frac_out"], "%.3f" % (1000 * x["t90"]), "%.5f" % x["reach"],
                                     "%.5f" % x["eclipsed"]])
    print("%s %s: %d runs in %.0fs" % (exp, label, len(jobs), time.time() - t0), file=sys.stderr, flush=True)


def experiments():
    """Yield (exp id, label, patches, params, jobs)."""
    none = "none"
    # E1 long horizon: does capture level off? 2,000 rounds, no attack phase.
    yield ("E1", "long_2000", (), dict(BAIT=2000, ATK=0),
           [(p, 0.3, none, s) for p in ("greedy", "shield_closed") for s in range(5)] +
           [("random", 0.3, none, s) for s in range(2)])
    # E2 ideal adversary: colluders always score best. Compare with the analytic bound.
    yield ("E2", "ideal_adversary", ("ideal_adversary",), dict(BAIT=600, ATK=0),
           [(p, f, none, s) for p in ("greedy", "shield_closed") for f in (0.1, 0.3) for s in range(3)])
    # E3 slot split: random slots 0..6 of 8. Capture at 30% colluders and speed with none.
    for rs in range(0, 7):
        yield ("E3", "rand_slots_%d" % rs, (), dict(BAIT=300, ATK=0, RAND_SLOTS=rs),
               [("shield_closed", 0.3, none, s) for s in range(3)] +
               [("shield_closed", 0.0, none, s) for s in range(3)])
    # E3b same split under the ideal adversary (bound check across the split).
    for rs in (0, 3, 5):
        yield ("E3b", "ideal_rand_slots_%d" % rs, ("ideal_adversary",), dict(BAIT=600, ATK=0, RAND_SLOTS=rs),
               [("shield_closed", 0.3, none, s) for s in range(2)])
    # E4 colluder speed advantage: baseline, modest, parity with honest nodes, slower.
    for label, ap, al in (("adv_1ms_backbone", 0.001, 0.005), ("adv_10ms_no_backbone", 0.010, None),
                          ("adv_parity", None, None), ("adv_40ms_no_backbone", 0.040, None)):
        yield ("E4", label, ("adv_proc", "adv_link"), dict(BAIT=300, ATK=0, ADV_PROC=ap, ADV_LINK=al),
               [(p, 0.3, none, s) for p in ("greedy", "shield_closed") for s in range(3)])
    # E5 larger network.
    yield ("E5", "N_1000", (), dict(BAIT=200, ATK=0, N=1000),
           [("shield_closed", 0.3, none, s) for s in range(2)] + [("greedy", 0.3, none, 0), ("random", 0.3, none, 0)])
    # E6 inbound cap applied to colluders too.
    yield ("E6", "cap_colluders", ("cap_colluders",), dict(BAIT=300, ATK=0),
           [("shield_closed", 0.3, none, s) for s in range(3)] + [("greedy_open", 0.3, none, s) for s in range(3)])
    # E7 more seeds for the two headline 300-round figures (seeds 5 to 14).
    yield ("E7", "seeds_5_14", (), dict(BAIT=300, ATK=0),
           [(p, 0.3, none, s) for p in ("greedy", "shield_closed") for s in range(5, 15)])
    # E8 smaller colluder shares at long horizon (is capture above share at 10% and 20%?).
    yield ("E8", "f_sweep_600", (), dict(BAIT=600, ATK=0),
           [("shield_closed", f, none, s) for f in (0.05, 0.1, 0.2) for s in range(3)])


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--sim", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--only", default="")
    ap.add_argument("--procs", type=int, default=1)
    a = ap.parse_args()
    only = set(x for x in a.only.split(",") if x)
    with open(a.out, "w", newline="") as f:
        w = csv.writer(f)
        w.writerow(["experiment", "config", "policy", "f", "seed", "round", "adv_frac_out", "t90_ms", "reach", "eclipsed"])
        for exp, label, patches, params, jobs in experiments():
            if only and exp not in only:
                continue
            run_config(a.sim, label, patches, params, jobs, a.procs, w, exp)
            f.flush()
    print("done", file=sys.stderr)
