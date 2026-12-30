import Language

namespace Safety
open Verified Verified.Parser

-- Membership in the declarations defines the typing relation. Zero can
-- have any unit. Every other quantity must have a source of that unit.
def HasUnit (m : Model) (u : String) : Quantity → Prop
  | .zero => True
  | .value (.fact n) => (n, u) ∈ m.facts
  | .value (.before n) | .value (.after n) | .increase n | .decrease n =>
    (n, u) ∈ m.states

def Typed (m : Model) : Law → Prop
  | .equal a b | .greater a b => ∃ u, HasUnit m u a ∧ HasUnit m u b
  | .conserve ns => ∃ u, ∀ n ∈ ns, (n, u) ∈ m.states

structure Safe (m : Model) : Prop where
  fields : ((m.facts ++ m.states).map Prod.fst).Nodup
  labels : (m.laws.map Prod.fst).Nodup
  laws : ∀ entry ∈ m.laws, Typed m entry.2

private theorem bind_ok {α β : Type} (x : Result α) (f : α → Result β) (b : β) :
    (x >>= f) = .ok b ↔ ∃ a, x = .ok a ∧ f a = .ok b := by
  cases x <;> simp [Bind.bind, Except.bind]

private theorem pure_ok {α : Type} (a b : α) :
    (pure a : Result α) = .ok b ↔ a = b := (Except.ok.injEq _ _).to_iff

private theorem throw_ne {α : Type} (msg : String) (a : α) :
    (throw msg : Result α) ≠ .ok a := by intro h; cases h

private theorem lookup_sound {fields kind name u}
    (h : fieldUnit fields kind name = .ok u) : (name, u) ∈ fields := by
  unfold fieldUnit at h
  split at h <;> simp [pure_ok, throw_ne] at h
  rename_i found
  obtain ⟨xs, ys, rfl, _⟩ := List.lookup_eq_some_iff.mp found
  subst u
  simp

private theorem quantity_sound {m token q inferred}
    (h : quantity m token = .ok (q, inferred)) :
    ∀ u, inferred = none ∨ inferred = some u → HasUnit m u q := by
  unfold quantity at h
  split at h <;> simp [-bind_pure_comp, bind_ok, pure_ok, throw_ne] at h
  · obtain ⟨rfl, rfl⟩ := h
    simp [HasUnit]
  · obtain ⟨unit, found, rfl, rfl⟩ := h
    simpa [HasUnit] using lookup_sound found
  · obtain ⟨unit, found, h⟩ := h
    split at h <;> simp [-bind_pure_comp, bind_ok, pure_ok, throw_ne] at h
    all_goals
      obtain ⟨rfl, rfl⟩ := h
      simpa [HasUnit] using lookup_sound found

private theorem summands_sound {fields} {ns units : List String}
    (h : ns.mapM (fieldUnit fields "state") = .ok units) :
    ∀ n ∈ ns, ∃ u ∈ units, (n, u) ∈ fields := by
  induction ns generalizing units with
  | nil => simp
  | cons n ns ih =>
    simp only [List.mapM_cons, bind_ok, pure_ok] at h
    obtain ⟨u, found, us, rest, rfl⟩ := h
    intro k member
    rcases List.mem_cons.mp member with rfl | tail
    · exact ⟨u, by simp, lookup_sound found⟩
    · obtain ⟨v, inside, pair⟩ := ih rest k tail
      exact ⟨v, List.mem_cons_of_mem _ inside, pair⟩

theorem law_sound {m tokens rule} (h : law m tokens = .ok rule) : Typed m rule := by
  unfold law at h
  split at h <;> simp [-bind_pure_comp, bind_ok, throw_ne] at h
  · obtain ⟨ns, _, units, found, h⟩ := h
    split at h <;> simp [-bind_pure_comp, bind_ok, pure_ok, throw_ne] at h
    subst rule
    rename_i same
    refine ⟨units.head?.getD "", ?_⟩
    intro n member
    obtain ⟨u, inside, pair⟩ := summands_sound found n member
    rw [← same u inside]
    exact pair
  · obtain ⟨a, u, ha, b, v, hb, h⟩ := h
    split at h
    · simp [bind_ok, throw_ne] at h
    rename_i compatible
    have common : ∃ unit, HasUnit m unit a ∧ HasUnit m unit b := by
      refine ⟨u.getD (v.getD ""), quantity_sound ha _ ?_, quantity_sound hb _ ?_⟩
      · cases u <;> simp
      · cases u <;> cases v <;> simp_all
    split at h <;> simp [pure_ok, throw_ne] at h
    all_goals subst rule; exact common

