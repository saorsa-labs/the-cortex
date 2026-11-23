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
    "Weights.fixedRule_as_weights",
    "Weights.fixedRule_as_weights_all",
    "Weights.features_all_length",
    "Weights.features_all_complete",
    "Weights.features_all_nodup",
    "Weights.index_ofIndex",
    "Weights.ofIndex_index",
    "Weights.fixedRuleTable_numbers",
    "Weights.fixedRule_bounds",
    "Weights.fixedRule_monotone_tieBounded",
    "Weights.fromScorer_exact_of_additive",
    "Weights.additive_of_fromScorer_exact",
    "Weights.fixedRule_additive",
    "Weights.fixedRule_small",
    "Weights.check_noSaturation",
    "Weights.check_directions",
    "Weights.check_roles",
    "Weights.check_roles_tiePart",
    "Weights.fixedRuleTable_checkOk",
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
