import Lean
import Lean.Replay
import Lean.Compiler.ImplementedByAttr
import Lean.Compiler.ExternAttr
import Lean.Elab.Term
import trusted.Statements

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

/-- Elaborate the pinned type in the replayed environment and compare it. -/
def matchesPinned (env : Environment) (ci : ConstantInfo) (expected : String) : IO Bool := do
  match Parser.runParserCategory env `term expected with
  | .error err =>
    IO.eprintln s!"{ci.name}: pinned type did not parse: {err}"
    return false
  | .ok stx =>
    let coreCtx : Core.Context := { fileName := "statements", fileMap := FileMap.ofString expected }
    let act : Lean.Elab.Term.TermElabM Expr := do
      let elaborated ← Lean.Elab.Term.withoutErrToSorry do
        Lean.Elab.Term.elabTerm stx none
      let elaborated ← instantiateMVars elaborated
      let ids := (collectLevelMVars {} elaborated).result
      if ids.size != ci.levelParams.length then
        throwError "{ci.name}: universe levels {ids.size} vs {ci.levelParams.length}"
      for id in ids, name in ci.levelParams do
        unless (← isLevelMVarAssigned id) do
          assignLevelMVar id (Level.param name)
      instantiateMVars elaborated
    try
      let (got, _, _, _) ← act.toIO coreCtx { env } {} {} {} {}
      if got == ci.type then
        return true
      IO.eprintln s!"{ci.name}: replayed type differs from the pinned statement"
      return false
    catch err =>
      IO.eprintln s!"{ci.name}: {err}"
      return false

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

def metaExtension (name : Name) : Bool :=
  let s := name.toString
  s == "Lean.regularInitAttr" || s == "Lean.Parser.parserExtension" ||
    s.endsWith "commandElabAttribute" || s.endsWith "termElabAttribute" ||
    s.endsWith "tacticElabAttribute" || s.endsWith "macroAttribute"

def artifactKind (rel : String) : String :=
  if rel.endsWith ".olean.server" || rel.endsWith ".olean.private" then "part"
  else if rel.endsWith ".olean.hash" || rel.endsWith ".ilean.hash" ||
      rel.endsWith ".trace" || rel.endsWith ".ilean" then "aux"
  else if rel.endsWith ".olean" then "olean"
  else "other"

def packageStem (stem : String) : Bool :=
  stem.startsWith "Band/" || stem.startsWith "Band." || stem.startsWith "BandDiff." ||
    stem == "Band" || stem == "BandDiff"

def allowedRel (rel : String) : Bool :=
  let kind := artifactKind rel
  kind != "part" && kind != "other" && packageStem (rel.dropEnd kind.length).toString

def moduleOfOLean (rel : String) : Option Name := do
  if !(rel.endsWith ".olean") || rel.endsWith ".hash" then
    none
  let stem := (rel.dropEnd 6).toString
  let parts := (stem.splitOn "/").filter (· ≠ "")
  if parts.isEmpty then
    none
  let mut n : Name := .anonymous
  for part in parts do
    n := Name.str n part
  some n

def walk (dir : System.FilePath) : IO (Array System.FilePath) := do
  let mut stack : Array System.FilePath := #[dir]
  let mut out : Array System.FilePath := #[]
  while stack.size > 0 do
    let here := stack.back!
    stack := stack.pop
    for entry in (← here.readDir) do
      if (← entry.path.isDir) then
        stack := stack.push entry.path
      else
        out := out.push entry.path
  return out

/-- Copies one replayed declaration into the elaborator environment.
`trusted/env_add.c` provides the symbol. -/
@[extern "l_addUnchecked"]
opaque addUnchecked (env : Environment) (ci : ConstantInfo) : Environment

unsafe def readPart (module : Name) : IO ModuleData := do
  let mFile ← findOLean module
  unless (← mFile.pathExists) do
    throw <| .userError s!"missing olean for {module}"
  let serverFile := OLeanLevel.server.adjustFileName mFile
  let privateFile := OLeanLevel.private.adjustFileName mFile
  if (← serverFile.pathExists) || (← privateFile.pathExists) then
    throw <| .userError s!"extra olean part for {module}"
  let (data, _) ← readModuleData mFile
  return data

unsafe def replayOne (mod : ModuleData) : IO Kernel.Environment := do
  if mod.constNames.size != mod.constants.size then
    throw <| .userError "constant list length does not match the name list"
  let mut seen : NameSet := {}
  let mut fresh : Std.HashMap Name ConstantInfo := {}
  for name in mod.constNames, ci in mod.constants do
    if name != ci.name then
      throw <| .userError s!"constant list entry {name} is declaration {ci.name}"
    if seen.contains name then
      throw <| .userError s!"constant list repeats {name}"
    seen := seen.insert name
    fresh := fresh.insert name ci
  let (_, s) ← importModulesCore mod.imports |>.run
  let env ← finalizeImport s mod.imports {} 0 false false (isModule := mod.isModule)
  let kenv ← env.toKernelEnv.replay fresh
  for ci in mod.constants do
    if ci.isUnsafe || ci.isPartial then
      continue
    match kenv.find? ci.name with
    | none => throw <| .userError s!"replay did not produce {ci.name}"
    | some info =>
      unless info == ci do
        throw <| .userError s!"replayed declaration differs from the olean for {ci.name}"
  return kenv

unsafe def main (args : List String) : IO UInt32 := do
  let [dir] := args
    | throw <| .userError "usage: ReplayCheck <olean-directory>"
  let root : System.FilePath := dir
  initSearchPath (← findSysroot)
  let sys := ((← findSysroot) / "lib" / "lean").toString
  let mut failed := false
  let mut mods : Array Name := #[]
  let mut pinned : Std.HashMap Name String := {}
  for (n, ty) in expectedStatements do
    pinned := pinned.insert n ty
  -- Elaborators come from the toolchain. Package constants are added afterwards,
  -- so the package's initializers never run.
  enableInitializersExecution
  let mut elabEnv ← importModules #[`Lean.Elab.Term] {} (loadExts := true)
  for path in (← walk root) do
    let rel := path.toString.dropPrefix (root.toString ++ "/")
    let rel := if path.toString == root.toString then "" else rel.toString
    if !allowedRel rel then
      IO.eprintln s!"olean outside the package: {rel}"
      failed := true
      continue
    if artifactKind rel != "olean" then
      continue
    if let some m := moduleOfOLean rel then
      if !isPackage m then
        IO.eprintln s!"module outside the package: {m}"
        failed := true
      else if !mods.contains m then
        mods := mods.push m
  if mods.isEmpty then
    throw <| .userError "no package oleans in the artifact"
  let sorted := mods.qsort fun a b => a.toString < b.toString
  let mut seen : NameSet := {}
  let mut pending : Array (ConstantInfo × String) := #[]
  let mut allCi : Array ConstantInfo := #[]
  for module in sorted do
    let data ← readPart module
    for imp in data.imports do
      if !allowedImport imp.module then
        IO.eprintln s!"{module} imports {imp.module}"
        failed := true
      if imp.module == `Init || imp.module.getRoot == `Init then
        let resolved ← findOLean imp.module
        unless resolved.toString.startsWith sys do
          IO.eprintln s!"{imp.module} resolved outside the toolchain: {resolved}"
          failed := true
    for (extName, entries) in data.entries do
      if entries.size > 0 && metaExtension extName then
        IO.eprintln s!"{module} has metaprogram extension {extName}"
        failed := true
    let (_, imported) ← importModulesCore #[{module}] |>.run
    let loaded ← finalizeImport imported #[{module}] {} 0 false false
    for ci in data.constants do
      if (Compiler.getImplementedBy? loaded ci.name).isSome || isExtern loaded ci.name then
        IO.eprintln s!"{ci.name} is implemented_by or extern"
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
      allCi := allCi.push ci
      if let some ty := pinned[ci.name]? then
        pending := pending.push (ci, ty)
    for ci in data.constants do
      if seen.contains ci.name then
        IO.eprintln s!"duplicate constant {ci.name}"
        failed := true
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
  for ci in allCi do
    -- Private names from different modules can normalize to one string.
    -- The pinned types only mention public declarations.
    if !isPrivateName ci.name then
      elabEnv := addUnchecked elabEnv ci
  for (ci, ty) in pending do
    unless (← matchesPinned elabEnv ci ty) do
      failed := true
  for n in required do
    if !seen.contains n then
      IO.eprintln s!"missing {n}"
      failed := true
    if !pinned.contains n then
      IO.eprintln s!"no pinned statement for {n}"
      failed := true
  if failed then
    return 1
  return 0
