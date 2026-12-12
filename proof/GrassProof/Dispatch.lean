import GrassProof.Schedule

namespace GrassProof.Dispatch
open Schedule

/-!
# Update dispatch (grass_scheduler/src/manager/dispatch.rs)

The registry is the **current** update vector. A dispatch is a call to
`run_update_entry`, not a guarantee that a conditional system's body runs.
We project away setup, timings, resources, and namespace metadata: none
participate in the predicate in `run_phase`. Organization is separate; when
it reorders entries the input must be that reordered vector. Original
registration indices apply directly when that order is preserved (or within
each selected group if only whole groups moved).

Assume successful validation/preparation, including the prohibition on mixing
whole-type and variant selectors for one type. Type tokens model TypeId by
equality and Nat embeds u32 indices. RustDispatch refines this specification for a restricted loop.
-/

variable {α β σ : Type}

/-- The ascending index scan in one call of run_phase. -/
def scan (r : List α) (accept : α → Bool) : List Nat :=
  (List.range r.length).filter fun i => r[i]?.any accept

theorem mem_scan {r : List α} {accept : α → Bool} {i : Nat} :
    i ∈ scan r accept ↔ ∃ e, r[i]? = some e ∧ accept e = true := by
  simp only [scan, List.mem_filter, List.mem_range]
  cases h : r[i]? with
  | none => simp
  | some e =>
    obtain ⟨hi, _⟩ := List.getElem?_eq_some_iff.mp h
    simp [hi]

theorem scan_ordered (r : List α) (accept : α → Bool) :
    (scan r accept).Pairwise (· < ·) :=
  List.pairwise_lt_range.filter _

/-- A push leaves the old scan intact and contributes only at the end. -/
theorem scan_push (r : List α) (e : α) (accept : α → Bool) :
    scan (r ++ [e]) accept = scan r accept ++ (if accept e then [r.length] else []) := by
  simp only [scan, List.length_append, List.length_singleton, List.range_succ,
    List.filter_append, List.filter_cons, List.getElem?_concat_length,
    Option.any_some, List.filter_nil]
  congr 1
  exact List.filter_congr fun _ hi => by rw [List.getElem?_append_left (List.mem_range.mp hi)]

/-- Expand *visited* phases, not the static set of phases in a tree. -/
def expand (r : List α) (accept : β → α → Bool) (ps : List β) : List Nat :=
  ps.flatMap fun p => scan r (accept p)

theorem expand_append (r : List α) (accept : β → α → Bool) (xs ys : List β) :
    expand r accept (xs ++ ys) = expand r accept xs ++ expand r accept ys :=
  List.flatMap_append

theorem mem_expand {r : List α} {accept : β → α → Bool} {ps : List β} {i : Nat} :
    i ∈ expand r accept ps ↔ ∃ p ∈ ps, ∃ e, r[i]? = some e ∧ accept p e = true := by
  simp only [expand, List.mem_flatMap, mem_scan]

/-- Each registered slot runs once per matching visit, even for duplicate entries. -/
theorem count_expand {r : List α} {i : Nat} {e : α} (hi : r[i]? = some e)
    (accept : β → α → Bool) (ps : List β) :
    (expand r accept ps).count i = ps.countP (fun p => accept p e) := by
  induction ps with
  | nil => rfl
  | cons p ps ih =>
    have hn : (scan r (accept p)).Nodup :=
      (scan_ordered r (accept p)).imp fun h => Nat.ne_of_lt h
    change (scan r (accept p) ++ expand r accept ps).count i = _
    rw [List.count_append, hn.count, ih, List.countP_cons]
    simp [mem_scan, hi, Nat.add_comm]

/-- Differential-test API: exact phase keys, no intra-phase reordering. -/
def trace {α : Type} [DecidableEq α] (registered scheduled : List α) : List Nat :=
  expand registered (fun p e => decide (e = p)) scheduled

theorem mem_trace [DecidableEq α] {r ps : List α} {i : Nat} :
    i ∈ trace r ps ↔ ∃ p ∈ ps, r[i]? = some p := by
  simp [trace, mem_expand]

theorem count_trace [DecidableEq α] {r : List α} {i : Nat} {e : α}
    (hi : r[i]? = some e) (ps : List α) :
    (trace r ps).count i = ps.count e := by
  rw [trace, count_expand hi]
  induction ps with
  | nil => rfl
  | cons p ps ih => simp [List.countP_cons, List.count_cons, ih, show e = p ↔ p = e from eq_comm]

structure Entry (α : Type) where
  name : String
  typeId : α
  index : Nat

structure Selector (α : Type) where
  typeId : α
  variant : Option Nat

variable [DecidableEq α]

