"""Test, not a proof.

The exact integer comparisons against the simulation's floating z, using the
population variance and a floor of 1e-12. A mismatch is a disagreement away
from an exact tie.
"""

import math
import random


def paired(num, den, n, s1, s2, better=False):
    left = num**2 * (n * s2 - s1**2)
    right = den**2 * n * s1**2
    sign = s1 < 0 if better else s1 > 0
    return sign and left <= right


def split(num, den, policy, rule, better=False):
    np_, ps1, ps2 = policy
    nr, rs1, rs2 = rule
    diff = ps1 * nr - rs1 * np_
    sign = diff < 0 if better else diff > 0
    moment = nr**3 * (np_ * ps2 - ps1**2) + np_**3 * (nr * rs2 - rs1**2)
    return np_ > 0 and nr > 0 and sign and num**2 * moment <= den**2 * np_ * nr * diff**2


def main():
    mismatches = 0
    random.seed(1)
    for _ in range(200000):
        n = random.choice([8, 16, 64, 256])
        xs = [random.randint(-50, 60) for _ in range(n)]
        s1 = sum(xs)
        s2 = sum(x * x for x in xs)
        mean = s1 / n
        variance = max(s2 / n - mean * mean, 1e-12)
        z = -mean / math.sqrt(variance / n)
        if (z <= -2.33) != paired(233, 100, n, s1, s2):
            mismatches += 1
        if (z >= 3.09) != paired(309, 100, n, s1, s2, True):
            mismatches += 1
        nt = random.choice([8, 16, 64])
        nc = random.choice([8, 30, 200])
        policy = [random.randint(0, 100) for _ in range(nt)]
        rule = [random.randint(0, 95) for _ in range(nc)]
        mean_p = sum(policy) / nt
        mean_r = sum(rule) / nc
        var_p = max(sum(x * x for x in policy) / nt - mean_p * mean_p, 1e-12)
        var_r = max(sum(x * x for x in rule) / nc - mean_r * mean_r, 1e-12)
        z = (mean_r - mean_p) / math.sqrt(var_p / nt + var_r / nc)
        packed_p = (nt, sum(policy), sum(x * x for x in policy))
        packed_r = (nc, sum(rule), sum(x * x for x in rule))
        if (z <= -2.33) != split(233, 100, packed_p, packed_r):
            mismatches += 1
        if (z >= 3.09) != split(309, 100, packed_p, packed_r, True):
            mismatches += 1
    print("mismatches", mismatches)
    if mismatches != 0:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
