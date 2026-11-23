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
    "TrialWatch.pairedTest_lawful",
    "TrialWatch.splitTrialTest_lawful",
    "TrialWatch.splitWatchTest_lawful",
    "TrialWatch.pointDecide_band",
    "TrialWatch.pointDecide_rule_of_out",
    "TrialWatch.trialStep_absorbing",
    "TrialWatch.trialStep_verdict_at_look",
    "TrialWatch.trialStep_adopt_sound",
    "TrialWatch.trialStep_stop_sound",
    "TrialWatch.runTrial_bounded",
    "TrialWatch.runTrial_count_le",
    "TrialWatch.periodStep_removed_sound",
    "TrialWatch.runPeriod_no_fire_of_compliant",
    "TrialWatch.runPeriod_fires_by_look",
    "TrialWatch.runPeriod_bounded",
    "TrialWatch.pointStep_period_fresh",
    "TrialWatch.pointStep_remove",
    "TrialWatch.pointDecide_cooling_eq_fixed",
    "TrialWatch.pointStep_cooling_holds",
    "TrialWatch.pointStep_cooling_lifts",
    "TrialWatch.pointStep_reentry_live",
    "TrialWatch.pointStep_watched_only_by_adopt",
    "TrialWatch.pointStep_start_only_from_fixed",
    "TrialWatch.pairedWorse_pos",
    "TrialWatch.pairedWorse_not_better",
    "TrialWatch.paired_no_fire_of_never_worse",
    "TrialWatch.split_no_fire_of_separated",
    "TrialWatch.sums_bound",
    "TrialWatch.oneInK_count",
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
