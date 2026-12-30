import Verified

namespace Verified

abbrev Result := Except String

-- Structural recursion lets the kernel reduce the source text in a proof.
private def split (separator : Char → Bool) (s : String) : List String :=
  let parts := s.toList.foldr (fun c parts =>
    if separator c then [] :: parts
    else (c :: parts.headD []) :: parts.tail) [[]]
  parts.map String.mk

def identifier (word : String) (upper : Bool := false) : Result Unit := do
  let first := word.toList.headD ' '
  unless (if upper then first.isUpper else first.isLower) &&
      word.toList.all (fun c => c.isAlphanum || c == '_') do
    throw s!"invalid name: {word}"

namespace Parser

def fieldUnit (fields : List (String × String)) (kind name : String) : Result String := do
  let some unit := fields.lookup name | throw s!"unknown {kind}: {name}"
  return unit

def quantity (m : Model) (token : String) : Result (Quantity × Option String) := do
  match split (· == '.') token with
  | ["0"] => return (.zero, none)
  | [name] => return (.value (.fact name), some (← fieldUnit m.facts "fact" name))
  | [name, side] =>
    let unit ← fieldUnit m.states "state" name
    let q ← match side with
      | "before" => pure (Quantity.value (.before name))
      | "after" => pure (Quantity.value (.after name))
      | "increase" => pure (Quantity.increase name)
      | "decrease" => pure (Quantity.decrease name)
      | _ => throw s!"unknown measure: {side}"
    return (q, some unit)
  | _ => throw s!"invalid expression: {token}"

private def summands : List String → Result (List String)
  | [name] => pure [name]
  | name :: "+" :: rest => return name :: (← summands rest)
  | _ => throw "expected a sum of state names"

def law (m : Model) (tokens : List String) : Result Law := do
  match tokens with
  | "conserve" :: rest =>
    let fields ← summands rest
    let units ← fields.mapM (fieldUnit m.states "state")
    unless units.all (fun u => some u == units.head?) do throw "incompatible units"
    return .conserve fields
  | [lhs, op, rhs] =>
    let (a, u) ← quantity m lhs
    let (b, v) ← quantity m rhs
    if u.isSome && v.isSome && u != v then throw "incompatible units"
    match op with
    | "=" => return .equal a b
    | ">" => return .greater a b
    | _ => throw s!"unknown comparison: {op}"
  | _ => throw "invalid expression"

def declaration (m : Model) (line : List String) : Result Model := do
  match line with
  | "law" :: name :: ":" :: tokens =>
    identifier name
    if m.laws.any (fun p => p.1 == name) then throw s!"duplicate law: {name}"
    let condition ← law m tokens
    return { m with laws := m.laws ++ [(name, condition)] }
  | [kind, name, ":", unit] =>
    identifier name
    if kind == "fact" && name == "conserve" then throw "reserved name: conserve"
    identifier unit true
    if (m.facts ++ m.states).any (fun p => p.1 == name) then throw s!"duplicate field: {name}"
    match kind with
    | "fact" => return { m with facts := m.facts ++ [(name, unit)] }
    | "state" => return { m with states := m.states ++ [(name, unit)] }
    | _ => throw s!"unknown declaration: {kind}"
  | _ => throw "expected a fact, state or law"

end Parser

private def tokens (line : String) : List String :=
  (split Char.isWhitespace line).filter (fun word => word != "")

def lines (text : String) : List (List String) :=
  ((split (· == '\n') text).map tokens).filter (fun line => !line.isEmpty)

def parse (text : String) : Result Model := do
  let ["domain", name, "{"] :: rest := lines text | throw "expected domain Name {"
  identifier name true
  let ["}"] :: body := rest.reverse | throw "expected closing brace"
  let m ← body.reverse.foldlM Parser.declaration ⟨name, [], [], []⟩
  if m.states.isEmpty || m.laws.isEmpty then throw "expected state and law declarations"
  return m

def satisfies (text : String) (env : Env) : Prop :=
  match parse text with
  | .ok m => m.holds env
  | .error _ => False

def run (text : String) (env : Env) : Bool :=
  match parse text with
  | .ok m => (compile m).all (Test.run env)
  | .error _ => false

theorem run_correct (text : String) (env : Env) :
    run text env = true ↔ satisfies text env := by
  unfold run satisfies
  cases parse text with
  | error => simp
  | ok m => exact compile_correct m env

end Verified