def selects (p : Selector α) (e : Entry α) : Bool :=
  decide (e.typeId = p.typeId) && p.variant.all (fun v => decide (e.index = v))

theorem selects_iff (p : Selector α) (e : Entry α) :
    selects p e = true ↔ e.typeId = p.typeId ∧ (p.variant = none ∨ p.variant = some e.index) := by
  unfold selects
  cases p.variant <;> simp
  exact fun _ => eq_comm

theorem exact_dispatch {r : List (Entry α)} {i : Nat} {ps : List (Selector α)} :
    i ∈ expand r selects ps ↔ ∃ p ∈ ps, ∃ e, r[i]? = some e ∧
      e.typeId = p.typeId ∧ (p.variant = none ∨ p.variant = some e.index) := by
  simp only [mem_expand, selects_iff]

theorem omitted {r : List (Entry α)} {i : Nat} {e : Entry α} (hi : r[i]? = some e)
    {ps : List (Selector α)} (miss : ∀ p ∈ ps, selects p e = false) :
    i ∉ expand r selects ps := by
  rw [mem_expand]
  rintro ⟨p, hp, f, hf, h⟩
  have := Option.some.inj (hi.symm.trans hf)
  subst f
  simp [miss p hp] at h

/-- Exact-key traces are the per-variant specialization of Rust dispatch. -/
theorem variant_trace (r : List (Entry α)) (ps : List (α × Nat)) :
    expand r selects (ps.map fun k => ⟨k.1, some k.2⟩) =
      trace (r.map fun e => (e.typeId, e.index)) ps := by
  simp only [trace, expand, List.flatMap_map, scan, List.length_map]
  congr 1
  funext p
  apply List.filter_congr
  intro i _
  rw [List.getElem?_map]
  cases p
  apply Bool.eq_iff_iff.mpr
  cases r[i]? <;> simp [selects]

/-- Projected manager with an installed schedule. -/
structure Manager (α σ : Type) where
  updates : List (Entry α)
  root : ScheduleNode σ (Selector α)
  cursor : ExecutionState

namespace Manager

variable (m : Manager α σ)

def register (e : Entry α) : Manager α σ :=
  { m with updates := m.updates ++ [e] }

/-- has_update_system compares system names, not phase keys. -/
def has (name : String) : Bool :=
  m.updates.any fun e => e.name == name

omit [DecidableEq α] in
theorem has_iff (name : String) :
    m.has name = true ↔ ∃ e ∈ m.updates, e.name = name := by
  simp [has]

omit [DecidableEq α] in
theorem has_register (e : Entry α) (name : String) :
    (m.register e).has name = (m.has name || e.name == name) := by
  simp [register, has]

/-- A late system is visible on every subsequent matching visit, without
reinstalling. This scan identity is before any further organization; it
does not imply that unprepared Rust systems are safe to execute. -/
theorem late_registration (e : Entry α) (p : Selector α) :
    (m.register e).root = m.root ∧ (m.register e).cursor = m.cursor ∧
    scan (m.register e).updates (selects p) =
      scan m.updates (selects p) ++ (if selects p e then [m.updates.length] else []) :=
  ⟨rfl, rfl, scan_push _ _ _⟩

/-- Cursor guard of set_schedule. None models rejection, not recovery from panic. -/
def replace (root : ScheduleNode σ (Selector α)) : Option (Manager α σ) :=
  if m.cursor = .notStarted then some { m with root } else none

omit [DecidableEq α] in
theorem replace_suspended (root : ScheduleNode σ (Selector α)) (h : m.cursor ≠ .notStarted) :
    m.replace root = none := by
  simp [replace, h]

omit [DecidableEq α] in
theorem replace_idle (root : ScheduleNode σ (Selector α)) (h : m.cursor = .notStarted) :
    m.replace root = some ⟨m.updates, root, .notStarted⟩ := by
  simp [replace, h]

end Manager

/-- A total transition per update slot. State includes anything observable by
branch or loop predicates. As in Schedule, predicates are pure and the
registry is fixed throughout a timestep, including across yields. -/
def semantics (r : List (Entry α)) (step : σ → Nat → σ) : Semantics σ (Selector α) :=
  ⟨fun p s => (scan r (selects p)).foldl step s⟩

section Replay

variable (r : List (Entry α)) (step : σ → Nat → σ)

/-- The result's state is obtained by executing exactly the expanded trace. -/
def Replays (s : σ) : EvalResult σ (Selector α) → Prop
  | .complete t ps | .panicked t ps => t = (expand r selects ps).foldl step s

