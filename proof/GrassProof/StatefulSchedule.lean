import GrassProof.Snapshot
import GrassProof.Schedule

namespace GrassProof.StatefulSchedule
open Schedule

/-- A failed guard can update memory before the next arm is tested. -/
structure Effects (σ P G : Type) where
  phase : P → σ → σ
  check : G → σ → σ × Bool

/-- Chained choices represent first-match branches; the loop fallback runs on exhaustion. -/
inductive Program (P G : Type) where
  | skip
  | abort
  | phase (p : P)
  | seam (id : SeamId)
  | seq (a b : Program P G)
  | choice (guard : G) (yes no : Program P G)
  | repeatUntil (body : Program P G) (guard : G) (limit : Nat) (fallback : Program P G)

variable {σ P G : Type}
abbrev Event (P G : Type) := Sum P G
abbrev Result (σ P G : Type) := EvalResult (σ × Bool) (Event P G)
abbrev Node (σ P G : Type) := ScheduleNode (σ × Bool) (Event P G)

def after (r : Result σ P G) (next : σ × Bool → Result σ P G) : Result σ P G :=
  match r with
  | .panicked s tr => .panicked s tr
  | .complete s tr => (next s).prependTrace tr

/-- A completed body triggers exactly one check, including on the last allowed iteration. -/
def iterate (e : Effects σ P G) (body : σ × Bool → Result σ P G) (g : G)
    (fallback : σ × Bool → Result σ P G) : Nat → σ × Bool → Result σ P G
  | 0, s => fallback s
  | n+1, s =>
    match body s with
    | .panicked t tr => .panicked t tr
    | .complete t tr =>
      let checked := e.check g t.1
      let events := tr ++ [.inr g]
      if checked.2 then .complete checked events
      else (iterate e body g fallback n checked).prependTrace events

/-- Direct interpreter; only the newly returned decision controls a branch or loop. -/
def run (e : Effects σ P G) : Program P G → σ × Bool → Result σ P G
  | .skip, s | .seam _, s => .complete s []
  | .abort, s => .panicked s []
  | .phase p, s => .complete (e.phase p s.1, s.2) [.inl p]
  | .seq a b, s => after (run e a s) (run e b)
  | .choice g a b, s =>
    let t := e.check g s.1
    (if t.2 then run e a t else run e b t).prependTrace [.inr g]
  | .repeatUntil body g n fallback, s => iterate e (run e body) g (run e fallback) n s

def semantics (e : Effects σ P G) : Semantics (σ × Bool) (Event P G) where
  runPhase
    | .inl p, s => (e.phase p s.1, s.2)
    | .inr g, s => e.check g s.1

/-- Lower each effectful check to a single event followed by a pure read of its decision. -/
def lower : Program P G → Node σ P G
  | .skip => .sequence []
  | .abort => .loop (.sequence []) Prod.snd 0 .panic
  | .phase p => .phase (.inl p)
  | .seam id => .exportedSeam id
  | .seq a b => .sequence [lower a, lower b]
  | .choice g a b => .sequence [.phase (.inr g),
      .branch [(Prod.snd, lower a), (fun _ => true, lower b)]]
  | .repeatUntil body g n fallback =>
    .loop (.sequence [lower body, .phase (.inr g)]) Prod.snd n (.rollback (lower fallback))

private theorem single (sem : Semantics (σ × Bool) (Event P G)) (n : Node σ P G) (s : σ × Bool) :
    evalSeq sem [n] s = eval sem n s := by
  rw [evalSeq]
  cases eval sem n s <;> simp [evalSeq, EvalResult.prependTrace]

private theorem loop_correct (e : Effects σ P G) (body fallback : Node σ P G) (g : G)
    (n : Nat) (s : σ × Bool) :
    evalLoopAux (eval (semantics e) (.sequence [body, .phase (.inr g)])) Prod.snd
      (.rollback (eval (semantics e) fallback)) n s =
    iterate e (eval (semantics e) body) g (eval (semantics e) fallback) n s := by
  induction n generalizing s with
  | zero => rfl
  | succ n ih =>
    rw [evalLoopAux, iterate, eval, evalSeq]
    cases eval (semantics e) body s with
    | panicked => rfl
    | complete t tr =>
      simp only [single, eval, semantics, EvalResult.prependTrace]
      exact congrArg (fun r => if (e.check g t.1).2 then
        EvalResult.complete (e.check g t.1) (tr ++ [.inr g])
        else EvalResult.prependTrace (tr ++ [.inr g]) r) (ih (e.check g t.1))

theorem lower_correct (e : Effects σ P G) (p : Program P G) :
    eval (semantics e) (lower p) = run e p := by
  induction p with
  | skip | abort | phase | seam => funext s; rfl
  | seq a b ha hb =>
    funext s
    rw [lower, eval, evalSeq, run, ha]
    cases run e a s with
    | panicked => rfl
    | complete => simp only [after, single, hb]
  | choice g a b ha hb =>
    funext s
    rw [lower, eval, evalSeq, eval, run]
    simp only [single, eval, evalBranch, ha, hb, ↓reduceIte]
    rfl
  | repeatUntil body g n fallback hb hf =>
    funext s
    rw [lower, eval, onMaxToEval, loop_correct, hb, hf, run]

