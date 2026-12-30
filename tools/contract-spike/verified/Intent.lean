import Language

namespace Intent
open Verified

-- State the required relationships without evaluating a change by subtraction.
def represents (e : Env) (q : Quantity) (x : Int) : Prop :=
  match q with
  | .zero => x = 0
  | .value s => x = e s
  | .increase n => (e (.before n) : Int) + x = e (.after n)
  | .decrease n => (e (.after n) : Int) + x = e (.before n)

def permits (e : Env) : Law → Prop
  | .equal a b => ∃ x, represents e a x ∧ represents e b x
  | .greater a b => ∃ x y, represents e a x ∧ represents e b y ∧ y + 1 ≤ x
  | .conserve ns =>
    (ns.map fun n => e (.before n)).sum = (ns.map fun n => e (.after n)).sum

theorem quantity_exact (e : Env) (q : Quantity) (x : Int) :
    represents e q x ↔ x = q.meaning e := by
  cases q <;> simp only [represents, Quantity.meaning] <;> omega

private theorem total_exact (e : Env) (side : String → Slot) (ns : List String) :
    total e side ns = ((ns.map fun n => e (side n)).sum : Nat) := by
  induction ns with
  | nil => rfl
  | cons n ns ih =>
    unfold total at *
    simp only [List.map_cons, List.sum_cons, ih, Int.natCast_add]

theorem law_exact (e : Env) (law : Law) : law.holds e ↔ permits e law := by
  cases law <;> simp [Law.holds, permits, quantity_exact, total_exact] <;> omega

-- Agreement is required for every model, even one with contradictory laws.
theorem model_exact (m : Model) (e : Env) :
    (compile m).all (Test.run e) = true ↔ ∀ entry ∈ m.laws, permits e entry.2 := by
  rw [compile_correct]
  simp only [Model.holds, law_exact]

end Intent
