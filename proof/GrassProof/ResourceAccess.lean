import Std

/-!
Guard accounting for grass_scheduler/src/param/mod.rs after prepare. A present
Option uses the same request as its required counterpart; missing represents
only an optional usize::MAX. Assume stable, correctly typed, distinct cells,
sequential retrieval, sufficient reader counter capacity, and RefCell's
admission rules. Each acquired guard stays live until dropped exactly once;
unwinding drops the acquired prefix, without leaks, abort or a second panic.
The callback neither escapes guards nor changes ambient borrows. Reverse
release models stack cleanup; only final counts matter on callback return.
This does not verify RefCell, pointer provenance, custom parameters, or rollback
of resource values. The state counts guards, not phase-level access metadata.
-/
namespace GrassProof.ResourceAccess

structure Cell where
  readers : Nat
  writers : Nat
  deriving DecidableEq, Repr

abbrev State := Nat → Cell

def Safe (s : State) : Prop :=
  ∀ i, (s i).writers = 0 ∨ s i = ⟨0, 1⟩

inductive Param where
  | read (slot : Nat)
  | write (slot : Nat)
  | missing
  deriving Repr

open Param

def touches (i : Nat) : Param → Prop
  | .read j | .write j => i = j
  | missing => False

def put (s : State) (i : Nat) (c : Cell) : State :=
  fun j => if j = i then c else s j

def acquire (s : State) : Param → Option State
  | missing => some s
  | .read i => if (s i).writers = 0 then some (put s i ⟨(s i).readers + 1, 0⟩) else none
  | write i => if s i = ⟨0, 0⟩ then some (put s i ⟨0, 1⟩) else none

/-- Only applied to a request owned by the current frame. -/
def release (s : State) : Param → State
  | missing => s
  | .read i => put s i ⟨(s i).readers - 1, 0⟩
  | write i => put s i ⟨0, 0⟩

theorem compatible_reads (s : State) (i : Nat) (h : (s i).writers = 0) :
    ∃ t, acquire s (.read i) = some t ∧
      t i = ⟨(s i).readers + 1, 0⟩ ∧ (acquire t (.read i)).isSome := by
  simp [acquire, h, put]

theorem write_iff_idle (s : State) (i : Nat) :
    (acquire s (.write i)).isSome ↔ s i = ⟨0, 0⟩ := by
  simp [acquire]

theorem exclusive (s t : State) (i : Nat) (h : acquire s (.write i) = some t) :
    t i = ⟨0, 1⟩ ∧ acquire t (.read i) = none ∧ acquire t (.write i) = none := by
  simp [acquire] at h
  obtain ⟨_, rfl⟩ := h
  simp [acquire, put]

theorem undo {s t : State} {p : Param} (h : acquire s p = some t) :
    release t p = s := by
  cases p with
  | missing => simpa [acquire, release] using h.symm
  | read i | write i =>
    simp [acquire] at h
    obtain ⟨hc, rfl⟩ := h
    funext j
    by_cases e : j = i
    · subst j
      cases hi : s i <;> simp [hi] at hc <;> simp [release, put, *]
    · simp [release, put, e]

theorem preserved {s t : State} {p : Param} (hs : Safe s)
    (h : acquire s p = some t) : Safe t := by
  intro j
  cases p with
  | missing => simp [acquire] at h; subst t; exact hs j
  | read i | write i =>
    simp [acquire] at h
    obtain ⟨_, rfl⟩ := h
    by_cases e : j = i
    · simp [put, e]
    · simpa [put, e] using hs j

theorem acquire_frame {s t : State} {p : Param} {i : Nat}
    (h : acquire s p = some t) (hp : ¬ touches i p) : t i = s i := by
  cases p <;> simp [acquire, touches] at h hp
  · rw [← h.2]; simp [put, hp]
  · rw [← h.2]; simp [put, hp]
  · rw [← h]

/-- A matched drop reverses a legal acquisition at the current counts.
Guard identity and ownership are trusted; readers of one slot are interchangeable. -/
inductive Step (p : Param) (s t : State) : Prop where
  | take (h : acquire s p = some t)
  | reject (h : acquire s p = none) (same : t = s)
  | drop (h : acquire t p = some s)

