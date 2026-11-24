#!/usr/bin/env bash
# The replay must reject implemented_by and extern on their own.
# A missing theorem also exits 1, so the check looks for the attribute line.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
shim=${1:?shim}
trust=${2:?statement-olean-dir}
spec=${3:?spec-olean-dir}
artbase=${4:-$root/.lake/build/lib/lean}
sysroot=$(cd "$root" && lean --print-libdir)
leanbin=$(cd "$root" && lean --print-prefix)/bin/lean
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

mkdir -p "$work/src/Band" "$work/impl/Band" "$work/ext/Band"
cat > "$work/src/Band/BadImpl.lean" << 'EOF'
def real : Nat := 0
@[implemented_by real]
def implFace : Nat := 0
EOF
cat > "$work/src/Band/BadExtern.lean" << 'EOF'
@[extern "c_face"]
opaque externFace : Nat
EOF

( cd "$work/src" && "$leanbin" -o "$work/impl/Band/BadImpl.olean" Band/BadImpl.lean )
( cd "$work/src" && "$leanbin" -o "$work/ext/Band/BadExtern.olean" Band/BadExtern.lean )

reject() {
  local dir=$1
  local needle=$2
  local out
  local code
  set +e
  out=$(LEAN_PATH="$sysroot:$trust:$spec:$dir" \
    "$leanbin" --load-dynlib="$shim" --run "$root/trusted/ReplayCheck.lean" "$spec" "$dir" 2>&1)
  code=$?
  set -e
  if [[ $code -eq 0 ]]; then
    printf '%s\n' "$out" >&2
    echo "replay accepted $dir" >&2
    exit 1
  fi
  if ! printf '%s\n' "$out" | grep -q "$needle"; then
    printf '%s\n' "$out" >&2
    echo "replay output for $dir lacked: $needle" >&2
    exit 1
  fi
}

reject "$work/impl" "implementedByAttr entries"
reject "$work/ext" "externAttr entries"

# A swapped definition of bandPickCounted, in an otherwise real artifact.
swapped="$work/swapped"
cp -a "$artbase" "$swapped"
mkdir -p "$work/badspec"
python3 - "$root/trusted/Spec.lean" "$work/badspec/Spec.lean" << 'PY'
import pathlib, sys
src, dst = sys.argv[1:]
text = pathlib.Path(src).read_text(encoding="utf-8")
old = """def bandPickCounted {F : Type} (rule : F → Int) (policy : Option (F → Int))
    (cs : List (Candidate F)) (margin : Int) : PickOutcome × Calls :=
  pickFrom subFloor (ruleStep rule) (policy.map policyStep) cs margin
    { ruleCalls := 0, policyCalls := 0 }"""
new = """def bandPickCounted {F : Type} (_rule : F → Int) (_policy : Option (F → Int))
    (_cs : List (Candidate F)) (_margin : Int) : PickOutcome × Calls :=
  (⟨none, none, 0, 0, 0⟩, { ruleCalls := 0, policyCalls := 0 })"""
if old not in text:
    raise SystemExit("could not find bandPickCounted in the spec")
pathlib.Path(dst).write_text(text.replace(old, new, 1), encoding="utf-8")
PY
( cd "$work/badspec" && "$leanbin" -DrelaxedAutoImplicit=false -o "$swapped/Spec.olean" Spec.lean )
reject "$swapped" "Band.bandPickCounted differs from the trusted definition"

# A prelude module does not import Init.
mkdir -p "$work/prelude/Band"
cat > "$work/prelude/Band/PreludeMod.lean" << 'EOF'
prelude
axiom Band.marker : Prop
EOF
( cd "$work/prelude" && "$leanbin" -o Band/PreludeMod.olean Band/PreludeMod.lean )
reject "$work/prelude" "does not import Init"

# A package constant that captures a toolchain name.
mkdir -p "$work/shadowsrc/Band" "$work/shadow/Band"
cat > "$work/shadowsrc/Band/Shadow.lean" << 'EOF'
prelude
axiom Eq : Type
EOF
( cd "$work/shadowsrc" && "$leanbin" -o "$work/shadow/Band/Shadow.olean" Band/Shadow.lean )
reject "$work/shadow" "Eq shadows a toolchain declaration"

# Copy the implemented_by entries onto a module whose own constants are
# empty, so the per-constant lookup has nothing to see.
mkdir -p "$work/plant/Band"
cat > "$work/plant.lean" << 'EOF'
import Lean
open Lean

unsafe def main (args : List String) : IO UInt32 := do
  let [src, dst] := args | throw <| IO.userError "usage: plant src dst"
  let (data, _) ← readModuleData src
  saveModuleData dst `Band.Planted { data with constants := #[], constNames := #[] }
  return 0
EOF
LEAN_PATH="$sysroot" "$leanbin" --run "$work/plant.lean" \
  "$work/impl/Band/BadImpl.olean" "$work/plant/Band/Planted.olean"
reject "$work/plant" "implementedByAttr entries"
mkdir -p "$work/plant-extern/Band"
LEAN_PATH="$sysroot" "$leanbin" --run "$work/plant.lean" \
  "$work/ext/Band/BadExtern.olean" "$work/plant-extern/Band/Planted.olean"
reject "$work/plant-extern" "externAttr entries"

# The import root is present and has a declaration. leanchecker does not see it.
mkdir -p "$work/rootdeclsrc" "$work/rootdecl"
cat > "$work/rootdeclsrc/Band.lean" << 'EOF'
import Init
def marker : Nat := 0
EOF
( cd "$work/rootdeclsrc" && "$leanbin" -o "$work/rootdecl/Band.olean" Band.lean )
reject "$work/rootdecl" "Band has"

# A package module that imports Init, with the import root absent.
mkdir -p "$work/nobandsrc/Band" "$work/noband/Band"
cat > "$work/nobandsrc/Band/Present.lean" << 'EOF'
import Init
def marker : Nat := 0
EOF
( cd "$work/nobandsrc" && "$leanbin" -o "$work/noband/Band/Present.olean" Band/Present.lean )
reject "$work/noband" "Band olean is missing"

# The trial module is required. Deleting its olean is a missing V5 development.
notrial="$work/notrial"
cp -a "$artbase" "$notrial"
# The differential module imports TrialWatch. Remove both, or resolving that
# import aborts before the missing-olean report.
rm -f "$notrial/TrialWatch.olean" "$notrial/TrialWatchDiff.olean"
reject "$notrial" "TrialWatch olean is missing"

# A weakened V5 theorem: the name is present and its type is not the pinned one.
mkdir -p "$work/weaks"
cat > "$work/weaks/TrialWatch.lean" << 'EOF'
import Init
import Spec
theorem TrialWatch.pointDecide_band : True := trivial
EOF
weak="$work/weak"
cp -a "$artbase" "$weak"
( cd "$work/weaks" && LEAN_PATH="$sysroot:$weak" \
  "$leanbin" -DrelaxedAutoImplicit=false -o "$weak/TrialWatch.olean" TrialWatch.lean )
reject "$weak" "TrialWatch.pointDecide_band: replayed type differs from the pinned statement"

# An empty path segment must not collapse to the import root.
emptyseg="$work/emptyseg"
cp -a "$artbase" "$emptyseg"
printf '' > "$emptyseg/Band/.olean"
reject "$emptyseg" "empty path segment: Band/.olean"

echo "replay rejects implemented_by and extern"
