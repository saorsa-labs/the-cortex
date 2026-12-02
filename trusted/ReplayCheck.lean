import Lean
import Lean.Replay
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
  m == `Band || m == `BandDiff || m == `TrialWatch || m == `TrialWatchDiff || m == `Spec ||
    m.getRoot == `Band || m.getRoot == `TrialWatch

def badComponent (s : String) : Bool :=
  s == ".." || s == "." || s.toList.any fun c =>
    c == '«' || c == '»' || c == '/' || c == '\\'

def badName (n : Name) : Bool :=
  match n with
  | .anonymous => false
  | .num _ _ => true
  | .str p s => s.isEmpty || badComponent s || badName p

def allowedImport (m : Name) : Bool :=
  !badName m &&
    (m == `Init || m == `Band || m == `BandDiff || m == `TrialWatch || m == `TrialWatchDiff ||
      m == `Spec || m.getRoot == `Init || m.getRoot == `Band || m.getRoot == `TrialWatch)

/-- A package declaration, a private name of a package module, or `main`. -/
def inPackage (n : Name) : Bool :=
  let user := privateToUserName n
  if user == `main || user == `Band || user == `BandDiff || user == `TrialWatch ||
      user == `TrialWatchDiff || user.getRoot == `Band || user.getRoot == `BandDiff ||
      user.getRoot == `TrialWatch || user.getRoot == `TrialWatchDiff then
    true
  else
    match privatePrefix? n with
    | some (.num p 0) =>
      let m := p.replacePrefix privateHeader .anonymous
      m == `Band || m == `BandDiff || m == `TrialWatch || m == `TrialWatchDiff || m == `Spec ||
        m.getRoot == `Band || m.getRoot == `TrialWatch
    | _ => false

def loadRequired : IO (Array Name) := do
  let text ← IO.FS.readFile "trusted/required.txt"
  let mut out : Array Name := #[]
  for line in text.splitOn "\n" do
    let line := line.trimAscii.toString
    if line.isEmpty then
      continue
    let mut n : Name := .anonymous
    for part in line.splitOn "." do
      n := Name.str n part
    out := out.push n
  return out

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

