import GrassProof.TopoSort

namespace GrassProof.TopoLabels

open TopoSort

/-- Ordering metadata within one phase group, after lowering requires to after. -/
structure Entry where
  name : String
  label : Option String
  befores : List String
  afters : List String

def Entry.matchesKey (e : Entry) (key : String) : Bool :=
  e.name == key || e.label == some key

variable {n : Nat}

/-- Later insertions overwrite earlier names and labels in the same map. -/
def resolve (g : Fin n → Entry) (key : String) : Option (Fin n) :=
  (List.finRange n).reverse.find? fun i => (g i).matchesKey key

/-- Preserve registration order, before then after, including parallel edges. -/
def adjacency (g : Fin n → Entry) (u : Fin n) : List (Fin n) :=
  (List.finRange n).flatMap fun i =>
    (if i = u then (g i).befores.filterMap (resolve g) else []) ++
    (g i).afters.filterMap fun key => if resolve g key = some u then some i else none

def orders (g : Fin n → Entry) (u v : Fin n) : Prop :=
  (∃ key ∈ (g u).befores, resolve g key = some v) ∨
  (∃ key ∈ (g v).afters, resolve g key = some u)

theorem edge_iff (g : Fin n → Entry) (u v : Fin n) :
    HasEdge (adjacency g) u v ↔ orders g u v := by
  simp only [HasEdge, adjacency, orders, List.mem_flatMap, List.mem_finRange,
    true_and, List.mem_append, List.mem_filterMap]
  constructor
  · rintro ⟨i, hb | ⟨key, hk, ha⟩⟩
    · split at hb
      · subst i
        exact .inl (List.mem_filterMap.mp hb)
      · simp at hb
    · split at ha
      · cases ha
        exact .inr ⟨key, hk, by assumption⟩
      · contradiction
  · rintro (hb | ⟨key, hk, ha⟩)
    · exact ⟨u, .inl (by simp [hb])⟩
    · exact ⟨v, .inr ⟨key, hk, by simp [ha]⟩⟩

theorem unconstrained (g : Fin n → Entry)
    (empty : ∀ i, (g i).befores = [] ∧ (g i).afters = []) :
    topoSort (adjacency g) = some (List.finRange n) := by
  apply topoSort_independent_order
  intro u
  apply List.eq_nil_iff_forall_not_mem.mpr
  intro v
  exact fun edge => by
    have h := (edge_iff g u v).mp edge
    simp [orders, (empty u).1, (empty v).2] at h

theorem ordered (g : Fin n → Entry) (order : List (Fin n))
    (ok : topoSort (adjacency g) = some order) (u v : Fin n) (h : orders g u v) :
    order.idxOf u < order.idxOf v :=
  topoSort_sound _ order ok u v ((edge_iff g u v).mpr h)

theorem self_cycle (g : Fin n → Entry) (i : Fin n) (h : orders g i i) :
    topoSort (adjacency g) = none :=
  (topoSort_none_iff_hasCycle _).mpr ⟨i, .single ((edge_iff g i i).mpr h)⟩

theorem singleton (e : Entry) :
    topoSort (adjacency (n := 1) (fun _ => e)) =
      if (e.befores ++ e.afters).any e.matchesKey then none else some [0] := by
  have self : orders (n := 1) (fun _ => e) 0 0 ↔
      (e.befores ++ e.afters).any e.matchesKey = true := by
    simp [orders, resolve, List.finRange_succ, List.any_eq_true]
  split
  · exact self_cycle _ 0 (self.mpr (by assumption))
  · next h =>
    apply topoSort_independent_order
    intro u
    apply List.eq_nil_iff_forall_not_mem.mpr
    intro v
    rw [Subsingleton.elim u 0, Subsingleton.elim v 0]
    exact fun edge => h (self.mp ((edge_iff _ 0 0).mp edge))

end GrassProof.TopoLabels
