import Band
import Lean

open Lean Elab Command

def isProjectConst (n : Name) : Bool :=
  n.components.contains `Band

/-- Walk every constant whose name mentions the Band namespace, reject
    unsafe, partial, opaque and axiom declarations, and print the axioms
    each constant uses. -/
elab "#audit_band" : command => do
  let env ← getEnv
  -- `_unsafe_rec` is the compiler's code-generation auxiliary for recursion,
  -- not a declaration written with `unsafe`.
  let entries := env.constants.toList.filter fun (n, _) =>
    isProjectConst n && !n.toString.endsWith "_unsafe_rec"
  for (n, info) in entries do
    if info.isUnsafe then
      throwError "unsafe declaration {n}"
    if info.isPartial then
      throwError "partial declaration {n}"
    if info matches .opaqueInfo _ then
      throwError "opaque declaration {n}"
    if info matches .axiomInfo _ then
      throwError "axiom declaration {n}"
  let names := (entries.map (·.1)).toArray.qsort fun a b => a.toString < b.toString
  if names.isEmpty then
    throwError "no Band constants"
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