def inductNames (v : InductiveVal) : List Name :=
  v.ctors ++ v.all ++ [v.name ++ `rec, v.name ++ `casesOn, v.name ++ `recOn]

/-- Package constants reachable from `exprs`, including definition bodies. -/
def packageCone (trusted : Std.HashMap Name ConstantInfo) (exprs : Array Expr) :
    Except String (Array Name) := do
  let mut stack : Array Name := #[]
  for e in exprs do
    for n in e.getUsedConstants do
      stack := stack.push n
  let mut seen : NameSet := {}
  let mut acc : Array Name := #[]
  while !stack.isEmpty do
    let n := stack.back!
    stack := stack.pop
    if seen.contains n then
      continue
    seen := seen.insert n
    if !inPackage n || n == `main then
      continue
    match trusted[n]? with
    | none => throw s!"unpinned package constant {n}"
    | some ci =>
      acc := acc.push n
      if let .inductInfo v := ci then
        for c in inductNames v do
          if c != n && trusted[c]?.isSome then
            stack := stack.push c
      for e in exprsOf ci do
        for m in e.getUsedConstants do
          stack := stack.push m
  return acc

/-- Elaborate the pinned type against the trusted definitions and compare it. -/
def matchesPinned (env : Environment) (ci : ConstantInfo) (expected : String) : IO (Option Expr) := do
  match Parser.runParserCategory env `term expected with
  | .error err =>
    IO.eprintln s!"{ci.name}: pinned type did not parse: {err}"
    return none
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
        return some got
      IO.eprintln s!"{ci.name}: replayed type differs from the pinned statement"
      return none
    catch err =>
      IO.eprintln s!"{ci.name}: {err}"
      return none

abbrev EnvM := ReaderT Environment Id

instance : MonadEnv EnvM where
  getEnv := read
  modifyEnv _ := pure ()

def axiomsIn (env : Environment) (n : Name) : Array Name :=
  (collectAxioms n : EnvM (Array Name)).run env

/-- Axioms of an `_unsafe_rec` chain. A later link is not in the kernel
environment, so its body is read from the olean instead of `axiomsIn`. -/
def auxAxioms (env : Environment) (table : Std.HashMap Name ConstantInfo)
    (ci : ConstantInfo) : Array Name := Id.run do
  let mut stack : Array Name := #[ci.name]
  let mut seen : NameSet := {}
  let mut acc : Array Name := #[]
  while !stack.isEmpty do
    let n := stack.back!
    stack := stack.pop
    if seen.contains n then
      continue
    seen := seen.insert n
    match table[n]? with
    | none =>
      for a in axiomsIn env n do
        if !acc.contains a then
          acc := acc.push a
    | some info =>
      for e in exprsOf info do
        for m in e.getUsedConstants do
          if Compiler.isUnsafeRecName? m |>.isSome then
            stack := stack.push m
          else
            for a in axiomsIn env m do
              if !acc.contains a then
                acc := acc.push a
  return acc

def metaExtension (name : Name) : Bool :=
  let s := name.toString
  s == "Lean.regularInitAttr" || s == "Lean.Parser.parserExtension" ||
    s.endsWith "commandElabAttribute" || s.endsWith "termElabAttribute" ||
    s.endsWith "tacticElabAttribute" || s.endsWith "macroAttribute" ||
    s.endsWith "builtinInitAttr" || s.endsWith "simprocExtension" ||
    s.endsWith "delabAttribute" || s.endsWith "appUnexpanderAttribute" ||
    s.endsWith "exportAttr"

/-- Why one `implemented_by` entry is not the compiler's ctorIdx edge.
This predicate is the whole allowance. It does not mention a particular
development, so another replay can use the same function. -/
inductive ImplFault
  | crossModule
  | notCtorIdx
  | wrongTarget
  | notInductive
  | unsafeFace

/-- `decl → target` is allowed only when `decl` is `T.ctorIdx`, `T` is an
inductive in `consts`, `target` is exactly `T.ctorIdx._impl` and that name is
also in `consts`, and `T.ctorIdx` is a safe non-partial definition. An entry
whose declaration is not one of this module's constants is cross-module. -/
def implFault? (consts : Std.HashMap Name ConstantInfo) (decl target : Name) : Option ImplFault :=
  if !consts.contains decl then
    some .crossModule
  else
    match decl with
    | .str parent "ctorIdx" =>
      let expected := Name.str decl "_impl"
      if target != expected then
        some .wrongTarget
      else if !consts.contains target then
        some .crossModule
      else
        match consts[parent]? with
        | some (.inductInfo _) =>
          match consts[decl]? with
          | some info =>
            if info.isUnsafe || info.isPartial || !(info matches .defnInfo _) then
              some .unsafeFace
            else
              none
          | none => some .crossModule
        | _ => some .notInductive
    | _ => some .notCtorIdx

def implFaultMessage (decl target : Name) (fault : ImplFault) : String :=
  match fault with
  | .crossModule => s!"{decl}: cross-module implemented_by entry"
  | .notCtorIdx => s!"{decl} is implemented_by or extern"
  | .wrongTarget => s!"{decl}: implemented_by target {target} is not {Name.str decl "_impl"}"
  | .notInductive =>
    match decl with
    | .str parent _ => s!"{parent}: ctorIdx parent is not an inductive"
    | _ => s!"{decl}: ctorIdx parent is not an inductive"
  | .unsafeFace => s!"{decl}: ctorIdx face is unsafe or partial"

/-- Entries of `Lean.Compiler.implementedByAttr` stored in this olean.
The array is the one the compiler wrote into the artifact file. -/
unsafe def implementedByEntries (data : ModuleData) : Array (Name × Name) :=
  Id.run do
    for (n, es) in data.entries do
      if n == `Lean.Compiler.implementedByAttr then
        return unsafe unsafeCast es
    return #[]

def attrEntry (name : Name) : Bool :=
  let s := name.toString
  s.endsWith "externAttr"

def artifactSuffix (rel : String) : Option String :=
  let suffixes := #[
    ".olean.server", ".olean.private", ".olean.hash", ".ilean.hash",
    ".trace", ".ilean", ".olean"]
  suffixes.find? (rel.endsWith ·)