private theorem chain {s t : σ} {ps : List (Selector α)} {res : EvalResult σ (Selector α)}
    (h : Replays r step s (.complete t ps)) (k : Replays r step t res) :
    Replays r step s (res.prependTrace ps) := by
  cases res <;> simp only [EvalResult.prependTrace, Replays, expand_append,
    List.foldl_append] at h k ⊢ <;> rw [← h, k]

local notation "sem" => semantics r step

private theorem loop_replay (body : σ → EvalResult σ (Selector α))
    (hb : ∀ s, Replays r step s (body s)) (cond : σ → Bool)
    (om : OnMax (σ → EvalResult σ (Selector α)))
    (hr : ∀ f, om = .rollback f → ∀ s, Replays r step s (f s)) :
    ∀ n s, Replays r step s (evalLoopAux body cond om n s)
  | 0, s => by
    cases om with
    | rollback f => exact hr f rfl s
    | _ => rfl
  | n + 1, s => by
    have h := hb s
    cases he : body s with
    | panicked t ps =>
      rw [he] at h
      simpa only [evalLoopAux, he] using h
    | complete t ps =>
      rw [he] at h
      simp only [evalLoopAux, he]
      split
      · exact h
      · exact chain r step h (loop_replay body hb cond om hr n t)

mutual
  theorem eval_replay : ∀ (node : ScheduleNode σ (Selector α)) (s : σ),
      Replays r step s (eval sem node s)
    | .phase p, s => by simp [eval, Replays, semantics, expand]
    | .exportedSeam _, _ => rfl
    | .sequence cs, s => seq_replay cs s
    | .branch arms, s => branch_replay arms s
    | .loop body cond n om, s => by
      apply loop_replay r step (eval sem body) (eval_replay body) cond (onMaxToEval sem om) _ n s
      intro f hf
      cases om with
      | rollback rb =>
        injection hf with he
        subst f
        exact eval_replay rb
      | _ => cases hf

  private theorem seq_replay : ∀ (cs : List (ScheduleNode σ (Selector α))) (s : σ),
      Replays r step s (evalSeq sem cs s)
    | [], _ => rfl
    | c :: cs, s => by
      have h := eval_replay c s
      cases he : eval sem c s with
      | panicked t ps =>
        rw [he] at h
        simpa only [evalSeq, he] using h
      | complete t ps =>
        rw [he] at h
        simp only [evalSeq, he]
        exact chain r step h (seq_replay cs t)

  private theorem branch_replay :
      ∀ (arms : List ((σ → Bool) × ScheduleNode σ (Selector α))) (s : σ),
      Replays r step s (evalBranch sem arms s)
    | [], _ => rfl
    | (cond, body) :: rest, s => by
      rw [evalBranch]
      split
      · exact eval_replay body s
      · exact branch_replay rest s
end

/-- Observe the update indices, rather than selectors, from a complete
resumption run. Preserve faults and distinguish them from empty traces. -/
def observe : ResumeResult σ (Selector α) → ResumeResult σ Nat
  | .complete t ps => .complete t (expand r selects ps)
  | .panicked t ps => .panicked t (expand r selects ps)
  | .invalid => .invalid
  | .outOfFuel => .outOfFuel

/-- Repeatedly resuming, with no external state changes at seams, gives the
same ordered update calls, outcome and replayed state as big-step execution. -/
theorem resume_dispatch (node : ScheduleNode σ (Selector α)) (s : σ) :
    observe r (resumeToCompletion sem node s) =
      match eval sem node s with
      | .complete _ ps =>
        .complete ((expand r selects ps).foldl step s) (expand r selects ps)
      | .panicked _ ps =>
        .panicked ((expand r selects ps).foldl step s) (expand r selects ps) := by
  rw [exported_seam_resumption_equivalence]
  have h := eval_replay r step node s
  cases he : eval sem node s <;> rw [he] at h <;>
    simp only [Replays] at h <;> simp only [ResumeResult.ofEval, observe, h]

end Replay

/-- After successful replacement, the next fresh timestep uses the new
tree's visits and the same registry. No old phase list is appended or cached. -/
theorem replacement_dispatch {m m' : Manager α σ} {root : ScheduleNode σ (Selector α)}
    (h : m.replace root = some m') (step : σ → Nat → σ) (s : σ) :
    m'.cursor = .notStarted ∧ m'.updates = m.updates ∧
    observe m'.updates (resumeToCompletion (semantics m'.updates step) m'.root s) =
      observe m.updates (ResumeResult.ofEval (eval (semantics m.updates step) root s)) := by
  by_cases hc : m.cursor = .notStarted
  · rw [m.replace_idle root hc] at h
    cases h
    exact ⟨rfl, rfl, congrArg (observe m.updates)
      (exported_seam_resumption_equivalence _ _ _)⟩
  · rw [m.replace_suspended root hc] at h
    cases h

end GrassProof.Dispatch
