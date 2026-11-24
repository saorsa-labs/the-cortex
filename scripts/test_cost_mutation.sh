#!/usr/bin/env bash
# Zeroing the policy counter inside bandPickCost keeps the index and still
# typechecks. The pinned policy count then fails. The unmutated spec passes.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
leanbin=$(cd "$root" && lean --print-prefix)/bin/lean
sysroot=$(cd "$root" && lean --print-libdir)

cat > "$work/Check.lean" << 'EOF'
import Spec
open Band

theorem policy_counter :
    (bandPickCost (fun x : Int => x) (some fun x : Int => -x) [⟨0, 1⟩, ⟨1, 0⟩] 0).2 =
      (10, 0) := by
  decide
EOF

build_spec() {
  local dir=$1
  ( cd "$dir" && LEAN_PATH="$sysroot" "$leanbin" -DrelaxedAutoImplicit=false -o Spec.olean Spec.lean )
}

check_spec() {
  local dir=$1
  LEAN_PATH="$sysroot:$dir" "$leanbin" "$work/Check.lean"
}

mkdir -p "$work/good" "$work/zero"
cp "$root/trusted/Spec.lean" "$work/good/Spec.lean"
cp "$root/trusted/Spec.lean" "$work/zero/Spec.lean"
python3 - "$work/zero/Spec.lean" << 'PY'
import pathlib, sys
path = pathlib.Path(sys.argv[1])
text = path.read_text(encoding="utf-8")
needle = "      let policyCounter := policyPick.2"
if text.count(needle) != 1:
    raise SystemExit(f"expected one policy counter, found {text.count(needle)}")
path.write_text(text.replace(needle, "      let policyCounter := (0, 0)", 1), encoding="utf-8")
PY

build_spec "$work/good"
check_spec "$work/good"
build_spec "$work/zero"
set +e
check_spec "$work/zero"
code=$?
set -e
if [[ $code -eq 0 ]]; then
  echo "zeroed policy counter was accepted" >&2
  exit 1
fi
echo "zeroed policy counter fails the count check"
