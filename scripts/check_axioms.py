#!/usr/bin/env python3
"""Accept only Lean's standard axioms in an audit log.

Every non-empty line must be an axiom report. Duplicate names fail.
Every reported constant is checked, not only the required list.
"""

from __future__ import annotations

import re
import sys

ALLOWED = {"propext", "Classical.choice", "Quot.sound"}
REQUIRED = [
    "Band.bandPick_sound",
    "Band.bandPick_nil",
    "Band.bandPick_fields",
    "Band.bandPick_noPolicy",
    "Band.bandPick_flatPolicy",
    "Band.bandPick_ruleChoice",
    "Band.bandPick_negMargin",
    "Band.ruleChoice_inBand",
    "Band.bandPick_ruleChoice_policy_indep",
    "Band.bandPick_eligible",
    "Band.bandPick_policyOptimal",
    "Band.bandPickCounted_eq",
    "Band.bandPickCounted_ruleCalls",
    "Band.bandPickCounted_policyCalls",
    "Band.pickFrom_sub_eq",
    "Band.sub_le_saturatingSub",
    "Band.i64_eligible_iff",
    "Band.bandPickSat_eq_bandPick",
    "Band.check_noPolicy_tie",
    "Band.check_slow_lover",
    "Band.check_flat_lower_id",
    "Band.check_empty",
    "Band.check_prefer_overrides_lower_id",
    "Band.check_duplicate_id_lower_index",
    "Band.check_negative_margin",
    "Band.check_policy_tie_excludes_rule_choice",
    "TrialWatch.push_n",
    "TrialWatch.push_sum",
    "TrialWatch.push_sumSq",
    "TrialWatch.moment_zero",
    "TrialWatch.moment_push_eq",
    "TrialWatch.moment_push_nonneg",
    "TrialWatch.moment_ofList_nonneg",
    "TrialWatch.clearlyBetter_requires_two",
    "TrialWatch.clearlyBetter_pos_sum",
    "TrialWatch.clearlyWorse_neg_sum",
    "TrialWatch.not_both_clear",
    "TrialWatch.zero_moment_pos_is_better",
    "TrialWatch.verdict_sticky",
    "TrialWatch.checks_only_at_looks",
    "TrialWatch.stop_before_adopt",
    "TrialWatch.no_adopt_before_min",
    "TrialWatch.adopt_needs_both",
    "TrialWatch.stop_needs_either",
    "TrialWatch.inconclusive_only_at_cap",
    "TrialWatch.copy_samples_every_fifth",
    "TrialWatch.live_samples_every_tenth",
    "TrialWatch.watch_samples_every_tenth",
    "TrialWatch.copy_trial_user_sees_rule",
    "TrialWatch.shadow_user_sees_rule",
    "TrialWatch.cooling_blocks_point",
    "TrialWatch.later_period_same_thresholds",
    "TrialWatch.cooling_end_not_restore",
]
LINE = re.compile(
    r"^'(?P<name>.+)' (?P<body>depends on axioms: \[(?P<axioms>.*)\]|does not depend on any axioms)$"
)


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: check_axioms.py <log>", file=sys.stderr)
        return 2
    text = open(sys.argv[1], encoding="utf-8").read().splitlines()
    found: dict[str, set[str]] = {}
    failed = False
    for number, raw in enumerate(text, start=1):
        line = raw.strip()
        if not line:
            continue
        match = LINE.match(line)
        if not match:
            print(f"{number}: unparsed line: {line}", file=sys.stderr)
            failed = True
            continue
        name = match.group("name")
        if name in found:
            print(f"{number}: duplicate report for {name}", file=sys.stderr)
            failed = True
            continue
        if match.group("axioms") is None:
            found[name] = set()
        else:
            inner = match.group("axioms").strip()
            found[name] = set() if not inner else {part.strip() for part in inner.split(",")}
    if not found:
        print("no axiom reports found", file=sys.stderr)
        return 1
    missing = [name for name in REQUIRED if name not in found]
    if missing:
        print("missing axiom reports:", ", ".join(missing), file=sys.stderr)
        failed = True
    for name in sorted(found):
        extra = found[name] - ALLOWED
        if extra:
            print(f"{name}: unexpected axioms {sorted(extra)}", file=sys.stderr)
            failed = True
    if failed:
        return 1
    print(f"checked {len(found)} declarations; only standard axioms")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