private theorem weaken {m m' : Model} (facts : m.facts ⊆ m'.facts)
    (states : m.states ⊆ m'.states) {rule : Law} (h : Typed m rule) : Typed m' rule := by
  have keep (u : String) (q : Quantity) : HasUnit m u q → HasUnit m' u q := by
    cases q with
    | zero => exact id
    | value slot => cases slot <;> first | exact fun p => facts p | exact fun p => states p
    | _ => exact fun p => states p
  cases rule with
  | conserve ns =>
    obtain ⟨u, all⟩ := h
    exact ⟨u, fun n hn => states (all n hn)⟩
  | equal a b | greater a b =>
    obtain ⟨u, left, right⟩ := h
    exact ⟨u, keep u a left, keep u b right⟩

private theorem insert_fresh {xs ys : List String} {n : String}
    (distinct : (xs ++ ys).Nodup) (fresh : n ∉ xs ++ ys) :
    (xs ++ [n] ++ ys).Nodup := by
  simp [List.nodup_append] at *
  grind

private theorem append_fresh {xs : List String} {n : String}
    (distinct : xs.Nodup) (fresh : n ∉ xs) : (xs ++ [n]).Nodup := by
  simpa using insert_fresh (xs := xs) (ys := []) (n := n)
    (by simpa using distinct) (by simpa using fresh)

private theorem fresh_name {α : Type} {entries : List (String × α)} {n : String}
    (h : ¬ entries.any (fun p => p.1 == n) = true) : n ∉ entries.map Prod.fst := by
  simp [List.any_eq_true, List.mem_map] at *
  grind

theorem declaration_safe {m m' line} (safe : Safe m)
    (h : declaration m line = .ok m') : Safe m' := by
  unfold declaration at h
  split at h <;> simp [-bind_pure_comp, bind_ok, throw_ne] at h
  · obtain ⟨_, h⟩ := h
    split at h <;> simp [-bind_pure_comp, bind_ok, pure_ok, throw_ne] at h
    rename_i fresh
    obtain ⟨rule, parsed, rfl⟩ := h
    refine ⟨safe.fields, ?_, ?_⟩
    · simpa using append_fresh safe.labels (fresh_name fresh)
    · intro entry member
      rcases List.mem_append.mp member with old | new
      · exact weaken (List.Subset.refl _) (List.Subset.refl _) (safe.laws entry old)
      · have eq := List.mem_singleton.mp new
        subst entry
        exact weaken (List.Subset.refl _) (List.Subset.refl _) (law_sound parsed)
  · obtain ⟨_, h⟩ := h
    split at h <;> simp [bind_ok, throw_ne] at h
    obtain ⟨_, h⟩ := h
    split at h
    · simp [bind_ok, throw_ne] at h
    rename_i fresh
    have distinct := safe.fields
    have unused := fresh_name fresh
    rw [List.map_append] at distinct unused
    split at h <;> simp [pure_ok, throw_ne] at h
    · subst m'
      refine ⟨?_, safe.labels, fun entry mem => weaken ?_ ?_ (safe.laws entry mem)⟩
      · simpa using insert_fresh distinct unused
      · exact List.subset_append_left _ _
      · exact List.Subset.refl _
    · subst m'
      refine ⟨?_, safe.labels, fun entry mem => weaken ?_ ?_ (safe.laws entry mem)⟩
      · simpa using append_fresh distinct unused
      · exact List.Subset.refl _
      · exact List.subset_append_left _ _

private theorem body_safe {lines : List (List String)} {m m' : Model} (safe : Safe m)
    (h : lines.foldlM declaration m = .ok m') : Safe m' := by
  induction lines generalizing m with
  | nil =>
    simp [pure_ok] at h
    exact h ▸ safe
  | cons line lines ih =>
    simp only [List.foldlM_cons, bind_ok] at h
    obtain ⟨next, step, rest⟩ := h
    exact ih (declaration_safe safe step) rest

theorem parse_safe {text m} (h : parse text = .ok m) : Safe m := by
  simp only [parse] at h
  split at h <;> simp [-List.foldlM_reverse, bind_ok, throw_ne] at h
  obtain ⟨_, h⟩ := h
  split at h <;> simp only [bind_ok, throw_ne] at h
  obtain ⟨result, parsed, h⟩ := h
  split at h
  · cases h
  simp [pure_ok] at h
  subst m
  exact body_safe ⟨by simp, by simp, by simp⟩ parsed

-- Environments can hold additional values. Only the declared ones can
-- affect the result of a check.
structure Agree (m : Model) (a b : Env) : Prop where
  facts : ∀ n u, (n, u) ∈ m.facts → a (.fact n) = b (.fact n)
  initial : ∀ n u, (n, u) ∈ m.states → a (.before n) = b (.before n)
  final : ∀ n u, (n, u) ∈ m.states → a (.after n) = b (.after n)

private theorem same_quantity {m a b u q} (agree : Agree m a b) (typed : HasUnit m u q) :
    q.meaning a = q.meaning b := by
  cases q with
  | zero => rfl
  | value slot =>
    cases slot with
    | fact n => rw [Quantity.meaning, Quantity.meaning, agree.facts n u typed]
    | before n => rw [Quantity.meaning, Quantity.meaning, agree.initial n u typed]
    | after n => rw [Quantity.meaning, Quantity.meaning, agree.final n u typed]
  | increase n | decrease n =>
    simp only [Quantity.meaning, agree.initial n u typed, agree.final n u typed]

private theorem same_law {m a b rule} (agree : Agree m a b) (typed : Typed m rule) :
    rule.holds a ↔ rule.holds b := by
  cases rule with
  | equal x y | greater x y =>
    obtain ⟨_, left, right⟩ := typed
    simp only [Law.holds, same_quantity agree left, same_quantity agree right]
  | conserve ns =>
    obtain ⟨u, all⟩ := typed
    have same (side : String → Slot)
        (eq : ∀ n u, (n, u) ∈ m.states → a (side n) = b (side n)) :
        total a side ns = total b side ns := by
      apply congrArg List.sum
      exact List.map_congr_left fun n hn => congrArg Int.ofNat (eq n u (all n hn))
    simp only [Law.holds, same .before agree.initial, same .after agree.final]

theorem declared_inputs_only {text m a b} (parsed : parse text = .ok m) (agree : Agree m a b) :
    (compile m).all (Test.run a) = (compile m).all (Test.run b) := by
  rw [Bool.eq_iff_iff, compile_correct, compile_correct]
  exact forall_congr' fun entry => forall_congr' fun member =>
    same_law agree ((parse_safe parsed).laws entry member)

end Safety
