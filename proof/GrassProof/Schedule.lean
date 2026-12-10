namespace GrassProof.Schedule

/-!
# GRASS Hierarchical Schedule Formalization

Formalizes `ScheduleNode`, `OnMax`, `ExecutionState`, big-step non-yielding evaluation (`eval`),
and small-step resumable cursor stepping (`advanceNode`) corresponding to
`crates/grass_scheduler/src/schedule/mod.rs` and `crates/grass_scheduler/src/manager/mod.rs`.
-/

/-- Stable identifier for an exported scheduler yield point (`ScheduleSeam`). -/
abbrev SeamId := String

/-- Policy when a `ScheduleNode.loop` reaches `maxIters` without `until` returning `true`. -/
inductive OnMax (α : Type) where
  | acceptUnconverged
  | panic
  | rollback (node : α)
  deriving Repr, DecidableEq

/-- Execution node in a hierarchical `Schedule` tree. -/
inductive ScheduleNode (σ P : Type) where
  | phase (p : P)
  | sequence (children : List (ScheduleNode σ P))
  | loop (body : ScheduleNode σ P) (untilCond : σ → Bool) (maxIters : Nat)
      (onMax : OnMax (ScheduleNode σ P))
  | branch (arms : List ((σ → Bool) × ScheduleNode σ P))
  | exportedSeam (seam : SeamId)

/-- Phase execution semantics over state `σ` and phase identifiers `P`. -/
structure Semantics (σ P : Type) where
  runPhase : P → σ → σ

/-- Resumable cursor state (`ExecutionState` in `manager/mod.rs`). -/
inductive ExecutionState where
  | notStarted
  | sequence (next : Nat) (child : ExecutionState)
  | loop (iterations : Nat) (rollback : Bool) (child : ExecutionState)
  | branch (selected : Option Nat) (evaluated : Bool) (child : ExecutionState)
  | seamYielded
  | complete
  deriving Repr, DecidableEq

/-- Result of big-step non-yielding evaluation. -/
inductive EvalResult (σ P : Type) where
  | complete (state : σ) (trace : List P)
  | panicked (state : σ) (trace : List P)
  deriving Repr, DecidableEq

def EvalResult.prependTrace {σ P : Type} (prefixTrace : List P) :
    EvalResult σ P → EvalResult σ P
  | .complete s tr => .complete s (prefixTrace ++ tr)
  | .panicked s tr => .panicked s (prefixTrace ++ tr)

theorem EvalResult.prependTrace_nil {σ P : Type} (r : EvalResult σ P) :
    r.prependTrace [] = r := by
  cases r <;> rfl

theorem EvalResult.prependTrace_append {σ P : Type} (t1 t2 : List P) (r : EvalResult σ P) :
    (r.prependTrace t2).prependTrace t1 = r.prependTrace (t1 ++ t2) := by
  cases r <;> simp [EvalResult.prependTrace, List.append_assoc]

/-- Result of one small-step `advanceNode` call. -/
inductive StepResult (σ P : Type) where
  | yielded (seam : SeamId) (cursor : ExecutionState) (state : σ) (trace : List P)
  | complete (state : σ) (trace : List P)
  | panicked (state : σ) (trace : List P)
  | invalid
  deriving Repr, DecidableEq

def StepResult.prependTrace {σ P : Type} (prefixTrace : List P) :
    StepResult σ P → StepResult σ P
  | .yielded seam c s tr => .yielded seam c s (prefixTrace ++ tr)
  | .complete s tr => .complete s (prefixTrace ++ tr)
  | .panicked s tr => .panicked s (prefixTrace ++ tr)
  | .invalid => .invalid

theorem StepResult.prependTrace_nil {σ P : Type} (r : StepResult σ P) :
    r.prependTrace [] = r := by
  cases r <;> rfl

theorem StepResult.prependTrace_append {σ P : Type} (t1 t2 : List P) (r : StepResult σ P) :
    (r.prependTrace t2).prependTrace t1 = r.prependTrace (t1 ++ t2) := by
  cases r <;> simp [StepResult.prependTrace, List.append_assoc]

/-! ### Big-step non-yielding evaluation (`eval`) -/

/-- Evaluates a `Loop` with `rem` remaining iterations. -/
def evalLoopAux {σ P : Type} (evalBody : σ → EvalResult σ P) (untilCond : σ → Bool)
    (onMax : OnMax (σ → EvalResult σ P)) : Nat → σ → EvalResult σ P
  | 0, s =>
    match onMax with
    | .acceptUnconverged => .complete s []
    | .panic => .panicked s []
    | .rollback evalRb => evalRb s
  | rem + 1, s =>
    match evalBody s with
    | .panicked s1 tr1 => .panicked s1 tr1
    | .complete s1 tr1 =>
      if untilCond s1 then
        .complete s1 tr1
      else
        (evalLoopAux evalBody untilCond onMax rem s1).prependTrace tr1

/-- First-match-wins arm index lookup for `ScheduleNode.branch`. -/
def findFirstArm {σ P : Type} : List ((σ → Bool) × ScheduleNode σ P) → σ → Option Nat
  | [], _ => none
  | (cond, _) :: rest, s =>
    if cond s then some 0 else (findFirstArm rest s).map (· + 1)

theorem findFirstArm_lt {σ P : Type} :
    ∀ (arms : List ((σ → Bool) × ScheduleNode σ P)) (s : σ) (idx : Nat),
      findFirstArm arms s = some idx → idx < arms.length
  | [], _, _, h => by simp [findFirstArm] at h
  | (cond, _) :: rest, s, idx, h => by
    simp only [findFirstArm] at h
    split at h
    · injection h with h0; subst h0; simp
    · cases hrest : findFirstArm rest s with
      | none => simp [hrest] at h
      | some j =>
        simp [hrest] at h
        subst h
        have := findFirstArm_lt rest s j hrest
        simp; omega

mutual
  /-- Big-step non-yielding evaluation of a `ScheduleNode`. -/
  def eval {σ P : Type} (sem : Semantics σ P) : ScheduleNode σ P → σ → EvalResult σ P
    | .phase p, s => .complete (sem.runPhase p s) [p]
    | .exportedSeam _, s => .complete s []
    | .sequence children, s => evalSeq sem children s
    | .branch arms, s => evalBranch sem arms s
    | .loop body untilCond maxIters onMax, s =>
      evalLoopAux (eval sem body) untilCond (onMaxToEval sem onMax) maxIters s

  def onMaxToEval {σ P : Type} (sem : Semantics σ P) :
      OnMax (ScheduleNode σ P) → OnMax (σ → EvalResult σ P)
    | .acceptUnconverged => .acceptUnconverged
    | .panic => .panic
    | .rollback rb => .rollback (eval sem rb)

  def evalSeq {σ P : Type} (sem : Semantics σ P) :
      List (ScheduleNode σ P) → σ → EvalResult σ P
    | [], s => .complete s []
    | c :: cs, s =>
      match eval sem c s with
      | .panicked s1 tr1 => .panicked s1 tr1
      | .complete s1 tr1 => (evalSeq sem cs s1).prependTrace tr1

  def evalBranch {σ P : Type} (sem : Semantics σ P) :
      List ((σ → Bool) × ScheduleNode σ P) → σ → EvalResult σ P
    | [], s => .complete s []
    | (cond, body) :: rest, s =>
      if cond s then eval sem body s else evalBranch sem rest s
end

theorem evalBranch_eq_none {σ P : Type} (sem : Semantics σ P) :
    ∀ (arms : List ((σ → Bool) × ScheduleNode σ P)) (s : σ),
      findFirstArm arms s = none → evalBranch sem arms s = .complete s []
  | [], _, _ => rfl
  | (cond, body) :: rest, s, h => by
    simp only [findFirstArm] at h
    split at h
    · cases h
    · rename_i hc
      have hrest : findFirstArm rest s = none := by
        cases hr : findFirstArm rest s <;> simp [hr] at h ⊢
      simp only [evalBranch, hc, Bool.false_eq_true, ↓reduceIte]
      exact evalBranch_eq_none sem rest s hrest

