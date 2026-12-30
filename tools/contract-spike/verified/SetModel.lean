import Language

-- Experimental set laws. The proofs for quantities do not cover these laws.
namespace SetModel
open Verified

inductive Operation where
  | union | intersection | difference

structure Expression where
  left : String
  op : Operation
  right : String
  entity : String

structure Model where
  name : String
  sets : List (String × String) := []
  definitions : List (String × Expression) := []
  laws : List (String × String × Expression) := []

private def entityOf (m : Model) (name : String) : Result String := do
  if let some entity := m.sets.lookup name then return entity
  if let some expr := m.definitions.lookup name then return expr.entity
  throw s!"unknown set: {name}"

private def fresh (m : Model) (name : String) : Result Unit := do
  identifier name
  if (m.sets.lookup name).isSome || (m.definitions.lookup name).isSome then
    throw s!"duplicate set: {name}"

private def expression (m : Model) (a op b : String) : Result Expression := do
  let entity ← entityOf m a
  unless (← entityOf m b) == entity do throw s!"incompatible sets: {a} and {b}"
  let operation ← match op with
    | "|" => pure Operation.union
    | "&" => pure Operation.intersection
    | "-" => pure Operation.difference
    | _ => throw s!"unknown set operation: {op}"
  return ⟨a, operation, b, entity⟩

private def declaration (m : Model) (line : List String) : Result Model := do
  match line with
  | ["set", name, ":", entity] =>
    fresh m name
    identifier entity true
    return { m with sets := m.sets ++ [(name, entity)] }
  | ["let", name, "=", a, op, b] =>
    fresh m name
    let expr ← expression m a op b
    return { m with definitions := m.definitions ++ [(name, expr)] }
  | ["law", label, ":", name, "=", a, op, b] =>
    identifier label
    if (m.laws.lookup label).isSome then throw s!"duplicate law: {label}"
    let some entity := m.sets.lookup name | throw s!"expected an observed set: {name}"
    let expr ← expression m a op b
    unless entity == expr.entity do throw s!"incompatible sets in {label}"
    return { m with laws := m.laws ++ [(label, name, expr)] }
  | _ => throw s!"invalid set declaration: {String.intercalate " " line}"

def parse (text : String) : Result Model := do
  let ["domain", name, "{"] :: rest := lines text | throw "expected domain Name {"
  identifier name true
  let ["}"] :: body := rest.reverse | throw "expected closing brace"
  let m ← body.reverse.foldlM declaration { name }
  if m.laws.isEmpty then throw "expected at least one set law"
  return m

end SetModel
