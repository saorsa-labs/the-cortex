#!/usr/bin/env bash
# A mutation fixture. Zeroing the counters inside bandPickCost makes the
# kernel-checked count fail. The unmutated spec passes that same check.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
leanbin=$(cd "$root" && lean --print-prefix)/bin/lean
sysroot=$(cd "$root" && lean --print-libdir)

cat > "$work/Check.lean" << 'EOF'
import Spec
open Band

theorem counters_two :
    (bandPickCost (fun x : Int => x) none [⟨0, 1⟩, ⟨1, 0⟩] 0).2 = (5, 0) := by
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
needle = "    let counts :="
start = text.find(needle)
if start < 0:
    raise SystemExit("bandPickCost has no counts binding")
end = text.find("\n    (", start)
if end < 0:
    raise SystemExit("bandPickCost return was not found")
path.write_text(text[:start] + "    let counts := (0, 0)\n" + text[end + 1 :], encoding="utf-8")
PY

build_spec "$work/good"
check_spec "$work/good"
build_spec "$work/zero"
set +e
check_spec "$work/zero"
code=$?
set -e
if [[ $code -eq 0 ]]; then
  echo "zeroed counters were accepted" >&2
  exit 1
fi
echo "zeroed counters fail the count check"
