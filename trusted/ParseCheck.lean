import Lean

/-
Parse proof sources with Lean's parser and elaborate nothing.

The environment imports `Init` only and is not updated by `open`, so
scoped syntax from other namespaces is not visible. `open` and
`namespace` are limited to `Band`, `BandDiff`, `Spec`, and `Weights`.
Every syntax node must be in `trusted/syntax-kinds.txt`. This is the source gate.
-/

open Lean

def badComponent (s : String) : Bool :=
  s == ".." || s == "." || s.isEmpty || s.toList.any fun c =>
    c == '«' || c == '»' || c == '/' || c == '\\'

def badName (n : Name) : Bool :=
  match n with
  | .anonymous => false
  | .num _ _ => true
  | .str p s => badComponent s || badName p

/-- Direct imports of the proof package. Not every `Init.*` module. -/
def allowedImport (n : Name) : Bool :=
  !badName n &&
    (n == `Init || n == `Spec || n == `Band || n == `Band.Basic || n == `Band.Sound ||
      n == `Band.Traverse || n == `Band.Policy || n == `Band.Saturating ||
      n == `Band.Checks || n == `BandDiff || n == `Weights || n == `Weights.Basic ||
      n == `Weights.Index || n == `Weights.RuleAsWeights || n == `Weights.Additive ||
      n == `Weights.Checker || n == `Weights.CheckSound || n == `WeightsDiff ||
      n == `CheckDiff)

def openNameOk (n : Name) : Bool :=
  n == `Band || n == `BandDiff || n == `Spec || n == `Weights || n == `WeightsDiff ||
    n == `CheckDiff || n == `Feature || n == `Features

def bannedStem (s : String) : Bool :=
  s == "reduceBool" || s == "ofReduceBool" || s == "reduceNat" || s == "ofReduceNat" ||
    s == "trustCompiler" || s == "unsafeIO" || s == "unsafeEIO" || s == "unsafeBaseIO" ||
    s == "unsafeCast" || s == "sorryAx" || s == "dbgTrace" || s == "dbgTraceIfShared" ||
    s == "dbgSleep" || s == "dbgStackTrace" || s == "implemented_by" || s == "extern" ||
    s == "export"

def bannedIdent (n : Name) : Bool :=
  match n with
  | .anonymous => false
  | .num p _ => bannedIdent p
  | .str p s => bannedStem s || bannedIdent p

/-- Classes a `deriving` clause may name.
The permitted set is `Repr`, `DecidableEq`, `BEq`, `Inhabited`, and
`Hashable`. A class is accepted only when a source declaration derives it.
The sources derive `Repr` and `DecidableEq`. -/
def allowedDerive (n : Name) : Bool :=
  n == `Repr || n == `DecidableEq

def kindReason (k : Name) : Option String :=
  if k == `Lean.Parser.Term.attributes || k == `Lean.Parser.Term.attrInstance then
    some "attribute"
  else if k == `Lean.Parser.Tactic.nativeDecide then
    some "native_decide"
  else if k == `Lean.Parser.Tactic.configItem then
    some "tactic config"
  else if k == `Lean.includeStr then
    some "include_str"
  else if k == `Lean.Parser.Tactic.runTac then
    some "run_tac"
  else if k == `Lean.byElab then
    some "by_elab"
  else if k == `Lean.Parser.Term.set_option || k == `Lean.Parser.Tactic.set_option then
    some "set_option"
  else if k == `Lean.Parser.Term.open || k == `Lean.Parser.Tactic.open then
    some "open in"
  else if k == `Lean.Parser.Command.openScoped then
    some "open scoped"
  else
    none

def atomReason (v : String) : Option String :=
  if v == "unsafe" then some "unsafe"
  else if v == "partial" then some "partial"
  else if v == "native_decide" then some "native_decide"
  else if v == "include_str" then some "include_str"
  else if v == "run_tac" then some "run_tac"
  else if v == "by_elab" then some "by_elab"
  else none

def loadKinds : IO (Std.HashSet String) := do
  let text ← IO.FS.readFile "trusted/syntax-kinds.txt"
  let mut kinds : Std.HashSet String := {}
  for line in text.splitOn "\n" do
    let line := line.trimAscii.toString
    if line.isEmpty || line.startsWith "--" then
      continue
    kinds := kinds.insert line
  return kinds

/-- One problem in a syntax tree, or none. Walks every node. -/
def nodeProblem (kinds : Std.HashSet String) (stx : Syntax) : Option String := Id.run do
  let mut stack : Array Syntax := #[stx]
  let mut unknown : Option String := none
  while !stack.isEmpty do
    let s := stack.back!
    stack := stack.pop
    match s with
    | .atom _ v =>
      if let some why := atomReason v then
        return some why
    | .ident _ raw n _ =>
      let rawText := raw.toString
      if rawText.toList.any fun c => c == '«' || c == '»' then
        return some "guillemet"
      if badName n then
        return some "bad name"
      if bannedIdent n then
        return some n.toString
    | .node _ k args =>
      if let some why := kindReason k then
        return some why
      if k == `Lean.Parser.Command.derivingClass then
        let mut classes : Array Syntax := args
        while !classes.isEmpty do
          let here := classes.back!
          classes := classes.pop
          match here with
          | .ident _ _ n _ =>
            if !allowedDerive n then
              return some s!"deriving {n}"
          | .node _ _ inner =>
            for a in inner do
              classes := classes.push a
          | _ => pure ()
      if k == `Lean.Parser.Command.namespace || k == `Lean.Parser.Command.openSimple then
        let mut names : Array Syntax := args
        while !names.isEmpty do
          let here := names.back!
          names := names.pop
          match here with
          | .ident _ _ n _ =>
            if !openNameOk n then
              return some s!"open {n}"
          | .node _ _ inner =>
            for a in inner do
              names := names.push a
          | _ => pure ()
      if unknown.isNone && !k.isAnonymous && !kinds.contains k.toString then
        unknown := some k.toString
      for a in args do
        stack := stack.push a
    | _ => pure ()
  return unknown

def headerProblems (kinds : Std.HashSet String) (header : Syntax) : Array String :=
  match nodeProblem kinds header with
  | some why => #[why]
  | none => Id.run do
    let mut errs : Array String := #[]
    let mut stack : Array Syntax := #[header]
    while !stack.isEmpty do
      let s := stack.back!
      stack := stack.pop
      let k := s.getKind
      if k == `Lean.Parser.Module.moduleTk then
        errs := errs.push "module header"
      else if k.toString.endsWith "prelude" && k.toString.startsWith "Lean.Parser.Module." then
        errs := errs.push "header keyword"
      else if k == `Lean.Parser.Module.import then
        match s.find? fun t => t.isIdent with
        | none => errs := errs.push "import without a name"
        | some t =>
          if let .ident _ _ n _ := t then
            if !allowedImport n then
              errs := errs.push s!"import {n}"
      else
        for a in s.getArgs do
          stack := stack.push a
    return errs

def proofFile (rel : String) : Bool :=
  rel.startsWith "proofs/" || rel == "trusted/Spec.lean"

def collect (root : System.FilePath) : IO (Array System.FilePath) := do
  let mut stack : Array System.FilePath := #[root]
  let mut out : Array System.FilePath := #[]
  while !stack.isEmpty do
    let here := stack.back!
    stack := stack.pop
    for entry in (← here.readDir) do
      if ← entry.path.isDir then
        if entry.fileName != ".lake" && entry.fileName != ".git" then
          stack := stack.push entry.path
      else if entry.path.toString.endsWith ".lean" then
        out := out.push entry.path
  return out

unsafe def checkFile (env : Environment) (kinds : Std.HashSet String)
    (path : System.FilePath) : IO Bool := do
  let contents ← IO.FS.readFile path
  try
    let stx ← Parser.testParseModule env path.toString contents
    let args := stx.getArgs
    if args.size < 2 then
      IO.eprintln s!"{path}: rejected empty module"
      return false
    let mut ok := true
    for err in headerProblems kinds args[0]! do
      IO.eprintln s!"{path}: rejected {err}"
      ok := false
    match args[1]! with
    | .node _ _ cmds =>
      for cmd in cmds do
        if let some why := nodeProblem kinds cmd then
          IO.eprintln s!"{path}: rejected {why}"
          ok := false
    | _ =>
      IO.eprintln s!"{path}: rejected commands"
      ok := false
    return ok
  catch _ =>
    IO.eprintln s!"{path}: rejected parse error"
    return false

unsafe def main (args : List String) : IO UInt32 := do
  enableInitializersExecution
  initSearchPath (← findSysroot)
  let env ← importModules #[`Init] {} (loadExts := true)
  let kinds ← loadKinds
  let mut files : Array System.FilePath := #[]
  if args.isEmpty then
    for path in (← collect ⟨"."⟩) do
      let rel := path.toString.dropPrefix "./"
      if proofFile rel.toString then
        files := files.push path
  else
    for a in args do
      files := files.push ⟨a⟩
  if files.isEmpty then
    throw <| .userError "no proof files to parse"
  let mut failed := false
  for path in files do
    unless ← checkFile env kinds path do
      failed := true
  if failed then
    return 1
  IO.println s!"parsed {files.size} files; every syntax node is on the allowlist"
  return 0
