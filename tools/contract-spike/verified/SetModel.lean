import Language

-- Experimental set laws. The proofs for quantities do not cover these laws.
namespace SetModel
open Verified

inductive Operation where
  | union | intersection | difference

-- An entity owns its key. A relation can cite a key that has no entity.
structure Rows where
  name : String
  key : String
  owner : String
  category : String
  values : List String

def Rows.path (r : Rows) : String := r.name ++ "." ++ r.key

inductive Term where
  | combine (left : String) (op : Operation) (right : String)
  | select (rows : Rows) (values : List String)

structure Expression where
  term : Term
  entity : String

structure Model where
  name : String
  rows : List Rows := []
  sets : List (String × String) := []
  definitions : List (String × Expression) := []
  laws : List (String × String × Expression) := []

private def identityOwner (m : Model) (path : String) : Result String := do
  let some r := m.rows.find? (fun r => r.name == r.owner && r.path == path)
    | throw s!"unknown identity: {path}"
  return r.owner

private def alternatives : List String → Result (List String)
  | [value] => do
    identifier value
    return [value]
  | value :: "|" :: rest => do
    identifier value
    let tail ← alternatives rest
    if tail.contains value then throw s!"duplicate value: {value}"
    return value :: tail
  | _ => throw "expected values separated by |"

private def addRows (m : Model) (kind name : String)
    (identity classification : List String) : Result Model := do
  identifier name true
  if m.rows.any (·.name == name) then throw s!"duplicate declaration: {name}"
  let (key, owner) ← match kind, identity with
    | "entity", ["key", key] => pure (key, name)
    | "relation", [key, ":", path] => do pure (key, ← identityOwner m path)
    | _, _ => throw "expected an entity key or relation reference"
  identifier key
  let category :: ":" :: words := classification | throw "expected a categorical field"
  identifier category
  if category == key then throw s!"duplicate field: {key}"
  let values ← alternatives words
  return { m with rows := m.rows ++ [⟨name, key, owner, category, values⟩] }

private def entityOf (m : Model) (name : String) : Result String := do
  if let some entity := m.sets.lookup name then return entity
  if let some expr := m.definitions.lookup name then return expr.entity
  throw s!"unknown set: {name}"

private def fresh (m : Model) (name : String) : Result Unit := do
  identifier name
  if (m.sets.lookup name).isSome || (m.definitions.lookup name).isSome then
    throw s!"duplicate set: {name}"

private def combine (m : Model) (a op b : String) : Result Expression := do
  let entity ← entityOf m a
  unless (← entityOf m b) == entity do throw s!"incompatible sets: {a} and {b}"
  let operation ← match op with
    | "|" => pure Operation.union
    | "&" => pure Operation.intersection
    | "-" => pure Operation.difference
    | _ => throw s!"unknown set operation: {op}"
  return ⟨.combine a operation b, entity⟩

private def expression (m : Model) (words : List String) : Result Expression := do
  if let [a, op, b] := words then return ← combine m a op b
  let path :: rest := words | throw "expected an expression"
  let some rows := m.rows.find? (·.path == path) | throw s!"unknown projection: {path}"
  if rest.isEmpty then return ⟨.select rows [], rows.owner⟩
  let "where" :: field :: "=" :: choices := rest | throw "expected where field = value"
  unless field == rows.category do throw s!"unknown field: {rows.name}.{field}"
  let values ← alternatives choices
  for value in values do
    unless rows.values.contains value do throw s!"unknown value: {value}"
  return ⟨.select rows values, rows.owner⟩

private def declaration (m : Model) (line : List String) : Result Model := do
  match line with
  | ["set", name, ":", path] =>
    fresh m name
    let entity ← identityOwner m path
    return { m with sets := m.sets ++ [(name, entity)] }
  | "let" :: name :: "=" :: words =>
    fresh m name
    let expr ← expression m words
    return { m with definitions := m.definitions ++ [(name, expr)] }
  | "law" :: label :: ":" :: name :: "=" :: words =>
    identifier label
    if (m.laws.lookup label).isSome then throw s!"duplicate law: {label}"
    let some entity := m.sets.lookup name | throw s!"expected an observed set: {name}"
    let expr ← expression m words
    unless entity == expr.entity do throw s!"incompatible sets in {label}"
    return { m with laws := m.laws ++ [(label, name, expr)] }
  | _ => throw s!"invalid set declaration: {String.intercalate " " line}"

private def declarations (m : Model) : List (List String) → Result Model
  | [] => pure m
  | [kind, name, "{"] :: key :: category :: ["}"] :: rest => do
    declarations (← addRows m kind name key category) rest
  | line :: rest => do declarations (← declaration m line) rest

def parse (text : String) : Result Model := do
  let ["domain", name, "{"] :: rest := lines text | throw "expected domain Name {"
  identifier name true
  let ["}"] :: body := rest.reverse | throw "expected closing brace"
  let m ← declarations { name } body.reverse
  if m.laws.isEmpty then throw "expected at least one set law"
  return m

end SetModel
