namespace Verified

inductive Slot where
  | fact (name : String)
  | before (name : String)
  | after (name : String)

abbrev Env := Slot → Nat

inductive Quantity where
  | zero
  | value (slot : Slot)
  | increase (field : String)
  | decrease (field : String)

inductive Law where
  | equal (lhs rhs : Quantity)
  | greater (lhs rhs : Quantity)
  | conserve (fields : List String)

structure Model where
  name : String
  facts : List (String × String)
  states : List (String × String)
  laws : List (String × Law)

-- Meaning of a declaration. Stored quantities are natural numbers.
-- A change can be negative, including when the state holds zero.
def Quantity.meaning (env : Env) : Quantity → Int
  | .zero => 0
  | .value s => env s
  | .increase n => (env (.after n) : Int) - env (.before n)
  | .decrease n => (env (.before n) : Int) - env (.after n)

def total (env : Env) (side : String → Slot) (fields : List String) : Int :=
  (fields.map fun n => (env (side n) : Int)).sum

def Law.holds (env : Env) : Law → Prop
  | .equal a b => a.meaning env = b.meaning env
  | .greater a b => a.meaning env > b.meaning env
  | .conserve fields => total env .before fields = total env .after fields

def Model.holds (m : Model) (env : Env) : Prop :=
  ∀ entry ∈ m.laws, entry.2.holds env

-- Target-independent code. Conservation becomes a sum of signed changes.
inductive Term where
  | zero
  | read (slot : Slot)
  | add (a b : Term)
  | sub (a b : Term)

inductive Test where
  | eq (a b : Term)
  | gt (a b : Term)

def Term.eval (env : Env) : Term → Int
  | .zero => 0
  | .read slot => env slot
  | .add a b => a.eval env + b.eval env
  | .sub a b => a.eval env - b.eval env

def Test.run (env : Env) : Test → Bool
  | .eq a b => decide (a.eval env = b.eval env)
  | .gt a b => decide (a.eval env > b.eval env)

def lower : Quantity → Term
  | .zero => .zero
  | .value s => .read s
  | .increase n => .sub (.read (.after n)) (.read (.before n))
  | .decrease n => .sub (.read (.before n)) (.read (.after n))

def net : List String → Term
  | [] => .zero
  | n :: ns => .add (lower (.increase n)) (net ns)

def compileLaw : Law → Test
  | .equal a b => .eq (lower a) (lower b)
  | .greater a b => .gt (lower a) (lower b)
  | .conserve fields => .eq (net fields) .zero

def compile (m : Model) : List Test := m.laws.map (fun entry => compileLaw entry.2)

theorem lower_correct (env : Env) (q : Quantity) :
    (lower q).eval env = q.meaning env := by
  cases q <;> rfl

theorem net_correct (env : Env) (ns : List String) :
    (net ns).eval env = total env .after ns - total env .before ns := by
  induction ns with
  | nil => simp [net, Term.eval, total]
  | cons n ns ih =>
    simp only [net, Term.eval, ih, lower_correct, Quantity.meaning, total, List.map_cons, List.sum_cons]
    omega

theorem law_correct (env : Env) (law : Law) :
    (compileLaw law).run env = true ↔ law.holds env := by
  cases law <;> simp [compileLaw, Test.run, lower_correct, net_correct, Term.eval, Law.holds]
  omega

theorem compile_correct (m : Model) (env : Env) :
    (compile m).all (Test.run env) = true ↔ m.holds env := by
  simp [compile, List.all_eq_true, law_correct, Model.holds]

end Verified
