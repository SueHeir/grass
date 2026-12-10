namespace GrassProof.TopoSort

/-!
# Kahn FIFO Topological Sort over `Fin n`

Formalization of `topo_sort_group` in `crates/grass_scheduler/src/param/mod.rs`:
Kahn's FIFO topological sort over `Fin n` represented by adjacency lists
`adj : Fin n → List (Fin n)`.

Main theorems (machine-checked with standard Lean axioms only):
1. Soundness: `topoSort_sound`, `topoSort_sound_getElem`
2. Permutation: `topoSort_permutation`
3. Completeness / cycle-detection iff: `topoSort_none_iff_hasCycle`, `topoSort_isSome_iff_acyclic`
4. Determinism & FIFO registration-order tie-breaking:
   `topoSort_deterministic`, `topoSort_initialQueue_prefix`,
   `topoSort_fifo_sources`, `topoSort_fifo_sources_before_dependents`,
   `topoSort_independent_order`, `kahnLoop_fifo_order`
-/

/-- Directed edge `(u, v)` in adjacency-list representation `adj`. -/
def HasEdge {n : Nat} (adj : Fin n → List (Fin n)) (u v : Fin n) : Prop :=
  v ∈ adj u

/-- Non-empty directed path from `u` to `v`. -/
inductive Path {n : Nat} (adj : Fin n → List (Fin n)) : Fin n → Fin n → Prop where
  | single {u v : Fin n} : HasEdge adj u v → Path adj u v
  | cons {u w v : Fin n} : HasEdge adj u w → Path adj w v → Path adj u v

/-- A directed graph contains a cycle iff some vertex reaches itself via a non-empty path. -/
def HasCycle {n : Nat} (adj : Fin n → List (Fin n)) : Prop :=
  ∃ v : Fin n, Path adj v v

/-- A directed graph is acyclic iff it has no directed cycle. -/
def IsAcyclic {n : Nat} (adj : Fin n → List (Fin n)) : Prop :=
  ¬ HasCycle adj

/-- Number of directed edges into `v` originating from vertices not yet in `processed`. -/
def remainingInDegree {n : Nat} (adj : Fin n → List (Fin n))
    (processed : List (Fin n)) (v : Fin n) : Nat :=
  ((List.finRange n).map (fun u => if u ∈ processed then 0 else (adj u).count v)).sum

/-- Initial in-degree of vertex `v` across all edges in `adj`. -/
def initialInDegree {n : Nat} (adj : Fin n → List (Fin n)) (v : Fin n) : Nat :=
  remainingInDegree adj [] v

/-- Relax all outgoing edges in `nbrs`: decrement each neighbor's in-degree and
    enqueue it at the back of the FIFO queue when its in-degree reaches zero. -/
def relaxNeighbors {n : Nat} (nbrs : List (Fin n))
    (indeg : Fin n → Nat) (queue : List (Fin n)) :
    (Fin n → Nat) × List (Fin n) :=
  match nbrs with
  | [] => (indeg, queue)
  | v :: vs =>
    let d := indeg v - 1
    let indeg' := fun x => if x == v then d else indeg x
    let queue' := if d == 0 then queue ++ [v] else queue
    relaxNeighbors vs indeg' queue'

/-- Kahn's FIFO topological sort loop with explicit fuel bound `fuel`. -/
def kahnLoop {n : Nat} (adj : Fin n → List (Fin n)) :
    Nat → List (Fin n) → (Fin n → Nat) → List (Fin n) → List (Fin n)
  | 0, _, _, order => order
  | _ + 1, [], _, order => order
  | fuel + 1, u :: qrest, indeg, order =>
    let (indeg', queue') := relaxNeighbors (adj u) indeg qrest
    kahnLoop adj fuel queue' indeg' (order ++ [u])

/-- Initial FIFO queue of zero-in-degree vertices in registration order `0, 1, ..., n - 1`. -/
def initialQueue {n : Nat} (adj : Fin n → List (Fin n)) : List (Fin n) :=
  (List.finRange n).filter (fun v => initialInDegree adj v == 0)

/-- Kahn FIFO topological sort over `Fin n`.
    Returns `some order` if all `n` vertices are emitted, or `none` if a cycle blocks completion. -/
def topoSort {n : Nat} (adj : Fin n → List (Fin n)) : Option (List (Fin n)) :=
  let indeg := initialInDegree adj
  let queue := initialQueue adj
  let order := kahnLoop adj n queue indeg []
  if order.length == n then some order else none

/-! ### Helper lemmas on lists, `Nodup`, `idxOf`, and `List.finRange` -/

private theorem nodup_length_le_of_subset {α : Type} [DecidableEq α] :
    ∀ {l₁ l₂ : List α}, l₁.Nodup → (∀ x ∈ l₁, x ∈ l₂) → l₁.length ≤ l₂.length
  | [], _, _, _ => Nat.zero_le _
  | a :: t, l₂, hnodup, hsub => by
    rw [List.nodup_cons] at hnodup
    have ha : a ∈ l₂ := hsub a (by simp)
    have hsub' : ∀ x ∈ t, x ∈ l₂.erase a := by
      intro x hx
      have hne : x ≠ a := fun h => hnodup.1 (h ▸ hx)
      exact (List.mem_erase_of_ne hne).mpr (hsub x (by simp [hx]))
    have hih := nodup_length_le_of_subset hnodup.2 hsub'
    have hlen : (l₂.erase a).length + 1 = l₂.length := by
      rw [List.length_erase_of_mem ha]
      have hpos : 0 < l₂.length := List.length_pos_of_mem ha
      omega
    simp only [List.length_cons]
    omega

private theorem nodup_length_le_n {n : Nat} {l : List (Fin n)} (hnodup : l.Nodup) :
    l.length ≤ n := by
  have h := nodup_length_le_of_subset hnodup (fun x _ => List.mem_finRange x)
  simpa [List.length_finRange] using h

private theorem nodup_length_eq_mem_all {n : Nat} {l : List (Fin n)}
    (hnodup : l.Nodup) (hlen : l.length = n) : ∀ v : Fin n, v ∈ l := by
  intro v
  by_cases hv : v ∈ l
  · exact hv
  · have hnodup' : (v :: l).Nodup := List.nodup_cons.mpr ⟨hv, hnodup⟩
    have hle := nodup_length_le_n hnodup'
    simp [hlen] at hle
    omega

