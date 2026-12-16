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
  # A pipe into grep -q closes early and, with pipefail, looks like a miss.
  if ! grep -q -F -- "$needle" <<< "$out"; then
    printf '%s\n' "$out" >&2
    echo "replay output for $dir lacked: $needle" >&2
    exit 1
  fi
}

# stderr is exactly one failure line. stdout (the axiom report) is ignored.
reject_only() {
  local dir=$1
  local exact=$2
  local err
  local code
  set +e
  err=$(LEAN_PATH="$sysroot:$trust:$spec:$dir" \
    "$leanbin" --load-dynlib="$shim" --run "$root/trusted/ReplayCheck.lean" "$spec" "$dir" 2>&1 1>/dev/null)
  code=$?
  set -e
  if [[ $code -eq 0 ]]; then
    echo "replay accepted $dir" >&2
    exit 1
  fi
  if [[ $err != "$exact" ]]; then
    printf 'expected only [%s]\n' "$exact" >&2
    printf '%s\n' "$err" >&2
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

# The import root is the real artifact plus one in-package declaration.
# The only failure is that declaration.
rootdecl="$work/rootdecl"
mkdir -p "$work/rootdeclsrc"
cp -a "$artbase" "$rootdecl"
cat > "$work/rootdeclsrc/Band.lean" << 'EOF'
import Init
namespace Band
def marker : Nat := 0
end Band
EOF
( cd "$work/rootdeclsrc" && "$leanbin" -o "$rootdecl/Band.olean" Band.lean )
reject_only "$rootdecl" "Band has 1 declarations"

# The real artifact with the import root removed. The only failure is its absence.
noband="$work/noband"
cp -a "$artbase" "$noband"
rm -f "$noband/Band.olean"
reject_only "$noband" "Band olean is missing"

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

# Mutate one artifact olean. The mode names the failure this must report.
cat > "$work/mutate.lean" << 'EOF'
import Lean
open Lean

unsafe def rewriteEntries (data : ModuleData)
    (f : Array (Name × Name) → Array (Name × Name)) : ModuleData :=
  let entries := data.entries.map fun (n, es) =>
    if n == `Lean.Compiler.implementedByAttr then
      let pairs : Array (Name × Name) := unsafe unsafeCast es
      (n, unsafe unsafeCast (f pairs))
    else
      (n, es)
  { data with entries }

unsafe def main (args : List String) : IO UInt32 := do
  let [mode, src, dst] := args | throw <| IO.userError "usage: mutate mode src dst"
  let (data, _) ← readModuleData ⟨src⟩
  match mode with
  | "wrong-target" =>
    let data := rewriteEntries data fun pairs =>
      pairs.map fun (decl, target) =>
        if decl == `TrialWatch.Verdict.ctorIdx then (decl, `TrialWatch.looks) else (decl, target)
    saveModuleData ⟨dst⟩ `Spec data
  | "cross-module" =>
    let data := rewriteEntries data fun pairs =>
      pairs.push (`Band.plantedFace, `Band.plantedImpl)
    saveModuleData ⟨dst⟩ `Spec data
  | "axiom-body" =>
    let constants := data.constants.map fun ci =>
      if ci.name == `TrialWatch.Verdict.ctorIdx._impl then
        match ci with
        | .defnInfo v =>
          .defnInfo { v with value := mkApp2 (mkConst ``sorryAx [0]) (mkConst ``Nat []) (mkConst ``Bool.true) }
        | other => other
      else
        ci
    saveModuleData ⟨dst⟩ `Spec { data with constants }
  | "drop-name" =>
    let drop := `TrialWatch.pointDecide_band
    saveModuleData ⟨dst⟩ `TrialWatch
      { data with
        constants := data.constants.filter (·.name != drop)
        constNames := data.constNames.filter (· != drop) }
  | _ => throw <| IO.userError s!"unknown mode {mode}"
  return 0
EOF

mutate() {
  local mode=$1
  local src=$2
  local dst=$3
  LEAN_PATH="$sysroot" "$leanbin" --run "$work/mutate.lean" "$mode" "$src" "$dst"
}

# A ctorIdx entry whose target is not T.ctorIdx._impl.
wrong="$work/wrong-target"
cp -a "$artbase" "$wrong"
mutate wrong-target "$artbase/Spec.olean" "$wrong/Spec.olean"
reject "$wrong" "TrialWatch.Verdict.ctorIdx: implemented_by target TrialWatch.looks is not TrialWatch.Verdict.ctorIdx._impl"

# An entry whose declaration is not a constant of the module that stores it.
cross="$work/cross-module"
cp -a "$artbase" "$cross"
mutate cross-module "$artbase/Spec.olean" "$cross/Spec.olean"
reject "$cross" "Band.plantedFace: cross-module implemented_by entry"

# T.ctorIdx where T is a definition, not an inductive.
mkdir -p "$work/notindsrc/Band"
cat > "$work/notindsrc/Band/NotInd.lean" << 'EOF'
import Init
namespace Band
def notInd : Nat := 0
def notInd.ctorIdx : Nat := 0
def notInd.ctorIdx._impl : Nat := 0
attribute [implemented_by notInd.ctorIdx._impl] notInd.ctorIdx
end Band
EOF
cp -a "$artbase" "$work/notind"
( cd "$work/notindsrc" && "$leanbin" -o "$work/notind/Band/NotInd.olean" Band/NotInd.lean )
reject "$work/notind" "Band.notInd: ctorIdx parent is not an inductive"

# The unsafe implementation's body mentions an axiom outside the allowlist.
axiombody="$work/axiom-body"
cp -a "$artbase" "$axiombody"
mutate axiom-body "$artbase/Spec.olean" "$axiombody/Spec.olean"
reject "$axiombody" "TrialWatch.Verdict.ctorIdx._impl uses sorryAx"

# One required V5 theorem is absent. The other names stay.
dropped="$work/dropped"
cp -a "$artbase" "$dropped"
mutate drop-name "$artbase/TrialWatch.olean" "$dropped/TrialWatch.olean"
reject "$dropped" "missing TrialWatch.pointDecide_band"

# An empty path segment must not collapse to the import root.
emptyseg="$work/emptyseg"
cp -a "$artbase" "$emptyseg"
printf '' > "$emptyseg/Band/.olean"
reject_only "$emptyseg" "empty path segment: Band/.olean"

# A dotted segment must not collapse to Band.A.B.
dotted="$work/dotted"
cp -a "$artbase" "$dotted"
printf '' > "$dotted/Band/A.B.olean"
reject_only "$dotted" "dotted path segment: Band/A.B.olean"

# A filename containing a newline is not a module name.
newline="$work/newline"
cp -a "$artbase" "$newline"
printf '' > "$newline/Band/a
b.olean"
reject "$newline" "newline in path:"

# Segments outside [A-Za-z_][A-Za-z0-9_]*.
python3 - "$work" "$artbase" << 'PY'
import pathlib, shutil, sys
work, art = map(pathlib.Path, sys.argv[1:])
cases = {
    "space": ("foo bar.olean", "bad path segment: Band/foo bar.olean"),
    "tab": ("a\tb.olean", "bad path segment: Band/a\tb.olean"),
    "guillemet": ("«x».olean", "bad path segment: Band/«x».olean"),
    "backslash": ("a\\b.olean", "bad path segment: Band/a\\b.olean"),
    "hyphen": ("-x.olean", "bad path segment: Band/-x.olean"),
}
manifest = work / "badseg-manifest"
lines = []
for label, (name, message) in cases.items():
    dest = work / f"seg-{label}"
    if dest.exists():
        shutil.rmtree(dest)
    shutil.copytree(art, dest)
    (dest / "Band" / name).write_bytes(b"")
    lines.append(f"{dest}\t{message}")
manifest.write_text("\n".join(lines) + "\n", encoding="utf-8")
PY
while IFS=$'\t' read -r dir message; do
  reject_only "$dir" "$message"
done < "$work/badseg-manifest"

echo "replay fixtures rejected the planted modules"
