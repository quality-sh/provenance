import SetModel

namespace PythonTarget
open SetModel

private def expression (expr : Expression) : String :=
  let op := match expr.op with
    | .union => "|"
    | .intersection => "&"
    | .difference => "-"
  s!"sets['{expr.left}'] {op} sets['{expr.right}']"

def render (m : Model) : String :=
  let fields := m.sets.map fun (name, _) => s!"'{name}'"
  let defs := m.definitions.map fun (name, expr) =>
    s!"    sets['{name}'] = {expression expr}"
  let laws := m.laws.map fun (label, name, expr) =>
    s!"    compare('{label}', sets['{name}'], {expression expr})"
  String.intercalate "\n" ([
    s!"# Generated from {m.name}.domain. Experimental set checks.",
    "", "def check(observed):", "    sets = {}",
    s!"    for name in [{String.intercalate ", " fields}]:",
    "        if not isinstance(observed[name], (set, frozenset)):",
    "            raise TypeError(f'expected a set: {name}')",
    "        sets[name] = observed[name]",
    "    differences = []", "",
    "    def compare(law, actual, expected):",
    "        differences.extend((law, 'missing', x) for x in sorted(expected - actual))",
    "        differences.extend((law, 'unexpected', x) for x in sorted(actual - expected))", ""
  ] ++ defs ++ laws ++ ["    return differences", ""])

end PythonTarget