private theorem exists_not_mem_of_length_lt {n : Nat} {l : List (Fin n)}
    (hlt : l.length < n) : ∃ v : Fin n, v ∉ l := by
  cases hfind : (List.finRange n).find? (fun v => !decide (v ∈ l)) with
  | some v =>
    have hsat := List.find?_some hfind
    simp only [Bool.not_eq_true', decide_eq_false_iff_not] at hsat
    exact ⟨v, hsat⟩
  | none =>
    have hsub : ∀ v ∈ List.finRange n, v ∈ l := by
      intro v hv
      have hfalse := List.find?_eq_none.mp hfind v hv
      simp only [Bool.not_eq_true', decide_eq_false_iff_not] at hfalse
      exact Decidable.of_not_not hfalse
    have hle := nodup_length_le_of_subset (List.nodup_finRange n) hsub
    rw [List.length_finRange] at hle
    omega

private theorem not_nodup_exists_dup {α : Type} [DecidableEq α] :
    ∀ {l : List α}, ¬ l.Nodup →
      ∃ i j : Nat, ∃ (hij : i < j) (hj : j < l.length), l[i]'(Nat.lt_trans hij hj) = l[j]
  | [], h => absurd List.nodup_nil h
  | a :: t, h => by
    rw [List.nodup_cons] at h
    by_cases ha : a ∈ t
    · refine ⟨0, t.idxOf a + 1, Nat.zero_lt_succ _, ?_, ?_⟩
      · have hidx : t.idxOf a < t.length := List.idxOf_lt_length_iff.mpr ha
        simp [hidx]
      · simp [List.getElem_idxOf]
    · have ht : ¬ t.Nodup := fun hnd => h ⟨ha, hnd⟩
      rcases not_nodup_exists_dup ht with ⟨i, j, hij, hj, heq⟩
      refine ⟨i + 1, j + 1, Nat.succ_lt_succ hij, Nat.succ_lt_succ hj, ?_⟩
      simpa using heq

private theorem idxOf_append_of_mem {α : Type} [DecidableEq α]
    {l₁ l₂ : List α} {x : α} (hx : x ∈ l₁) :
    (l₁ ++ l₂).idxOf x = l₁.idxOf x := by
  induction l₁ with
  | nil => simp at hx
  | cons a t ih =>
    simp only [List.cons_append, List.idxOf_cons]
    split
    · rfl
    · next hne =>
      have hxt : x ∈ t := by
        rcases List.mem_cons.mp hx with rfl | hxt
        · simp at hne
        · exact hxt
      rw [ih hxt]

private theorem idxOf_append_right_of_not_mem {α : Type} [DecidableEq α]
    {l₁ l₂ : List α} {x : α} (hx : x ∉ l₁) :
    (l₁ ++ l₂).idxOf x = l₁.length + l₂.idxOf x := by
  induction l₁ with
  | nil => simp
  | cons a t ih =>
    simp only [List.cons_append, List.idxOf_cons, List.length_cons]
    have hne : (a == x) = false := by
      simp only [beq_eq_false_iff_ne]
      intro heq
      exact hx (by simp [heq])
    rw [hne]
    simp only [Bool.false_eq_true, ↓reduceIte]
    have hxt : x ∉ t := fun h => hx (List.mem_cons_of_mem a h)
    rw [ih hxt]
    omega

private theorem idxOf_getElem_of_nodup {α : Type} [DecidableEq α] :
    ∀ {l : List α}, l.Nodup → ∀ (i : Nat) (hi : i < l.length), l.idxOf l[i] = i
  | [], _, _, hi => by simp at hi
  | a :: t, hnd, 0, _ => by simp
  | a :: t, hnd, i + 1, hi => by
    rw [List.nodup_cons] at hnd
    simp only [List.getElem_cons_succ, List.idxOf_cons]
    have hmem : t[i]'(Nat.lt_of_succ_lt_succ hi) ∈ t := List.getElem_mem _
    have hne : a ≠ t[i]'(Nat.lt_of_succ_lt_succ hi) := fun h => hnd.1 (h ▸ hmem)
    have hbeq : (a == t[i]'(Nat.lt_of_succ_lt_succ hi)) = false := beq_eq_false_iff_ne.mpr hne
    rw [hbeq]
    simp only [Bool.false_eq_true, ↓reduceIte]
    rw [idxOf_getElem_of_nodup hnd.2 i (Nat.lt_of_succ_lt_succ hi)]

private theorem idxOf_lt_of_prefix {α : Type} [DecidableEq α]
    {p l : List α} {u v : α} (hpre : p <+: l) (hu : u ∈ p) (hv : v ∈ p)
    (hlt : p.idxOf u < p.idxOf v) : l.idxOf u < l.idxOf v := by
  rcases hpre with ⟨s, rfl⟩
  rw [idxOf_append_of_mem hu, idxOf_append_of_mem hv]
  exact hlt

private theorem idxOf_lt_of_prefix_mem_not_mem {α : Type} [DecidableEq α]
    {p l : List α} {u v : α} (hpre : p <+: l) (hu : u ∈ p) (hv : v ∉ p) :
    l.idxOf u < l.idxOf v := by
  rcases hpre with ⟨s, rfl⟩
  rw [idxOf_append_of_mem hu, idxOf_append_right_of_not_mem hv]
  have hlt : p.idxOf u < p.length := List.idxOf_lt_length_iff.mpr hu
  omega

private theorem list_sum_ge_of_mem {α : Type} (f : α → Nat) :
    ∀ {l : List α} {a : α}, a ∈ l → f a ≤ (l.map f).sum
  | [], _, h => by simp at h
  | x :: xs, a, h => by
    simp only [List.map_cons, List.sum_cons]
    rcases List.mem_cons.mp h with rfl | hxs
    · omega
    · have := list_sum_ge_of_mem f hxs
      omega

private theorem list_sum_eq_zero_of_forall {α : Type} (f : α → Nat) :
    ∀ {l : List α}, (∀ a ∈ l, f a = 0) → (l.map f).sum = 0
  | [], _ => rfl
  | x :: xs, h => by
    simp only [List.map_cons, List.sum_cons]
    rw [h x (by simp), list_sum_eq_zero_of_forall f (fun a ha => h a (List.mem_cons_of_mem x ha))]

/-! ### Helper lemmas on `remainingInDegree` -/

private theorem remainingInDegree_ge_count {n : Nat} (adj : Fin n → List (Fin n))
    (processed : List (Fin n)) {u v : Fin n} (hu : u ∉ processed) :
    (adj u).count v ≤ remainingInDegree adj processed v := by
  unfold remainingInDegree
  have h := list_sum_ge_of_mem (fun w => if w ∈ processed then 0 else (adj w).count v)
    (List.mem_finRange u)
  simpa [hu] using h

private theorem remainingInDegree_eq_zero_iff {n : Nat} (adj : Fin n → List (Fin n))
    (processed : List (Fin n)) (v : Fin n) :
    remainingInDegree adj processed v = 0 ↔
      ∀ u : Fin n, u ∉ processed → ¬ HasEdge adj u v := by
  constructor
  · intro hzero u hu hedge
    have hge := remainingInDegree_ge_count adj processed (v := v) hu
    have hpos : 0 < (adj u).count v := List.count_pos_iff.mpr hedge
    omega
  · intro hall
    unfold remainingInDegree
    apply list_sum_eq_zero_of_forall
    intro u _
    by_cases hu : u ∈ processed
    · simp [hu]
    · simp only [hu, ↓reduceIte]
      exact List.count_eq_zero.mpr (hall u hu)

private theorem sum_map_add_single {α : Type} [DecidableEq α] (f : α → Nat)
    (processed : List α) {u : α} (hu_proc : u ∉ processed) :
    ∀ {l : List α}, l.Nodup → u ∈ l →
      (l.map (fun w => if w ∈ processed ++ [u] then 0 else f w)).sum + f u =
      (l.map (fun w => if w ∈ processed then 0 else f w)).sum
  | [], _, h => by simp at h
  | w :: ws, hnd, hmem => by
    rw [List.nodup_cons] at hnd
    simp only [List.map_cons, List.sum_cons]
    by_cases hwu : w = u
    · subst hwu
      have hws : ws.map (fun x => if x ∈ processed ++ [w] then 0 else f x) =
                 ws.map (fun x => if x ∈ processed then 0 else f x) := by
        apply List.map_congr_left
        intro x hx
        have hne : x ≠ w := fun h => hnd.1 (h ▸ hx)
        simp [hne]
      rw [hws]
      simp [hu_proc]
      omega
    · have hu_ws : u ∈ ws := by
        rcases List.mem_cons.mp hmem with rfl | h
        · exact absurd rfl hwu
        · exact h
      have hih := sum_map_add_single f processed hu_proc hnd.2 hu_ws
      have hiff : (w ∈ processed ++ [u]) ↔ (w ∈ processed) := by
        simp [hwu]
      simp only [hiff]
      omega

private theorem remainingInDegree_append_single {n : Nat} (adj : Fin n → List (Fin n))
    (processed : List (Fin n)) {u : Fin n} (hu : u ∉ processed) (v : Fin n) :
    remainingInDegree adj (processed ++ [u]) v =
      remainingInDegree adj processed v - (adj u).count v := by
  unfold remainingInDegree
  have hadd := sum_map_add_single (fun w => (adj w).count v) processed hu
    (List.nodup_finRange n) (List.mem_finRange u)
  omega

/-! ### Specification of `relaxNeighbors` -/

private theorem relaxNeighbors_spec {n : Nat} :
    ∀ (vs : List (Fin n)) (indeg : Fin n → Nat) (q : List (Fin n)),
      (∀ x, vs.count x ≤ indeg x) →
      (∀ x ∈ vs, x ∉ q) →
      ∃ added : List (Fin n),
        (relaxNeighbors vs indeg q).2 = q ++ added ∧
        added.Nodup ∧
        (∀ x, (relaxNeighbors vs indeg q).1 x = indeg x - vs.count x) ∧
        (∀ x, x ∈ added ↔ x ∈ vs ∧ indeg x = vs.count x)
  | [], indeg, q, _, _ => by
    refine ⟨[], ?_, List.nodup_nil, ?_, ?_⟩
    · simp [relaxNeighbors]
    · intro x; simp [relaxNeighbors]
    · intro x; simp
  | v :: rest, indeg, q, hge, hdisj => by
    let d := indeg v - 1
    let indeg1 : Fin n → Nat := fun x => if x == v then d else indeg x
    let q1 : List (Fin n) := if d == 0 then q ++ [v] else q
    have hv_ge : rest.count v + 1 ≤ indeg v := by
      have h := hge v
      simpa [List.count_cons] using h
    have hge1 : ∀ x, rest.count x ≤ indeg1 x := by
      intro x
      show rest.count x ≤ (if x == v then indeg v - 1 else indeg x)
      by_cases hxv : x = v
      · subst hxv; simp; omega
      · have h := hge x
        have hbeq : (x == v) = false := beq_eq_false_iff_ne.mpr hxv
        have hcnt : (v :: rest).count x = rest.count x := List.count_cons_of_ne (Ne.symm hxv)
        rw [hbeq]; simp only [Bool.false_eq_true, ↓reduceIte]; omega
    have hdisj1 : ∀ x ∈ rest, x ∉ q1 := by
      intro x hx
      have hx_not_q : x ∉ q := hdisj x (List.mem_cons_of_mem v hx)
      show x ∉ (if d == 0 then q ++ [v] else q)
      split
      · next hd =>
        have hd0 : d = 0 := by simpa using hd
        have hxv : x ≠ v := by
          intro heq; subst heq
          have hpos : 0 < rest.count x := List.count_pos_iff.mpr hx
          omega
        simp [hx_not_q, hxv]
      · exact hx_not_q
    rcases relaxNeighbors_spec rest indeg1 q1 hge1 hdisj1 with
      ⟨added1, hq', hnd1, hindeg', hmem1⟩
    have hstep : relaxNeighbors (v :: rest) indeg q = relaxNeighbors rest indeg1 q1 := rfl
    rw [hstep]
    by_cases hd0 : d = 0
    · have hrest_v : rest.count v = 0 := by omega
      have hv_not_rest : v ∉ rest := List.count_eq_zero.mp hrest_v
      have hv_not_added1 : v ∉ added1 := fun h => hv_not_rest ((hmem1 v).mp h).1
      refine ⟨v :: added1, ?_, List.nodup_cons.mpr ⟨hv_not_added1, hnd1⟩, ?_, ?_⟩
      · rw [hq']
        show (if d == 0 then q ++ [v] else q) ++ added1 = q ++ (v :: added1)
        simp [hd0]
      · intro x
        rw [hindeg' x]
        show (if x == v then d else indeg x) - rest.count x = indeg x - (v :: rest).count x
        by_cases hxv : x = v
        · subst hxv; simp [hd0, hrest_v]; omega
        · have hbeq : (x == v) = false := beq_eq_false_iff_ne.mpr hxv
          have hcnt : (v :: rest).count x = rest.count x := List.count_cons_of_ne (Ne.symm hxv)
          rw [hbeq, hcnt]; simp
      · intro x
        by_cases hxv : x = v
        · subst hxv
          simp [hrest_v]
          omega
        · have hbeq : (x == v) = false := beq_eq_false_iff_ne.mpr hxv
          have hcnt : (v :: rest).count x = rest.count x := List.count_cons_of_ne (Ne.symm hxv)
          simp only [List.mem_cons, hxv, false_or, hmem1 x, hcnt]
          show (x ∈ rest ∧ (if x == v then d else indeg x) = rest.count x) ↔
               (x ∈ rest ∧ indeg x = rest.count x)
          rw [hbeq]; simp
    · refine ⟨added1, ?_, hnd1, ?_, ?_⟩
      · rw [hq']
        show (if d == 0 then q ++ [v] else q) ++ added1 = q ++ added1
        have hbeq : (d == 0) = false := beq_eq_false_iff_ne.mpr hd0
        simp [hbeq]
      · intro x
        rw [hindeg' x]
        show (if x == v then d else indeg x) - rest.count x = indeg x - (v :: rest).count x
        by_cases hxv : x = v
        · subst hxv; simp [d]; omega
        · have hbeq : (x == v) = false := beq_eq_false_iff_ne.mpr hxv
          have hcnt : (v :: rest).count x = rest.count x := List.count_cons_of_ne (Ne.symm hxv)
          rw [hbeq, hcnt]; simp
      · intro x
        rw [hmem1 x]
        by_cases hxv : x = v
        · subst hxv
          simp only [List.mem_cons, true_or, true_and, List.count_cons, beq_self_eq_true, ↓reduceIte]
          have hind1 : indeg1 x = d := by simp [indeg1]
          rw [hind1]
          constructor
          · intro ⟨_, h⟩; omega
          · intro h
            have hpos : 0 < rest.count x := by omega
            exact ⟨List.count_pos_iff.mp hpos, by omega⟩
        · have hbeq : (x == v) = false := beq_eq_false_iff_ne.mpr hxv
          have hcnt : (v :: rest).count x = rest.count x := List.count_cons_of_ne (Ne.symm hxv)
          simp only [List.mem_cons, hxv, false_or, hcnt]
          show (x ∈ rest ∧ (if x == v then d else indeg x) = rest.count x) ↔
               (x ∈ rest ∧ indeg x = rest.count x)
          rw [hbeq]; simp

/-! ### Kahn loop invariant -/

/-- Loop invariant for `kahnLoop`: disjointness/uniqueness of `order ++ queue`,
    exact remaining in-degree tracking, FIFO queue membership characterization,
    predecessor closure of `order`, and topological ordering of `order`. -/
structure KahnInv {n : Nat} (adj : Fin n → List (Fin n))
    (order queue : List (Fin n)) (indeg : Fin n → Nat) : Prop where
  nodup : (order ++ queue).Nodup
  indeg_eq : ∀ v : Fin n, indeg v = remainingInDegree adj order v
  mem_queue_iff : ∀ v : Fin n, v ∈ queue ↔ (v ∉ order ∧ indeg v = 0)
  pred_closed : ∀ u v : Fin n, HasEdge adj u v → v ∈ order → u ∈ order
  ordered : ∀ u v : Fin n, HasEdge adj u v → v ∈ order → order.idxOf u < order.idxOf v

private theorem kahnInv_init {n : Nat} (adj : Fin n → List (Fin n)) :
    KahnInv adj [] (initialQueue adj) (initialInDegree adj) where
  nodup := by
    simp only [List.nil_append, initialQueue]
    exact (List.nodup_finRange n).filter _
  indeg_eq := fun _ => rfl
  mem_queue_iff := by
    intro v
    simp [initialQueue, List.mem_finRange]
  pred_closed := by intro _ _ _ h; simp at h
  ordered := by intro _ _ _ h; simp at h

private theorem kahnLoop_inv {n : Nat} (adj : Fin n → List (Fin n)) :
    ∀ (fuel : Nat) (queue : List (Fin n)) (indeg : Fin n → Nat) (order : List (Fin n)),
      KahnInv adj order queue indeg →
      order.length + fuel = n →
      let res := kahnLoop adj fuel queue indeg order
      KahnInv adj res [] (remainingInDegree adj res) ∧ (order ++ queue) <+: res
  | 0, queue, indeg, order, hinv, hfuel => by
    have hlen : order.length = n := by omega
    have hq_nil : queue = [] := by
      have hle := nodup_length_le_n hinv.nodup
      rw [List.length_append, hlen] at hle
      exact List.eq_nil_of_length_eq_zero (by omega)
    subst hq_nil
    simp only [kahnLoop]
    refine ⟨?_, by simp⟩
    exact {
      nodup := hinv.nodup
      indeg_eq := fun _ => rfl
      mem_queue_iff := fun v => by
        have := hinv.mem_queue_iff v
        rw [hinv.indeg_eq v] at this
        exact this
      pred_closed := hinv.pred_closed
      ordered := hinv.ordered
    }
  | fuel + 1, [], indeg, order, hinv, _ => by
    simp only [kahnLoop]
    refine ⟨?_, by simp⟩
    exact {
      nodup := hinv.nodup
      indeg_eq := fun _ => rfl
      mem_queue_iff := fun v => by
        have := hinv.mem_queue_iff v
        rw [hinv.indeg_eq v] at this
        exact this
      pred_closed := hinv.pred_closed
      ordered := hinv.ordered
    }
  | fuel + 1, u :: qrest, indeg, order, hinv, hfuel => by
    have hu_mem : u ∈ u :: qrest := by simp
    have ⟨hu_not_order, hu_indeg0⟩ := (hinv.mem_queue_iff u).mp hu_mem
    have hge : ∀ x, (adj u).count x ≤ indeg x := by
      intro x
      rw [hinv.indeg_eq x]
      exact remainingInDegree_ge_count adj order hu_not_order
    have hdisj : ∀ x ∈ adj u, x ∉ qrest := by
      intro x hx hxq
      have hx_q : x ∈ u :: qrest := List.mem_cons_of_mem u hxq
      have hx0 : indeg x = 0 := ((hinv.mem_queue_iff x).mp hx_q).2
      have hpos : 0 < (adj u).count x := List.count_pos_iff.mpr hx
      have hle := hge x
      omega
    rcases relaxNeighbors_spec (adj u) indeg qrest hge hdisj with
      ⟨added, hq', hnd_added, hindeg', hmem_added⟩
    let indeg' := (relaxNeighbors (adj u) indeg qrest).1
    let queue' := (relaxNeighbors (adj u) indeg qrest).2
    have hinv' : KahnInv adj (order ++ [u]) queue' indeg' := by
      have hadded_disj : ∀ x ∈ added, x ∉ order ++ (u :: qrest) := by
        intro x hx hmem
        have hx_adj : x ∈ adj u := ((hmem_added x).mp hx).1
        have hx_pos : 0 < (adj u).count x := List.count_pos_iff.mpr hx_adj
        rcases List.mem_append.mp hmem with hx_ord | hx_q
        · exact hu_not_order (hinv.pred_closed u x hx_adj hx_ord)
        · have hx0 : indeg x = 0 := ((hinv.mem_queue_iff x).mp hx_q).2
          have hle := hge x
          omega
      have hnd_step : ((order ++ [u]) ++ queue').Nodup := by
        dsimp only [queue']
        rw [hq']
        have heq : (order ++ [u]) ++ (qrest ++ added) = (order ++ (u :: qrest)) ++ added := by
          simp [List.append_assoc]
        rw [heq, List.nodup_append]
        refine ⟨hinv.nodup, hnd_added, ?_⟩
        intro a ha b hb hab
        subst hab
        exact hadded_disj a hb ha
      have hindeg_eq' : ∀ v : Fin n, indeg' v = remainingInDegree adj (order ++ [u]) v := by
        intro v
        dsimp only [indeg']
        rw [hindeg' v, hinv.indeg_eq v, remainingInDegree_append_single adj order hu_not_order v]
      have hmem_q' : ∀ v : Fin n, v ∈ queue' ↔ (v ∉ order ++ [u] ∧ indeg' v = 0) := by
        intro v
        dsimp only [queue', indeg']
        rw [hq', List.mem_append, hmem_added v, hindeg' v]
        constructor
        · rintro (hv_qr | ⟨hv_adj, hv_eq⟩)
          · have hv_q : v ∈ u :: qrest := List.mem_cons_of_mem u hv_qr
            have ⟨hv_not_ord, hv_ind0⟩ := (hinv.mem_queue_iff v).mp hv_q
            have hv_ne_u : v ≠ u := by
              have hnd_q : (u :: qrest).Nodup := (List.nodup_append.mp hinv.nodup).2.1
              intro heq; subst heq
              exact (List.nodup_cons.mp hnd_q).1 hv_qr
            exact ⟨by simp [hv_not_ord, hv_ne_u], by omega⟩
          · have hv_not_ord : v ∉ order := fun h => hu_not_order (hinv.pred_closed u v hv_adj h)
            have hv_ne_u : v ≠ u := by
              intro heq; subst heq
              have hpos : 0 < (adj v).count v := List.count_pos_iff.mpr hv_adj
              omega
            exact ⟨by simp [hv_not_ord, hv_ne_u], by omega⟩
        · rintro ⟨hv_not_ord_u, hv_zero⟩
          have hv_not_ord : v ∉ order := fun h => hv_not_ord_u (List.mem_append_left [u] h)
          have hv_ne_u : v ≠ u := fun h => hv_not_ord_u (by simp [h])
          by_cases hv_ind0 : indeg v = 0
          · left
            have hv_q : v ∈ u :: qrest := (hinv.mem_queue_iff v).mpr ⟨hv_not_ord, hv_ind0⟩
            rcases List.mem_cons.mp hv_q with rfl | hqr
            · exact absurd rfl hv_ne_u
            · exact hqr
          · right
            have hle := hge v
            have hv_cnt_pos : 0 < (adj u).count v := by omega
            exact ⟨List.count_pos_iff.mp hv_cnt_pos, by omega⟩
      have hpred_closed' : ∀ w v : Fin n, HasEdge adj w v → v ∈ order ++ [u] → w ∈ order ++ [u] := by
        intro w v hedge hv
        rcases List.mem_append.mp hv with hv_ord | hv_u
        · exact List.mem_append_left [u] (hinv.pred_closed w v hedge hv_ord)
        · simp only [List.mem_singleton] at hv_u
          subst hv_u
          have hrem0 : remainingInDegree adj order v = 0 := by
            rw [← hinv.indeg_eq v]; exact hu_indeg0
          by_cases hw : w ∈ order
          · exact List.mem_append_left [v] hw
          · exact absurd hedge ((remainingInDegree_eq_zero_iff adj order v).mp hrem0 w hw)
      have hordered' : ∀ w v : Fin n, HasEdge adj w v → v ∈ order ++ [u] →
          (order ++ [u]).idxOf w < (order ++ [u]).idxOf v := by
        intro w v hedge hv
        rcases List.mem_append.mp hv with hv_ord | hv_u
        · have hw_ord : w ∈ order := hinv.pred_closed w v hedge hv_ord
          rw [idxOf_append_of_mem hw_ord, idxOf_append_of_mem hv_ord]
          exact hinv.ordered w v hedge hv_ord
        · simp only [List.mem_singleton] at hv_u
          rw [hv_u] at hedge ⊢
          have hrem0 : remainingInDegree adj order u = 0 := by
            rw [← hinv.indeg_eq u]; exact hu_indeg0
          have hw_ord : w ∈ order := by
            by_cases hw : w ∈ order
            · exact hw
            · exact absurd hedge ((remainingInDegree_eq_zero_iff adj order u).mp hrem0 w hw)
          rw [idxOf_append_of_mem hw_ord, idxOf_append_right_of_not_mem hu_not_order]
          have hlt : order.idxOf w < order.length := List.idxOf_lt_length_iff.mpr hw_ord
          simp only [List.idxOf_cons_self]
          omega
      exact {
        nodup := hnd_step
        indeg_eq := hindeg_eq'
        mem_queue_iff := hmem_q'
        pred_closed := hpred_closed'
        ordered := hordered'
      }
    have hfuel' : (order ++ [u]).length + fuel = n := by
      simp only [List.length_append, List.length_singleton]
      omega
    have ⟨hres_inv, hres_pre⟩ := kahnLoop_inv adj fuel queue' indeg' (order ++ [u]) hinv' hfuel'
    refine ⟨hres_inv, ?_⟩
    have hpre_step : order ++ (u :: qrest) <+: (order ++ [u]) ++ queue' := by
      dsimp only [queue']
      rw [hq']
      refine ⟨added, ?_⟩
      simp [List.append_assoc]
    exact List.IsPrefix.trans hpre_step hres_pre

private theorem kahnLoop_init_spec {n : Nat} (adj : Fin n → List (Fin n)) :
    let res := kahnLoop adj n (initialQueue adj) (initialInDegree adj) []
    KahnInv adj res [] (remainingInDegree adj res) ∧ initialQueue adj <+: res := by
  have h := kahnLoop_inv adj n (initialQueue adj) (initialInDegree adj) [] (kahnInv_init adj) (by simp)
  simpa using h

/-! ### Main Theorem 2: Permutation -/

/-- When `topoSort` succeeds, the output list has length `n`, contains no duplicates,
    and contains every vertex in `Fin n`. -/
theorem topoSort_permutation {n : Nat} (adj : Fin n → List (Fin n)) (order : List (Fin n))
    (h : topoSort adj = some order) :
    order.length = n ∧ order.Nodup ∧ ∀ v : Fin n, v ∈ order := by
  unfold topoSort at h
  dsimp only at h
  split at h
  · next hlen =>
    injection h with hEq
    subst hEq
    have hlen' : (kahnLoop adj n (initialQueue adj) (initialInDegree adj) []).length = n := by
      simpa using hlen
    have hnd : (kahnLoop adj n (initialQueue adj) (initialInDegree adj) []).Nodup := by
      simpa using (kahnLoop_init_spec adj).1.nodup
    exact ⟨hlen', hnd, nodup_length_eq_mem_all hnd hlen'⟩
  · cases h

/-! ### Main Theorem 1: Soundness -/

/-- Every directed edge `(u, v)` satisfies `pos(u) < pos(v)` in the output list of `topoSort`. -/
theorem topoSort_sound {n : Nat} (adj : Fin n → List (Fin n)) (order : List (Fin n))
    (h : topoSort adj = some order) (u v : Fin n) (hedge : HasEdge adj u v) :
    order.idxOf u < order.idxOf v := by
  have ⟨_, _, hmem⟩ := topoSort_permutation adj order h
  unfold topoSort at h
  dsimp only at h
  split at h
  · injection h with hEq
    subst hEq
    exact (kahnLoop_init_spec adj).1.ordered u v hedge (hmem v)
  · cases h

/-- Index-based soundness: if `order[i] = u`, `order[j] = v`, and `(u, v)` is an edge, then `i < j`. -/
theorem topoSort_sound_getElem {n : Nat} (adj : Fin n → List (Fin n)) (order : List (Fin n))
    (h : topoSort adj = some order) {i j : Nat}
    (hi : i < order.length) (hj : j < order.length)
    (hedge : HasEdge adj order[i] order[j]) : i < j := by
  have ⟨_, hnd, _⟩ := topoSort_permutation adj order h
  have hlt := topoSort_sound adj order h order[i] order[j] hedge
  rw [idxOf_getElem_of_nodup hnd i hi, idxOf_getElem_of_nodup hnd j hj] at hlt
  exact hlt

/-! ### Main Theorem 3: Completeness / Cycle-Detection Iff -/

private theorem path_idxOf_lt {n : Nat} {adj : Fin n → List (Fin n)} {order : List (Fin n)}
    (h : topoSort adj = some order) {u v : Fin n} (hp : Path adj u v) :
    order.idxOf u < order.idxOf v := by
  induction hp with
  | single hedge => exact topoSort_sound adj order h _ _ hedge
  | cons hedge _ ih => exact Nat.lt_trans (topoSort_sound adj order h _ _ hedge) ih

/-- If `topoSort` succeeds, the graph is acyclic. -/
theorem topoSort_some_acyclic {n : Nat} (adj : Fin n → List (Fin n)) (order : List (Fin n))
    (h : topoSort adj = some order) : IsAcyclic adj := by
  intro ⟨v, hp⟩
  exact Nat.lt_irrefl (order.idxOf v) (path_idxOf_lt h hp)

private theorem path_of_backward_chain {n : Nat} {adj : Fin n → List (Fin n)}
    (f : Nat → Fin n) (hstep : ∀ k, HasEdge adj (f (k + 1)) (f k)) :
    ∀ {i j : Nat}, i < j → Path adj (f j) (f i)
  | i, j + 1, hij => by
    by_cases heq : i = j
    · subst heq
      exact Path.single (hstep i)
    · have hlt : i < j := by omega
      exact Path.cons (hstep j) (path_of_backward_chain f hstep hlt)

/-- If `topoSort` returns `none`, the graph contains a directed cycle. -/
theorem topoSort_none_hasCycle {n : Nat} (adj : Fin n → List (Fin n))
    (h : topoSort adj = none) : HasCycle adj := by
  unfold topoSort at h
  dsimp only at h
  split at h
  · cases h
  · next hne =>
    let res := kahnLoop adj n (initialQueue adj) (initialInDegree adj) []
    have hinv : KahnInv adj res [] (remainingInDegree adj res) := (kahnLoop_init_spec adj).1
    have hnd : res.Nodup := by simpa using hinv.nodup
    have hle : res.length ≤ n := nodup_length_le_n hnd
    have hneq : res.length ≠ n := by simpa [res] using hne
    have hlt : res.length < n := by omega
    rcases exists_not_mem_of_length_lt hlt with ⟨v₀, hv₀⟩
    -- Constructively pick the first unvisited predecessor in `List.finRange n`.
    let pickPred (v : Fin n) : Fin n :=
      match (List.finRange n).find? (fun u => !(decide (u ∈ res)) && decide (v ∈ adj u)) with
      | some u => u
      | none => v₀
    have hpick : ∀ v : Fin n, v ∉ res → pickPred v ∉ res ∧ HasEdge adj (pickPred v) v := by
      intro v hv
      have hnonzero : remainingInDegree adj res v ≠ 0 := by
        intro hzero
        have hvq : v ∈ ([] : List (Fin n)) := (hinv.mem_queue_iff v).mpr ⟨hv, hzero⟩
        simp at hvq
      dsimp only [pickPred]
      cases hfind : (List.finRange n).find? (fun u => !(decide (u ∈ res)) && decide (v ∈ adj u)) with
      | none =>
        have hall : ∀ u : Fin n, u ∉ res → ¬ HasEdge adj u v := by
          intro u hu hedge
          have hfalse := List.find?_eq_none.mp hfind u (List.mem_finRange u)
          simp [hu] at hfalse
          exact hfalse hedge
        exact absurd ((remainingInDegree_eq_zero_iff adj res v).mpr hall) hnonzero
      | some w =>
        have hsat := List.find?_some hfind
        simp only [Bool.and_eq_true, Bool.not_eq_true', decide_eq_false_iff_not,
          decide_eq_true_eq] at hsat
        exact hsat
    -- Walk backward `n + 1` steps from `v₀`.
    let walk : Nat → Fin n := fun k => Nat.rec v₀ (fun _ prev => pickPred prev) k
    have hwalk_not_res : ∀ k, walk k ∉ res := by
      intro k
      induction k with
      | zero => exact hv₀
      | succ k ih => exact (hpick (walk k) ih).1
    have hwalk_edge : ∀ k, HasEdge adj (walk (k + 1)) (walk k) := by
      intro k
      exact (hpick (walk k) (hwalk_not_res k)).2
    -- Apply Pigeonhole Principle to `[walk 0, walk 1, ..., walk n]`.
    let trace : List (Fin n) := (List.range (n + 1)).map walk
    have hnot_nd : ¬ trace.Nodup := by
      intro hnd_trace
      have hle_t := nodup_length_le_n hnd_trace
      simp [trace] at hle_t
      omega
    rcases not_nodup_exists_dup hnot_nd with ⟨i, j, hij, hj, heq⟩
    have hj_lt : j < n + 1 := by simpa [trace] using hj
    have hi_lt : i < n + 1 := Nat.lt_trans hij hj_lt
    have hwalk_eq : walk i = walk j := by
      simpa [trace, List.getElem_map, List.getElem_range] using heq
    refine ⟨walk i, ?_⟩
    have hp : Path adj (walk j) (walk i) := path_of_backward_chain walk hwalk_edge hij
    rw [← hwalk_eq] at hp
    exact hp

/-- Cycle-detection iff: `topoSort` returns `none` iff the graph contains a directed cycle. -/
theorem topoSort_none_iff_hasCycle {n : Nat} (adj : Fin n → List (Fin n)) :
    topoSort adj = none ↔ HasCycle adj := by
  constructor
  · exact topoSort_none_hasCycle adj
  · intro hcyc
    cases h : topoSort adj with
    | none => rfl
    | some order => exact absurd hcyc (topoSort_some_acyclic adj order h)

/-- Acyclicity iff: `topoSort` returns `some` iff the graph is acyclic. -/
theorem topoSort_isSome_iff_acyclic {n : Nat} (adj : Fin n → List (Fin n)) :
    (topoSort adj).isSome ↔ IsAcyclic adj := by
  unfold IsAcyclic
  rw [← topoSort_none_iff_hasCycle]
  cases topoSort adj <;> simp

/-! ### Main Theorem 4: Determinism and FIFO Registration-Order Tie-Breaking -/

/-- Determinism: extensionally equal adjacency lists yield identical topological sort outputs. -/
theorem topoSort_deterministic {n : Nat} (adj₁ adj₂ : Fin n → List (Fin n))
    (h : ∀ u : Fin n, adj₁ u = adj₂ u) :
    topoSort adj₁ = topoSort adj₂ := by
  have heq : adj₁ = adj₂ := funext h
  rw [heq]

/-- FIFO queue order preservation at every step of `kahnLoop`: if `u` appears ahead of `v`
    in the active FIFO queue, then `u` appears ahead of `v` in the final emitted list. -/
theorem kahnLoop_fifo_order {n : Nat} (adj : Fin n → List (Fin n))
    (fuel : Nat) (queue : List (Fin n)) (indeg : Fin n → Nat) (order : List (Fin n))
    (hinv : KahnInv adj order queue indeg) (hfuel : order.length + fuel = n)
    {u v : Fin n} (hu : u ∈ queue) (hv : v ∈ queue)
    (hlt : queue.idxOf u < queue.idxOf v) :
    let res := kahnLoop adj fuel queue indeg order
    res.idxOf u < res.idxOf v := by
  have ⟨_, hpre⟩ := kahnLoop_inv adj fuel queue indeg order hinv hfuel
  have hu_not_ord : u ∉ order := ((hinv.mem_queue_iff u).mp hu).1
  have hv_not_ord : v ∉ order := ((hinv.mem_queue_iff v).mp hv).1
  have hlt_app : (order ++ queue).idxOf u < (order ++ queue).idxOf v := by
    rw [idxOf_append_right_of_not_mem hu_not_ord, idxOf_append_right_of_not_mem hv_not_ord]
    omega
  exact idxOf_lt_of_prefix hpre (List.mem_append_right order hu)
    (List.mem_append_right order hv) hlt_app

/-- The initial zero-in-degree vertices (in registration order) form an exact prefix
    of the `topoSort` output. -/
theorem topoSort_initialQueue_prefix {n : Nat} (adj : Fin n → List (Fin n)) (order : List (Fin n))
    (h : topoSort adj = some order) :
    initialQueue adj <+: order := by
  unfold topoSort at h
  dsimp only at h
  split at h
  · injection h with hEq
    subst hEq
    exact (kahnLoop_init_spec adj).2
  · cases h

private theorem idxOf_filter_lt_of_idxOf_lt {α : Type} [DecidableEq α] (p : α → Bool) :
    ∀ {l : List α} {u v : α}, l.Nodup → u ∈ l.filter p → v ∈ l.filter p →
      l.idxOf u < l.idxOf v → (l.filter p).idxOf u < (l.filter p).idxOf v
  | [], _, _, _, hu, _, _ => by simp at hu
  | a :: t, u, v, hnd, hu, hv, hlt => by
    rw [List.nodup_cons] at hnd
    have hpu : p u = true := (List.mem_filter.mp hu).2
    have hpv : p v = true := (List.mem_filter.mp hv).2
    have hu_mem : u ∈ a :: t := (List.mem_filter.mp hu).1
    have hv_mem : v ∈ a :: t := (List.mem_filter.mp hv).1
    cases hpa : p a with
    | true =>
      simp only [List.filter_cons, hpa, ↓reduceIte, List.idxOf_cons]
      by_cases hau : a = u
      · subst hau
        have hav : a ≠ v := by
          intro h; subst h; simp at hlt
        have hbeq : (a == v) = false := beq_eq_false_iff_ne.mpr hav
        simp [hbeq]
      · have hav : a ≠ v := by
          intro h; subst h
          have hbequ : (a == u) = false := beq_eq_false_iff_ne.mpr hau
          simp [List.idxOf_cons, hbequ] at hlt
        have hbequ : (a == u) = false := beq_eq_false_iff_ne.mpr hau
        have hbeqv : (a == v) = false := beq_eq_false_iff_ne.mpr hav
        simp only [hbequ, hbeqv, Bool.false_eq_true, ↓reduceIte]
        simp only [List.idxOf_cons, hbequ, hbeqv, Bool.false_eq_true, ↓reduceIte] at hlt
        have hu_t : u ∈ t.filter p := by
          simp only [List.mem_filter]
          exact ⟨by rcases List.mem_cons.mp hu_mem with rfl | ht; exact absurd rfl hau; exact ht, hpu⟩
        have hv_t : v ∈ t.filter p := by
          simp only [List.mem_filter]
          exact ⟨by rcases List.mem_cons.mp hv_mem with rfl | ht; exact absurd rfl hav; exact ht, hpv⟩
        exact Nat.succ_lt_succ (idxOf_filter_lt_of_idxOf_lt p hnd.2 hu_t hv_t (Nat.lt_of_succ_lt_succ hlt))
    | false =>
      simp only [List.filter_cons, hpa, Bool.false_eq_true, ↓reduceIte]
      have hau : a ≠ u := fun h => by subst h; rw [hpa] at hpu; cases hpu
      have hav : a ≠ v := fun h => by subst h; rw [hpa] at hpv; cases hpv
      have hbequ : (a == u) = false := beq_eq_false_iff_ne.mpr hau
      have hbeqv : (a == v) = false := beq_eq_false_iff_ne.mpr hav
      simp only [List.idxOf_cons, hbequ, hbeqv, Bool.false_eq_true, ↓reduceIte] at hlt
      have hu_t : u ∈ t.filter p := by
        simp only [List.mem_filter]
        exact ⟨by rcases List.mem_cons.mp hu_mem with rfl | ht; exact absurd rfl hau; exact ht, hpu⟩
      have hv_t : v ∈ t.filter p := by
        simp only [List.mem_filter]
        exact ⟨by rcases List.mem_cons.mp hv_mem with rfl | ht; exact absurd rfl hav; exact ht, hpv⟩
      exact idxOf_filter_lt_of_idxOf_lt p hnd.2 hu_t hv_t (Nat.lt_of_succ_lt_succ hlt)

private theorem idxOf_finRange {n : Nat} (u : Fin n) :
    (List.finRange n).idxOf u = u.val := by
  have hnd := List.nodup_finRange n
  have hlt : u.val < (List.finRange n).length := by simp
  have hget : (List.finRange n)[u.val]'hlt = u := by
    simp [List.getElem_finRange]
  conv => lhs; rw [← hget]
  exact idxOf_getElem_of_nodup hnd u.val hlt

/-- FIFO registration-order tie-breaking for zero-in-degree (source / independent) nodes:
    if `u` and `v` both have no incoming edges and `u.val < v.val`, then `u` precedes `v`
    in the output of `topoSort`. -/
theorem topoSort_fifo_sources {n : Nat} (adj : Fin n → List (Fin n)) (order : List (Fin n))
    (h : topoSort adj = some order) {u v : Fin n}
    (hu0 : initialInDegree adj u = 0) (hv0 : initialInDegree adj v = 0)
    (hlt : u.val < v.val) :
    order.idxOf u < order.idxOf v := by
  have hpre := topoSort_initialQueue_prefix adj order h
  have hu_q : u ∈ initialQueue adj := by
    simp [initialQueue, List.mem_finRange, hu0]
  have hv_q : v ∈ initialQueue adj := by
    simp [initialQueue, List.mem_finRange, hv0]
  have hlt_fr : (List.finRange n).idxOf u < (List.finRange n).idxOf v := by
    rw [idxOf_finRange, idxOf_finRange]; exact hlt
  have hlt_q : (initialQueue adj).idxOf u < (initialQueue adj).idxOf v :=
    idxOf_filter_lt_of_idxOf_lt (fun x => initialInDegree adj x == 0)
      (List.nodup_finRange n) hu_q hv_q hlt_fr
  exact idxOf_lt_of_prefix hpre hu_q hv_q hlt_q

/-- Every zero-in-degree source node is emitted before any node with positive in-degree. -/
theorem topoSort_fifo_sources_before_dependents {n : Nat} (adj : Fin n → List (Fin n))
    (order : List (Fin n)) (h : topoSort adj = some order) {u v : Fin n}
    (hu0 : initialInDegree adj u = 0) (hvpos : 0 < initialInDegree adj v) :
    order.idxOf u < order.idxOf v := by
  have hpre := topoSort_initialQueue_prefix adj order h
  have hu_q : u ∈ initialQueue adj := by
    simp [initialQueue, List.mem_finRange, hu0]
  have hv_nq : v ∉ initialQueue adj := by
    simp only [initialQueue, List.mem_filter, beq_iff_eq]
    intro ⟨_, h0⟩
    omega
  exact idxOf_lt_of_prefix_mem_not_mem hpre hu_q hv_nq

/-- Completely independent nodes (edgeless graph) preserve exact registration order
    `List.finRange n = [0, 1, ..., n - 1]`. -/
theorem topoSort_independent_order {n : Nat} (adj : Fin n → List (Fin n))
    (hnoedges : ∀ u : Fin n, adj u = []) :
    topoSort adj = some (List.finRange n) := by
  have hind0 : ∀ v : Fin n, initialInDegree adj v = 0 := by
    intro v
    apply (remainingInDegree_eq_zero_iff adj [] v).mpr
    intro u _ hedge
    simp [HasEdge, hnoedges u] at hedge
  have hq : initialQueue adj = List.finRange n := by
    unfold initialQueue
    apply List.filter_eq_self.mpr
    intro v _
    simp [hind0 v]
  have hacyc : IsAcyclic adj := by
    intro ⟨v, hp⟩
    cases hp with
    | single hedge => simp [HasEdge, hnoedges] at hedge
    | cons hedge _ => simp [HasEdge, hnoedges] at hedge
  have hsome : (topoSort adj).isSome := (topoSort_isSome_iff_acyclic adj).mpr hacyc
  cases hres : topoSort adj with
  | none => simp [hres] at hsome
  | some order =>
    have hpre : List.finRange n <+: order := by
      rw [← hq]
      exact topoSort_initialQueue_prefix adj order hres
    have ⟨hlen, _, _⟩ := topoSort_permutation adj order hres
    rcases hpre with ⟨s, hs⟩
    have hs_nil : s = [] := by
      have hlen_eq : (List.finRange n).length + s.length = n := by
        rw [← List.length_append, hs, hlen]
      rw [List.length_finRange] at hlen_eq
      exact List.eq_nil_of_length_eq_zero (by omega)
    subst hs_nil
    simp only [List.append_nil] at hs
    rw [← hs]

end GrassProof.TopoSort
