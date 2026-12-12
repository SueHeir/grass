import GrassProof.RoutedExchange

namespace GrassProof.RoutedExchange

variable {P : Nat} {α : Type} {outgoing : Rank P → List (RoutedRecord P α)}
    {tag : Nat} {Step : NbxState P α → NbxState P α → Prop}

/-- Polls may stutter; the trace is extended by idle polls after completion. -/
structure PollRun (Step : NbxState P α → NbxState P α → Prop)
    (initial : NbxState P α) (run : Nat → NbxState P α) : Prop where
  start : run 0 = initial
  poll : ∀ i, Reachable Step (run i) (run (i+1))

/-- Global progress: the state cannot stay fixed forever with a transition enabled. -/
def PollFair (Step : NbxState P α → NbxState P α → Prop)
    (run : Nat → NbxState P α) : Prop :=
  ∀ i, (∃ s, Step (run i) s) → ∃ j, i < j ∧ run j ≠ run i

variable {run : Nat → NbxState P α}

theorem PollRun.reachable {initial : NbxState P α} (h : PollRun Step initial run) (i : Nat) :
    Reachable Step initial (run i) := by
  induction i with
  | zero => rw [h.start]; exact .refl _
  | succ i ih =>
    suffices ∀ a b c, Reachable Step a b → Reachable Step b c → Reachable Step a c from
      this _ _ _ ih (h.poll i)
    intro a b c hab hbc
    induction hab with
    | refl _ => exact hbc
    | step h1 _ ih1 => exact .step h1 (ih1 hbc)

private theorem batch_decreases (hT : MpiTransportHypotheses P α outgoing tag Step)
    {a b : NbxState P α} (inv : NbxInvariant outgoing tag a) (batch : Reachable Step a b) :
    b = a ∨ nbxMeasure b < nbxMeasure a := by
  induction batch with
  | refl _ => exact .inl rfl
  | step hs _ ih =>
    have hd := hT.step_decreases_measure _ _ inv hs
    right
    rcases ih (hT.preserves_invariant _ _ inv hs) with he | hl
    · rwa [he]
    · exact Nat.lt_trans hl hd

/-- An arbitrary polling trace stabilizes, even without fairness. -/
theorem poll_stabilizes (hT : MpiTransportHypotheses P α outgoing tag Step)
    (h : PollRun Step (initNbxState outgoing tag) run) :
    ∃ i, ∀ j, i ≤ j → run j = run i := by
  have decrease : ∀ i j, i ≤ j → run j = run i ∨ nbxMeasure (run j) < nbxMeasure (run i) := by
    intro i j hij
    induction hij with
    | refl => exact .inl rfl
    | @step j _ ih =>
      rcases batch_decreases hT (reachable_preserves_invariant hT (h.reachable j))
          (h.poll j) with he | hd
      · rw [he]; exact ih
      · right
        rcases ih with he | hl
        · rwa [he] at hd
        · exact Nat.lt_trans hd hl
  suffices ∀ k i, nbxMeasure (run i) ≤ k → ∃ n, ∀ j, n ≤ j → run j = run n from
    this _ 0 (Nat.le_refl _)
  intro k
  induction k with
  | zero =>
    intro i hi
    refine ⟨i, fun j hj => ?_⟩
    exact (decrease i j hj).resolve_right (by omega)
  | succ k ih =>
    intro i hi
    by_cases fixed : ∀ j, i ≤ j → run j = run i
    · exact ⟨i, fixed⟩
    · apply Classical.byContradiction
      intro never
      apply fixed
      intro j hj
      exact (decrease i j hj).resolve_right fun hd => never (ih j (by omega))

/-- Every fair polling run eventually stays complete, with no bound on idle polls. -/
theorem fair_poll_terminates (hp : P ≥ 1)
    (hT : MpiTransportHypotheses P α outgoing tag Step)
    (h : PollRun Step (initNbxState outgoing tag) run) (fair : PollFair Step run) :
    ∃ i, ∀ j, i ≤ j → allDone (run j) := by
  obtain ⟨i, fixed⟩ := poll_stabilizes hT h
  refine ⟨i, fun j hj => ?_⟩
  rw [fixed j hj]
  apply (nbx_deadlock_free hp hT (h.reachable i)).resolve_right
  intro enabled
  obtain ⟨k, hk, changed⟩ := fair i enabled
  exact changed (fixed k (Nat.le_of_lt hk))

/-- Without fairness, even an empty round on a nonempty communicator can stall forever. -/
theorem idle_counterexample (hp : P ≥ 1) (tag : Nat) :
    let empty := fun _ : Rank P => ([] : List (RoutedRecord P α))
    let initial := initNbxState empty tag
    let idle := fun _ : Nat => initial
    PollRun (NbxStep empty tag) initial idle ∧ ¬ PollFair (NbxStep empty tag) idle ∧
      ∀ i, ¬ allDone (idle i) := by
  intro empty initial idle
  have poll : PollRun (NbxStep empty tag) initial idle := ⟨rfl, fun _ => .refl _⟩
  have stuck : ∀ i, ¬ allDone (idle i) := fun _ h => by
    have impossible : RankPhase.sending = .done := h ⟨0, hp⟩
    contradiction
  refine ⟨poll, fun fair => ?_, stuck⟩
  obtain ⟨i, done⟩ := fair_poll_terminates hp (nbxStep_satisfies_transport_hypotheses _ _) poll fair
  exact stuck i (done i (Nat.le_refl _))

end GrassProof.RoutedExchange
