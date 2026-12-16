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
  shift 2
  local out
  local code
  set +e
  out=$(LEAN_PATH="$sysroot:$trust:$spec:$dir" \
    "$leanbin" --load-dynlib="$shim" --run "$root/trusted/ReplayCheck.lean" "$spec" "$dir" "$@" 2>&1)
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
mkdir -p "$swapped"
# The swap check replays the artifact. Copy the band modules only, so the
# weights proofs are not in this process.
cp -a "$artbase/Band" "$swapped/Band"
cp -a "$artbase"/Band.* "$artbase"/BandDiff.* "$artbase"/Spec.* "$swapped/"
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

# A ctorIdx entry whose target is not `T.ctorIdx._impl`.
mkdir -p "$work/wrongsrc/Band" "$work/wrong/Band"
cat > "$work/wrongsrc/Band/Ind.lean" << 'EOF'
import Init
namespace Band
def marker : Nat := 0
inductive T where
  | a
  | b
end Band
EOF
( cd "$work/wrongsrc" && "$leanbin" -o "$work/wrong/Band/Ind.olean" Band/Ind.lean )
cat > "$work/retarget.lean" << 'EOF'
import Lean
open Lean
unsafe def main (args : List String) : IO UInt32 := do
  let [src] := args | throw <| IO.userError "usage: retarget olean"
  let (data, _) ← readModuleData src
  let entries := data.entries.map fun (n, es) =>
    if n.toString.endsWith "implementedByAttr" then
      let pairs : Array (Name × Name) := unsafeCast es
      let pairs := pairs.map fun (d, _) => (d, `Band.marker)
      let back : Array EnvExtensionEntry := unsafeCast pairs
      (n, back)
    else
      (n, es)
  saveModuleData src `Band.Ind { data with entries }
  return 0
EOF
LEAN_PATH="$sysroot" "$leanbin" --run "$work/retarget.lean" "$work/wrong/Band/Ind.olean"
reject "$work/wrong" "implementedByAttr entries"

# The inductive and its ctorIdx live in another module. The host keeps its own constants.
mkdir -p "$work/crosssrc/Band" "$work/cross/Band"
cat > "$work/crosssrc/Band/Ind.lean" << 'EOF'
import Init
namespace Band
inductive T where
  | a
  | b
end Band
EOF
cat > "$work/crosssrc/Band/Host.lean" << 'EOF'
import Init
namespace Band
def marker : Nat := 0
end Band
EOF
( cd "$work/crosssrc" && "$leanbin" -o "$work/cross/Band/Ind.olean" Band/Ind.lean )
( cd "$work/crosssrc" && "$leanbin" -o "$work/cross/Band/Host.olean" Band/Host.lean )
cat > "$work/crossplant.lean" << 'EOF'
import Lean
open Lean
unsafe def main (args : List String) : IO UInt32 := do
  let [src, dst] := args | throw <| IO.userError "usage: crossplant src dst"
  let (ind, _) ← readModuleData src
  let (host, _) ← readModuleData dst
  let taken := ind.entries.filter fun (n, _) => n.toString.endsWith "implementedByAttr"
  let kept := host.entries.filter fun (n, _) => !n.toString.endsWith "implementedByAttr"
  saveModuleData dst `Band.Host { host with entries := kept ++ taken }
  return 0
EOF
LEAN_PATH="$sysroot" "$leanbin" --run "$work/crossplant.lean" \
  "$work/cross/Band/Ind.olean" "$work/cross/Band/Host.olean"
reject "$work/cross" "implementedByAttr entries"

# `T` is a definition, not an inductive.
mkdir -p "$work/nonindsrc/Band" "$work/nonind/Band"
cat > "$work/nonindsrc/Band/Box.lean" << 'EOF'
import Init
namespace Band
def T : Nat := 0
unsafe def T.ctorIdx._impl : Nat := 0
@[implemented_by T.ctorIdx._impl]
def T.ctorIdx : Nat := 0
end Band
EOF
( cd "$work/nonindsrc" && "$leanbin" -o "$work/nonind/Band/Box.olean" Band/Box.lean )
reject "$work/nonind" "implementedByAttr entries"

# The compiler `_impl` is unsafe and is not replayed. Its body still has to be audited.
mkdir -p "$work/axsrc/Band" "$work/ax/Band"
cat > "$work/axsrc/Band/Ind.lean" << 'EOF'
import Init
namespace Band
inductive T where
  | a
  | b
end Band
EOF
( cd "$work/axsrc" && "$leanbin" -o "$work/ax/Band/Ind.olean" Band/Ind.lean )
cat > "$work/axpatch.lean" << 'EOF'
import Lean
open Lean
unsafe def main (args : List String) : IO UInt32 := do
  let [src] := args | throw <| IO.userError "usage: axpatch olean"
  let (data, _) ← readModuleData src
  let constants := data.constants.map fun ci =>
    match ci with
    | .defnInfo v =>
      if v.name == `Band.T.ctorIdx._impl then
        let body := Expr.lam `x v.type.bindingDomain!
          (mkApp (mkConst `sorryAx [1]) (mkConst `Nat)) BinderInfo.default
        .defnInfo { v with value := body }
      else
        ci
    | _ => ci
  saveModuleData src `Band.Ind { data with constants }
  return 0
EOF
LEAN_PATH="$sysroot" "$leanbin" --run "$work/axpatch.lean" "$work/ax/Band/Ind.olean"
reject "$work/ax" "uses sorryAx"

echo "replay fixtures rejected the planted modules"
