import Lean

/-
Parse proof sources with Lean's parser and elaborate nothing.

The environment imports `Init` only, so the command parsers are the
toolchain's. A file that does not parse, or whose commands are outside
the allowlist, is rejected. This is the source gate.
-/

open Lean

def allowedDecl : Name → Bool
  | `Lean.Parser.Command.theorem => true
  | `Lean.Parser.Command.definition => true
  | `Lean.Parser.Command.abbrev => true
  | `Lean.Parser.Command.structure => true
  | `Lean.Parser.Command.inductive => true
  | `Lean.Parser.Command.instance => true
  | _ => false

def allowedCommand : Name → Bool
  | `Lean.Parser.Command.declaration => true
  | `Lean.Parser.Command.namespace => true
  | `Lean.Parser.Command.section => true
  | `Lean.Parser.Command.end => true
  | `Lean.Parser.Command.open => true
  | `Lean.Parser.Command.variable => true
  | `Lean.Parser.Command.moduleDoc => true
  | `Lean.Parser.Command.eoi => true
  | _ => false

/-- No `set_option` is allowed in proof or spec files. -/
def allowedOption : Name → Bool := fun _ => false

def atomBad (v : String) : Bool :=
  v == "unsafe" || v == "partial" || v == "noncomputable"

def forbiddenIn (stx : Syntax) : Option String := Id.run do
  let mut stack : Array Syntax := #[stx]
  while !stack.isEmpty do
    let s := stack.back!
    stack := stack.pop
    match s with
    | .atom _ v =>
      if atomBad v then
        return some v
    | .node _ k args =>
      if k == `Lean.Parser.Term.attributes then
        return some "attribute"
      for a in args do
        stack := stack.push a
    | _ => pure ()
  return none

def checkDecl (stx : Syntax) : Option String :=
  let args := stx.getArgs
  if args.size < 2 then
    some "declaration"
  else if let some bad := forbiddenIn args[0]! then
    some bad
  else
    let k := args[1]!.getKind
    if allowedDecl k then none else some k.toString

def checkCommand (stx : Syntax) : Option String :=
  let k := stx.getKind
  if k == `Lean.Parser.Command.declaration then
    checkDecl stx
  else if k == `Lean.Parser.Command.set_option then
    if allowedOption .anonymous then none else some "set_option"
  else if allowedCommand k then
    none
  else
    some k.toString

def badComponent (s : String) : Bool :=
  s == ".." || s == "." || s.toList.any fun c =>
    c == '«' || c == '»' || c == '/' || c == '\\'

def badName (n : Name) : Bool :=
  match n with
  | .anonymous => false
  | .num p _ => badName p
  | .str p s => badComponent s || badName p

def allowedImport (n : Name) : Bool :=
  !badName n &&
    (n == `Init || n == `Spec || n == `BandDiff || n.getRoot == `Init || n.getRoot == `Band)

def findIdent (stx : Syntax) : Option Name := Id.run do
  let mut stack : Array Syntax := #[stx]
  while !stack.isEmpty do
    let s := stack.back!
    stack := stack.pop
    match s with
    | .ident _ _ n _ => return some n
    | .node _ _ args =>
      for a in args do
        stack := stack.push a
    | _ => pure ()
  return none

def headerProblems (header : Syntax) : Array String := Id.run do
  let mut errs : Array String := #[]
  let mut stack : Array Syntax := #[header]
  while !stack.isEmpty do
    let s := stack.back!
    stack := stack.pop
    let k := s.getKind
    if k == `Lean.Parser.Module.moduleTk then
      errs := errs.push "module header"
    else if k.toString == "Lean.Parser.Module." ++ "prelude" then
      errs := errs.push "header keyword"
    else if k == `Lean.Parser.Module.import then
      match findIdent s with
      | none => errs := errs.push "import without a name"
      | some n =>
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

unsafe def checkFile (env : Environment) (path : System.FilePath) : IO Bool := do
  let contents ← IO.FS.readFile path
  try
    let stx ← Parser.testParseModule env path.toString contents
    let args := stx.getArgs
    if args.size < 2 then
      IO.eprintln s!"{path}: rejected empty module"
      return false
    let mut ok := true
    for err in headerProblems args[0]! do
      IO.eprintln s!"{path}: rejected {err}"
      ok := false
    match args[1]! with
    | .node _ _ cmds =>
      for cmd in cmds do
        if let some why := checkCommand cmd then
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
    unless ← checkFile env path do
      failed := true
  if failed then
    return 1
  IO.println s!"parsed {files.size} files; commands are on the allowlist"
  return 0