theorem evalBranch_eq_some {σ P : Type} (sem : Semantics σ P) :
    ∀ (arms : List ((σ → Bool) × ScheduleNode σ P)) (s : σ) (idx : Nat)
      (h : findFirstArm arms s = some idx),
      evalBranch sem arms s = eval sem (arms[idx]'(findFirstArm_lt arms s idx h)).2 s
  | [], _, _, h => by simp [findFirstArm] at h
  | (cond, body) :: rest, s, idx, h => by
    simp only [findFirstArm] at h
    split at h
    · rename_i hc
      injection h with h0; subst h0
      simp [evalBranch, hc]
    · rename_i hc
      cases hr : findFirstArm rest s with
      | none => simp [hr] at h
      | some j =>
        simp [hr] at h
        subst h
        simp only [evalBranch, hc, Bool.false_eq_true, ↓reduceIte, List.getElem_cons_succ]
        exact evalBranch_eq_some sem rest s j hr

/-! ### Small-step resumable cursor evaluation (`advanceNode`) -/

/-- Advances a loop starting at iteration `iters` with `rem = maxIters - iters` iterations left. -/
def advanceLoopIter {σ P : Type}
    (advBody : ExecutionState → σ → StepResult σ P)
    (untilCond : σ → Bool)
    (onMaxAdv : OnMax (ExecutionState → σ → StepResult σ P)) :
    Nat → Nat → ExecutionState → σ → StepResult σ P
  | 0, iters, _, s =>
    match onMaxAdv with
    | .acceptUnconverged => .complete s []
    | .panic => .panicked s []
    | .rollback advRb =>
      match advRb .notStarted s with
      | .yielded seam child' s' tr => .yielded seam (.loop iters true child') s' tr
      | .complete s' tr => .complete s' tr
      | .panicked s' tr => .panicked s' tr
      | .invalid => .invalid
  | rem + 1, iters, child, s =>
    match advBody child s with
    | .yielded seam child' s' tr => .yielded seam (.loop iters false child') s' tr
    | .panicked s' tr => .panicked s' tr
    | .invalid => .invalid
    | .complete s1 tr1 =>
      let nextIters := iters + 1
      if untilCond s1 then
        .complete s1 tr1
      else
        (advanceLoopIter advBody untilCond onMaxAdv rem nextIters .notStarted s1).prependTrace tr1

mutual
  /-- Small-step resumable advancement of a `ScheduleNode` from `cursor` (`advance_node`). -/
  def advanceNode {σ P : Type} (sem : Semantics σ P) :
      ScheduleNode σ P → ExecutionState → σ → StepResult σ P
    | .phase p, cursor, s =>
      match cursor with
      | .complete => .complete s []
      | _ => .complete (sem.runPhase p s) [p]
    | .exportedSeam seam, cursor, s =>
      match cursor with
      | .notStarted => .yielded seam .seamYielded s []
      | .seamYielded => .complete s []
      | .complete => .complete s []
      | _ => .invalid
    | .sequence children, cursor, s =>
      match cursor with
      | .notStarted => advanceSeq sem children 0 .notStarted s
      | .sequence next child => advanceSeqAt sem children next next child s
      | _ => .invalid
    | .branch arms, cursor, s =>
      match cursor with
      | .notStarted =>
        match findFirstArm arms s with
        | none => .complete s []
        | some idx => advanceBranchArm sem arms idx idx .notStarted s
      | .branch selected evaluated child =>
        if !evaluated then
          match findFirstArm arms s with
          | none => .complete s []
          | some idx => advanceBranchArm sem arms idx idx child s
        else
          match selected with
          | none => .complete s []
          | some idx => advanceBranchArm sem arms idx idx child s
      | _ => .invalid
    | .loop body untilCond maxIters onMax, cursor, s =>
      match cursor with
      | .notStarted =>
        advanceLoopIter (advanceNode sem body) untilCond (onMaxToAdv sem onMax) maxIters 0 .notStarted s
      | .loop iters rollback child =>
        if rollback then
          match onMax with
          | .rollback rb =>
            match advanceNode sem rb child s with
            | .yielded seam child' s' tr => .yielded seam (.loop iters true child') s' tr
            | .complete s' tr => .complete s' tr
            | .panicked s' tr => .panicked s' tr
            | .invalid => .invalid
          | _ => .invalid
        else if iters == 0 && maxIters == 0 then
          advanceLoopIter (advanceNode sem body) untilCond (onMaxToAdv sem onMax) 0 0 .notStarted s
        else if iters < maxIters then
          advanceLoopIter (advanceNode sem body) untilCond (onMaxToAdv sem onMax) (maxIters - iters) iters child s
        else
          .invalid
      | _ => .invalid

  def onMaxToAdv {σ P : Type} (sem : Semantics σ P) :
      OnMax (ScheduleNode σ P) → OnMax (ExecutionState → σ → StepResult σ P)
    | .acceptUnconverged => .acceptUnconverged
    | .panic => .panic
    | .rollback rb => .rollback (advanceNode sem rb)

  def advanceSeq {σ P : Type} (sem : Semantics σ P) :
      List (ScheduleNode σ P) → Nat → ExecutionState → σ → StepResult σ P
    | [], _, _, s => .complete s []
    | c :: cs, next, child, s =>
      match advanceNode sem c child s with
      | .yielded seam child' s' tr => .yielded seam (.sequence next child') s' tr
      | .panicked s' tr => .panicked s' tr
      | .invalid => .invalid
      | .complete s1 tr1 => (advanceSeq sem cs (next + 1) .notStarted s1).prependTrace tr1

  def advanceSeqAt {σ P : Type} (sem : Semantics σ P) :
      List (ScheduleNode σ P) → Nat → Nat → ExecutionState → σ → StepResult σ P
    | [], _, _, _, s => .complete s []
    | c :: cs, 0, origNext, child, s =>
      match advanceNode sem c child s with
      | .yielded seam child' s' tr => .yielded seam (.sequence origNext child') s' tr
      | .panicked s' tr => .panicked s' tr
      | .invalid => .invalid
      | .complete s1 tr1 => (advanceSeq sem cs (origNext + 1) .notStarted s1).prependTrace tr1
    | _ :: cs, n + 1, origNext, child, s =>
      advanceSeqAt sem cs n origNext child s

  def advanceBranchArm {σ P : Type} (sem : Semantics σ P) :
      List ((σ → Bool) × ScheduleNode σ P) → Nat → Nat → ExecutionState → σ → StepResult σ P
    | [], _, _, _, _ => .invalid
    | (_, body) :: _, 0, origIdx, child, s =>
      match advanceNode sem body child s with
      | .yielded seam child' s' tr => .yielded seam (.branch (some origIdx) true child') s' tr
      | .complete s' tr => .complete s' tr
      | .panicked s' tr => .panicked s' tr
      | .invalid => .invalid
    | _ :: rest, n + 1, origIdx, child, s =>
      advanceBranchArm sem rest n origIdx child s
end

/-! ### Seams, valid cursors, remaining yield measure, and continuation semantics -/

mutual
  /-- All exported seam IDs occurring anywhere in a `ScheduleNode`. -/
  def seamsOf {σ P : Type} : ScheduleNode σ P → List SeamId
    | .phase _ => []
    | .exportedSeam seam => [seam]
    | .sequence children => seamsOfList children
    | .branch arms => seamsOfArms arms
    | .loop body _ _ onMax =>
      seamsOf body ++ match onMax with
        | .rollback rb => seamsOf rb
        | _ => []

  def seamsOfList {σ P : Type} : List (ScheduleNode σ P) → List SeamId
    | [] => []
    | c :: cs => seamsOf c ++ seamsOfList cs

  def seamsOfArms {σ P : Type} : List ((σ → Bool) × ScheduleNode σ P) → List SeamId
    | [] => []
    | (_, body) :: rest => seamsOf body ++ seamsOfArms rest
end

def containsSeam {σ P : Type} (node : ScheduleNode σ P) : Bool :=
  !(seamsOf node).isEmpty

theorem mem_seamsOfList_of_getElem {σ P : Type} :
    ∀ (cs : List (ScheduleNode σ P)) (i : Nat) (hi : i < cs.length) (seam : SeamId),
      seam ∈ seamsOf cs[i] → seam ∈ seamsOfList cs
  | [], _, hi, _, _ => absurd hi (Nat.not_lt_zero _)
  | _ :: _, 0, _, _, h => by
    simp only [seamsOfList, List.mem_append]
    left
    exact h
  | _ :: cs, i + 1, hi, seam, h => by
    simp only [seamsOfList, List.mem_append]
    right
    exact mem_seamsOfList_of_getElem cs i (by simp at hi; omega) seam h

theorem mem_seamsOfArms_of_getElem {σ P : Type} :
    ∀ (arms : List ((σ → Bool) × ScheduleNode σ P)) (i : Nat) (hi : i < arms.length) (seam : SeamId),
      seam ∈ seamsOf arms[i].2 → seam ∈ seamsOfArms arms
  | [], _, hi, _, _ => absurd hi (Nat.not_lt_zero _)
  | _ :: _, 0, _, _, h => by
    simp only [seamsOfArms, List.mem_append]
    left
    exact h
  | _ :: rest, i + 1, hi, seam, h => by
    simp only [seamsOfArms, List.mem_append]
    right
    exact mem_seamsOfArms_of_getElem rest i (by simp at hi; omega) seam h

mutual
  /-- Upper bound on the number of exported-seam yields in one execution of a `ScheduleNode`. -/
  def maxYields {σ P : Type} : ScheduleNode σ P → Nat
    | .phase _ => 0
    | .exportedSeam _ => 1
    | .sequence children => maxYieldsList children
    | .branch arms => maxYieldsArms arms
    | .loop body _ maxIters onMax =>
      maxIters * maxYields body + onMaxYields onMax

  def onMaxYields {σ P : Type} : OnMax (ScheduleNode σ P) → Nat
    | .rollback rb => maxYields rb
    | _ => 0

  def maxYieldsList {σ P : Type} : List (ScheduleNode σ P) → Nat
    | [] => 0
    | c :: cs => maxYields c + maxYieldsList cs

  def maxYieldsArms {σ P : Type} : List ((σ → Bool) × ScheduleNode σ P) → Nat
    | [] => 0
    | (_, body) :: rest => Nat.max (maxYields body) (maxYieldsArms rest)
end

theorem maxYields_le_arms_getElem {σ P : Type} :
    ∀ (arms : List ((σ → Bool) × ScheduleNode σ P)) (i : Nat) (hi : i < arms.length),
      maxYields arms[i].2 ≤ maxYieldsArms arms
  | [], _, hi => absurd hi (Nat.not_lt_zero _)
  | _ :: _, 0, _ => Nat.le_max_left _ _
  | _ :: rest, i + 1, hi =>
    Nat.le_trans (maxYields_le_arms_getElem rest i (by simp at hi; omega)) (Nat.le_max_right _ _)

theorem maxYieldsList_drop_succ {σ P : Type} :
    ∀ (cs : List (ScheduleNode σ P)) (i : Nat) (hi : i < cs.length),
      maxYieldsList (cs.drop i) = maxYields cs[i] + maxYieldsList (cs.drop (i + 1))
  | [], _, hi => absurd hi (Nat.not_lt_zero _)
  | _ :: _, 0, _ => rfl
  | _ :: cs, i + 1, hi => by
    simpa [List.drop_succ_cons] using maxYieldsList_drop_succ cs i (by simp at hi; omega)

/-- Structural validity invariant for an `ExecutionState` cursor at a `ScheduleNode`. -/
inductive ValidCursor {σ P : Type} : ScheduleNode σ P → ExecutionState → Prop where
  | notStarted (node : ScheduleNode σ P) :
      ValidCursor node .notStarted
  | seamYielded (seam : SeamId) :
      ValidCursor (.exportedSeam seam) .seamYielded
  | sequence {children : List (ScheduleNode σ P)} {next : Nat} {child : ExecutionState}
      (hnext : next < children.length)
      (hchild : ValidCursor children[next] child) :
      ValidCursor (.sequence children) (.sequence next child)
  | branch {arms : List ((σ → Bool) × ScheduleNode σ P)} {idx : Nat} {child : ExecutionState}
      (hidx : idx < arms.length)
      (hchild : ValidCursor arms[idx].2 child) :
      ValidCursor (.branch arms) (.branch (some idx) true child)
  | loopBody {body : ScheduleNode σ P} {untilCond : σ → Bool} {maxIters : Nat}
      {onMax : OnMax (ScheduleNode σ P)} {iters : Nat} {child : ExecutionState}
      (hiters : iters < maxIters)
      (hchild : ValidCursor body child) :
      ValidCursor (.loop body untilCond maxIters onMax) (.loop iters false child)
  | loopRollback {body rb : ScheduleNode σ P} {untilCond : σ → Bool} {maxIters : Nat}
      {iters : Nat} {child : ExecutionState}
      (hchild : ValidCursor rb child) :
      ValidCursor (.loop body untilCond maxIters (.rollback rb)) (.loop iters true child)

/-- Remaining yield budget from a cursor state; strictly decreases on every `.yielded` step. -/
def remainingYields {σ P : Type} : ScheduleNode σ P → ExecutionState → Nat
  | node, .notStarted => maxYields node
  | .exportedSeam _, .seamYielded => 0
  | .sequence children, .sequence next child =>
    match children[next]? with
    | some c => remainingYields c child + maxYieldsList (children.drop (next + 1))
    | none => 0
  | .branch arms, .branch (some idx) true child =>
    match arms[idx]? with
    | some (_, body) => remainingYields body child
    | none => 0
  | .loop body _ maxIters onMax, .loop iters rollback child =>
    if rollback then
      match onMax with
      | .rollback rb => remainingYields rb child
      | _ => 0
    else if iters < maxIters then
      remainingYields body child + (maxIters - 1 - iters) * maxYields body + onMaxYields onMax
    else 0
  | _, _ => 0

/-- Big-step continuation semantics from a suspended cursor `cursor`. -/
def evalFrom {σ P : Type} (sem : Semantics σ P) :
    ScheduleNode σ P → ExecutionState → σ → EvalResult σ P
  | node, .notStarted, s => eval sem node s
  | .exportedSeam _, .seamYielded, s => .complete s []
  | .sequence children, .sequence next child, s =>
    match children[next]? with
    | some c =>
      match evalFrom sem c child s with
      | .panicked s1 tr1 => .panicked s1 tr1
      | .complete s1 tr1 => (evalSeq sem (children.drop (next + 1)) s1).prependTrace tr1
    | none => .complete s []
  | .branch arms, .branch (some idx) true child, s =>
    match arms[idx]? with
    | some (_, body) => evalFrom sem body child s
    | none => .complete s []
  | .loop body untilCond maxIters onMax, .loop iters rollback child, s =>
    if rollback then
      match onMax with
      | .rollback rb => evalFrom sem rb child s
      | _ => .complete s []
    else if iters < maxIters then
      match evalFrom sem body child s with
      | .panicked s1 tr1 => .panicked s1 tr1
      | .complete s1 tr1 =>
        if untilCond s1 then
          .complete s1 tr1
        else
          (evalLoopAux (eval sem body) untilCond (onMaxToEval sem onMax) (maxIters - 1 - iters) s1).prependTrace tr1
    else .complete s []
  | _, _, s => .complete s []

/-- Single-step specification relating `advanceNode` to `ValidCursor`, `seamsOf`,
`remainingYields`, and `evalFrom`. -/
def StepSpec {σ P : Type} (sem : Semantics σ P) (node : ScheduleNode σ P)
    (cursor : ExecutionState) (s : σ) : StepResult σ P → Prop
  | .yielded seam cursor' s' tr =>
      seam ∈ seamsOf node ∧
      ValidCursor node cursor' ∧
      remainingYields node cursor' < remainingYields node cursor ∧
      evalFrom sem node cursor s = (evalFrom sem node cursor' s').prependTrace tr
  | .complete s' tr =>
      evalFrom sem node cursor s = .complete s' tr
  | .panicked s' tr =>
      evalFrom sem node cursor s = .panicked s' tr
  | .invalid => False

theorem advanceSeqAt_eq_advanceSeq {σ P : Type} (sem : Semantics σ P) :
    ∀ (cs : List (ScheduleNode σ P)) (n orig : Nat) (child : ExecutionState) (s : σ),
      advanceSeqAt sem cs n orig child s = advanceSeq sem (cs.drop n) orig child s
  | [], _, _, _, _ => by simp [advanceSeqAt, advanceSeq]
  | c :: cs, 0, orig, child, s => by simp [advanceSeqAt, advanceSeq]
  | _ :: cs, n + 1, orig, child, s => by
    simp only [advanceSeqAt, List.drop_succ_cons]
    exact advanceSeqAt_eq_advanceSeq sem cs n orig child s

theorem advanceBranchArm_eq {σ P : Type} (sem : Semantics σ P) :
    ∀ (arms : List ((σ → Bool) × ScheduleNode σ P)) (n orig : Nat) (hn : n < arms.length)
      (child : ExecutionState) (s : σ),
      advanceBranchArm sem arms n orig child s =
        match advanceNode sem arms[n].2 child s with
        | .yielded seam child' s' tr => .yielded seam (.branch (some orig) true child') s' tr
        | .complete s' tr => .complete s' tr
        | .panicked s' tr => .panicked s' tr
        | .invalid => .invalid
  | [], _, _, hn, _, _ => absurd hn (Nat.not_lt_zero _)
  | _ :: _, 0, _, _, _, _ => rfl
  | _ :: rest, n + 1, orig, hn, child, s => by
    simpa [advanceBranchArm] using
      advanceBranchArm_eq sem rest n orig (by simp at hn; omega) child s

theorem advanceSeq_spec_aux {σ P : Type} (sem : Semantics σ P)
    (allChildren : List (ScheduleNode σ P))
    (hIH : ∀ (i : Nat) (hi : i < allChildren.length) (c : ExecutionState) (s : σ),
      ValidCursor allChildren[i] c →
      StepSpec sem allChildren[i] c s (advanceNode sem allChildren[i] c s)) :
    ∀ (cs : List (ScheduleNode σ P)) (next : Nat) (_hk : allChildren.drop next = cs)
      (_hnext : next + cs.length = allChildren.length)
      (child : ExecutionState) (s : σ)
      (_hchild : ∀ (h0 : next < allChildren.length), ValidCursor allChildren[next] child),
      let r := advanceSeq sem cs next child s
      match r with
      | .yielded seam cursor' s' tr =>
          seam ∈ seamsOf (.sequence allChildren) ∧
          ValidCursor (.sequence allChildren) cursor' ∧
          remainingYields (.sequence allChildren) cursor' <
            (if h0 : next < allChildren.length then
               remainingYields allChildren[next] child + maxYieldsList (allChildren.drop (next + 1))
             else 0) ∧
          (if h0 : next < allChildren.length then
             match evalFrom sem allChildren[next] child s with
             | .panicked s1 tr1 => EvalResult.panicked s1 tr1
             | .complete s1 tr1 => (evalSeq sem (allChildren.drop (next + 1)) s1).prependTrace tr1
           else EvalResult.complete s []) =
            (evalFrom sem (.sequence allChildren) cursor' s').prependTrace tr
      | .complete s' tr =>
          (if h0 : next < allChildren.length then
             match evalFrom sem allChildren[next] child s with
             | .panicked s1 tr1 => EvalResult.panicked s1 tr1
             | .complete s1 tr1 => (evalSeq sem (allChildren.drop (next + 1)) s1).prependTrace tr1
           else EvalResult.complete s []) = EvalResult.complete s' tr
      | .panicked s' tr =>
          (if h0 : next < allChildren.length then
             match evalFrom sem allChildren[next] child s with
             | .panicked s1 tr1 => EvalResult.panicked s1 tr1
             | .complete s1 tr1 => (evalSeq sem (allChildren.drop (next + 1)) s1).prependTrace tr1
           else EvalResult.complete s []) = EvalResult.panicked s' tr
      | .invalid => False := by
  intro cs next hk hnext child s hchild
  induction cs generalizing next child s with
  | nil =>
    have hge : ¬ next < allChildren.length := by simp at hnext; omega
    simp [advanceSeq, hge]
  | cons c cs ih =>
    have hlt : next < allChildren.length := by simp at hnext; omega
    have hc_eq : allChildren[next] = c := by
      have hdrop := List.drop_eq_getElem_cons hlt
      rw [hk] at hdrop
      exact (List.cons.inj hdrop).1.symm
    have hcs_eq : allChildren.drop (next + 1) = cs := by
      have hdrop := List.drop_eq_getElem_cons hlt
      rw [hk] at hdrop
      exact (List.cons.inj hdrop).2.symm
    have hspec := hIH next hlt child s (hchild hlt)
    rw [hc_eq] at hspec
    simp only [advanceSeq, hlt, ↓reduceDIte]
    cases hstep : advanceNode sem c child s with
    | invalid =>
      rw [hstep] at hspec; exact hspec
    | panicked s1 tr1 =>
      rw [hstep] at hspec
      simp only [StepSpec] at hspec
      simp [hc_eq, hspec]
    | yielded seam child' s1 tr1 =>
      rw [hstep] at hspec
      obtain ⟨hseam, hvc, hlt_y, heval⟩ := hspec
      refine ⟨?_, ?_, ?_, ?_⟩
      · exact mem_seamsOfList_of_getElem allChildren next hlt seam (by rw [hc_eq]; exact hseam)
      · exact ValidCursor.sequence hlt (by rw [hc_eq]; exact hvc)
      · simp only [remainingYields, List.getElem?_eq_getElem hlt, hc_eq]
        omega
      · simp only [evalFrom, List.getElem?_eq_getElem hlt, hc_eq, heval]
        cases hrem : evalFrom sem c child' s1 with
        | panicked s2 tr2 =>
          simp [EvalResult.prependTrace]
        | complete s2 tr2 =>
          cases hseq : evalSeq sem (allChildren.drop (next + 1)) s2 <;>
            simp [hseq, EvalResult.prependTrace, List.append_assoc]
    | complete s1 tr1 =>
      rw [hstep] at hspec
      simp only [StepSpec] at hspec
      have hih := ih (next + 1) hcs_eq (by simp at hnext; omega) .notStarted s1 (fun _ => .notStarted _)
      dsimp only at hih ⊢
      cases hrest : advanceSeq sem cs (next + 1) .notStarted s1 with
      | invalid =>
        rw [hrest] at hih; exact hih
      | complete s2 tr2 =>
        rw [hrest] at hih
        simp only [StepResult.prependTrace]
        by_cases hlt2 : next + 1 < allChildren.length
        · simp only [hlt2, ↓reduceDIte] at hih
          have hdrop2 : allChildren.drop (next + 1) = allChildren[next + 1] :: allChildren.drop (next + 2) :=
            List.drop_eq_getElem_cons hlt2
          simp only [hc_eq, hspec, hdrop2, evalSeq]
          simp only [evalFrom] at hih
          cases hnext_eval : eval sem allChildren[next + 1] s1 with
          | panicked sp tp =>
            rw [hnext_eval] at hih; cases hih
          | complete sc tc =>
            rw [hnext_eval] at hih
            have hadd : next + 1 + 1 = next + 2 := by omega
            rw [hadd] at hih
            dsimp only at hih ⊢
            rw [hih]
            simp [EvalResult.prependTrace]
        · simp only [hlt2, ↓reduceDIte] at hih
          have hdrop_nil : allChildren.drop (next + 1) = [] := by
            rw [List.drop_eq_nil_iff]; omega
          simp only [hc_eq, hspec, hdrop_nil, evalSeq]
          injection hih with hs2 htr2
          subst hs2; subst htr2
          simp [EvalResult.prependTrace]
      | panicked s2 tr2 =>
        rw [hrest] at hih
        simp only [StepResult.prependTrace]
        by_cases hlt2 : next + 1 < allChildren.length
        · simp only [hlt2, ↓reduceDIte] at hih
          have hdrop2 : allChildren.drop (next + 1) = allChildren[next + 1] :: allChildren.drop (next + 2) :=
            List.drop_eq_getElem_cons hlt2
          simp only [hc_eq, hspec, hdrop2, evalSeq]
          simp only [evalFrom] at hih
          cases hnext_eval : eval sem allChildren[next + 1] s1 with
          | panicked sp tp =>
            rw [hnext_eval] at hih
            dsimp only at hih
            rw [hih]
            simp [EvalResult.prependTrace]
          | complete sc tc =>
            rw [hnext_eval] at hih
            have hadd : next + 1 + 1 = next + 2 := by omega
            rw [hadd] at hih
            dsimp only at hih ⊢
            rw [hih]
            simp [EvalResult.prependTrace]
        · simp only [hlt2, ↓reduceDIte] at hih
          cases hih
      | yielded seam cursor' s2 tr2 =>
        rw [hrest] at hih
        obtain ⟨hseam, hvc, hlt_y, heval⟩ := hih
        simp only [StepResult.prependTrace]
        by_cases hlt2 : next + 1 < allChildren.length
        · simp only [hlt2, ↓reduceDIte] at hlt_y heval
          refine ⟨hseam, hvc, ?_, ?_⟩
          · have hdrop_y := maxYieldsList_drop_succ allChildren (next + 1) hlt2
            simp only [remainingYields] at hlt_y
            omega
          · have hdrop2 : allChildren.drop (next + 1) = allChildren[next + 1] :: allChildren.drop (next + 2) :=
              List.drop_eq_getElem_cons hlt2
            simp only [hc_eq, hspec, hdrop2, evalSeq]
            simp only [evalFrom] at heval
            have hadd : next + 1 + 1 = next + 2 := by omega
            rw [hadd] at heval
            cases hnext_eval : eval sem allChildren[next + 1] s1 with
            | panicked sp tp =>
              rw [hnext_eval] at heval
              rw [heval, EvalResult.prependTrace_append]
            | complete sc tc =>
              rw [hnext_eval] at heval
              rw [heval, EvalResult.prependTrace_append]
        · simp only [hlt2, ↓reduceDIte] at hlt_y
          exact absurd hlt_y (Nat.not_lt_zero _)

theorem advanceLoopIter_spec {σ P : Type} (sem : Semantics σ P)
    (body : ScheduleNode σ P) (untilCond : σ → Bool) (maxIters : Nat)
    (onMax : OnMax (ScheduleNode σ P))
    (hBody : ∀ (c : ExecutionState) (s : σ),
      ValidCursor body c → StepSpec sem body c s (advanceNode sem body c s))
    (hRb : ∀ (rb : ScheduleNode σ P), onMax = .rollback rb →
      ∀ (c : ExecutionState) (s : σ),
        ValidCursor rb c → StepSpec sem rb c s (advanceNode sem rb c s)) :
    ∀ (rem iters : Nat) (_hsum : iters + rem = maxIters)
      (child : ExecutionState) (s : σ) (_hchild : ValidCursor body child),
      let loopNode := ScheduleNode.loop body untilCond maxIters onMax
      let r := advanceLoopIter (advanceNode sem body) untilCond (onMaxToAdv sem onMax) rem iters child s
      let expectedEval : EvalResult σ P :=
        match rem with
        | 0 => evalLoopAux (eval sem body) untilCond (onMaxToEval sem onMax) 0 s
        | rem' + 1 =>
          match evalFrom sem body child s with
          | .panicked s1 tr1 => .panicked s1 tr1
          | .complete s1 tr1 =>
            if untilCond s1 then .complete s1 tr1
            else (evalLoopAux (eval sem body) untilCond (onMaxToEval sem onMax) rem' s1).prependTrace tr1
      let budget : Nat :=
        match rem with
        | 0 => onMaxYields onMax
        | rem' + 1 =>
          remainingYields body child + rem' * maxYields body + onMaxYields onMax
      match r with
      | .yielded seam cursor' s' tr =>
          seam ∈ seamsOf loopNode ∧
          ValidCursor loopNode cursor' ∧
          remainingYields loopNode cursor' < budget ∧
          expectedEval = (evalFrom sem loopNode cursor' s').prependTrace tr
      | .complete s' tr => expectedEval = .complete s' tr
      | .panicked s' tr => expectedEval = .panicked s' tr
      | .invalid => False := by
  intro rem
  induction rem with
  | zero =>
    intro iters hsum child s hchild
    rcases onMax with _ | _ | rb
    · simp [advanceLoopIter, onMaxToAdv, evalLoopAux, onMaxToEval]
    · simp [advanceLoopIter, onMaxToAdv, evalLoopAux, onMaxToEval]
    · have hspec := hRb rb rfl .notStarted s (.notStarted rb)
      simp only [advanceLoopIter, onMaxToAdv, evalLoopAux, onMaxToEval, onMaxYields]
      cases hstep : advanceNode sem rb .notStarted s with
      | invalid =>
        rw [hstep] at hspec; exact hspec
      | complete s' tr =>
        rw [hstep] at hspec; exact hspec
      | panicked s' tr =>
        rw [hstep] at hspec; exact hspec
      | yielded seam child' s' tr =>
        rw [hstep] at hspec
        obtain ⟨hseam, hvc, hlt_y, heval⟩ := hspec
        refine ⟨?_, ?_, ?_, ?_⟩
        · simp only [seamsOf, List.mem_append]; right; exact hseam
        · exact ValidCursor.loopRollback hvc
        · simp [remainingYields] at hlt_y ⊢; exact hlt_y
        · simp [evalFrom] at heval ⊢; exact heval
  | succ rem' ih =>
    intro iters hsum child s hchild
    have hiters : iters < maxIters := by omega
    have hspec := hBody child s hchild
    simp only [advanceLoopIter]
    cases hstep : advanceNode sem body child s with
    | invalid =>
      rw [hstep] at hspec; exact hspec
    | panicked s1 tr1 =>
      rw [hstep] at hspec
      simp only [StepSpec] at hspec
      simp [hspec]
    | yielded seam child' s1 tr1 =>
      rw [hstep] at hspec
      obtain ⟨hseam, hvc, hlt_y, heval⟩ := hspec
      refine ⟨?_, ?_, ?_, ?_⟩
      · unfold seamsOf; exact List.mem_append_left _ hseam
      · exact ValidCursor.loopBody hiters hvc
      · have hsub : maxIters - 1 - iters = rem' := by omega
        simp only [remainingYields, Bool.false_eq_true, ↓reduceIte, hiters, hsub]
        omega
      · have hsub : maxIters - 1 - iters = rem' := by omega
        simp only [evalFrom, Bool.false_eq_true, ↓reduceIte, hiters, hsub, heval]
        cases hrem : evalFrom sem body child' s1 with
        | panicked s2 tr2 =>
          simp [EvalResult.prependTrace]
        | complete s2 tr2 =>
          simp only [EvalResult.prependTrace]
          split
          · rfl
          · cases evalLoopAux (eval sem body) untilCond (onMaxToEval sem onMax) rem' s2 <;>
              simp [List.append_assoc]
    | complete s1 tr1 =>
      rw [hstep] at hspec
      simp only [StepSpec] at hspec
      by_cases hu : untilCond s1 = true
      · simp [hu, hspec]
      · simp only [hu]
        have hih := ih (iters + 1) (by omega) .notStarted s1 (.notStarted body)
        dsimp only at hih ⊢
        cases hnext : advanceLoopIter (advanceNode sem body) untilCond (onMaxToAdv sem onMax)
            rem' (iters + 1) .notStarted s1 with
        | invalid =>
          rw [hnext] at hih; exact hih
        | complete s2 tr2 =>
          rw [hnext] at hih
          simp only [StepResult.prependTrace, hspec, hu, Bool.false_eq_true, ↓reduceIte]
          cases rem' with
          | zero =>
            dsimp only at hih
            rw [hih]; simp [EvalResult.prependTrace]
          | succ rem'' =>
            simp only [evalFrom] at hih
            simp only [evalLoopAux]
            cases hbe : eval sem body s1 with
            | panicked sp tp =>
              rw [hbe] at hih; cases hih
            | complete sc tc =>
              rw [hbe] at hih
              dsimp only at hih ⊢
              rw [hih]
              simp [EvalResult.prependTrace]
        | panicked s2 tr2 =>
          rw [hnext] at hih
          simp only [StepResult.prependTrace, hspec, hu, Bool.false_eq_true, ↓reduceIte]
          cases rem' with
          | zero =>
            dsimp only at hih
            rw [hih]; simp [EvalResult.prependTrace]
          | succ rem'' =>
            simp only [evalFrom] at hih
            simp only [evalLoopAux]
            cases hbe : eval sem body s1 with
            | panicked sp tp =>
              rw [hbe] at hih
              dsimp only at hih ⊢
              rw [hih]
              simp [EvalResult.prependTrace]
            | complete sc tc =>
              rw [hbe] at hih
              dsimp only at hih ⊢
              rw [hih]
              simp [EvalResult.prependTrace]
        | yielded seam cursor' s2 tr2 =>
          rw [hnext] at hih
          obtain ⟨hseam, hvc, hlt_y, heval⟩ := hih
          simp only [StepResult.prependTrace]
          refine ⟨hseam, hvc, ?_, ?_⟩
          · cases rem' with
            | zero =>
              dsimp only at hlt_y
              simp only [Nat.zero_mul, Nat.add_zero]
              omega
            | succ rem'' =>
              dsimp only at hlt_y
              simp only [remainingYields] at hlt_y
              have hmul : (rem'' + 1) * maxYields body = maxYields body + rem'' * maxYields body := by
                rw [Nat.succ_mul, Nat.add_comm]
              omega
          · simp only [hspec, hu, Bool.false_eq_true, ↓reduceIte]
            cases rem' with
            | zero =>
              dsimp only at heval
              rw [heval, EvalResult.prependTrace_append]
            | succ rem'' =>
              dsimp only at heval
              simp only [evalFrom] at heval
              simp only [evalLoopAux]
              cases hbe : eval sem body s1 with
              | panicked sp tp =>
                rw [hbe] at heval
                dsimp only at heval ⊢
                rw [heval, EvalResult.prependTrace_append]
              | complete sc tc =>
                rw [hbe] at heval
                dsimp only at heval ⊢
                rw [heval, EvalResult.prependTrace_append]

/-- Master step theorem: every valid cursor advances without hitting `.invalid`,
yields only at valid seams with a valid cursor and strictly smaller `remainingYields`,
and preserves big-step continuation semantics `evalFrom`. -/
theorem advanceNode_spec {σ P : Type} (sem : Semantics σ P) :
    ∀ (node : ScheduleNode σ P) (cursor : ExecutionState) (s : σ),
      ValidCursor node cursor →
      StepSpec sem node cursor s (advanceNode sem node cursor s)
  | .phase p, cursor, s, hvc => by
    cases hvc
    simp [advanceNode, StepSpec, evalFrom, eval]
  | .exportedSeam seam, cursor, s, hvc => by
    cases hvc with
    | notStarted =>
      simp [advanceNode, StepSpec, seamsOf, remainingYields, maxYields, evalFrom, eval,
        EvalResult.prependTrace]
      exact ValidCursor.seamYielded seam
    | seamYielded =>
      simp [advanceNode, StepSpec, evalFrom]
  | .sequence children, cursor, s, hvc => by
    have hIH : ∀ (i : Nat) (hi : i < children.length) (c : ExecutionState) (s' : σ),
        ValidCursor children[i] c →
        StepSpec sem children[i] c s' (advanceNode sem children[i] c s') := by
      intro i hi c s' hvc'
      have hsz : sizeOf children[i] < 1 + sizeOf children := by
        have h1 := List.sizeOf_lt_of_mem (List.getElem_mem hi)
        omega
      exact advanceNode_spec sem children[i] c s' hvc'
    cases hvc with
    | notStarted =>
      have haux := advanceSeq_spec_aux sem children hIH children 0 (by simp) (by simp) .notStarted s
        (fun _ => .notStarted _)
      simp only [advanceNode]
      cases hstep : advanceSeq sem children 0 .notStarted s with
      | invalid =>
        rw [hstep] at haux; exact haux
      | complete s' tr =>
        rw [hstep] at haux
        simp only [StepSpec, evalFrom, eval]
        cases children with
        | nil => simp [evalSeq] at haux ⊢; exact haux
        | cons c cs =>
          simp only [List.length_cons, Nat.zero_lt_succ, ↓reduceDIte, List.getElem_cons_zero,
            evalFrom, List.drop_succ_cons, List.drop_zero] at haux
          simpa [evalSeq] using haux
      | panicked s' tr =>
        rw [hstep] at haux
        simp only [StepSpec, evalFrom, eval]
        cases children with
        | nil => simp at haux
        | cons c cs =>
          simp only [List.length_cons, Nat.zero_lt_succ, ↓reduceDIte, List.getElem_cons_zero,
            evalFrom, List.drop_succ_cons, List.drop_zero] at haux
          simpa [evalSeq] using haux
      | yielded seam cursor' s' tr =>
        rw [hstep] at haux
        obtain ⟨hseam, hvc', hlt_y, heval⟩ := haux
        simp only [StepSpec]
        refine ⟨hseam, hvc', ?_, ?_⟩
        · cases children with
          | nil => simp at hlt_y
          | cons c cs =>
            simp only [List.length_cons, Nat.zero_lt_succ, ↓reduceDIte, List.getElem_cons_zero,
              remainingYields, List.drop_succ_cons, List.drop_zero] at hlt_y
            simpa [remainingYields, maxYields, maxYieldsList] using hlt_y
        · cases children with
          | nil => simp at hlt_y
          | cons c cs =>
            simp only [List.length_cons, Nat.zero_lt_succ, ↓reduceDIte, List.getElem_cons_zero,
              evalFrom, List.drop_succ_cons, List.drop_zero] at heval
            simpa [evalFrom, eval, evalSeq] using heval
    | @sequence _ next child hnext hchild =>
      have haux := advanceSeq_spec_aux sem children hIH (children.drop next) next rfl
        (by simp [List.length_drop]; omega) child s (fun _ => hchild)
      simp only [advanceNode, advanceSeqAt_eq_advanceSeq]
      cases hstep : advanceSeq sem (children.drop next) next child s with
      | invalid =>
        rw [hstep] at haux; exact haux
      | complete s' tr =>
        rw [hstep] at haux
        simp only [StepSpec, evalFrom, List.getElem?_eq_getElem hnext]
        simpa [hnext] using haux
      | panicked s' tr =>
        rw [hstep] at haux
        simp only [StepSpec, evalFrom, List.getElem?_eq_getElem hnext]
        simpa [hnext] using haux
      | yielded seam cursor' s' tr =>
        rw [hstep] at haux
        obtain ⟨hseam, hvc', hlt_y, heval⟩ := haux
        simp only [StepSpec, remainingYields, evalFrom, List.getElem?_eq_getElem hnext]
        simp only [hnext, ↓reduceDIte] at hlt_y heval
        exact ⟨hseam, hvc', hlt_y, heval⟩
  | .branch arms, cursor, s, hvc => by
    have hIH : ∀ (i : Nat) (hi : i < arms.length) (c : ExecutionState) (s' : σ),
        ValidCursor arms[i].2 c →
        StepSpec sem arms[i].2 c s' (advanceNode sem arms[i].2 c s') := by
      intro i hi c s' hvc'
      have hsz : sizeOf arms[i].2 < 1 + sizeOf arms := by
        have h1 := List.sizeOf_lt_of_mem (List.getElem_mem hi)
        have h2 : sizeOf arms[i].2 < sizeOf arms[i] := by
          cases arms[i]; simp +arith
        omega
      exact advanceNode_spec sem arms[i].2 c s' hvc'
    cases hvc with
    | notStarted =>
      simp only [advanceNode]
      cases hfind : findFirstArm arms s with
      | none =>
        simp [StepSpec, evalFrom, eval, evalBranch_eq_none sem arms s hfind]
      | some idx =>
        have hidx := findFirstArm_lt arms s idx hfind
        dsimp only
        rw [advanceBranchArm_eq sem arms idx idx hidx .notStarted s]
        have hspec := hIH idx hidx .notStarted s (.notStarted _)
        cases hstep : advanceNode sem arms[idx].2 .notStarted s with
        | invalid =>
          rw [hstep] at hspec; exact hspec
        | complete s' tr =>
          rw [hstep] at hspec
          simp only [StepSpec, evalFrom, eval, evalBranch_eq_some sem arms s idx hfind] at hspec ⊢
          exact hspec
        | panicked s' tr =>
          rw [hstep] at hspec
          simp only [StepSpec, evalFrom, eval, evalBranch_eq_some sem arms s idx hfind] at hspec ⊢
          exact hspec
        | yielded seam child' s' tr =>
          rw [hstep] at hspec
          obtain ⟨hseam, hvc', hlt_y, heval⟩ := hspec
          refine ⟨?_, ?_, ?_, ?_⟩
          · exact mem_seamsOfArms_of_getElem arms idx hidx seam hseam
          · exact ValidCursor.branch hidx hvc'
          · have hle := maxYields_le_arms_getElem arms idx hidx
            simp only [remainingYields, List.getElem?_eq_getElem hidx, maxYields] at hlt_y ⊢
            omega
          · simp only [evalFrom, eval, evalBranch_eq_some sem arms s idx hfind,
              List.getElem?_eq_getElem hidx] at heval ⊢
            exact heval
    | @branch _ idx child hidx hchild =>
      simp only [advanceNode, Bool.not_true, Bool.false_eq_true, ↓reduceIte]
      rw [advanceBranchArm_eq sem arms idx idx hidx child s]
      have hspec := hIH idx hidx child s hchild
      cases hstep : advanceNode sem arms[idx].2 child s with
      | invalid =>
        rw [hstep] at hspec; exact hspec
      | complete s' tr =>
        rw [hstep] at hspec
        simp only [StepSpec, evalFrom, List.getElem?_eq_getElem hidx] at hspec ⊢
        exact hspec
      | panicked s' tr =>
        rw [hstep] at hspec
        simp only [StepSpec, evalFrom, List.getElem?_eq_getElem hidx] at hspec ⊢
        exact hspec
      | yielded seam child' s' tr =>
        rw [hstep] at hspec
        obtain ⟨hseam, hvc', hlt_y, heval⟩ := hspec
        refine ⟨?_, ?_, ?_, ?_⟩
        · exact mem_seamsOfArms_of_getElem arms idx hidx seam hseam
        · exact ValidCursor.branch hidx hvc'
        · simp only [remainingYields, List.getElem?_eq_getElem hidx]
          exact hlt_y
        · simp only [evalFrom, List.getElem?_eq_getElem hidx]
          exact heval
  | .loop body untilCond maxIters onMax, cursor, s, hvc => by
    have hBody : ∀ (c : ExecutionState) (s' : σ),
        ValidCursor body c → StepSpec sem body c s' (advanceNode sem body c s') := by
      intro c s' hvc'
      exact advanceNode_spec sem body c s' hvc'
    have hRb : ∀ (rb : ScheduleNode σ P), onMax = .rollback rb →
        ∀ (c : ExecutionState) (s' : σ),
          ValidCursor rb c → StepSpec sem rb c s' (advanceNode sem rb c s') := by
      intro rb hOM c s' hvc'
      subst hOM
      exact advanceNode_spec sem rb c s' hvc'
    cases hvc with
    | notStarted =>
      have haux := advanceLoopIter_spec sem body untilCond maxIters onMax hBody hRb
        maxIters 0 (by omega) .notStarted s (.notStarted body)
      simp only [advanceNode]
      cases hstep : advanceLoopIter (advanceNode sem body) untilCond (onMaxToAdv sem onMax)
          maxIters 0 .notStarted s with
      | invalid =>
        rw [hstep] at haux; exact haux
      | complete s' tr =>
        rw [hstep] at haux
        simp only [StepSpec, evalFrom, eval]
        cases maxIters with
        | zero => exact haux
        | succ m =>
          simp only [evalFrom] at haux
          simpa [evalLoopAux] using haux
      | panicked s' tr =>
        rw [hstep] at haux
        simp only [StepSpec, evalFrom, eval]
        cases maxIters with
        | zero => exact haux
        | succ m =>
          simp only [evalFrom] at haux
          simpa [evalLoopAux] using haux
      | yielded seam cursor' s' tr =>
        rw [hstep] at haux
        obtain ⟨hseam, hvc', hlt_y, heval⟩ := haux
        refine ⟨hseam, hvc', ?_, ?_⟩
        · cases maxIters with
          | zero =>
            simpa [remainingYields, maxYields] using hlt_y
          | succ m =>
            simp only [remainingYields, maxYields] at hlt_y ⊢
            have hmul : (m + 1) * maxYields body = maxYields body + m * maxYields body := by
              rw [Nat.succ_mul, Nat.add_comm]
            omega
        · cases maxIters with
          | zero =>
            simpa [evalFrom, eval] using heval
          | succ m =>
            simp only [evalFrom] at heval
            simpa [evalFrom, eval, evalLoopAux] using heval
    | @loopBody _ _ _ _ iters child hiters hchild =>
      have hnot0 : ¬ (iters == 0 && maxIters == 0) = true := by
        simp; omega
      have hrem : maxIters - iters = (maxIters - 1 - iters) + 1 := by omega
      have haux := advanceLoopIter_spec sem body untilCond maxIters onMax hBody hRb
        ((maxIters - 1 - iters) + 1) iters (by omega) child s hchild
      unfold advanceNode
      simp only [Bool.false_eq_true, ↓reduceIte, hnot0, hiters, hrem]
      cases hstep : advanceLoopIter (advanceNode sem body) untilCond (onMaxToAdv sem onMax)
          ((maxIters - 1 - iters) + 1) iters child s with
      | invalid =>
        rw [hstep] at haux; exact haux
      | complete s' tr =>
        rw [hstep] at haux
        simpa [StepSpec, evalFrom, hiters] using haux
      | panicked s' tr =>
        rw [hstep] at haux
        simpa [StepSpec, evalFrom, hiters] using haux
      | yielded seam cursor' s' tr =>
        rw [hstep] at haux
        obtain ⟨hseam, hvc', hlt_y, heval⟩ := haux
        refine ⟨hseam, hvc', ?_, ?_⟩
        · simpa [remainingYields, hiters] using hlt_y
        · simpa [evalFrom, hiters] using heval
    | @loopRollback _ rb _ _ iters child hchild =>
      have hspec := hRb rb rfl child s hchild
      simp only [advanceNode, ↓reduceIte]
      cases hstep : advanceNode sem rb child s with
      | invalid =>
        rw [hstep] at hspec; exact hspec
      | complete s' tr =>
        rw [hstep] at hspec
        simpa [StepSpec, evalFrom] using hspec
      | panicked s' tr =>
        rw [hstep] at hspec
        simpa [StepSpec, evalFrom] using hspec
      | yielded seam child' s' tr =>
        rw [hstep] at hspec
        obtain ⟨hseam, hvc', hlt_y, heval⟩ := hspec
        refine ⟨?_, ?_, ?_, ?_⟩
        · simp only [seamsOf, List.mem_append]; right; exact hseam
        · exact ValidCursor.loopRollback hvc'
        · simpa [remainingYields] using hlt_y
        · simpa [evalFrom] using heval
termination_by node => sizeOf node

/-! ### Main Theorem (2): State-machine progress -/

/-- Single-step state-machine progress: from any valid cursor, `advanceNode` never enters
an invalid state; it either yields at a valid seam with a valid cursor and strictly smaller
remaining yield budget, faults on `OnMax.panic`, or completes. -/
theorem state_machine_progress {σ P : Type} (sem : Semantics σ P)
    (node : ScheduleNode σ P) (cursor : ExecutionState) (s : σ)
    (hvc : ValidCursor node cursor) :
    (∃ seam cursor' s' tr,
      advanceNode sem node cursor s = .yielded seam cursor' s' tr ∧
      seam ∈ seamsOf node ∧
      ValidCursor node cursor' ∧
      remainingYields node cursor' < remainingYields node cursor) ∨
    (∃ s' tr, advanceNode sem node cursor s = .panicked s' tr) ∨
    (∃ s' tr, advanceNode sem node cursor s = .complete s' tr) := by
  have hspec := advanceNode_spec sem node cursor s hvc
  cases hstep : advanceNode sem node cursor s with
  | invalid =>
    rw [hstep] at hspec; exact False.elim hspec
  | yielded seam cursor' s' tr =>
    rw [hstep] at hspec
    obtain ⟨hseam, hvc', hlt, _⟩ := hspec
    exact Or.inl ⟨seam, cursor', s', tr, rfl, hseam, hvc', hlt⟩
  | panicked s' tr =>
    exact Or.inr (Or.inl ⟨s', tr, rfl⟩)
  | complete s' tr =>
    exact Or.inr (Or.inr ⟨s', tr, rfl⟩)

/-- Seam-free schedules (`containsSeam node = false`) never yield and complete or panic
in a single `advanceNode` call matching big-step `eval`. -/
theorem seam_free_single_step {σ P : Type} (sem : Semantics σ P)
    (node : ScheduleNode σ P) (s : σ) (hno : containsSeam node = false) :
    match advanceNode sem node .notStarted s with
    | .complete s' tr => eval sem node s = .complete s' tr
    | .panicked s' tr => eval sem node s = .panicked s' tr
    | .yielded _ _ _ _ => False
    | .invalid => False := by
  have hnil : seamsOf node = [] := by
    unfold containsSeam at hno
    cases hs : seamsOf node with
    | nil => rfl
    | cons _ _ => simp [hs] at hno
  have hspec := advanceNode_spec sem node .notStarted s (.notStarted node)
  cases hstep : advanceNode sem node .notStarted s with
  | invalid => rw [hstep] at hspec; exact hspec
  | complete s' tr => rw [hstep] at hspec; exact hspec
  | panicked s' tr => rw [hstep] at hspec; exact hspec
  | yielded seam cursor' s' tr =>
    rw [hstep] at hspec
    obtain ⟨hseam, _, _, _⟩ := hspec
    rw [hnil] at hseam
    cases hseam

/-! ### Main Theorem (1): Exported-seam resumption equivalence -/

/-- Result of repeatedly calling `advanceNode` until completion or fault. -/
inductive ResumeResult (σ P : Type) where
  | complete (state : σ) (trace : List P)
  | panicked (state : σ) (trace : List P)
  | invalid
  | outOfFuel
  deriving Repr, DecidableEq

def ResumeResult.ofEval {σ P : Type} : EvalResult σ P → ResumeResult σ P
  | .complete s tr => .complete s tr
  | .panicked s tr => .panicked s tr

def ResumeResult.prependTrace {σ P : Type} (prefixTrace : List P) :
    ResumeResult σ P → ResumeResult σ P
  | .complete s tr => .complete s (prefixTrace ++ tr)
  | .panicked s tr => .panicked s (prefixTrace ++ tr)
  | .invalid => .invalid
  | .outOfFuel => .outOfFuel

theorem ResumeResult.ofEval_prependTrace {σ P : Type} (tr : List P) (r : EvalResult σ P) :
    ResumeResult.ofEval (r.prependTrace tr) = (ResumeResult.ofEval r).prependTrace tr := by
  cases r <;> rfl

/-- Repeatedly resumes `node` from `cursor` with `fuel` resume steps, accumulating the phase trace. -/
def resumeFrom {σ P : Type} (sem : Semantics σ P) (node : ScheduleNode σ P) :
    ExecutionState → σ → Nat → ResumeResult σ P
  | _, _, 0 => .outOfFuel
  | cursor, s, fuel + 1 =>
    match advanceNode sem node cursor s with
    | .complete s' tr => .complete s' tr
    | .panicked s' tr => .panicked s' tr
    | .invalid => .invalid
    | .yielded _ cursor' s' tr =>
      (resumeFrom sem node cursor' s' fuel).prependTrace tr

/-- Runs a schedule from `.notStarted` across all exported seams using its exact yield bound. -/
def resumeToCompletion {σ P : Type} (sem : Semantics σ P) (node : ScheduleNode σ P) (s : σ) :
    ResumeResult σ P :=
  resumeFrom sem node .notStarted s (maxYields node + 1)

/-- General resumption equivalence from any valid suspended cursor with sufficient fuel. -/
theorem resumeFrom_eq_evalFrom {σ P : Type} (sem : Semantics σ P) (node : ScheduleNode σ P) :
    ∀ (fuel : Nat) (cursor : ExecutionState) (s : σ),
      ValidCursor node cursor →
      remainingYields node cursor < fuel →
      resumeFrom sem node cursor s fuel = ResumeResult.ofEval (evalFrom sem node cursor s)
  | 0, _, _, _, hfuel => absurd hfuel (Nat.not_lt_zero _)
  | fuel + 1, cursor, s, hvc, hfuel => by
    have hspec := advanceNode_spec sem node cursor s hvc
    simp only [resumeFrom]
    cases hstep : advanceNode sem node cursor s with
    | invalid =>
      rw [hstep] at hspec; exact False.elim hspec
    | complete s' tr =>
      rw [hstep] at hspec
      simp only [StepSpec] at hspec
      rw [hspec]; rfl
    | panicked s' tr =>
      rw [hstep] at hspec
      simp only [StepSpec] at hspec
      rw [hspec]; rfl
    | yielded seam cursor' s' tr =>
      rw [hstep] at hspec
      obtain ⟨_, hvc', hlt, heval⟩ := hspec
      have hih := resumeFrom_eq_evalFrom sem node fuel cursor' s' hvc' (by omega)
      dsimp only
      rw [hih, heval, ResumeResult.ofEval_prependTrace]

/-- Finite-step progress: every valid suspended cursor reaches `.complete` or `.panicked`
in at most `remainingYields node cursor + 1` resume steps (never `.invalid` or `.outOfFuel`). -/
theorem finite_step_progress {σ P : Type} (sem : Semantics σ P)
    (node : ScheduleNode σ P) (cursor : ExecutionState) (s : σ)
    (hvc : ValidCursor node cursor) :
    ∃ s' tr,
      resumeFrom sem node cursor s (remainingYields node cursor + 1) = .complete s' tr ∨
      resumeFrom sem node cursor s (remainingYields node cursor + 1) = .panicked s' tr := by
  have heq := resumeFrom_eq_evalFrom sem node (remainingYields node cursor + 1) cursor s hvc (Nat.lt_succ_self _)
  rw [heq]
  cases evalFrom sem node cursor s with
  | complete s' tr => exact ⟨s', tr, Or.inl rfl⟩
  | panicked s' tr => exact ⟨s', tr, Or.inr rfl⟩

/-- Main Theorem (1): Exported-seam resumption equivalence.
Repeatedly resuming a schedule across arbitrary nested exported seams produces the exact same
outcome, final state, and phase trace as big-step non-yielding evaluation `eval`. -/
theorem exported_seam_resumption_equivalence {σ P : Type} (sem : Semantics σ P)
    (node : ScheduleNode σ P) (s : σ) :
    resumeToCompletion sem node s = ResumeResult.ofEval (eval sem node s) := by
  unfold resumeToCompletion
  exact resumeFrom_eq_evalFrom sem node (maxYields node + 1) .notStarted s
    (.notStarted node) (Nat.lt_succ_self _)

/-- Branch selection latching: once a `Branch` arm `idx` is selected (`evaluated = true`),
resuming after a seam dispatches directly to `arms[idx].2` regardless of arm conditions on `s`. -/
theorem branch_selection_latched {σ P : Type} (sem : Semantics σ P)
    (arms : List ((σ → Bool) × ScheduleNode σ P)) (idx : Nat) (hidx : idx < arms.length)
    (child : ExecutionState) (s : σ) :
    advanceNode sem (.branch arms) (.branch (some idx) true child) s =
      match advanceNode sem arms[idx].2 child s with
      | .yielded seam child' s' tr => .yielded seam (.branch (some idx) true child') s' tr
      | .complete s' tr => .complete s' tr
      | .panicked s' tr => .panicked s' tr
      | .invalid => .invalid := by
  simp only [advanceNode, Bool.not_true, Bool.false_eq_true, ↓reduceIte]
  exact advanceBranchArm_eq sem arms idx idx hidx child s

/-- Loop counter preservation: when a `Loop` body yields at iteration `iters < maxIters`,
the suspended loop cursor preserves `iterations = iters` and `rollback = false`. -/
theorem loop_counter_preserved {σ P : Type} (sem : Semantics σ P)
    (body : ScheduleNode σ P) (untilCond : σ → Bool) (maxIters : Nat)
    (onMax : OnMax (ScheduleNode σ P)) (iters : Nat) (hiters : iters < maxIters)
    (child child' : ExecutionState) (s s' : σ) (seam : SeamId) (tr : List P)
    (hy : advanceNode sem body child s = .yielded seam child' s' tr) :
    advanceNode sem (.loop body untilCond maxIters onMax) (.loop iters false child) s =
      .yielded seam (.loop iters false child') s' tr := by
  have hnot0 : ¬ (iters == 0 && maxIters == 0) = true := by simp; omega
  have hrem : maxIters - iters = (maxIters - 1 - iters) + 1 := by omega
  unfold advanceNode
  simp only [Bool.false_eq_true, ↓reduceIte, hnot0, hiters, hrem, advanceLoopIter, hy]

/-! ### Main Theorem (3): Loop termination bounds -/

/-- Execution counters for a single `ScheduleNode.loop` invocation. -/
structure LoopCounts where
  bodyExecs : Nat
  rollbackExecs : Nat
  deriving Repr, DecidableEq

/-- Counted big-step evaluator for a `Loop` with `rem` remaining iterations. -/
def evalLoopCounted {σ P : Type} (evalBody : σ → EvalResult σ P) (untilCond : σ → Bool)
    (onMax : OnMax (σ → EvalResult σ P)) : Nat → σ → EvalResult σ P × LoopCounts
  | 0, s =>
    match onMax with
    | .acceptUnconverged => (.complete s [], { bodyExecs := 0, rollbackExecs := 0 })
    | .panic => (.panicked s [], { bodyExecs := 0, rollbackExecs := 0 })
    | .rollback evalRb => (evalRb s, { bodyExecs := 0, rollbackExecs := 1 })
  | rem + 1, s =>
    match evalBody s with
    | .panicked s1 tr1 => (.panicked s1 tr1, { bodyExecs := 1, rollbackExecs := 0 })
    | .complete s1 tr1 =>
      if untilCond s1 then
        (.complete s1 tr1, { bodyExecs := 1, rollbackExecs := 0 })
      else
        let (res, cnt) := evalLoopCounted evalBody untilCond onMax rem s1
        (res.prependTrace tr1, { bodyExecs := cnt.bodyExecs + 1, rollbackExecs := cnt.rollbackExecs })

/-- `evalLoopCounted` produces the exact same `EvalResult` as `evalLoopAux`. -/
theorem evalLoopCounted_sound {σ P : Type} (evalBody : σ → EvalResult σ P) (untilCond : σ → Bool)
    (onMax : OnMax (σ → EvalResult σ P)) :
    ∀ (rem : Nat) (s : σ),
      (evalLoopCounted evalBody untilCond onMax rem s).1 =
        evalLoopAux evalBody untilCond onMax rem s
  | 0, s => by
    cases onMax <;> rfl
  | rem + 1, s => by
    simp only [evalLoopCounted, evalLoopAux]
    cases evalBody s with
    | panicked s1 tr1 => rfl
    | complete s1 tr1 =>
      dsimp only
      by_cases hu : untilCond s1 = true
      · simp [hu]
      · simp only [hu, Bool.false_eq_true, ↓reduceIte]
        have ih := evalLoopCounted_sound evalBody untilCond onMax rem s1
        rw [← ih]

/-- Main Theorem (3): Loop termination bounds.
Every `ScheduleNode.loop` terminates in at most `maxIters` body executions plus at most `1`
rollback execution (and `0` rollback executions when `onMax` is not `OnMax.rollback`). -/
theorem loop_termination_bounds {σ P : Type} (sem : Semantics σ P)
    (body : ScheduleNode σ P) (untilCond : σ → Bool) (maxIters : Nat)
    (onMax : OnMax (ScheduleNode σ P)) (s : σ) :
    let (res, cnt) := evalLoopCounted (eval sem body) untilCond (onMaxToEval sem onMax) maxIters s
    res = eval sem (.loop body untilCond maxIters onMax) s ∧
    cnt.bodyExecs ≤ maxIters ∧
    cnt.rollbackExecs ≤ 1 ∧
    ((∀ rb, onMax ≠ .rollback rb) → cnt.rollbackExecs = 0) := by
  have haux : ∀ (rem : Nat) (s0 : σ),
      let (res, cnt) := evalLoopCounted (eval sem body) untilCond (onMaxToEval sem onMax) rem s0
      res = evalLoopAux (eval sem body) untilCond (onMaxToEval sem onMax) rem s0 ∧
      cnt.bodyExecs ≤ rem ∧
      cnt.rollbackExecs ≤ 1 ∧
      ((∀ rb, onMax ≠ .rollback rb) → cnt.rollbackExecs = 0) := by
    intro rem
    induction rem with
    | zero =>
      intro s0
      cases onMax with
      | acceptUnconverged => simp [evalLoopCounted, evalLoopAux, onMaxToEval]
      | panic => simp [evalLoopCounted, evalLoopAux, onMaxToEval]
      | rollback rb =>
        refine ⟨rfl, Nat.le_refl 0, Nat.le_refl 1, ?_⟩
        intro hno
        exact absurd rfl (hno rb)
    | succ rem' ih =>
      intro s0
      simp only [evalLoopCounted, evalLoopAux]
      cases eval sem body s0 with
      | panicked s1 tr1 =>
        dsimp only
        refine ⟨rfl, ?_, Nat.zero_le 1, fun _ => rfl⟩
        omega
      | complete s1 tr1 =>
        dsimp only
        by_cases hu : untilCond s1 = true
        · simp only [hu, ↓reduceIte]
          exact ⟨trivial, by omega, Nat.zero_le 1, fun _ => trivial⟩
        · simp only [hu, Bool.false_eq_true, ↓reduceIte]
          have ⟨hres, hbody, hrb, hnorb⟩ := ih s1
          refine ⟨?_, ?_, hrb, hnorb⟩
          · rw [hres]
          · omega
  exact haux maxIters s

/-! ### Main Theorem (4): Single-solver scheduling universality -/

/-- Finite-step structured numerical integrator workflow: DAG phase calls, sequential composition,
state-dependent conditionals, and bounded iterative / rollback / strict-convergence loops. -/
inductive Integrator (σ P : Type) where
  | nop
  | phase (p : P)
  | seq (w₁ w₂ : Integrator σ P)
  | cond (c : σ → Bool) (thenBranch elseBranch : Integrator σ P)
  | iter (body : Integrator σ P) (converged : σ → Bool) (maxIters : Nat)
  | iterRollback (body : Integrator σ P) (converged : σ → Bool) (maxIters : Nat)
      (rollback : Integrator σ P)
  | iterStrict (body : Integrator σ P) (converged : σ → Bool) (maxIters : Nat)

/-- Standalone big-step operational semantics of a structured numerical integrator. -/
def evalIntegrator {σ P : Type} (sem : Semantics σ P) :
    Integrator σ P → σ → EvalResult σ P
  | .nop, s => .complete s []
  | .phase p, s => .complete (sem.runPhase p s) [p]
  | .seq w₁ w₂, s =>
    match evalIntegrator sem w₁ s with
    | .panicked s1 tr1 => .panicked s1 tr1
    | .complete s1 tr1 => (evalIntegrator sem w₂ s1).prependTrace tr1
  | .cond c t e, s =>
    if c s then evalIntegrator sem t s else evalIntegrator sem e s
  | .iter body conv maxIters, s =>
    evalLoopAux (evalIntegrator sem body) conv .acceptUnconverged maxIters s
  | .iterRollback body conv maxIters rb, s =>
    evalLoopAux (evalIntegrator sem body) conv (.rollback (evalIntegrator sem rb)) maxIters s
  | .iterStrict body conv maxIters, s =>
    evalLoopAux (evalIntegrator sem body) conv .panic maxIters s

/-- Extracts the phase trace from an `EvalResult`. -/
def EvalResult.trace {σ P : Type} : EvalResult σ P → List P
  | .complete _ tr => tr
  | .panicked _ tr => tr

/-- Full state trajectory visited by executing a phase trace starting from `s`. -/
def stateTrajectory {σ P : Type} (sem : Semantics σ P) : σ → List P → List σ
  | s, [] => [s]
  | s, p :: ps => s :: stateTrajectory sem (sem.runPhase p s) ps

/-- Faithful embedding of any structured numerical integrator into `ScheduleNode`. -/
def embedIntegrator {σ P : Type} : Integrator σ P → ScheduleNode σ P
  | .nop => .sequence []
  | .phase p => .phase p
  | .seq w₁ w₂ => .sequence [embedIntegrator w₁, embedIntegrator w₂]
  | .cond c t e => .branch [(c, embedIntegrator t), (fun _ => true, embedIntegrator e)]
  | .iter body conv maxIters =>
    .loop (embedIntegrator body) conv maxIters .acceptUnconverged
  | .iterRollback body conv maxIters rb =>
    .loop (embedIntegrator body) conv maxIters (.rollback (embedIntegrator rb))
  | .iterStrict body conv maxIters =>
    .loop (embedIntegrator body) conv maxIters .panic

theorem evalLoopAux_congr {σ P : Type}
    (f g : σ → EvalResult σ P) (hf : ∀ s, f s = g s)
    (untilCond : σ → Bool)
    (om1 om2 : OnMax (σ → EvalResult σ P))
    (hom : (om1 = .acceptUnconverged ∧ om2 = .acceptUnconverged) ∨
           (om1 = .panic ∧ om2 = .panic) ∨
           (∃ r1 r2, om1 = .rollback r1 ∧ om2 = .rollback r2 ∧ ∀ s, r1 s = r2 s)) :
    ∀ (rem : Nat) (s : σ),
      evalLoopAux f untilCond om1 rem s = evalLoopAux g untilCond om2 rem s
  | 0, s => by
    rcases hom with ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨r1, r2, rfl, rfl, hr⟩
    · rfl
    · rfl
    · exact hr s
  | rem + 1, s => by
    simp only [evalLoopAux, hf s]
    cases g s with
    | panicked s1 tr1 => rfl
    | complete s1 tr1 =>
      dsimp only
      by_cases hu : untilCond s1 = true
      · simp [hu]
      · simp only [hu, Bool.false_eq_true, ↓reduceIte]
        rw [evalLoopAux_congr f g hf untilCond om1 om2 hom rem s1]

theorem embedIntegrator_seams_empty {σ P : Type} :
    ∀ (w : Integrator σ P), seamsOf (embedIntegrator w) = []
  | .nop => rfl
  | .phase _ => rfl
  | .seq w₁ w₂ => by
    simp [embedIntegrator, seamsOf, seamsOfList,
      embedIntegrator_seams_empty w₁, embedIntegrator_seams_empty w₂]
  | .cond _ t e => by
    simp [embedIntegrator, seamsOf, seamsOfArms,
      embedIntegrator_seams_empty t, embedIntegrator_seams_empty e]
  | .iter body _ _ => by
    simp [embedIntegrator, seamsOf, embedIntegrator_seams_empty body]
  | .iterRollback body _ _ rb => by
    simp [embedIntegrator, seamsOf,
      embedIntegrator_seams_empty body, embedIntegrator_seams_empty rb]
  | .iterStrict body _ _ => by
    simp [embedIntegrator, seamsOf, embedIntegrator_seams_empty body]

/-- Main Theorem (4a): Faithful big-step embedding of any structured numerical integrator. -/
theorem embedIntegrator_eval_eq {σ P : Type} (sem : Semantics σ P) :
    ∀ (w : Integrator σ P) (s : σ),
      eval sem (embedIntegrator w) s = evalIntegrator sem w s
  | .nop, _ => rfl
  | .phase _, _ => rfl
  | .seq w₁ w₂, s => by
    simp only [embedIntegrator, eval, evalSeq, evalIntegrator, embedIntegrator_eval_eq sem w₁ s]
    cases evalIntegrator sem w₁ s with
    | panicked s1 tr1 => rfl
    | complete s1 tr1 =>
      dsimp only
      rw [embedIntegrator_eval_eq sem w₂ s1]
      cases evalIntegrator sem w₂ s1 <;> simp [EvalResult.prependTrace]
  | .cond c t e, s => by
    simp only [embedIntegrator, eval, evalBranch, evalIntegrator]
    split
    · exact embedIntegrator_eval_eq sem t s
    · simp only [↓reduceIte]
      exact embedIntegrator_eval_eq sem e s
  | .iter body conv maxIters, s => by
    simp only [embedIntegrator, eval, onMaxToEval, evalIntegrator]
    exact evalLoopAux_congr (eval sem (embedIntegrator body)) (evalIntegrator sem body)
      (embedIntegrator_eval_eq sem body) conv .acceptUnconverged .acceptUnconverged
      (Or.inl ⟨rfl, rfl⟩) maxIters s
  | .iterRollback body conv maxIters rb, s => by
    simp only [embedIntegrator, eval, onMaxToEval, evalIntegrator]
    exact evalLoopAux_congr (eval sem (embedIntegrator body)) (evalIntegrator sem body)
      (embedIntegrator_eval_eq sem body) conv
      (.rollback (eval sem (embedIntegrator rb))) (.rollback (evalIntegrator sem rb))
      (Or.inr (Or.inr ⟨_, _, rfl, rfl, embedIntegrator_eval_eq sem rb⟩)) maxIters s
  | .iterStrict body conv maxIters, s => by
    simp only [embedIntegrator, eval, onMaxToEval, evalIntegrator]
    exact evalLoopAux_congr (eval sem (embedIntegrator body)) (evalIntegrator sem body)
      (embedIntegrator_eval_eq sem body) conv .panic .panic
      (Or.inr (Or.inl ⟨rfl, rfl⟩)) maxIters s

/-- Main Theorem (4): Single-solver scheduling universality.
Any finite-step structured numerical integrator embeds faithfully into `ScheduleNode` with:
(a) identical big-step evaluation (outcome, final state, and phase trace),
(b) identical intermediate state trajectory,
(c) identical resumable cursor execution, and
(d) zero exported seams (single-step non-yielding execution). -/
theorem single_solver_universality {σ P : Type} (sem : Semantics σ P)
    (w : Integrator σ P) (s : σ) :
    eval sem (embedIntegrator w) s = evalIntegrator sem w s ∧
    stateTrajectory sem s (eval sem (embedIntegrator w) s).trace =
      stateTrajectory sem s (evalIntegrator sem w s).trace ∧
    resumeToCompletion sem (embedIntegrator w) s =
      ResumeResult.ofEval (evalIntegrator sem w s) ∧
    containsSeam (embedIntegrator w) = false := by
  have heval := embedIntegrator_eval_eq sem w s
  refine ⟨heval, ?_, ?_, ?_⟩
  · rw [heval]
  · rw [exported_seam_resumption_equivalence, heval]
  · simp [containsSeam, embedIntegrator_seams_empty w]

end GrassProof.Schedule
