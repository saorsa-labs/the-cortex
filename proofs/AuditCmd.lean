import Band
import BandDiff
import TrialWatch
import Lean
import Lean.Compiler.ImplementedByAttr
import Lean.Compiler.ExternAttr

open Lean Elab Command

/-- A module of this Lake package. Imported libraries are not included. -/
def packageModule (env : Environment) (idx : ModuleIdx) : Bool :=
  let m := env.header.moduleNames[idx]!
  m == `Band || m == `BandDiff || m == `TrialWatch || m.getRoot == `Band || m.getRoot == `TrialWatch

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

/-- `T.ctorIdx._impl` is the code generator's tag read for an inductive `T`
    with more than one constructor. Lean marks that definition unsafe and
    installs it with `implemented_by` on the safe `T.ctorIdx`. A hand-written
    declaration with the same suffix is not one. -/
def genuineCtorIdxImpl (env : Environment) (n : Name) : Bool :=
  match n with
  | .str ctor "_impl" =>
    match ctor with
    | .str ind "ctorIdx" =>
      match env.find? ind with
      | some info => info.isInductive && !info.isUnsafe
      | none => false
    | _ => false
  | _ => false

/-- `implemented_by` is rejected except for the compiler's `T.ctorIdx` edge. -/
def compilerCtorIdxImpl (env : Environment) (n : Name) : Bool :=
  match Compiler.getImplementedBy? env n with
  | some impl => genuineCtorIdxImpl env impl && n == impl.getPrefix
  | none => false

/-- Walk every constant defined in this package. A compiler `_unsafe_rec`
    auxiliary is exempt from the `unsafe` and `partial` flags the compiler
    sets on it, and is still checked for axioms, opacity, `implemented_by`,
    and `extern`. `T.ctorIdx._impl` is exempt from the unsafe flag, and the
    `implemented_by` edge from `T.ctorIdx` to that impl is the one compiler
    edge this audit allows. Both declarations are still checked for axioms. -/
elab "#audit_band" : command => do
  let env ← getEnv
  let entries := env.constants.toList.filter fun (n, _) => inPackage env n
  if entries.isEmpty then
    throwError "no package constants"
  for (n, info) in entries do
    let auxiliary := genuineUnsafeRec env n info || genuineCtorIdxImpl env n
    if info.isUnsafe && !auxiliary then
      throwError "unsafe declaration {n}"
    if info.isPartial && !auxiliary then
      throwError "partial declaration {n}"
    if info matches .opaqueInfo _ then
      throwError "opaque declaration {n}"
    if info matches .axiomInfo _ then
      throwError "axiom declaration {n}"
    if (Compiler.getImplementedBy? env n).isSome && !compilerCtorIdxImpl env n then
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
