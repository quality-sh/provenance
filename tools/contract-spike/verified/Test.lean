-- These checks exercise the generated module. They do not approve product behaviour.
import Settlement
import Dispatch
import Inventory
import Intent
import Safety

open Settlement

-- A derived obligation, independent of the compiler correctness proof.
theorem recipient_credit (f : Facts) (a b : State) (h : check f a b = true) :
    b.recipientBalance = a.recipientBalance + f.amount := by
  simp [check] at h
  omega

example : check ⟨4⟩ ⟨7, 3⟩ ⟨3, 7⟩ = true := by decide
example : check ⟨4⟩ ⟨7, 3⟩ ⟨3, 6⟩ = false := by decide
example : check ⟨0⟩ ⟨7, 3⟩ ⟨7, 3⟩ = false := by decide
example : check ⟨1⟩ ⟨0, 1⟩ ⟨1, 0⟩ = false := by decide
example : Dispatch.check ⟨3⟩ ⟨6, 1, 2⟩ ⟨3, 4, 2⟩ = true := by decide
example : Dispatch.check ⟨3⟩ ⟨6, 1, 2⟩ ⟨3, 5, 1⟩ = false := by decide
example : Inventory.check {} ⟨0⟩ ⟨1⟩ = true := by decide

-- The quantified inputs come from the declaration, independently of the emitter.
example (e : Verified.Env) :
    check ⟨e (.fact "amount")⟩
      ⟨e (.before "senderBalance"), e (.before "recipientBalance")⟩
      ⟨e (.after "senderBalance"), e (.after "recipientBalance")⟩ = true ↔
      Verified.satisfies Settlement.source e :=
  Settlement.correct e

#print axioms Verified.compile_correct
#print axioms Settlement.correct
#print axioms Dispatch.correct
#print axioms Intent.model_exact
#print axioms Safety.parse_safe
#print axioms Safety.declared_inputs_only
#print axioms recipient_credit
