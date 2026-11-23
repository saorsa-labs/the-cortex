import Lean
import Lean.Replay

/-
Kernel replay and axiom audit.

This file is compiled on its own. It imports the toolchain, not the proof
package, and it reads `.olean` files that a build job already produced.
It does not elaborate those proofs.
-/

open Lean

def isPackage (m : Name) : Bool :=
  m == `Band || m == `BandDiff || m.getRoot == `Band

def allowedImport (m : Name) : Bool :=
  m == `Init || m == `Band || m == `BandDiff || m.getRoot == `Init || m.getRoot == `Band

def required : Array Name := #[
  `Band.bandPick_sound, `Band.bandPick_nil, `Band.bandPick_fields,
  `Band.bandPick_noPolicy, `Band.bandPick_flatPolicy, `Band.bandPick_ruleChoice,
  `Band.bandPick_negMargin, `Band.ruleChoice_inBand,
  `Band.bandPick_ruleChoice_policy_indep, `Band.bandPick_eligible,
  `Band.bandPick_policyOptimal, `Band.bandPickCounted_eq,
  `Band.bandPickCounted_ruleCalls, `Band.bandPickCounted_policyCalls,
  `Band.pickFrom_sub_eq, `Band.sub_le_saturatingSub, `Band.i64_eligible_iff,
  `Band.bandPickSat_eq_bandPick, `Band.check_noPolicy_tie, `Band.check_slow_lover,
  `Band.check_flat_lower_id, `Band.check_empty, `Band.check_prefer_overrides_lower_id,
  `Band.check_duplicate_id_lower_index, `Band.check_negative_margin,
  `Band.check_policy_tie_excludes_rule_choice
]

def allowedAx (n : Name) : Bool :=
  n == `propext || n == `Classical.choice || n == `Quot.sound

def genuineAux (consts : Std.HashMap Name ConstantInfo) (ci : ConstantInfo) : Bool :=
  match Compiler.isUnsafeRecName? ci.name with
  | some parent =>
    match consts[parent]? with
    | some parentInfo =>
      !parentInfo.isUnsafe && !parentInfo.isPartial && (ci matches .defnInfo _)
    | none => false
  | none => false

def exprsOf (ci : ConstantInfo) : Array Expr :=
  match ci with
  | .axiomInfo v => #[v.type]
  | .defnInfo v => #[v.type, v.value]
  | .thmInfo v => #[v.type, v.value]
  | .opaqueInfo v => #[v.type, v.value]
  | .ctorInfo v => #[v.type]
  | .recInfo v => #[v.type]
  | .inductInfo v => #[v.type]
  | .quotInfo _ => #[]

abbrev EnvM := ReaderT Environment Id

instance : MonadEnv EnvM where
  getEnv := read
  modifyEnv _ := pure ()

def axiomsIn (env : Environment) (n : Name) : Array Name :=
  (collectAxioms n : EnvM (Array Name)).run env

def auxAxioms (env : Environment) (ci : ConstantInfo) : Array Name := Id.run do
  let mut acc : Array Name := #[]
  for e in exprsOf ci do
    for n in e.getUsedConstants do
      for a in axiomsIn env n do
        if !acc.contains a then
          acc := acc.push a
  return acc

unsafe def readPart (module : Name) : IO ModuleData := do
  let mFile ← findOLean module
  unless (← mFile.pathExists) do
    throw <| .userError s!"missing olean for {module}"
  let mut fnames : Array System.FilePath := #[mFile]
  let serverFile := OLeanLevel.server.adjustFileName mFile
  if (← serverFile.pathExists) then
    fnames := fnames.push serverFile
    let privateFile := OLeanLevel.private.adjustFileName mFile
    if (← privateFile.pathExists) then
      fnames := fnames.push privateFile
  let parts ← readModuleDataParts fnames
  if h : parts.size = 0 then
    throw <| .userError s!"empty olean for {module}"
  else
    return parts[parts.size - 1].1

unsafe def replayOne (mod : ModuleData) : IO Kernel.Environment := do
  let (_, s) ← importModulesCore mod.imports |>.run
  let env ← finalizeImport s mod.imports {} 0 false false (isModule := mod.isModule)
  let mut fresh : Std.HashMap Name ConstantInfo := {}
  for name in mod.constNames, ci in mod.constants do
    fresh := fresh.insert name ci
  env.toKernelEnv.replay fresh

unsafe def main : IO UInt32 := do
  initSearchPath (← findSysroot)
  let sp ← searchPathRef.get
  let mut mods : Array Name := #[]
  for path in (← SearchPath.findAllWithExt sp "olean") do
    if let some m := (← searchModuleNameOfFileName path sp) then
      if isPackage m && !mods.contains m then
        mods := mods.push m
  if mods.isEmpty then
    throw <| .userError "no package oleans on the search path"
  let sorted := mods.qsort fun a b => a.toString < b.toString
  let mut seen : NameSet := {}
  let mut failed := false
  for module in sorted do
    let data ← readPart module
    for imp in data.imports do
      if !allowedImport imp.module then
        IO.eprintln s!"{module} imports {imp.module}"
        failed := true
    for (extName, entries) in data.entries do
      if entries.size > 0 &&
          (extName == `Lean.Compiler.implementedByAttr || extName == `Lean.externAttr) then
        IO.eprintln s!"{module} has {extName}"
        failed := true
    let mut table : Std.HashMap Name ConstantInfo := {}
    for ci in data.constants do
      table := table.insert ci.name ci
    for ci in data.constants do
      if (ci.isUnsafe || ci.isPartial) && !genuineAux table ci then
        IO.eprintln s!"{ci.name} is unsafe or partial"
        failed := true
      if ci matches .opaqueInfo _ || ci matches .axiomInfo _ then
        IO.eprintln s!"{ci.name} is opaque or an axiom"
        failed := true
    let kenv ← replayOne data
    let env := Environment.ofKernelEnv kenv
    for ci in data.constants do
      if seen.contains ci.name then
        continue
      let axs :=
        if (ci.isUnsafe || ci.isPartial) && genuineAux table ci then
          auxAxioms env ci
        else
          axiomsIn env ci.name
      for a in axs do
        if !allowedAx a then
          IO.eprintln s!"{ci.name} uses {a}"
          failed := true
      let rendered := ", ".intercalate (axs.toList.map (·.toString))
      if rendered.isEmpty then
        IO.println s!"'{ci.name}' does not depend on any axioms"
      else
        IO.println s!"'{ci.name}' depends on axioms: [{rendered}]"
      seen := seen.insert ci.name
  for n in required do
    if !seen.contains n then
      IO.eprintln s!"missing {n}"
      failed := true
  if failed then
    return 1
  return 0