/-- Resumption preserves condition memory, check order, phases and the terminal outcome. -/
theorem resume_correct (e : Effects σ P G) (p : Program P G) (s : σ × Bool) :
    resumeToCompletion (semantics e) (lower p) s = ResumeResult.ofEval (run e p s) := by
  rw [exported_seam_resumption_equivalence, lower_correct]

end GrassProof.StatefulSchedule

namespace GrassProof.StatefulSchedule.Checkpoint
open Schedule

inductive Op where
  | save | step | restore | clear
  deriving DecidableEq, Repr

def effects (target : Nat) : Effects (Snapshot Nat) Op Unit where
  phase
    | .save => Snapshot.save
    | .step => fun s => { s with live := s.live + 1 }
    | .restore => Snapshot.restore
    | .clear => Snapshot.clear
  check _ s := (s, s.live == target)

def body : Program Op Unit := .seq (.phase .step) (.seam "trial")

def undo : Program Op Unit :=
  .seq (.seam "undo") (.seq (.phase .restore) (.seam "restored"))

/-- Save once outside the loop. Only the explicit fallback restores the slot. -/
def plan (limit : Nat) : Program Op Unit :=
  .seq (.phase .save) (.repeatUntil body () limit undo)

def trials : Nat → List (Event Op Unit)
  | 0 => []
  | n+1 => .inl .step :: .inr () :: trials n

private theorem exhausted (n x v target : Nat) (h : target ≤ x ∨ x + n < target) :
    iterate (effects target) (run (effects target) body) () (run (effects target) undo)
      n (⟨x, some v⟩, false) =
      .complete (⟨v, none⟩, false) (trials n ++ [.inl .restore]) := by
  induction n generalizing x with
  | zero => rfl
  | succ n ih =>
    have ne : x + 1 ≠ target := by omega
    have next := ih (x+1) (by omega)
    rw [iterate]
    simp [body, run, after, effects, beq_eq_false_iff_ne.mpr ne,
      EvalResult.prependTrace, trials] at next ⊢
    rw [next]

private theorem lastCheck (n x v target : Nat) (h : x + (n+1) = target) :
    iterate (effects target) (run (effects target) body) () (run (effects target) undo)
      (n+1) (⟨x, some v⟩, false) =
      .complete (⟨target, some v⟩, true) (trials (n+1)) := by
  induction n generalizing x with
  | zero =>
    subst target
    simp [iterate, body, run, after, effects, EvalResult.prependTrace, trials]
  | succ n ih =>
    have ne : x + 1 ≠ target := by omega
    have next := ih (x+1) (by omega)
    rw [iterate]
    simp [body, run, after, effects, beq_eq_false_iff_ne.mpr ne,
      EvalResult.prependTrace, trials] at next ⊢
    rw [next]

/-- A target outside the checked interval triggers exactly one explicit restore. -/
theorem resume_exhausted (s : Snapshot Nat) (limit target : Nat)
    (h : target ≤ s.live ∨ s.live + limit < target) :
    resumeToCompletion (semantics (effects target)) (lower (plan limit)) (s, false) =
      .complete (⟨s.live, none⟩, false) (.inl .save :: (trials limit ++ [.inl .restore])) := by
  rw [resume_correct, plan, run, run, after, run]
  change ResumeResult.ofEval (EvalResult.prependTrace [.inl Op.save]
    (iterate (effects target) (run (effects target) body) () (run (effects target) undo)
      limit (⟨s.live, some s.live⟩, false))) = _
  rw [exhausted _ _ _ _ h]
  rfl

/-- Zero iterations dispatch directly to rollback, even at the target. -/
theorem resume_zero (s : Snapshot Nat) (target : Nat) :
    resumeToCompletion (semantics (effects target)) (lower (plan 0)) (s, false) =
      .complete (⟨s.live, none⟩, false) [.inl .save, .inl .restore] :=
  resume_exhausted s 0 target (by omega)

/-- A true final check keeps the tentative value and leaves the save available. -/
theorem resume_final_check (s : Snapshot Nat) (n : Nat) :
    resumeToCompletion (semantics (effects (s.live + (n+1)))) (lower (plan (n+1))) (s, false) =
      .complete (⟨s.live + (n+1), some s.live⟩, true) (.inl .save :: trials (n+1)) := by
  rw [resume_correct, plan, run, run, after, run]
  rw [show (effects (s.live + (n+1))).phase .save s = ⟨s.live, some s.live⟩ from rfl]
  rw [lastCheck _ _ _ _ rfl]
  rfl

end GrassProof.StatefulSchedule.Checkpoint