def isOLean (rel : String) : Bool :=
  artifactSuffix rel == some ".olean"

def hasNewline (s : String) : Bool :=
  s.toList.any fun c => c == '\n' || c == '\r'

/-- One suffix lookup. `none` when the path is not an artifact file. -/
def stemOf (rel : String) : Option (String × String) :=
  match artifactSuffix rel with
  | some suf => some ((rel.dropEnd suf.length).toString, suf)
  | none => none

/-- `Band/.olean` has stem `Band/`. Dropping the empty segment would name it `Band`. -/
def emptySegment (stem : String) : Bool :=
  (stem.splitOn "/").any (· == "")

/-- `Band/A.B.olean` has stem segment `A.B`. -/
def dottedSegment (stem : String) : Bool :=
  (stem.splitOn "/").any fun part => part.toList.any (· == '.')

def identStart (c : Char) : Bool :=
  c == '_' || ('A' ≤ c && c ≤ 'Z') || ('a' ≤ c && c ≤ 'z')

def identCont (c : Char) : Bool :=
  identStart c || ('0' ≤ c && c ≤ '9')

/-- A segment matching `[A-Za-z_][A-Za-z0-9_]*`. -/
def identSegment (part : String) : Bool :=
  match part.toList with
  | [] => false
  | c :: cs => identStart c && cs.all identCont

def badIdentSegment (stem : String) : Bool :=
  (stem.splitOn "/").any fun part => !identSegment part

def allowedRel (rel : String) : Bool :=
  match stemOf rel with
  | none => false
  | some (stem, suf) =>
    suf != ".olean.server" && suf != ".olean.private" &&
      !hasNewline rel && !emptySegment stem && !dottedSegment stem &&
      !badIdentSegment stem &&
      (stem == "Band" || stem == "BandDiff" || stem == "TrialWatch" || stem == "TrialWatchDiff" ||
        stem == "Spec" || stem.startsWith "Band/" || stem.startsWith "TrialWatch/")

def moduleOfOLean (rel : String) : Option Name := do
  if !(rel.endsWith ".olean") || rel.endsWith ".hash" then
    none
  if hasNewline rel then
    none
  let stem := (rel.dropEnd 6).toString
  let parts := stem.splitOn "/"
  if parts.isEmpty || parts.any (· == "") || parts.any fun part => part.toList.any (· == '.') ||
      parts.any fun part => !identSegment part then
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

unsafe def readPartAt (mFile : System.FilePath) : IO ModuleData := do
  unless (← mFile.pathExists) do
    throw <| .userError s!"missing olean {mFile}"
  let serverFile := OLeanLevel.server.adjustFileName mFile
  let privateFile := OLeanLevel.private.adjustFileName mFile
  if (← serverFile.pathExists) || (← privateFile.pathExists) then
    throw <| .userError s!"extra olean part for {mFile}"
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

def underDir (path root : String) : Bool :=
  path == root || path.startsWith (root ++ "/")

unsafe def collectOLeans (root : System.FilePath) : IO (Array (Name × System.FilePath) × Bool) := do
  let mut out : Array (Name × System.FilePath) := #[]
  let mut failed := false
  for path in (← walk root) do
    let rel := path.toString.dropPrefix (root.toString ++ "/")
    let rel := if path.toString == root.toString then "" else rel.toString
    if hasNewline rel then
      IO.eprintln s!"newline in path: {rel}"
      failed := true
      continue
    if let some (stem, _) := stemOf rel then
      if emptySegment stem then
        IO.eprintln s!"empty path segment: {rel}"
        failed := true
        continue
      if dottedSegment stem then
        IO.eprintln s!"dotted path segment: {rel}"
        failed := true
        continue
      if badIdentSegment stem then
        IO.eprintln s!"bad path segment: {rel}"
        failed := true
        continue
    if !allowedRel rel then
      IO.eprintln s!"olean outside the package: {rel}"
      failed := true
      continue
    if !isOLean rel then
      continue
    match moduleOfOLean rel with
    | some m =>
      if !isPackage m then
        IO.eprintln s!"module outside the package: {m}"
        failed := true
      else if out.any (·.1 == m) then
        IO.eprintln s!"duplicate module {m}"
        failed := true
      else
        out := out.push (m, path)
    | none =>
      IO.eprintln s!"module name missing: {rel}"
      failed := true
  return (out, failed)

