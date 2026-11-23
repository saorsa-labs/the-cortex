import Band
import BandDiff
import Weights
import Lean
import Lean.Compiler.ImplementedByAttr
import Lean.Compiler.ExternAttr

open Lean Elab Command

/-- A module of this Lake package. Imported libraries are not included.
    `Weights.Checker` is covered by the `Weights` root. -/
def packageModule (env : Environment) (idx : ModuleIdx) : Bool :=
  let m := env.header.moduleNames[idx]!
  m == `Band || m == `BandDiff || m.getRoot == `Band
    || m == `Weights || m == `Weights.Checker || m == `WeightsDiff || m == `CheckDiff
    || m.getRoot == `Weights

def inPackage (env : Environment) (n : Name) : Bool :=
  match env.getModuleIdxFor? n with
  | some idx => packageModule env idx
  | none => false

/-- Compiler auxiliary `parent._unsafe_rec` of a safe, non-partial parent.
    A hand-written declaration with that suffix and no such parent is not one. -/
def genuineUnsafeRec (env : Environment) (n : Name) (info : ConstantInfo) : Bool :=
  match Compiler.isUnsafeRecName? n with
  | some parent =>
    match env.find? parent with
    | some parentInfo =>
      !parentInfo.isUnsafe && !parentInfo.isPartial && (info matches .defnInfo _)
    | none => false
  | none => false

/-- Compiler `Inductive.ctorIdx`, implemented by `Inductive.ctorIdx._impl`.
    The parent must be an inductive. A hand-written `implemented_by` is not one. -/
def genuineCtorIdx (env : Environment) (n : Name) : Bool :=
  match n with
  | Name.str parent suffix =>
    if suffix != "ctorIdx" then
      false
    else
      match Compiler.getImplementedBy? env n with
      | none => false
      | some impl =>
        if impl != Name.str n "_impl" then
          false
        else
          match env.find? parent with
          | none => false
          | some parentInfo => (parentInfo matches .inductInfo _)
  | Name.anonymous => false
  | Name.num _ _ => false

/-- Compiler body `Inductive.ctorIdx._impl` of an inductive. -/
def genuineCtorIdxImpl (env : Environment) (n : Name) (info : ConstantInfo) : Bool :=
  if !(info matches .defnInfo _) then
    false
  else
    match n with
    | Name.str ctor suffix =>
      if suffix != "_impl" then
        false
      else
        match ctor with
        | Name.str parent ctorSuffix =>
          if ctorSuffix != "ctorIdx" then
            false
          else
            match env.find? parent with
            | none => false
            | some parentInfo => (parentInfo matches .inductInfo _)
        | Name.anonymous => false
        | Name.num _ _ => false
    | Name.anonymous => false
    | Name.num _ _ => false

/-- Walk every constant defined in this package. A compiler `_unsafe_rec`
    auxiliary is exempt from the `unsafe` and `partial` flags the compiler
    sets on it, and is still checked for axioms, opacity, `implemented_by`,
    and `extern`. -/
elab "#audit_band" : command => do
  let env ← getEnv
  let entries := env.constants.toList.filter fun (n, _) => inPackage env n
  if entries.isEmpty then
    throwError "no package constants"
  for (n, info) in entries do
    let auxiliary := genuineUnsafeRec env n info || genuineCtorIdxImpl env n info
    if info.isUnsafe && !auxiliary then
      throwError "unsafe declaration {n}"
    if info.isPartial && !auxiliary then
      throwError "partial declaration {n}"
    if info matches .opaqueInfo _ then
      throwError "opaque declaration {n}"
    if info matches .axiomInfo _ then
      throwError "axiom declaration {n}"
    if (Compiler.getImplementedBy? env n).isSome && !genuineCtorIdx env n then
      throwError "implemented_by declaration {n}"
    if isExtern env n then
      throwError "extern declaration {n}"
  let names := (entries.map (·.1)).toArray.qsort fun a b => a.toString < b.toString
  for n in names do
    let axs ← collectAxioms n
    let bad := axs.filter fun a =>
      a != `propext && a != `Classical.choice && a != `Quot.sound
    if !bad.isEmpty then
      throwError "{n} uses {bad}"
    let rendered := ", ".intercalate (axs.toList.map (·.toString))
    if rendered.isEmpty then
      IO.println s!"'{n}' does not depend on any axioms"
    else
      IO.println s!"'{n}' depends on axioms: [{rendered}]"

#audit_band
