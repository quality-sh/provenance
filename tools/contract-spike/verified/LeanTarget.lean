import Verified

namespace LeanTarget
open Verified

private def record (name : String) (fields : List (String × String)) : String :=
  let lines := fields.map fun (field, unit) => s!"  «{field}» : Nat  -- {unit}"
  String.intercalate "\n" (s!"structure {name} where" :: lines)

private def projection : Slot → String
  | .fact n => s!"facts.«{n}»"
  | .before n => s!"initial.«{n}»"
  | .after n => s!"final.«{n}»"

private def inputs (side : String) (fields : List (String × String)) : String :=
  let entries := fields.map fun (n, _) => s!"«{n}» := env (.{side} \"{n}\")"
  "      { " ++ String.intercalate ", " entries ++ " }"

private def term : Term → String
  | .zero => "(0 : Int)"
  | .read s => s!"({projection s} : Int)"
  | .add a b => s!"({term a} + {term b})"
  | .sub a b => s!"({term a} - {term b})"

private def condition : Test → String
  | .eq a b => s!"decide ({term a} = {term b})"
  | .gt a b => s!"decide ({term a} > {term b})"

def render (m : Model) : String :=
  let checks := m.laws.zip (compile m) |>.map fun ((label, _), test) =>
    s!"    -- {label}\n    {condition test}"
  let facts := if m.facts.isEmpty then "_facts" else "facts"
  String.intercalate "\n" [
    "import Language", "",
    s!"namespace {m.name}", "",
    record "Facts" m.facts, "", record "State" m.states, "",
    s!"def check ({facts} : Facts) (initial final : State) : Bool :=",
    "  [", String.intercalate ",\n" checks, "  ].all id", "",
    s!"def source := include_str \"../models/{m.name}.domain\"", "",
    "set_option maxRecDepth 8192 in",
    "set_option maxHeartbeats 2000000 in",
    "theorem correct (env : Verified.Env) :",
    "    check", inputs "fact" m.facts, inputs "before" m.states,
    inputs "after" m.states ++ " = true ↔",
    "    Verified.satisfies source env := by",
    "  rw [← Verified.run_correct]",
    "  rfl", "",
    s!"end {m.name}", ""]

end LeanTarget
