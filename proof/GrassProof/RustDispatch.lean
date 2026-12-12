import GrassProof.Dispatch

namespace GrassProof.RustDispatch
open Dispatch

/-!
A restricted Rust loop: scan the fixed vector, read the phase at the current
index, and conditionally call run_update_entry. The renderer and interpreter
share the statement and guard syntax. The Rust spelling of each primitive and the fixed loop
skeleton are trusted; DispatchSource.lean checks the complete module text.
-/

structure Phase (α : Type) where
  typeId : α
  index : UInt32

structure Request (α : Type) where
  typeId : α
  variant : Option UInt32

variable {α σ : Type}

def Phase.entry (p : Phase α) : Entry α := ⟨"", p.typeId, p.index.toNat⟩

def Request.selector (q : Request α) : Selector α :=
  ⟨q.typeId, q.variant.map UInt32.toNat⟩

inductive Guard where
  | typeEq
  | variantEq
  | both (left right : Guard)

inductive Statement where
  | call
  | whenTrue (condition : Guard) (body : Statement)
  | seq (first second : Statement)

def guard : Guard := .both .typeEq .variantEq

def program : Statement := .whenTrue guard .call

def Guard.rust : Guard → String
  | .typeEq => "phase.schedule_type_id == type_id"
  | .variantEq => "variant.is_none_or(|index| phase.index == index)"
  | .both l r => l.rust ++ " && " ++ r.rust

def Statement.rust (indent : String) : Statement → List String
  | .call => [indent ++ "self.run_update_entry(idx);"]
  | .whenTrue g body =>
    [indent ++ "if " ++ g.rust, indent ++ "{"] ++ body.rust (indent ++ "    ") ++ [indent ++ "}"]
  | .seq a b => a.rust indent ++ b.rust indent

def render (body : Statement) : String :=
  String.intercalate "\n" <| [
    "#![deny(dead_code)]", "", "use super::{Scheduler, TypeId};",
    "",
    "impl Scheduler {",
    "    pub(super) fn run_phase(&mut self, type_id: TypeId, variant: Option<u32>) {",
    "        for idx in 0..self.update_systems.len() {",
    "            let phase = &self.update_systems[idx].1;"] ++
    body.rust "            " ++ [
    "        }",
    "    }",
    "}", ""]

variable [DecidableEq α]

def Guard.eval (q : Request α) (p : Phase α) : Guard → Bool
  | .typeEq => decide (p.typeId = q.typeId)
  | .variantEq => match q.variant with
    | none => true
    | some i => p.index == i
  | .both l r => if l.eval q p then r.eval q p else false

theorem guard_correct (q : Request α) (p : Phase α) :
    guard.eval q p = selects q.selector p.entry := by
  cases q with
  | mk t v =>
    apply Bool.eq_iff_iff.mpr
    cases v <;> by_cases h : p.typeId = t <;>
      simp [guard, Guard.eval, Request.selector, Phase.entry, selects, h,
        UInt32.toNat_inj]

def Statement.eval (q : Request α) (p : Phase α) (call : σ → Nat → σ) (i : Nat) :
    Statement → σ → σ
  | .call, s => call s i
  | .whenTrue g body, s => if g.eval q p then body.eval q p call i s else s
  | .seq a b, s => b.eval q p call i (a.eval q p call i s)

/-- A checked index read; none represents a bounds failure, not a skipped call. -/
def iteration (body : Statement) (r : List (Phase α)) (q : Request α)
    (call : σ → Nat → σ) (s : σ) (i : Nat) : Option σ := do
  let phase ← r[i]?
  return body.eval q phase call i s

def execute (body : Statement) (r : List (Phase α)) (q : Request α)
    (call : σ → Nat → σ) (s : σ) : Option σ :=
  (List.range r.length).foldlM (iteration body r q call) s

/-- Loop invariant for every prefix of the vector, including the empty prefix. -/
private theorem prefix_correct (r : List (Phase α)) (q : Request α)
    (call : σ → Nat → σ) (s : σ) (n : Nat) (bound : n ≤ r.length) :
    (List.range n).foldlM (iteration program r q call) s =
      some (((List.range n).filter fun i =>
        (r.map Phase.entry)[i]?.any (selects q.selector)).foldl call s) := by
  induction n with
  | zero => rfl
  | succ n ih =>
    have h : n < r.length := bound
    rw [List.range_succ, List.foldlM_append, ih (Nat.le_of_lt h),
        List.filter_append, List.foldl_append]
    simp only [List.foldlM_cons, List.foldlM_nil, Option.bind_some, Option.pure_def,
      Option.bind_eq_bind, List.filter_cons, List.getElem?_map, List.getElem?_eq_getElem h,
      Option.map_some, Option.any_some, List.filter_nil, iteration, program, Statement.eval, guard_correct]
    split <;> rfl

/-- Every lookup succeeds; all returning state transitions occur in specification order. -/
theorem execute_correct (r : List (Phase α)) (q : Request α)
    (call : σ → Nat → σ) (s : σ) :
    execute program r q call s =
      some ((scan (r.map Phase.entry) (selects q.selector)).foldl call s) := by
  unfold execute scan
  rw [List.length_map]
  exact prefix_correct r q call s _ (Nat.le_refl _)

theorem phase_correct (r : List (Phase α)) (q : Request α)
    (call : σ → Nat → σ) (s : σ) :
    execute program r q call s =
      some ((semantics (r.map Phase.entry) call).runPhase q.selector s) :=
  execute_correct r q call s

/-- Arbitrary sequences of phase visits refine Dispatch.expand, not just individual calls. -/
theorem visits_correct (r : List (Phase α)) (qs : List (Request α))
    (call : σ → Nat → σ) (s : σ) :
    qs.foldlM (fun acc q => execute program r q call acc) s =
      some ((expand (r.map Phase.entry) selects (qs.map Request.selector)).foldl call s) := by
  induction qs generalizing s with
  | nil => rfl
  | cons q qs ih =>
    rw [List.foldlM_cons, execute_correct, List.map_cons, expand, List.flatMap_cons, List.foldl_append]
    exact ih _

private theorem record_calls (xs acc : List Nat) :
    xs.foldl (fun log i => log ++ [i]) acc = acc ++ xs := by
  induction xs generalizing acc with
  | nil => simp
  | cons i xs ih => rw [List.foldl_cons, ih, List.append_assoc]; rfl

/-- No bounds faults, skipped slots, duplicates or reordering relative to the specification. -/
theorem trace_correct (r : List (Phase α)) (qs : List (Request α)) :
    qs.foldlM (fun acc q => execute program r q (fun log i => log ++ [i]) acc) [] =
      some (expand (r.map Phase.entry) selects (qs.map Request.selector)) := by
  rw [visits_correct, record_calls, List.nil_append]

end GrassProof.RustDispatch