unsafe def main (args : List String) : IO UInt32 := do
  let [specDir, artDir] := args
    | throw <| .userError "usage: ReplayCheck <spec-directory> <artifact-directory>"
  initSearchPath (← findSysroot)
  let sys := ((← findSysroot) / "lib" / "lean").toString
  let required ← loadRequired
  let mut failed := false
  let mut pinned : Std.HashMap Name String := {}
  for (n, ty) in expectedStatements do
    pinned := pinned.insert n ty
  enableInitializersExecution
  -- Toolchain elaborators only. Trusted definitions are added afterwards.
  let toolchain ← importModules #[`Lean.Elab.Term] {} (loadExts := true)
  let mut elabEnv := toolchain
  let mut trusted : Std.HashMap Name ConstantInfo := {}
  let (specMods, specBad) ← collectOLeans specDir
  if specBad || specMods.isEmpty then
    throw <| .userError "trusted spec oleans are missing or invalid"
  for (_, path) in specMods do
    let data ← readPartAt path
    for ci in data.constants do
      trusted := trusted.insert ci.name ci
      if !isPrivateName ci.name then
        elabEnv := addUnchecked elabEnv ci
  let (mods, artBad) ← collectOLeans artDir
  if artBad then
    failed := true
  if mods.isEmpty then
    throw <| .userError "no package oleans in the artifact"
  let sorted := mods.qsort fun a b => a.1.toString < b.1.toString
  let mut seen : NameSet := {}
  let mut pending : Array (ConstantInfo × String) := #[]
  let mut artifact : Std.HashMap Name ConstantInfo := {}
  let mut typeExprs : Array Expr := #[]
  let sysRoot ← IO.FS.realPath ⟨sys⟩
  let specRoot ← IO.FS.realPath specDir
  let artRoot ← IO.FS.realPath artDir
  let mut allConsts : Std.HashMap Name ConstantInfo := {}
  for (_, path) in sorted do
    let data ← readPartAt path
    for ci in data.constants do
      allConsts := allConsts.insert ci.name ci
  let mut sawRoot := false
  let mut sawTrial := false
  for (modName, path) in sorted do
    let mut moduleFailed := false
    let data ← readPartAt path
    if modName == `TrialWatch then
      sawTrial := true
      if data.constants.size == 0 then
        IO.eprintln "TrialWatch olean has no declarations"
        moduleFailed := true
    if modName == `Band then
      sawRoot := true
      -- leanchecker is not run on this olean. It is an import root, so a
      -- declaration here would skip the kernel check. Fail if one appears.
      if data.constants.size != 0 || data.constNames.size != 0 then
        IO.eprintln s!"Band has {data.constants.size} declarations"
        moduleFailed := true
    if data.isModule then
      IO.eprintln s!"{modName} has a module header"
      moduleFailed := true
    unless data.imports.any (·.module == `Init) do
      IO.eprintln s!"{modName} does not import Init"
      moduleFailed := true
    for imp in data.imports do
      if !allowedImport imp.module then
        IO.eprintln s!"{modName} imports {imp.module}"
        moduleFailed := true
        continue
      let resolved ← findOLean imp.module
      let canon ← IO.FS.realPath resolved
      let canonText := canon.toString
      if imp.module == `Init || imp.module.getRoot == `Init then
        unless underDir canonText sysRoot.toString do
          IO.eprintln s!"{imp.module} resolved outside the toolchain: {canon}"
          moduleFailed := true
      else unless underDir canonText specRoot.toString || underDir canonText artRoot.toString do
        IO.eprintln s!"{imp.module} resolved outside the package: {canon}"
        moduleFailed := true
    let mut sawImplAttr := false
    for (extName, entries) in data.entries do
      if entries.size == 0 then
        continue
      if extName.toString.endsWith "implementedByAttr" then
        sawImplAttr := true
      else if attrEntry extName then
        IO.eprintln s!"{modName} has {extName} entries"
        moduleFailed := true
      if metaExtension extName then
        IO.eprintln s!"{modName} has metaprogram extension {extName}"
        moduleFailed := true
    for ci in data.constants do
      if !inPackage ci.name then
        IO.eprintln s!"{ci.name} is outside Band, BandDiff, and TrialWatch"
        moduleFailed := true
      if (toolchain.find? ci.name).isSome then
        IO.eprintln s!"{ci.name} shadows a toolchain declaration"
        moduleFailed := true
    if moduleFailed && sawImplAttr then
      IO.eprintln s!"{modName} has Lean.Compiler.implementedByAttr entries"
    -- A bad module is not replayed. Later modules are still audited, so one
    -- failure is not reported as a missing theorem.
    if moduleFailed then
      failed := true
      continue
    -- Read the artifact olean's own entries. Importing the module would
    -- resolve Spec from the trusted directory, which is earlier on the path.
    let mut table : Std.HashMap Name ConstantInfo := {}
    for ci in data.constants do
      table := table.insert ci.name ci
    let mut acceptedImpl : NameSet := {}
    for (decl, target) in implementedByEntries data do
      match implFault? table decl target with
      | none =>
        acceptedImpl := acceptedImpl.insert target
      | some fault =>
        IO.eprintln (implFaultMessage decl target fault)
        IO.eprintln s!"{modName} has Lean.Compiler.implementedByAttr entries"
        failed := true
    for ci in data.constants do
      if (ci.isUnsafe || ci.isPartial) && !genuineAux table ci && !acceptedImpl.contains ci.name then
        IO.eprintln s!"{ci.name} is unsafe or partial"
        failed := true
      if ci matches .opaqueInfo _ || ci matches .axiomInfo _ then
        IO.eprintln s!"{ci.name} is opaque or an axiom"
        failed := true
    let kenv ← replayOne data
    let env := Environment.ofKernelEnv kenv
    for ci in data.constants do
      artifact := artifact.insert ci.name ci
      if let some ty := pinned[ci.name]? then
        pending := pending.push (ci, ty)
    for ci in data.constants do
      if seen.contains ci.name then
        if ci.name == `main then
          let axs := axiomsIn env ci.name
          for a in axs do
            if !allowedAx a then
              IO.eprintln s!"{ci.name} uses {a}"
              failed := true
        else
          IO.eprintln s!"duplicate constant {ci.name}"
          failed := true
        continue
      -- `ctorIdx._impl` is unsafe and is not replayed, so `axiomsIn` does not
      -- see it. Read the body from the olean instead.
      let axs :=
        if acceptedImpl.contains ci.name ||
            ((ci.isUnsafe || ci.isPartial) && genuineAux table ci) then
          auxAxioms env allConsts ci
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
  for (ci, ty) in pending do
    match ← matchesPinned elabEnv ci ty with
    | some e => typeExprs := typeExprs.push e
    | none => failed := true
  match packageCone trusted typeExprs with
  | .error err =>
    IO.eprintln err
    failed := true
  | .ok names =>
    for n in names do
      match trusted[n]?, artifact[n]? with
      | some specCi, some artCi =>
        unless specCi == artCi do
          IO.eprintln s!"{n} differs from the trusted definition"
          failed := true
      | _, none =>
        IO.eprintln s!"{n} is missing from the artifact"
        failed := true
      | none, _ =>
        IO.eprintln s!"{n} is missing from the trusted definitions"
        failed := true
  if !sawRoot then
    IO.eprintln "Band olean is missing"
    failed := true
  if !sawTrial then
    IO.eprintln "TrialWatch olean is missing"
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
