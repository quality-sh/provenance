import SetModel

namespace RustTarget
open SetModel

-- Escape literal underscores so that aB and a_b have different names.
private def snake (name : String) : String :=
  name.toList.foldl (fun s c =>
    if c.isUpper then (s.push '_').push c.toLower
    else if c == '_' then s ++ "__"
    else s.push c) ""

private def field (name : String) := "set_" ++ snake name
private def row (name : String) := "row" ++ snake name
private def input (name : String) := "rows" ++ snake name

private def record (r : Rows) : String :=
  let category := r.category.capitalize
  let id := if r.owner == r.name then "Id" else s!"super::{row r.owner}::Id"
  let key := if r.owner == r.name then [
    "    #[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]",
    "    pub struct Id(pub String);", ""
  ] else []
  let variants := String.intercalate ", " (r.values.map String.capitalize)
  let cases := r.values.map fun v => s!"                \"{v}\" => Ok(Self::{v.capitalize}),"
  String.intercalate "\n" ([s!"pub mod {row r.name} " ++ "{"] ++ key ++ [
    "    #[derive(Clone, Copy, Debug, Eq, PartialEq)]",
    s!"    pub enum {category} " ++ "{ " ++ variants ++ " }", "",
    s!"    impl std::str::FromStr for {category} " ++ "{",
    "        type Err = String;",
    "        fn from_str(value: &str) -> Result<Self, String> {",
    "            match value {"
  ] ++ cases ++ [
    "                _ => Err(format!(\"unknown " ++ r.name ++ "." ++ r.category ++ ": {value}\")),",
    "            }", "        }", "    }", "",
    "    pub struct Row {",
    s!"        pub {snake r.key}: {id},",
    s!"        pub {snake r.category}: {category},",
    "    }", "}", ""
  ])

private def uniqueKeys (r : Rows) : String :=
  let key := "item." ++ snake r.key
  String.intercalate "\n" [
    "    let mut seen = BTreeSet::new();",
    s!"    for item in &observed.{input r.name} " ++ "{",
    s!"        if !seen.insert(&{key}) " ++ "{",
    "            return Err(format!(\"duplicate " ++ r.path ++ ": {}\", " ++ key ++ ".0));",
    "        }", "    }", ""]

private def selection (r : Rows) (values : List String) : String :=
  let choices := values.map fun v => s!"{row r.name}::{r.category.capitalize}::{v.capitalize}"
  let pattern := String.intercalate " | " choices
  let condition := if values.isEmpty then "" else
    s!"\n        .filter(|item| matches!(item.{snake r.category}, {pattern}))"
  s!"observed.{input r.name}.iter(){condition}" ++
    s!"\n        .map(|item| item.{snake r.key}.clone()).collect::<BTreeSet<_>>()"

private def expression (expr : Expression) : String :=
  match expr.term with
  | .select r values => selection r values
  | .combine a operation b =>
    let op := match operation with
      | .union => "|"
      | .intersection => "&"
      | .difference => "-"
    s!"{field a} {op} {field b}"

private def compare (label name : String) (expr : Expression) : String :=
  let actual := field name
  String.intercalate "\n" [
    s!"    let expected = {expression expr};",
    s!"    differences.extend(expected.difference({actual})",
    s!"        .map(|id| (\"{label}\", \"missing\", id.0.clone())));",
    s!"    differences.extend({actual}.difference(&expected)",
    s!"        .map(|id| (\"{label}\", \"unexpected\", id.0.clone())));"]

def render (m : Model) : String :=
  let rows := m.rows.map fun r => s!"    pub {input r.name}: Vec<{row r.name}::Row>,"
  let keys := (m.rows.filter (fun r => r.name == r.owner)).map uniqueKeys
  let fields := m.sets.map fun (name, owner) => s!"    pub {field name}: BTreeSet<{row owner}::Id>,"
  let inputs := m.sets.map fun (name, _) => s!"    let {field name} = &observed.{field name};"
  let defs := m.definitions.map fun (name, expr) =>
    s!"    let {field name} = &({expression expr});"
  let laws := m.laws.map fun (label, name, expr) => compare label name expr
  String.intercalate "\n" ([
    s!"// Generated from {m.name}.domain.",
    "use std::collections::BTreeSet;",
    "pub type Difference = (&'static str, &'static str, String);", ""
  ] ++ m.rows.map record ++ [
    "pub struct Observations {"
  ] ++ rows ++ fields ++ [
    "}", "",
    "pub fn check(observed: &Observations) -> Result<Vec<Difference>, String> {",
    "    let mut differences = Vec::new();"
  ] ++ keys ++ inputs ++ defs ++ laws ++ ["    Ok(differences)", "}", ""])

end RustTarget