theorem step_safe {s t : State} {p : Param} (hs : Safe s) (step : Step p s t) :
    Safe t := by
  cases step with
  | take h => exact preserved hs h
  | reject _ same => exact same.symm ▸ hs
  | drop h =>
    intro i
    by_cases hp : touches i p
    · cases p <;> simp [touches, acquire] at hp h
      · subst i; exact Or.inl h.1
      · subst i; simp [h.1]
    · rw [← acquire_frame h hp]
      exact hs i

/-- Arbitrary chronological sequences, including non-LIFO drops and rejected requests. -/
inductive Trace : State → List Param → State → Prop where
  | nil (s : State) : Trace s [] s
  | cons {s t u : State} {p : Param} {ps : List Param}
      (step : Step p s t) (rest : Trace t ps u) : Trace s (p :: ps) u

theorem trace_invariant {s t : State} {ps : List Param} (run : Trace s ps t)
    (hs : Safe s) : Safe t ∧ ∀ i, (∀ p ∈ ps, ¬ touches i p) → t i = s i := by
  induction run with
  | nil => exact ⟨hs, fun _ _ => rfl⟩
  | cons step _ ih =>
    obtain ⟨safe, frame⟩ := ih (step_safe hs step)
    refine ⟨safe, ?_⟩
    intro i free
    simp only [List.forall_mem_cons] at free
    rw [frame i free.2]
    cases step with
    | take h => exact acquire_frame h free.1
    | reject _ same => rw [same]
    | drop h => exact (acquire_frame h free.1).symm

/-- Failure unwinds one successful acquisition per recursive frame. -/
def attempt (s : State) : List Param → Bool × State
  | [] => (true, s)
  | p :: ps =>
    match acquire s p with
    | none => (false, s)
    | some t =>
      let r := attempt t ps
      if r.1 then r else (false, release r.2 p)

/-- Release the full parameter list after callback return or panic. -/
def finish (s : State) : List Param → State
  | [] => s
  | p :: ps => release (finish s ps) p

theorem cleanup (ps : List Param) (s : State) :
    (if (attempt s ps).1 then finish (attempt s ps).2 ps else (attempt s ps).2) = s := by
  induction ps generalizing s with
  | nil => rfl
  | cons p ps ih =>
    cases h : acquire s p with
    | none => simp [attempt, h]
    | some t =>
      have undoTail := ih t
      cases b : (attempt t ps).1 <;>
        simp [b] at undoTail <;> simp [attempt, h, b, finish, undoTail, undo h]

theorem failure_restores (ps : List Param) (s : State) (h : (attempt s ps).1 = false) :
    (attempt s ps).2 = s := by
  simpa [h] using cleanup ps s

theorem trace_safe (ps : List Param) {s : State} (hs : Safe s) :
    Safe (attempt s ps).2 := by
  induction ps generalizing s with
  | nil => exact hs
  | cons p ps ih =>
    cases b : (attempt s (p :: ps)).1 with
    | false => rwa [failure_restores _ _ b]
    | true =>
      cases h : acquire s p with
      | none => simp [attempt, h] at b
      | some t =>
        cases c : (attempt t ps).1 <;> simp [attempt, h, c] at b ⊢
        exact ih (preserved hs h)

theorem disjoint (ps : List Param) (s : State) (i : Nat)
    (free : ∀ p ∈ ps, ¬ touches i p) : (attempt s ps).2 i = s i := by
  induction ps generalizing s with
  | nil => rfl
  | cons p ps ih =>
    simp only [List.forall_mem_cons] at free
    cases h : acquire s p with
    | none => simp [attempt, h]
    | some t =>
      have frame := acquire_frame h free.1
      cases b : (attempt t ps).1 with
      | true => simpa [attempt, h, b] using (ih t free.2).trans frame
      | false => exact congrFun (failure_restores _ _ (by simp [attempt, h, b])) i

/-- A completed call leaves the next system in the same phase free to reuse its slots. -/
theorem sequential (ps qs : List Param) (s : State) (h : (attempt s ps).1 = true) :
    attempt (finish (attempt s ps).2 ps) qs = attempt s qs := by
  have restored := cleanup ps s
  simp [h] at restored
  rw [restored]

end GrassProof.ResourceAccess
