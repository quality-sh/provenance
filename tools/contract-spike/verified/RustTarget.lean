import SetModel

namespace RustTarget
open SetModel

-- Escape literal underscores so that aB and a_b have different names.
private def field (name : String) : String :=
  name.toList.foldl (fun s c =>
    if c.isUpper then (s.push '_').push c.toLower
    else if c == '_' then s ++ "__"
    else s.push c) "set_"

private def expression (expr : Expression) : String :=
  let op := match expr.op with
    | .union => "|"
    | .intersection => "&"
    | .difference => "-"
  s!"{field expr.left} {op} {field expr.right}"

def render (m : Model) : String :=
  let fields := m.sets.map fun (name, _) => s!"    pub {field name}: Ids,"
  let inputs := m.sets.map fun (name, _) => s!"    let {field name} = &observed.{field name};"
  let defs := m.definitions.map fun (name, expr) =>
    s!"    let {field name} = &({expression expr});"
  let laws := m.laws.map fun (label, name, expr) =>
    s!"    compare(\"{label}\", {field name}, {expression expr});"
  String.intercalate "\n" ([
    s!"// Generated from {m.name}.domain.",
    "type Ids = std::collections::BTreeSet<String>;",
    "pub type Difference = (&'static str, &'static str, String);", "",
    "pub struct Observations {"
  ] ++ fields ++ [
    "}", "",
    "pub fn check(observed: &Observations) -> Vec<Difference> {",
    "    let mut differences = Vec::new();",
    "    let mut compare = |law: &'static str, actual: &Ids, expected: Ids| {",
    "        differences.extend(expected.difference(actual).map(|id| (law, \"missing\", id.clone())));",
    "        differences.extend(actual.difference(&expected).map(|id| (law, \"unexpected\", id.clone())));",
    "    };", ""
  ] ++ inputs ++ defs ++ laws ++ ["    differences", "}", ""])

end RustTarget
