import GrassProof.FrameDelivery

/-!
# Formal Verification of `MpiSparseRoutedExchange` (NBX + Lockstep Failure Agreement)

Machine-checked Lean 4 proofs (pure `Init`/`Std`, no incomplete proofs, standard Lean axioms only)
corresponding to `crates/grass_multi/src/routed_exchange.rs`:

1. **Deadlock freedom & bounded termination** of the Hoefler–Siebert–Lumsdaine NBX
   sparse routed exchange protocol for arbitrary rank count `P ≥ 1` and arbitrary
   sparse routing matrices.
2. **Tag non-aliasing across wraparound**: with `M ≥ 2` distinct round tags
   (`round % M`, instantiated at `EPOCH_TAG_MODULUS = 1024`), `Ibarrier`
   synchronization bounds round skew between any two ranks to `≤ 1`, preventing
   coexistence of in-flight messages from round `r` and round `r + k * M` (`k ≥ 1`).
3. **Exact root-bridge oracle equivalence**: for every destination rank, the
   delivered records (equivalently, arbitrarily-arrived received records sorted by
   `(source, record_order)`) equal the root-bridge oracle projection of all sent
   records targeting that destination.
4. **Lockstep failure agreement**: if any rank enters the `Allreduce(MAX)` failure-
   agreement collective with a local error, every rank returns `Except.error` (no
   partial success/hang split), preserving each failing rank's local error and
   returning `ExchangeError.peerAborted` on locally valid ranks.

MPI transport properties (reliable synchronous `Issend`, per-`(src, dst, tag)` FIFO
ordering, non-blocking `Ibarrier` collective semantics, and `Allreduce(MAX)`) are
encoded explicitly as Lean `structure` hypothesis records, never global axioms.
-/

namespace GrassProof.RoutedExchange

/-! ## Section 1: Ranks, Records, Sparse Routing, and FIFO Channels -/

/-- A rank in a communicator of `P` processes (`0 ≤ r < P`). -/
abbrev Rank (P : Nat) := Fin P

/-- One routed record addressed to a destination rank (mirrors `RoutedPayload`). -/
structure RoutedRecord (P : Nat) (Payload : Type) where
  dst : Rank P
  entityId : Nat
  payload : Payload
  deriving DecidableEq, Repr

/-- One delivered record tagged with its source rank (mirrors `ReceivedPayload`). -/
structure ReceivedRecord (P : Nat) (Payload : Type) where
  src : Rank P
  entityId : Nat
  payload : Payload
  deriving DecidableEq, Repr

/-- Bucket a rank's outgoing records for one destination, preserving `record_order`
    (mirrors `by_destination` in `MpiSparseRoutedExchange::exchange`). -/
def byDestination {P : Nat} {Payload : Type}
    (outgoing : List (RoutedRecord P Payload)) (dst : Rank P) :
    List (RoutedRecord P Payload) :=
  outgoing.filter (fun r => r.dst == dst)

/-- Whether rank `src` has a non-empty sparse route to `dst`. -/
def hasRoute {P : Nat} {Payload : Type}
    (outgoing : Rank P → List (RoutedRecord P Payload)) (src dst : Rank P) : Bool :=
  !(byDestination (outgoing src) dst).isEmpty

/-- Explicit per-`(src, dst, tag)` FIFO channel queue. -/
structure FifoChannel (Msg : Type) where
  queue : List Msg
  deriving DecidableEq, Repr

/-- Empty FIFO channel. -/
def FifoChannel.empty {Msg : Type} : FifoChannel Msg := ⟨[]⟩

/-- Enqueue a message at the tail of a FIFO channel (`Issend`). -/
def FifoChannel.enqueue {Msg : Type} (ch : FifoChannel Msg) (m : Msg) : FifoChannel Msg :=
  ⟨ch.queue ++ [m]⟩

/-- Dequeue the oldest message from the head of a FIFO channel (`Recv`). -/
def FifoChannel.dequeue {Msg : Type} (ch : FifoChannel Msg) :
    Option (Msg × FifoChannel Msg) :=
  match ch.queue with
  | [] => none
  | m :: rest => some (m, ⟨rest⟩)

/-- Enqueue a sequence of messages in order onto a FIFO channel. -/
def FifoChannel.enqueueAll {Msg : Type} (ch : FifoChannel Msg) (ms : List Msg) :
    FifoChannel Msg :=
  ms.foldl FifoChannel.enqueue ch

/-- Drain all messages from a FIFO channel in dequeue order. -/
def FifoChannel.drain {Msg : Type} (ch : FifoChannel Msg) : List Msg :=
  ch.queue

theorem fifo_enqueueAll_eq {Msg : Type} (ch : FifoChannel Msg) (ms : List Msg) :
    (ch.enqueueAll ms).queue = ch.queue ++ ms := by
  induction ms generalizing ch with
  | nil => simp [FifoChannel.enqueueAll]
  | cons m ms ih =>
    simp only [FifoChannel.enqueueAll, List.foldl_cons]
    have h := ih (ch.enqueue m)
    simp only [FifoChannel.enqueueAll] at h
    rw [h]
    simp [FifoChannel.enqueue, List.append_assoc]

/-- Per-`(src, dst, tag)` FIFO order preservation: enqueuing `ms` onto an empty
    channel and draining it yields `ms` in exact send order. -/
theorem fifo_preserves_order {Msg : Type} (ms : List Msg) :
    (FifoChannel.empty.enqueueAll ms).drain = ms := by
  simp [FifoChannel.drain, FifoChannel.empty, fifo_enqueueAll_eq]

/-! ## Section 2: Utility Lemmas for Finite Sums (Termination Measure) -/

/-- Sum of a `Nat`-valued function over a list of indices. -/
def listSum {α : Type} (l : List α) (f : α → Nat) : Nat :=
  match l with
  | [] => 0
  | x :: xs => f x + listSum xs f

theorem listSum_le {α : Type} (l : List α) (f g : α → Nat)
    (h : ∀ x, f x ≤ g x) : listSum l f ≤ listSum l g := by
  induction l with
  | nil => exact Nat.le_refl 0
  | cons x xs ih =>
    simp only [listSum]
    have hx := h x
    omega

theorem listSum_lt {α : Type} (l : List α) (f g : α → Nat) (a : α)
    (ha : a ∈ l) (hle : ∀ x, f x ≤ g x) (hlt : f a < g a) :
    listSum l f < listSum l g := by
  induction l with
  | nil => cases ha
  | cons x xs ih =>
    simp only [listSum]
    cases ha with
    | head =>
      have hxs := listSum_le xs f g hle
      omega
    | tail _ hmem =>
      have hx := hle x
      have hxs := ih hmem
      omega

/-- Sum over all ranks `Fin P`. -/
def sumFin (P : Nat) (f : Fin P → Nat) : Nat :=
  listSum (List.finRange P) f

theorem sumFin_le {P : Nat} (f g : Fin P → Nat) (h : ∀ i, f i ≤ g i) :
    sumFin P f ≤ sumFin P g :=
  listSum_le (List.finRange P) f g h

theorem sumFin_lt {P : Nat} (f g : Fin P → Nat) (i : Fin P)
    (hle : ∀ j, f j ≤ g j) (hlt : f i < g i) :
    sumFin P f < sumFin P g :=
  listSum_lt (List.finRange P) f g i (List.mem_finRange i) hle hlt

/-! ## Section 3: Single-Round NBX Operational State & Explicit MPI Transport Spec -/

/-- Lifecycle of one sparse `(src, dst)` `Issend` request in an NBX round. -/
inductive SendStatus where
  | none      -- empty route: no `Issend` posted
  | inFlight  -- `Issend` posted to FIFO channel, not yet received by `dst`
  | received  -- `dst` executed `matched_receive`, `Issend` ready to complete
  | completed -- `src` observed `Issend` completion via `test_all`
  deriving DecidableEq, Repr

/-- Local NBX loop phase of a rank (mirrors `routed_exchange.rs:245-274`). -/
inductive RankPhase where
  | sending   -- posting/testing local `Issend`s and draining incoming probes
  | inBarrier -- all local `Issend`s completed; `Ibarrier` active, still draining probes
  | done      -- `Ibarrier` completed; exited NBX loop
  deriving DecidableEq, Repr

/-- A single received frame logged in actual (arbitrary) arrival order. -/
structure ArrivedFrame (P : Nat) (Payload : Type) where
  src : Rank P
  records : List (RoutedRecord P Payload)
  deriving DecidableEq, Repr

/-- Global state of one NBX round on `P` ranks with round tag `tag`. -/
structure NbxState (P : Nat) (Payload : Type) where
  /-- Per-`(src, dst, tag)` FIFO message channels. -/
  channels : Rank P → Rank P → Nat → FifoChannel (List (RoutedRecord P Payload))
  /-- Per-`(src, dst)` `Issend` status. -/
  sendStatus : Rank P → Rank P → SendStatus
  /-- Per-rank NBX loop phase. -/
  rankPhase : Rank P → RankPhase
  /-- Per-destination receive buffer indexed by source rank (placeholder `[]`). -/
  receivedSlots : Rank P → Rank P → List (RoutedRecord P Payload)
  /-- Log of arrived frames at each destination in arbitrary reception order. -/
  arrivedLog : Rank P → List (ArrivedFrame P Payload)

/-- Initial NBX state after every rank posts `Issend` for its non-empty routes
    and initializes placeholder empty frames for all `P` source slots. -/
def initNbxState {P : Nat} {Payload : Type}
    (outgoing : Rank P → List (RoutedRecord P Payload)) (tag : Nat) :
    NbxState P Payload where
  channels := fun src dst t =>
    if t == tag && hasRoute outgoing src dst then
      FifoChannel.empty.enqueue (byDestination (outgoing src) dst)
    else
      FifoChannel.empty
  sendStatus := fun src dst =>
    if hasRoute outgoing src dst then .inFlight else .none
  rankPhase := fun _ => .sending
  receivedSlots := fun _ _ => []
  arrivedLog := fun _ => []

/-- Predicate: every rank has completed its NBX round. -/
def allDone {P : Nat} {Payload : Type} (s : NbxState P Payload) : Prop :=
  ∀ r : Rank P, s.rankPhase r = .done

/-- Predicate: all `Issend`s originated by rank `r` have completed (or were empty). -/
def rankSendsCompleted {P : Nat} {Payload : Type}
    (s : NbxState P Payload) (r : Rank P) : Prop :=
  ∀ dst : Rank P, s.sendStatus r dst = .none ∨ s.sendStatus r dst = .completed

/-- Predicate: every rank has entered `Ibarrier` (or already completed it). -/
def allEnteredBarrier {P : Nat} {Payload : Type} (s : NbxState P Payload) : Prop :=
  ∀ q : Rank P, s.rankPhase q = .inBarrier ∨ s.rankPhase q = .done

/-- Reflexive-transitive reachability for a transition relation. -/
inductive Reachable {S : Type} (Step : S → S → Prop) : S → S → Prop where
  | refl (s : S) : Reachable Step s s
  | step {s₁ s₂ s₃ : S} : Step s₁ s₂ → Reachable Step s₂ s₃ → Reachable Step s₁ s₃

/-- Bounded-length execution trace of exactly `n` steps. -/
inductive ExecN {S : Type} (Step : S → S → Prop) : Nat → S → S → Prop where
  | zero (s : S) : ExecN Step 0 s s
  | succ {n : Nat} {s₁ s₂ s₃ : S} : Step s₁ s₂ → ExecN Step n s₂ s₃ → ExecN Step (n + 1) s₁ s₃

theorem execN_to_reachable {S : Type} {Step : S → S → Prop} {n : Nat} {s₁ s₂ : S}
    (h : ExecN Step n s₁ s₂) : Reachable Step s₁ s₂ := by
  induction h with
  | zero s => exact .refl s
  | succ hstep _ ih => exact .step hstep ih

/-- Weight of one `(src, dst)` send status in the NBX termination potential. -/
def sendWeight : SendStatus → Nat
  | .none => 0
  | .inFlight => 2
  | .received => 1
  | .completed => 0

/-- Weight of one rank's phase in the NBX termination potential. -/
def phaseWeight : RankPhase → Nat
  | .sending => 2
  | .inBarrier => 1
  | .done => 0

/-- Strictly decreasing termination potential for an NBX round. -/
def nbxMeasure {P : Nat} {Payload : Type} (s : NbxState P Payload) : Nat :=
  sumFin P (fun src => sumFin P (fun dst => sendWeight (s.sendStatus src dst))) +
  sumFin P (fun r => phaseWeight (s.rankPhase r))

/-- Core NBX safety invariant preserved across all valid MPI transport steps. -/
structure NbxInvariant {P : Nat} {Payload : Type}
    (outgoing : Rank P → List (RoutedRecord P Payload)) (tag : Nat)
    (s : NbxState P Payload) : Prop where
  /-- Empty routes stay `.none`; non-empty routes are never `.none`. -/
  routeStatus : ∀ src dst,
    (hasRoute outgoing src dst = false → s.sendStatus src dst = .none) ∧
    (hasRoute outgoing src dst = true → s.sendStatus src dst ≠ .none)
  /-- FIFO channel content matches `sendStatus`: an `inFlight` route has its exact
      frame at the head of `channels src dst tag`; otherwise the channel is empty. -/
  channelSync : ∀ src dst,
    (s.sendStatus src dst = .inFlight →
      s.channels src dst tag = FifoChannel.empty.enqueue (byDestination (outgoing src) dst)) ∧
    (s.sendStatus src dst ≠ .inFlight →
      s.channels src dst tag = FifoChannel.empty)
  /-- Receive slot holds the exact frame iff the route was received/completed,
      and `[]` otherwise (including empty routes). -/
  slotSync : ∀ src dst,
    ((s.sendStatus src dst = .received ∨ s.sendStatus src dst = .completed) →
      s.receivedSlots dst src = byDestination (outgoing src) dst) ∧
    ((s.sendStatus src dst = .none ∨ s.sendStatus src dst = .inFlight) →
      s.receivedSlots dst src = [])
  /-- A rank enters `Ibarrier` (or `done`) only after all its `Issend`s completed. -/
  barrierAfterSends : ∀ r,
    (s.rankPhase r = .inBarrier ∨ s.rankPhase r = .done) → rankSendsCompleted s r
  /-- `Ibarrier` completes at any rank only after every rank has entered `Ibarrier`. -/
  doneAfterAllBarrier : ∀ r,
    s.rankPhase r = .done → allEnteredBarrier s

/-- Explicit MPI transport hypothesis record for single-round NBX (NO global axioms).
    Encodes:
    - reliable synchronous send (`Issend` completes only after matching `Recv`),
    - per-`(src, dst, tag)` FIFO ordering,
    - non-blocking `Ibarrier` collective semantics,
    - reliable MPI progress and strict measure decrease. -/
structure MpiTransportHypotheses (P : Nat) (Payload : Type)
    (outgoing : Rank P → List (RoutedRecord P Payload)) (tag : Nat)
    (Step : NbxState P Payload → NbxState P Payload → Prop) : Prop where
  /-- Reliable synchronous `Issend` + FIFO `Recv` + `Ibarrier` safety preservation. -/
  preserves_invariant : ∀ s s',
    NbxInvariant outgoing tag s → Step s s' → NbxInvariant outgoing tag s'
  /-- Every MPI transport step strictly decreases the NBX potential (no livelock). -/
  step_decreases_measure : ∀ s s',
    NbxInvariant outgoing tag s → Step s s' → nbxMeasure s' < nbxMeasure s
  /-- Synchronous send law: `Issend` transitions to `.completed` only from `.received`. -/
  synchronous_send_law : ∀ s s' src dst,
    NbxInvariant outgoing tag s → Step s s' →
    s'.sendStatus src dst = .completed → s.sendStatus src dst ≠ .completed →
    s.sendStatus src dst = .received
  /-- Per-`(src, dst, tag)` FIFO law: a `Recv` transition dequeues the head frame of
      `channels src dst tag` into `receivedSlots dst src` and leaves the FIFO tail. -/
  fifo_channel_law : ∀ s s' src dst,
    NbxInvariant outgoing tag s → Step s s' →
    s.sendStatus src dst = .inFlight → s'.sendStatus src dst = .received →
    (s.channels src dst tag).dequeue = some (s'.receivedSlots dst src, s'.channels src dst tag)
  /-- `Ibarrier` collective law: a rank transitions to `.done` only after all ranks entered. -/
  ibarrier_collective_law : ∀ s s' r,
    NbxInvariant outgoing tag s → Step s s' →
    s'.rankPhase r = .done → s.rankPhase r ≠ .done →
    allEnteredBarrier s
  /-- Progress (FIFO `Recv`): any `inFlight` message whose destination is not `done`
      can be probed and dequeued from its FIFO channel. -/
  progress_recv : ∀ s src dst,
    NbxInvariant outgoing tag s →
    s.sendStatus src dst = .inFlight → s.rankPhase dst ≠ .done →
    ∃ s', Step s s'
  /-- Progress (synchronous `Issend` completion): once received, `Issend` can complete. -/
  progress_send_complete : ∀ s src dst,
    NbxInvariant outgoing tag s →
    s.sendStatus src dst = .received →
    ∃ s', Step s s'
  /-- Progress (`Ibarrier` entry): once all local sends complete, rank can enter `Ibarrier`. -/
  progress_enter_barrier : ∀ s r,
    NbxInvariant outgoing tag s →
    s.rankPhase r = .sending → rankSendsCompleted s r →
    ∃ s', Step s s'
  /-- Progress (`Ibarrier` completion): once all ranks entered `Ibarrier`, any rank in
      `Ibarrier` can complete it. -/
  progress_complete_barrier : ∀ s r,
    NbxInvariant outgoing tag s →
    s.rankPhase r = .inBarrier → allEnteredBarrier s →
    ∃ s', Step s s'

/-! ## Section 4: Concrete NBX Transition Relation & Consistency Witness -/

/-- Concrete small-step operational semantics of `MpiSparseRoutedExchange::exchange`. -/
inductive NbxStep {P : Nat} {Payload : Type}
    (outgoing : Rank P → List (RoutedRecord P Payload)) (tag : Nat) :
    NbxState P Payload → NbxState P Payload → Prop where
  /-- `dst` (still in NBX loop) probes `tag`, dequeues the head of FIFO channel
      `(src, dst, tag)`, writes `receivedSlots[dst][src]`, and marks `(src, dst)` received. -/
  | recv (s : NbxState P Payload) (src dst : Rank P)
      (frame : List (RoutedRecord P Payload)) (rest : FifoChannel (List (RoutedRecord P Payload)))
      (hNotDone : s.rankPhase dst ≠ .done)
      (hInFlight : s.sendStatus src dst = .inFlight)
      (hDeq : (s.channels src dst tag).dequeue = some (frame, rest)) :
      NbxStep outgoing tag s
        { channels := fun s' d' t' =>
            if s' == src && d' == dst && t' == tag then rest else s.channels s' d' t'
          sendStatus := fun s' d' =>
            if s' == src && d' == dst then .received else s.sendStatus s' d'
          rankPhase := s.rankPhase
          receivedSlots := fun d' s' =>
            if d' == dst && s' == src then frame else s.receivedSlots d' s'
          arrivedLog := fun d' =>
            if d' == dst then s.arrivedLog d' ++ [{ src := src, records := frame }]
            else s.arrivedLog d' }
  /-- `src` observes completion of its synchronous `Issend` after `dst` received it. -/
  | completeSend (s : NbxState P Payload) (src dst : Rank P)
      (hRecvd : s.sendStatus src dst = .received) :
      NbxStep outgoing tag s
        { s with
          sendStatus := fun s' d' =>
            if s' == src && d' == dst then .completed else s.sendStatus s' d' }
  /-- `r` enters `Ibarrier` once all its own `Issend` requests have completed. -/
  | enterBarrier (s : NbxState P Payload) (r : Rank P)
      (hSending : s.rankPhase r = .sending)
      (hDoneSends : rankSendsCompleted s r) :
      NbxStep outgoing tag s
        { s with
          rankPhase := fun q => if q == r then .inBarrier else s.rankPhase q }
  /-- `r` completes `Ibarrier` once every rank has entered `Ibarrier`. -/
  | completeBarrier (s : NbxState P Payload) (r : Rank P)
      (hInBar : s.rankPhase r = .inBarrier)
      (hAllBar : allEnteredBarrier s) :
      NbxStep outgoing tag s
        { s with
          rankPhase := fun q => if q == r then .done else s.rankPhase q }

/-- The initial NBX state satisfies `NbxInvariant`. -/
theorem initNbxState_invariant {P : Nat} {Payload : Type}
    (outgoing : Rank P → List (RoutedRecord P Payload)) (tag : Nat) :
    NbxInvariant outgoing tag (initNbxState outgoing tag) := by
  refine ⟨?_, ?_, ?_, ?_, ?_⟩
  · intro src dst
    constructor
    · intro hfalse
      simp [initNbxState, hfalse]
    · intro htrue
      simp [initNbxState, htrue]
  · intro src dst
    constructor
    · intro hIn
      simp only [initNbxState] at hIn ⊢
      split at hIn
      · rename_i hr
        simp [hr]
      · cases hIn
    · intro hNotIn
      simp only [initNbxState] at hNotIn ⊢
      split at hNotIn
      · exact absurd rfl hNotIn
      · rename_i hr
        have hfalse : hasRoute outgoing src dst = false := by
          cases h : hasRoute outgoing src dst <;> simp_all
        simp [hfalse]
  · intro src dst
    constructor
    · intro h
      simp only [initNbxState] at h
      split at h <;> cases h <;> rename_i h1 <;> cases h1
    · intro _
      rfl
  · intro r hr
    simp only [initNbxState] at hr
    cases hr with
    | inl h => cases h
    | inr h => cases h
  · intro r hr
    simp only [initNbxState] at hr
    cases hr

/-- Every concrete `NbxStep` preserves `NbxInvariant`. -/
theorem nbxStep_preserves_invariant {P : Nat} {Payload : Type}
    (outgoing : Rank P → List (RoutedRecord P Payload)) (tag : Nat)
    {s s' : NbxState P Payload} (hInv : NbxInvariant outgoing tag s)
    (hStep : NbxStep outgoing tag s s') :
    NbxInvariant outgoing tag s' := by
  cases hStep with
  | recv src dst frame rest hNotDone hInFlight hDeq =>
    have hCh := (hInv.channelSync src dst).1 hInFlight
    rw [hCh] at hDeq
    simp [FifoChannel.empty, FifoChannel.enqueue, FifoChannel.dequeue] at hDeq
    rcases hDeq with ⟨hFrame, hRest⟩
    refine ⟨?_, ?_, ?_, ?_, ?_⟩
    · intro a b
      by_cases hEq : a = src ∧ b = dst
      · rcases hEq with ⟨rfl, rfl⟩
        have hRoute : hasRoute outgoing a b = true := by
          cases hr : hasRoute outgoing a b
          · have hNone := (hInv.routeStatus a b).1 hr
            rw [hNone] at hInFlight; cases hInFlight
          · rfl
        simp [hRoute]
      · have hne : (a == src && b == dst) = false := by
          by_cases ha : a = src <;> by_cases hb : b = dst <;> simp_all
        simpa [hne] using hInv.routeStatus a b
    · intro a b
      by_cases hEq : a = src ∧ b = dst
      · rcases hEq with ⟨rfl, rfl⟩
        constructor
        · intro h; simp at h
        · intro _; simp [← hRest, FifoChannel.empty]
      · have hne : (a == src && b == dst) = false := by
          by_cases ha : a = src <;> by_cases hb : b = dst <;> simp_all
        simpa [hne] using hInv.channelSync a b
    · intro a b
      by_cases hEq : a = src ∧ b = dst
      · rcases hEq with ⟨rfl, rfl⟩
        constructor
        · intro _; simp [hFrame]
        · intro h; simp at h
      · have hne1 : (a == src && b == dst) = false := by
          by_cases ha : a = src <;> by_cases hb : b = dst <;> simp_all
        have hne2 : (b == dst && a == src) = false := by
          by_cases ha : a = src <;> by_cases hb : b = dst <;> simp_all
        simpa [hne1, hne2] using hInv.slotSync a b
    · intro r hr d
      have hOld := hInv.barrierAfterSends r hr d
      by_cases hEq : r = src ∧ d = dst
      · rcases hEq with ⟨rfl, rfl⟩
        rw [hInFlight] at hOld
        cases hOld with
        | inl h => cases h
        | inr h => cases h
      · have hne : (r == src && d == dst) = false := by
          by_cases ha : r = src <;> by_cases hb : d = dst <;> simp_all
        simpa [hne] using hOld
    · intro r hr
      exact hInv.doneAfterAllBarrier r hr
  | completeSend src dst hRecvd =>
    refine ⟨?_, ?_, ?_, ?_, ?_⟩
    · intro a b
      by_cases hEq : a = src ∧ b = dst
      · rcases hEq with ⟨rfl, rfl⟩
        have hRoute : hasRoute outgoing a b = true := by
          cases hr : hasRoute outgoing a b
          · have hNone := (hInv.routeStatus a b).1 hr
            rw [hNone] at hRecvd; cases hRecvd
          · rfl
        simp [hRoute]
      · have hne : (a == src && b == dst) = false := by
          by_cases ha : a = src <;> by_cases hb : b = dst <;> simp_all
        simpa [hne] using hInv.routeStatus a b
    · intro a b
      by_cases hEq : a = src ∧ b = dst
      · rcases hEq with ⟨rfl, rfl⟩
        have hNotIn : s.sendStatus a b ≠ .inFlight := by rw [hRecvd]; decide
        constructor
        · intro h; simp at h
        · intro _; exact (hInv.channelSync a b).2 hNotIn
      · have hne : (a == src && b == dst) = false := by
          by_cases ha : a = src <;> by_cases hb : b = dst <;> simp_all
        simpa [hne] using hInv.channelSync a b
    · intro a b
      by_cases hEq : a = src ∧ b = dst
      · rcases hEq with ⟨rfl, rfl⟩
        constructor
        · intro _; exact (hInv.slotSync a b).1 (Or.inl hRecvd)
        · intro h; simp at h
      · have hne : (a == src && b == dst) = false := by
          by_cases ha : a = src <;> by_cases hb : b = dst <;> simp_all
        simpa [hne] using hInv.slotSync a b
    · intro r hr d
      by_cases hEq : r = src ∧ d = dst
      · rcases hEq with ⟨rfl, rfl⟩
        right; simp
      · have hne : (r == src && d == dst) = false := by
          by_cases ha : r = src <;> by_cases hb : d = dst <;> simp_all
        simpa [hne] using hInv.barrierAfterSends r hr d
    · intro r hr
      exact hInv.doneAfterAllBarrier r hr
  | enterBarrier r hSending hDoneSends =>
    refine ⟨hInv.routeStatus, hInv.channelSync, hInv.slotSync, ?_, ?_⟩
    · intro q hq
      by_cases heq : q = r
      · subst heq; exact hDoneSends
      · have hne : (q == r) = false := by simp [heq]
        simp [hne] at hq
        exact hInv.barrierAfterSends q hq
    · intro q hq
      by_cases heq : q = r
      · subst heq; simp at hq
      · have hne : (q == r) = false := by simp [heq]
        simp [hne] at hq
        intro p
        by_cases hp : p = r
        · subst hp; left; simp
        · have hpne : (p == r) = false := by simp [hp]
          simpa [hpne] using hInv.doneAfterAllBarrier q hq p
  | completeBarrier r hInBar hAllBar =>
    refine ⟨hInv.routeStatus, hInv.channelSync, hInv.slotSync, ?_, ?_⟩
    · intro q hq
      by_cases heq : q = r
      · subst heq; exact hInv.barrierAfterSends q (Or.inl hInBar)
      · have hne : (q == r) = false := by simp [heq]
        simp [hne] at hq
        exact hInv.barrierAfterSends q hq
    · intro q hq p
      by_cases hp : p = r
      · subst hp; right; simp
      · have hpne : (p == r) = false := by simp [hp]
        by_cases hqr : q = r
        · subst hqr; simpa [hpne] using hAllBar p
        · have hqne : (q == r) = false := by simp [hqr]
          simp [hqne] at hq
          simpa [hpne] using hInv.doneAfterAllBarrier q hq p

/-- Every concrete `NbxStep` strictly decreases `nbxMeasure`. -/
theorem nbxStep_decreases_measure {P : Nat} {Payload : Type}
    (outgoing : Rank P → List (RoutedRecord P Payload)) (tag : Nat)
    {s s' : NbxState P Payload}
    (hStep : NbxStep outgoing tag s s') :
    nbxMeasure s' < nbxMeasure s := by
  cases hStep with
  | recv src dst frame rest _ hInFlight _ =>
    simp only [nbxMeasure]
    have hlt :
        sumFin P (fun a => sumFin P (fun b =>
          sendWeight (if a == src && b == dst then SendStatus.received else s.sendStatus a b))) <
        sumFin P (fun a => sumFin P (fun b => sendWeight (s.sendStatus a b))) := by
      apply sumFin_lt _ _ src
      · intro a
        apply sumFin_le
        intro b
        by_cases h : a = src ∧ b = dst
        · rcases h with ⟨rfl, rfl⟩; simp [hInFlight, sendWeight]
        · have hne : (a == src && b == dst) = false := by
            by_cases ha : a = src <;> by_cases hb : b = dst <;> simp_all
          simp [hne]
      · apply sumFin_lt _ _ dst
        · intro b
          by_cases hb : b = dst
          · subst hb; simp [hInFlight, sendWeight]
          · simp [hb]
        · simp [hInFlight, sendWeight]
    omega
  | completeSend src dst hRecvd =>
    simp only [nbxMeasure]
    have hlt :
        sumFin P (fun a => sumFin P (fun b =>
          sendWeight (if a == src && b == dst then SendStatus.completed else s.sendStatus a b))) <
        sumFin P (fun a => sumFin P (fun b => sendWeight (s.sendStatus a b))) := by
      apply sumFin_lt _ _ src
      · intro a
        apply sumFin_le
        intro b
        by_cases h : a = src ∧ b = dst
        · rcases h with ⟨rfl, rfl⟩; simp [hRecvd, sendWeight]
        · have hne : (a == src && b == dst) = false := by
            by_cases ha : a = src <;> by_cases hb : b = dst <;> simp_all
          simp [hne]
      · apply sumFin_lt _ _ dst
        · intro b
          by_cases hb : b = dst
          · subst hb; simp [hRecvd, sendWeight]
          · simp [hb]
        · simp [hRecvd, sendWeight]
    omega
  | enterBarrier r hSending _ =>
    simp only [nbxMeasure]
    have hlt :
        sumFin P (fun q => phaseWeight (if q == r then RankPhase.inBarrier else s.rankPhase q)) <
        sumFin P (fun q => phaseWeight (s.rankPhase q)) := by
      apply sumFin_lt _ _ r
      · intro q
        by_cases hq : q = r
        · subst hq; simp [hSending, phaseWeight]
        · have hne : (q == r) = false := by simp [hq]
          simp [hne]
      · simp [hSending, phaseWeight]
    omega
  | completeBarrier r hInBar _ =>
    simp only [nbxMeasure]
    have hlt :
        sumFin P (fun q => phaseWeight (if q == r then RankPhase.done else s.rankPhase q)) <
        sumFin P (fun q => phaseWeight (s.rankPhase q)) := by
      apply sumFin_lt _ _ r
      · intro q
        by_cases hq : q = r
        · subst hq; simp [hInBar, phaseWeight]
        · have hne : (q == r) = false := by simp [hq]
          simp [hne]
      · simp [hInBar, phaseWeight]
    omega

/-- Consistency witness: the concrete `NbxStep` operational model satisfies
    `MpiTransportHypotheses` for arbitrary `P`, `outgoing`, and `tag`. -/
theorem nbxStep_satisfies_transport_hypotheses {P : Nat} {Payload : Type}
    (outgoing : Rank P → List (RoutedRecord P Payload)) (tag : Nat) :
    MpiTransportHypotheses P Payload outgoing tag (NbxStep outgoing tag) where
  preserves_invariant := fun _ _ hInv hStep => nbxStep_preserves_invariant outgoing tag hInv hStep
  step_decreases_measure := fun _ _ _ hStep => nbxStep_decreases_measure outgoing tag hStep
  synchronous_send_law := by
    intro s s' src dst _ hStep hAfter hBefore
    cases hStep with
    | recv a b _ _ _ _ _ =>
      by_cases h : src = a ∧ dst = b
      · rcases h with ⟨rfl, rfl⟩; simp at hAfter
      · have hne : (src == a && dst == b) = false := by
          by_cases ha : src = a <;> by_cases hb : dst = b <;> simp_all
        simp [hne] at hAfter
        exact absurd hAfter hBefore
    | completeSend a b hRecvd =>
      by_cases h : src = a ∧ dst = b
      · rcases h with ⟨rfl, rfl⟩; exact hRecvd
      · have hne : (src == a && dst == b) = false := by
          by_cases ha : src = a <;> by_cases hb : dst = b <;> simp_all
        simp [hne] at hAfter
        exact absurd hAfter hBefore
    | enterBarrier _ _ _ => exact absurd hAfter hBefore
    | completeBarrier _ _ _ => exact absurd hAfter hBefore
  fifo_channel_law := by
    intro s s' src dst _ hStep hBefore hAfter
    cases hStep with
    | recv a b frame rest _ _ hDeq =>
      by_cases h : src = a ∧ dst = b
      · rcases h with ⟨rfl, rfl⟩
        simpa using hDeq
      · have hne : (src == a && dst == b) = false := by
          by_cases ha : src = a <;> by_cases hb : dst = b <;> simp_all
        simp [hne] at hAfter
        rw [hBefore] at hAfter; cases hAfter
    | completeSend a b _ =>
      by_cases h : src = a ∧ dst = b
      · rcases h with ⟨rfl, rfl⟩; simp at hAfter
      · have hne : (src == a && dst == b) = false := by
          by_cases ha : src = a <;> by_cases hb : dst = b <;> simp_all
        simp [hne] at hAfter
        rw [hBefore] at hAfter; cases hAfter
    | enterBarrier _ _ _ => rw [hBefore] at hAfter; cases hAfter
    | completeBarrier _ _ _ => rw [hBefore] at hAfter; cases hAfter
  ibarrier_collective_law := by
    intro s s' r _ hStep hAfter hBefore
    cases hStep with
    | recv _ _ _ _ _ _ _ => exact absurd hAfter hBefore
    | completeSend _ _ _ => exact absurd hAfter hBefore
    | enterBarrier q _ _ =>
      by_cases h : r = q
      · subst h; simp at hAfter
      · have hne : (r == q) = false := by simp [h]
        simp [hne] at hAfter
        exact absurd hAfter hBefore
    | completeBarrier q _ hAllBar =>
      by_cases h : r = q
      · subst h; exact hAllBar
      · have hne : (r == q) = false := by simp [h]
        simp [hne] at hAfter
        exact absurd hAfter hBefore
  progress_recv := by
    intro s src dst hInv hInFlight hNotDone
    have hCh := (hInv.channelSync src dst).1 hInFlight
    refine ⟨_, NbxStep.recv s src dst (byDestination (outgoing src) dst) FifoChannel.empty
      hNotDone hInFlight ?_⟩
    rw [hCh]
    rfl
  progress_send_complete := by
    intro s src dst _ hRecvd
    exact ⟨_, NbxStep.completeSend s src dst hRecvd⟩
  progress_enter_barrier := by
    intro s r _ hSending hDoneSends
    exact ⟨_, NbxStep.enterBarrier s r hSending hDoneSends⟩
  progress_complete_barrier := by
    intro s r _ hInBar hAllBar
    exact ⟨_, NbxStep.completeBarrier s r hInBar hAllBar⟩

/-! ## Section 5: Theorem (1) — NBX Deadlock Freedom and Bounded Termination -/

/-- Any state reachable from `initNbxState` satisfies `NbxInvariant`. -/
theorem reachable_preserves_invariant {P : Nat} {Payload : Type}
    {outgoing : Rank P → List (RoutedRecord P Payload)} {tag : Nat}
    {Step : NbxState P Payload → NbxState P Payload → Prop}
    (hT : MpiTransportHypotheses P Payload outgoing tag Step)
    {s : NbxState P Payload}
    (hReach : Reachable Step (initNbxState outgoing tag) s) :
    NbxInvariant outgoing tag s := by
  suffices ∀ s₁ s₂, Reachable Step s₁ s₂ →
      NbxInvariant outgoing tag s₁ → NbxInvariant outgoing tag s₂ from
    this _ _ hReach (initNbxState_invariant outgoing tag)
  intro s₁ s₂ hR
  induction hR with
  | refl _ => intro h; exact h
  | step hStep _ ih => intro h; exact ih (hT.preserves_invariant _ _ h hStep)

/-- **NBX Safety**: If *any* rank has completed `Ibarrier` (`rankPhase r = .done`),
    then *every* posted `Issend` in the entire sparse routing matrix has already been
    received and completed (no in-flight message can remain). -/
theorem nbx_all_sends_completed_when_any_done {P : Nat} {Payload : Type}
    {outgoing : Rank P → List (RoutedRecord P Payload)} {tag : Nat}
    {s : NbxState P Payload} (hInv : NbxInvariant outgoing tag s)
    (r : Rank P) (hDone : s.rankPhase r = .done) :
    ∀ src dst : Rank P, s.sendStatus src dst = .none ∨ s.sendStatus src dst = .completed := by
  intro src dst
  have hAllBar := hInv.doneAfterAllBarrier r hDone
  exact hInv.barrierAfterSends src (hAllBar src) dst

/-- Crucial NBX lemma: if a message `(src, dst)` is still `.inFlight`, then its
    destination `dst` cannot have exited the NBX loop yet. -/
theorem nbx_dst_not_done_while_inFlight {P : Nat} {Payload : Type}
    {outgoing : Rank P → List (RoutedRecord P Payload)} {tag : Nat}
    {s : NbxState P Payload} (hInv : NbxInvariant outgoing tag s)
    {src dst : Rank P} (hInFlight : s.sendStatus src dst = .inFlight) :
    s.rankPhase dst ≠ .done := by
  intro hDone
  have hComp := nbx_all_sends_completed_when_any_done hInv dst hDone src dst
  rw [hInFlight] at hComp
  cases hComp with
  | inl h => cases h
  | inr h => cases h

/-- Helper: decidable search over `Fin P` for a witness of a `Bool` predicate. -/
private theorem exists_or_forall_fin {P : Nat} (p : Fin P → Bool) :
    (∃ i : Fin P, p i = true) ∨ (∀ i : Fin P, p i = false) := by
  by_cases h : (List.finRange P).any p = true
  · left
    rw [List.any_eq_true] at h
    rcases h with ⟨i, _, hi⟩
    exact ⟨i, hi⟩
  · right
    intro i
    cases hi : p i
    · rfl
    · exfalso
      apply h
      rw [List.any_eq_true]
      exact ⟨i, List.mem_finRange i, hi⟩

/-- **Theorem (1a) — Deadlock Freedom**: Under the explicit MPI transport hypotheses,
    for arbitrary rank count `P ≥ 1` and arbitrary sparse routing matrix `outgoing`,
    every reachable NBX state is either completely finished (`allDone`) or has an
    enabled next transition. -/
theorem nbx_deadlock_free {P : Nat} {Payload : Type} (_hP : P ≥ 1)
    {outgoing : Rank P → List (RoutedRecord P Payload)} {tag : Nat}
    {Step : NbxState P Payload → NbxState P Payload → Prop}
    (hT : MpiTransportHypotheses P Payload outgoing tag Step)
    {s : NbxState P Payload}
    (hReach : Reachable Step (initNbxState outgoing tag) s) :
    allDone s ∨ ∃ s', Step s s' := by
  have hInv := reachable_preserves_invariant hT hReach
  -- Case 1: Is any `(src, dst)` still `.inFlight`?
  cases exists_or_forall_fin (fun src : Rank P =>
      (List.finRange P).any (fun dst => s.sendStatus src dst == .inFlight)) with
  | inl hEx =>
    rcases hEx with ⟨src, hAny⟩
    rw [List.any_eq_true] at hAny
    rcases hAny with ⟨dst, _, hIn⟩
    have hInFlight : s.sendStatus src dst = .inFlight := by simpa using hIn
    have hDstNotDone := nbx_dst_not_done_while_inFlight hInv hInFlight
    exact Or.inr (hT.progress_recv s src dst hInv hInFlight hDstNotDone)
  | inr hNoInFlight =>
    -- Case 2: Is any `(src, dst)` in `.received`?
    cases exists_or_forall_fin (fun src : Rank P =>
        (List.finRange P).any (fun dst => s.sendStatus src dst == .received)) with
    | inl hEx =>
      rcases hEx with ⟨src, hAny⟩
      rw [List.any_eq_true] at hAny
      rcases hAny with ⟨dst, _, hRec⟩
      have hRecvd : s.sendStatus src dst = .received := by simpa using hRec
      exact Or.inr (hT.progress_send_complete s src dst hInv hRecvd)
    | inr hNoReceived =>
      -- All sends across all ranks are `.none` or `.completed`.
      have hAllSendsDone : ∀ r : Rank P, rankSendsCompleted s r := by
        intro r dst
        have h1 : (s.sendStatus r dst == .inFlight) = false := by
          have := hNoInFlight r
          cases hb : (s.sendStatus r dst == .inFlight)
          · rfl
          · exfalso
            have htrue : (List.finRange P).any (fun d => s.sendStatus r d == .inFlight) = true := by
              rw [List.any_eq_true]; exact ⟨dst, List.mem_finRange dst, hb⟩
            rw [this] at htrue; cases htrue
        have h2 : (s.sendStatus r dst == .received) = false := by
          have := hNoReceived r
          cases hb : (s.sendStatus r dst == .received)
          · rfl
          · exfalso
            have htrue : (List.finRange P).any (fun d => s.sendStatus r d == .received) = true := by
              rw [List.any_eq_true]; exact ⟨dst, List.mem_finRange dst, hb⟩
            rw [this] at htrue; cases htrue
        cases hs : s.sendStatus r dst
        · exact Or.inl rfl
        · simp [hs] at h1
        · simp [hs] at h2
        · exact Or.inr rfl
      -- Case 3: Is any rank still in `.sending`?
      cases exists_or_forall_fin (fun r : Rank P => s.rankPhase r == .sending) with
      | inl hEx =>
        rcases hEx with ⟨r, hr⟩
        have hSend : s.rankPhase r = .sending := by simpa using hr
        exact Or.inr (hT.progress_enter_barrier s r hInv hSend (hAllSendsDone r))
      | inr hNoSending =>
        -- All ranks have entered `Ibarrier` (or are `done`).
        have hAllBar : allEnteredBarrier s := by
          intro q
          have hq := hNoSending q
          cases hp : s.rankPhase q
          · simp [hp] at hq
          · exact Or.inl rfl
          · exact Or.inr rfl
        -- Case 4: Is any rank still in `.inBarrier`?
        cases exists_or_forall_fin (fun r : Rank P => s.rankPhase r == .inBarrier) with
        | inl hEx =>
          rcases hEx with ⟨r, hr⟩
          have hBar : s.rankPhase r = .inBarrier := by simpa using hr
          exact Or.inr (hT.progress_complete_barrier s r hInv hBar hAllBar)
        | inr hNoBar =>
          left
          intro r
          have h1 := hNoSending r
          have h2 := hNoBar r
          cases hp : s.rankPhase r
          · simp [hp] at h1
          · simp [hp] at h2
          · rfl

/-- **Theorem (1b) — Termination (Existence of Complete Run)**: From any reachable
    NBX state `s`, there exists a finite execution reaching a terminal state where
    every rank completes its NBX round. -/
theorem nbx_terminates {P : Nat} {Payload : Type} (hP : P ≥ 1)
    {outgoing : Rank P → List (RoutedRecord P Payload)} {tag : Nat}
    {Step : NbxState P Payload → NbxState P Payload → Prop}
    (hT : MpiTransportHypotheses P Payload outgoing tag Step)
    {s : NbxState P Payload}
    (hReach : Reachable Step (initNbxState outgoing tag) s) :
    ∃ s_final, Reachable Step s s_final ∧ allDone s_final := by
  -- Strong induction on `nbxMeasure s`.
  suffices ∀ k (s : NbxState P Payload),
      nbxMeasure s ≤ k →
      Reachable Step (initNbxState outgoing tag) s →
      ∃ s_final, Reachable Step s s_final ∧ allDone s_final from
    this (nbxMeasure s) s (Nat.le_refl _) hReach
  intro k
  induction k with
  | zero =>
    intro s hle hR
    have hInv := reachable_preserves_invariant hT hR
    cases nbx_deadlock_free hP hT hR with
    | inl hDone => exact ⟨s, .refl s, hDone⟩
    | inr hNext =>
      rcases hNext with ⟨s', hStep⟩
      have hDec := hT.step_decreases_measure s s' hInv hStep
      omega
  | succ k ih =>
    intro s hle hR
    have hInv := reachable_preserves_invariant hT hR
    cases nbx_deadlock_free hP hT hR with
    | inl hDone => exact ⟨s, .refl s, hDone⟩
    | inr hNext =>
      rcases hNext with ⟨s', hStep⟩
      have hDec := hT.step_decreases_measure s s' hInv hStep
      have hR' : Reachable Step (initNbxState outgoing tag) s' := by
        -- append one step to reachability
        suffices ∀ a b c, Reachable Step a b → Step b c → Reachable Step a c from
          this _ _ _ hR hStep
        intro a b c hab hbc
        induction hab with
        | refl _ => exact .step hbc (.refl _)
        | step h1 _ ih1 => exact .step h1 (ih1 hbc)
      rcases ih s' (by omega) hR' with ⟨s_final, hRun, hDone⟩
      exact ⟨s_final, .step hStep hRun, hDone⟩

/-- **Theorem (1c) — Bounded Termination (No Livelock)**: Every execution starting
    from a state satisfying `NbxInvariant` has length at most `nbxMeasure s`. -/
theorem nbx_execution_length_bounded {P : Nat} {Payload : Type}
    {outgoing : Rank P → List (RoutedRecord P Payload)} {tag : Nat}
    {Step : NbxState P Payload → NbxState P Payload → Prop}
    (hT : MpiTransportHypotheses P Payload outgoing tag Step)
    {n : Nat} {s₁ s₂ : NbxState P Payload}
    (hInv : NbxInvariant outgoing tag s₁)
    (hExec : ExecN Step n s₁ s₂) :
    n ≤ nbxMeasure s₁ := by
  induction hExec with
  | zero _ => exact Nat.zero_le _
  | succ hStep _ ih =>
    have hInv2 := hT.preserves_invariant _ _ hInv hStep
    have hDec := hT.step_decreases_measure _ _ hInv hStep
    have hBound := ih hInv2
    omega

/-! ## Section 6: Theorem (2) — Tag Non-Aliasing Across Wraparound -/

/-- The production modulus in `crates/grass_multi/src/routed_exchange.rs`. -/
def epochTagModulus : Nat := 1024

/-- Modulo round tag (`transport_round % M`). -/
def roundTag (M round : Nat) : Nat := round % M

/-- An in-flight message tagged with its originating round and modulo tag. -/
structure InFlightMsg (P : Nat) where
  src : Rank P
  dst : Rank P
  round : Nat
  tag : Nat
  deriving DecidableEq, Repr

/-- Multi-round state tracking each rank's current round, whether it has entered
    that round's `Ibarrier`, and all currently in-flight messages. -/
structure MultiRoundState (P : Nat) where
  round : Rank P → Nat
  inBarrier : Rank P → Bool
  inFlight : List (InFlightMsg P)

/-- Initial multi-round state: all ranks at round 0, not in barrier, no messages. -/
def initMultiRoundState (P : Nat) : MultiRoundState P where
  round := fun _ => 0
  inBarrier := fun _ => false
  inFlight := []

/-- Multi-round invariant induced by `Issend` + `Ibarrier` synchronization. -/
structure MultiRoundInvariant (P M : Nat) (s : MultiRoundState P) : Prop where
  /-- Round skew between any two ranks is at most 1. -/
  skew_le_one : ∀ p q : Rank P, s.round p ≤ s.round q + 1
  /-- Barrier monotonicity: if rank `p` is one round ahead of `q`, then `q` has
      already entered its `Ibarrier` (since `p` could not leave `q`'s round otherwise). -/
  ahead_implies_peer_in_barrier : ∀ p q : Rank P,
    s.round p = s.round q + 1 → s.inBarrier q = true
  /-- Every in-flight message belongs to its sender's current round (synchronous `Issend`
      prevents the sender from entering `Ibarrier` or advancing while its message is in-flight)
      and carries `tag = round % M`. -/
  inFlight_valid : ∀ m ∈ s.inFlight,
    s.round m.src = m.round ∧ s.inBarrier m.src = false ∧ m.tag = roundTag M m.round

/-- Explicit MPI transport hypothesis record for multi-round execution (NO global axioms). -/
structure MultiRoundTransportHypotheses (P M : Nat)
    (Step : MultiRoundState P → MultiRoundState P → Prop) : Prop where
  preserves_invariant : ∀ s s',
    MultiRoundInvariant P M s → Step s s' → MultiRoundInvariant P M s'

/-- Concrete multi-round transition relation modeling NBX across successive rounds. -/
inductive MultiRoundStep (P M : Nat) :
    MultiRoundState P → MultiRoundState P → Prop where
  /-- `src` (not yet in barrier) posts `Issend` to `dst` for its current round with `round % M`. -/
  | send (s : MultiRoundState P) (src dst : Rank P)
      (hNotBar : s.inBarrier src = false) :
      MultiRoundStep P M s
        { s with
          inFlight :=
            { src := src, dst := dst, round := s.round src,
              tag := roundTag M (s.round src) } :: s.inFlight }
  /-- Some in-flight message is received and removed from the network. -/
  | recv (s : MultiRoundState P) (m : InFlightMsg P) (rest : List (InFlightMsg P))
      (hSub : ∀ x ∈ rest, x ∈ s.inFlight) :
      MultiRoundStep P M s { s with inFlight := rest }
  /-- `r` enters `Ibarrier` once all its own sends from `s.round r` have been received
      (synchronous `Issend` requirement). -/
  | enterBarrier (s : MultiRoundState P) (r : Rank P)
      (hNotBar : s.inBarrier r = false)
      (hNoOwnInFlight : ∀ m ∈ s.inFlight, m.src ≠ r) :
      MultiRoundStep P M s
        { s with inBarrier := fun q => if q == r then true else s.inBarrier q }
  /-- `r` completes `Ibarrier` and advances to `s.round r + 1` only after every rank `q`
      has entered `Ibarrier` for `s.round r` (or already advanced to `s.round r + 1`). -/
  | completeBarrier (s : MultiRoundState P) (r : Rank P)
      (hInBar : s.inBarrier r = true)
      (hAllEntered : ∀ q : Rank P,
        (s.round q = s.round r ∧ s.inBarrier q = true) ∨ s.round q > s.round r) :
      MultiRoundStep P M s
        { s with
          round := fun q => if q == r then s.round r + 1 else s.round q
          inBarrier := fun q => if q == r then false else s.inBarrier q }

theorem initMultiRoundState_invariant (P M : Nat) :
    MultiRoundInvariant P M (initMultiRoundState P) where
  skew_le_one := by intro _ _; simp [initMultiRoundState]
  ahead_implies_peer_in_barrier := by intro _ _ h; simp [initMultiRoundState] at h
  inFlight_valid := by intro _ hm; cases hm

theorem multiRoundStep_satisfies_hypotheses (P M : Nat) :
    MultiRoundTransportHypotheses P M (MultiRoundStep P M) where
  preserves_invariant := by
    intro s s' hInv hStep
    cases hStep with
    | send src dst hNotBar =>
      refine ⟨hInv.skew_le_one, hInv.ahead_implies_peer_in_barrier, ?_⟩
      intro m hm
      cases hm with
      | head => exact ⟨rfl, hNotBar, rfl⟩
      | tail _ hmem => exact hInv.inFlight_valid m hmem
    | recv _ rest hSub =>
      refine ⟨hInv.skew_le_one, hInv.ahead_implies_peer_in_barrier, ?_⟩
      intro m hm
      exact hInv.inFlight_valid m (hSub m hm)
    | enterBarrier r _ hNoOwn =>
      refine ⟨hInv.skew_le_one, ?_, ?_⟩
      · intro p q hpq
        by_cases hqr : q = r
        · subst hqr; simp
        · have hne : (q == r) = false := by simp [hqr]
          simpa [hne] using hInv.ahead_implies_peer_in_barrier p q hpq
      · intro m hm
        rcases hInv.inFlight_valid m hm with ⟨hr, hb, ht⟩
        have hne : m.src ≠ r := hNoOwn m hm
        have hbf : (m.src == r) = false := by simp [hne]
        exact ⟨hr, by simpa [hbf] using hb, ht⟩
    | completeBarrier r hInBar hAllEntered =>
      refine ⟨?_, ?_, ?_⟩
      · -- skew_le_one
        intro p q
        by_cases hpr : p = r <;> by_cases hqr : q = r
        · subst p; subst q; simp
        · subst p
          have hqne : (q == r) = false := by simp [hqr]
          simp [hqne]
          rcases hAllEntered q with ⟨hqEq, _⟩ | hqGt <;> omega
        · subst q
          have hpne : (p == r) = false := by simp [hpr]
          simp [hpne]
          have hsk := hInv.skew_le_one p r
          omega
        · have hpne : (p == r) = false := by simp [hpr]
          have hqne : (q == r) = false := by simp [hqr]
          simp [hpne, hqne]
          exact hInv.skew_le_one p q
      · -- ahead_implies_peer_in_barrier
        intro p q hpq
        by_cases hpr : p = r <;> by_cases hqr : q = r
        · subst p; subst q; simp at hpq
        · subst p
          have hqne : (q == r) = false := by simp [hqr]
          simp [hqne] at hpq ⊢
          rcases hAllEntered q with ⟨_, hqBar⟩ | hqGt
          · exact hqBar
          · omega
        · subst q
          have hpne : (p == r) = false := by simp [hpr]
          simp [hpne] at hpq
          have hsk := hInv.skew_le_one p r
          omega
        · have hpne : (p == r) = false := by simp [hpr]
          have hqne : (q == r) = false := by simp [hqr]
          simp [hpne, hqne] at hpq ⊢
          exact hInv.ahead_implies_peer_in_barrier p q hpq
      · -- inFlight_valid
        intro m hm
        rcases hInv.inFlight_valid m hm with ⟨hr, hb, ht⟩
        have hne : m.src ≠ r := by
          intro heq
          subst heq
          rw [hInBar] at hb
          cases hb
        have hbf : (m.src == r) = false := by simp [hne]
        simp [hbf, hr, hb, ht]

/-- Pure arithmetic lemma: two rounds within skew `≤ 1` that share the same
    tag modulo `M ≥ 2` must be equal. -/
theorem mod_eq_of_skew_le_one {M r₁ r₂ : Nat} (hM : M ≥ 2)
    (h1 : r₁ ≤ r₂ + 1) (h2 : r₂ ≤ r₁ + 1)
    (hTag : r₁ % M = r₂ % M) : r₁ = r₂ := by
  have hModStep : ∀ a : Nat, a % M ≠ (a + 1) % M := by
    intro a hEq
    have hda := Nat.div_add_mod a M
    have hda1 := Nat.div_add_mod (a + 1) M
    have hmul : M * ((a + 1) / M) = M * (a / M) + 1 := by omega
    by_cases hle : (a + 1) / M ≤ a / M
    · have hle2 : M * ((a + 1) / M) ≤ M * (a / M) := Nat.mul_le_mul_left M hle
      omega
    · have hge : a / M + 1 ≤ (a + 1) / M := by omega
      have hge2 : M * (a / M + 1) ≤ M * ((a + 1) / M) := Nat.mul_le_mul_left M hge
      rw [Nat.mul_add, Nat.mul_one] at hge2
      omega
  by_cases hlt : r₁ < r₂
  · have heq : r₂ = r₁ + 1 := by omega
    subst heq
    exact absurd hTag (hModStep r₁)
  · by_cases hgt : r₂ < r₁
    · have heq : r₁ = r₂ + 1 := by omega
      subst heq
      exact absurd hTag.symm (hModStep r₂)
    · omega

/-- Reachability preserves `MultiRoundInvariant`. -/
theorem multiRound_reachable_invariant {P M : Nat}
    {Step : MultiRoundState P → MultiRoundState P → Prop}
    (hT : MultiRoundTransportHypotheses P M Step)
    {s : MultiRoundState P}
    (hReach : Reachable Step (initMultiRoundState P) s) :
    MultiRoundInvariant P M s := by
  suffices ∀ s₁ s₂, Reachable Step s₁ s₂ →
      MultiRoundInvariant P M s₁ → MultiRoundInvariant P M s₂ from
    this _ _ hReach (initMultiRoundState_invariant P M)
  intro s₁ s₂ hR
  induction hR with
  | refl _ => intro h; exact h
  | step hStep _ ih => intro h; exact ih (hT.preserves_invariant _ _ h hStep)

/-- **Theorem (2a) — Barrier-Enforced Round Skew `≤ 1`**: In any reachable multi-round
    state, the round numbers of any two ranks differ by at most 1. -/
theorem multiRound_skew_le_one {P M : Nat}
    {Step : MultiRoundState P → MultiRoundState P → Prop}
    (hT : MultiRoundTransportHypotheses P M Step)
    {s : MultiRoundState P}
    (hReach : Reachable Step (initMultiRoundState P) s)
    (p q : Rank P) :
    s.round p ≤ s.round q + 1 ∧ s.round q ≤ s.round p + 1 := by
  have hInv := multiRound_reachable_invariant hT hReach
  exact ⟨hInv.skew_le_one p q, hInv.skew_le_one q p⟩

/-- **Theorem (2b) — Tag Non-Aliasing Across Wraparound**: With `M ≥ 2` distinct
    round tags (`round % M`), any two simultaneously in-flight messages carrying the
    same MPI tag must belong to the exact same round. -/
theorem tag_non_aliasing {P M : Nat} (hM : M ≥ 2)
    {Step : MultiRoundState P → MultiRoundState P → Prop}
    (hT : MultiRoundTransportHypotheses P M Step)
    {s : MultiRoundState P}
    (hReach : Reachable Step (initMultiRoundState P) s)
    {m₁ m₂ : InFlightMsg P} (hm₁ : m₁ ∈ s.inFlight) (hm₂ : m₂ ∈ s.inFlight)
    (hSameTag : m₁.tag = m₂.tag) :
    m₁.round = m₂.round := by
  have hInv := multiRound_reachable_invariant hT hReach
  rcases hInv.inFlight_valid m₁ hm₁ with ⟨hr₁, _, ht₁⟩
  rcases hInv.inFlight_valid m₂ hm₂ with ⟨hr₂, _, ht₂⟩
  have h1 : m₁.round ≤ m₂.round + 1 := by
    rw [← hr₁, ← hr₂]; exact hInv.skew_le_one m₁.src m₂.src
  have h2 : m₂.round ≤ m₁.round + 1 := by
    rw [← hr₁, ← hr₂]; exact hInv.skew_le_one m₂.src m₁.src
  have hMod : m₁.round % M = m₂.round % M := by
    simpa [roundTag, ht₁, ht₂] using hSameTag
  exact mod_eq_of_skew_le_one hM h1 h2 hMod

/-- **Theorem (2c) — Wraparound Non-Coexistence**: With `M ≥ 2`, in-flight messages
    from round `r` and round `r + k * M` (for any `k ≥ 1`, in particular `r` and
    `r + M`) can never coexist in any reachable state. -/
theorem no_wraparound_coexistence {P M : Nat} (hM : M ≥ 2)
    {Step : MultiRoundState P → MultiRoundState P → Prop}
    (hT : MultiRoundTransportHypotheses P M Step)
    {s : MultiRoundState P}
    (hReach : Reachable Step (initMultiRoundState P) s)
    (r k : Nat) (hk : k ≥ 1)
    {m₁ m₂ : InFlightMsg P} (hm₁ : m₁ ∈ s.inFlight) (hm₂ : m₂ ∈ s.inFlight)
    (hR1 : m₁.round = r) (hR2 : m₂.round = r + k * M) :
    False := by
  have hInv := multiRound_reachable_invariant hT hReach
  rcases hInv.inFlight_valid m₁ hm₁ with ⟨_, _, ht₁⟩
  rcases hInv.inFlight_valid m₂ hm₂ with ⟨_, _, ht₂⟩
  have hSameTag : m₁.tag = m₂.tag := by
    rw [ht₁, ht₂, roundTag, roundTag, hR1, hR2, Nat.add_mul_mod_self_right]
  have hEq := tag_non_aliasing hM hT hReach hm₁ hm₂ hSameTag
  have hPos : k * M ≥ 2 := by
    have h1 : 1 * M ≤ k * M := Nat.mul_le_mul_right M hk
    omega
  omega

/-- **Theorem (2d) — Matched Probe Isolation**: When rank `dst` probes with its own
    round tag `roundTag M (s.round dst)`, any matching in-flight message must come
    from `dst`'s exact current round (neither stale nor future). -/
theorem probe_matches_same_round_only {P M : Nat} (hM : M ≥ 2)
    {Step : MultiRoundState P → MultiRoundState P → Prop}
    (hT : MultiRoundTransportHypotheses P M Step)
    {s : MultiRoundState P}
    (hReach : Reachable Step (initMultiRoundState P) s)
    (dst : Rank P) {m : InFlightMsg P} (hm : m ∈ s.inFlight)
    (hTagMatch : m.tag = roundTag M (s.round dst)) :
    m.round = s.round dst := by
  have hInv := multiRound_reachable_invariant hT hReach
  rcases hInv.inFlight_valid m hm with ⟨hr, _, ht⟩
  have h1 : m.round ≤ s.round dst + 1 := by
    rw [← hr]; exact hInv.skew_le_one m.src dst
  have h2 : s.round dst ≤ m.round + 1 := by
    rw [← hr]; exact hInv.skew_le_one dst m.src
  have hMod : m.round % M = s.round dst % M := by
    simpa [roundTag, ht] using hTagMatch
  exact mod_eq_of_skew_le_one hM h1 h2 hMod

/-- Concrete corollary for `EPOCH_TAG_MODULUS = 1024`. -/
theorem epochTagModulus_non_aliasing {P : Nat}
    {Step : MultiRoundState P → MultiRoundState P → Prop}
    (hT : MultiRoundTransportHypotheses P epochTagModulus Step)
    {s : MultiRoundState P}
    (hReach : Reachable Step (initMultiRoundState P) s)
    (r : Nat) {m₁ m₂ : InFlightMsg P} (hm₁ : m₁ ∈ s.inFlight) (hm₂ : m₂ ∈ s.inFlight)
    (hR1 : m₁.round = r) (hR2 : m₂.round = r + epochTagModulus) :
    False := by
  have hR2' : m₂.round = r + 1 * epochTagModulus := by simpa using hR2
  exact no_wraparound_coexistence (by decide : epochTagModulus ≥ 2) hT hReach
    r 1 (Nat.le_refl 1) hm₁ hm₂ hR1 hR2'

/-! ## Section 7: Theorem (3) — Exact Root-Bridge Oracle Equivalence -/

/-- Root-bridge oracle projection for destination `dst`
    (mirrors `deliver_frames` over all-gathered peer frames in `routed_exchange.rs:172-197`). -/
def rootBridgeOracle {P : Nat} {Payload : Type}
    (outgoing : Rank P → List (RoutedRecord P Payload)) (dst : Rank P) :
    List (ReceivedRecord P Payload) :=
  (List.finRange P).flatMap fun src =>
    (outgoing src).filterMap fun rec =>
      if rec.dst == dst then
        some { src := src, entityId := rec.entityId, payload := rec.payload }
      else
        none

/-- Delivery from sparse NBX receive slots in deterministic source-rank order
    (mirrors `deliver_frames(sparse_frames, ...)`). -/
def sparseDeliver {P : Nat} {Payload : Type}
    (slots : Rank P → List (RoutedRecord P Payload)) (dst : Rank P) :
    List (ReceivedRecord P Payload) :=
  (List.finRange P).flatMap fun src =>
    (slots src).filterMap fun rec =>
      if rec.dst == dst then
        some { src := src, entityId := rec.entityId, payload := rec.payload }
      else
        none

/-- Filtering `byDestination l dst` by `r.dst == dst` is identical to filtering `l`. -/
theorem filterMap_byDestination_eq {P : Nat} {Payload : Type}
    (l : List (RoutedRecord P Payload)) (src dst : Rank P) :
    (byDestination l dst).filterMap (fun rec =>
      if rec.dst == dst then
        some (ReceivedRecord.mk src rec.entityId rec.payload)
      else none) =
    l.filterMap (fun rec =>
      if rec.dst == dst then
        some (ReceivedRecord.mk src rec.entityId rec.payload)
      else none) := by
  induction l with
  | nil => rfl
  | cons rec rest ih =>
    unfold byDestination
    cases h : (rec.dst == dst)
    · simp only [List.filter_cons, h, List.filterMap_cons]
      exact ih
    · simp only [List.filter_cons, h, ↓reduceIte, List.filterMap_cons]
      exact congrArg (ReceivedRecord.mk src rec.entityId rec.payload :: ·) ih

/-- In any terminal NBX state (`allDone s`), every destination's receive slot for
    every source `src` equals `byDestination (outgoing src) dst`. -/
theorem nbx_terminal_slots_exact {P : Nat} {Payload : Type}
    {outgoing : Rank P → List (RoutedRecord P Payload)} {tag : Nat}
    {Step : NbxState P Payload → NbxState P Payload → Prop}
    (hT : MpiTransportHypotheses P Payload outgoing tag Step)
    {s : NbxState P Payload}
    (hReach : Reachable Step (initNbxState outgoing tag) s)
    (hDone : allDone s)
    (src dst : Rank P) :
    s.receivedSlots dst src = byDestination (outgoing src) dst := by
  have hInv := reachable_preserves_invariant hT hReach
  have hComp := nbx_all_sends_completed_when_any_done hInv dst (hDone dst) src dst
  cases hComp with
  | inl hNone =>
    have hSlotEmpty := (hInv.slotSync src dst).2 (Or.inl hNone)
    have hRouteFalse : hasRoute outgoing src dst = false := by
      cases hr : hasRoute outgoing src dst
      · rfl
      · exact absurd hNone ((hInv.routeStatus src dst).2 hr)
    have hByDstEmpty : byDestination (outgoing src) dst = [] := by
      unfold hasRoute at hRouteFalse
      cases hb : byDestination (outgoing src) dst
      · rfl
      · simp [hb] at hRouteFalse
    rw [hSlotEmpty, hByDstEmpty]
  | inr hCompleted =>
    exact (hInv.slotSync src dst).1 (Or.inr hCompleted)

/-- **Theorem (3a) — Exact Root-Bridge Oracle Equivalence**: In any reachable
    terminal NBX state, for every destination rank `dst`, the delivered records from
    the sparse NBX exchange equal `rootBridgeOracle outgoing dst`. -/
theorem nbx_oracle_equivalence {P : Nat} {Payload : Type}
    {outgoing : Rank P → List (RoutedRecord P Payload)} {tag : Nat}
    {Step : NbxState P Payload → NbxState P Payload → Prop}
    (hT : MpiTransportHypotheses P Payload outgoing tag Step)
    {s : NbxState P Payload}
    (hReach : Reachable Step (initNbxState outgoing tag) s)
    (hDone : allDone s)
    (dst : Rank P) :
    sparseDeliver (s.receivedSlots dst) dst = rootBridgeOracle outgoing dst := by
  unfold sparseDeliver rootBridgeOracle
  congr 1
  funext src
  rw [nbx_terminal_slots_exact hT hReach hDone src dst]
  exact filterMap_byDestination_eq (outgoing src) src dst

/-- A received record annotated with its `(source, record_order)` key for sorting. -/
structure KeyedRecord (P : Nat) (Payload : Type) where
  src : Rank P
  recordOrder : Nat
  entityId : Nat
  payload : Payload
  deriving DecidableEq, Repr

/-- Lexicographic order on `(source, record_order)`. -/
def keyedLe {P : Nat} {Payload : Type} (a b : KeyedRecord P Payload) : Bool :=
  a.src.val < b.src.val || (a.src.val == b.src.val && a.recordOrder ≤ b.recordOrder)

/-- Insertion sort by `(source, record_order)`. -/
def insertKeyed {P : Nat} {Payload : Type}
    (x : KeyedRecord P Payload) : List (KeyedRecord P Payload) → List (KeyedRecord P Payload)
  | [] => [x]
  | y :: ys => if keyedLe x y then x :: y :: ys else y :: insertKeyed x ys

def sortBySourceOrder {P : Nat} {Payload : Type} :
    List (KeyedRecord P Payload) → List (KeyedRecord P Payload)
  | [] => []
  | x :: xs => insertKeyed x (sortBySourceOrder xs)

/-- Tag each record in a source's frame with its 0-based `record_order`. -/
def enumerateFrame {P : Nat} {Payload : Type} (src : Rank P)
    (recs : List (RoutedRecord P Payload)) (offset : Nat := 0) :
    List (KeyedRecord P Payload) :=
  match recs with
  | [] => []
  | r :: rs =>
    { src := src, recordOrder := offset, entityId := r.entityId, payload := r.payload } ::
      enumerateFrame src rs (offset + 1)

/-- Drop the `recordOrder` key to recover `ReceivedRecord`. -/
def dropOrder {P : Nat} {Payload : Type} (k : KeyedRecord P Payload) :
    ReceivedRecord P Payload :=
  { src := k.src, entityId := k.entityId, payload := k.payload }

theorem map_dropOrder_enumerateFrame {P : Nat} {Payload : Type} (src : Rank P)
    (recs : List (RoutedRecord P Payload)) (offset : Nat) :
    (enumerateFrame src recs offset).map dropOrder =
      recs.map (fun r => { src := src, entityId := r.entityId, payload := r.payload }) := by
  induction recs generalizing offset with
  | nil => rfl
  | cons r rs ih => simp [enumerateFrame, dropOrder, ih]

/-- Pairwise sortedness predicate under `keyedLe`. -/
def IsSortedKeyed {P : Nat} {Payload : Type} : List (KeyedRecord P Payload) → Prop
  | [] => True
  | x :: xs => (∀ y ∈ xs, keyedLe x y = true) ∧ IsSortedKeyed xs

theorem keyedLe_antisymm_key {P : Nat} {Payload : Type}
    {a b : KeyedRecord P Payload}
    (h1 : keyedLe a b = true) (h2 : keyedLe b a = true) :
    a.src = b.src ∧ a.recordOrder = b.recordOrder := by
  simp [keyedLe] at h1 h2
  constructor
  · apply Fin.ext; omega
  · omega

theorem insertKeyed_of_le_all {P : Nat} {Payload : Type}
    (x : KeyedRecord P Payload) (ys : List (KeyedRecord P Payload))
    (h : ∀ y ∈ ys, keyedLe x y = true) :
    insertKeyed x ys = x :: ys := by
  cases ys with
  | nil => rfl
  | cons y ys' =>
    have hxy := h y (.head _)
    simp [insertKeyed, hxy]

theorem sortBySourceOrder_of_sorted {P : Nat} {Payload : Type}
    (l : List (KeyedRecord P Payload)) (h : IsSortedKeyed l) :
    sortBySourceOrder l = l := by
  induction l with
  | nil => rfl
  | cons x xs ih =>
    rcases h with ⟨hall, hxs⟩
    simp [sortBySourceOrder, ih hxs, insertKeyed_of_le_all x xs hall]

theorem enumerateFrame_mem_src_and_order {P : Nat} {Payload : Type}
    (src : Rank P) (recs : List (RoutedRecord P Payload)) (offset : Nat)
    {y : KeyedRecord P Payload} (hy : y ∈ enumerateFrame src recs offset) :
    y.src = src ∧ offset ≤ y.recordOrder := by
  induction recs generalizing offset with
  | nil => cases hy
  | cons r rs ih =>
    simp [enumerateFrame] at hy
    cases hy with
    | inl heq => subst heq; exact ⟨rfl, Nat.le_refl _⟩
    | inr hmem =>
      rcases ih (offset + 1) hmem with ⟨hs, ho⟩
      exact ⟨hs, by omega⟩

theorem enumerateFrame_sorted {P : Nat} {Payload : Type}
    (src : Rank P) (recs : List (RoutedRecord P Payload)) (offset : Nat) :
    IsSortedKeyed (enumerateFrame src recs offset) := by
  induction recs generalizing offset with
  | nil => trivial
  | cons r rs ih =>
    simp only [enumerateFrame, IsSortedKeyed]
    constructor
    · intro y hy
      rcases enumerateFrame_mem_src_and_order src rs (offset + 1) hy with ⟨hs, ho⟩
      simp [keyedLe, hs]
      omega
    · exact ih (offset + 1)

theorem append_sorted {P : Nat} {Payload : Type}
    {l₁ l₂ : List (KeyedRecord P Payload)}
    (h₁ : IsSortedKeyed l₁) (h₂ : IsSortedKeyed l₂)
    (hCross : ∀ x ∈ l₁, ∀ y ∈ l₂, keyedLe x y = true) :
    IsSortedKeyed (l₁ ++ l₂) := by
  induction l₁ with
  | nil => exact h₂
  | cons x xs ih =>
    rcases h₁ with ⟨hx, hxs⟩
    refine ⟨?_, ih hxs (fun a ha b hb => hCross a (.tail _ ha) b hb)⟩
    intro y hy
    rcases List.mem_append.mp hy with h1 | h2
    · exact hx y h1
    · exact hCross x (.head _) y h2

/-- Helper: `finRange P` is strictly increasing by `.val`. -/
private theorem finRange_sorted_aux (P : Nat) :
    ∀ {i j : Fin P} {l₁ l₂ : List (Fin P)},
      List.finRange P = l₁ ++ i :: l₂ → j ∈ l₂ → i.val < j.val := by
  intro i j l₁ l₂ hEq hj
  have hlen : (List.finRange P).length = P := List.length_finRange
  have hget : ∀ k (hk : k < (List.finRange P).length), ((List.finRange P)[k]).val = k := by
    intro k hk; simp
  have hiIdx : l₁.length < (List.finRange P).length := by rw [hEq]; simp
  have hiVal : i.val = l₁.length := by
    have h1 := hget l₁.length hiIdx
    have h2 : (List.finRange P)[l₁.length] = i := by simp [hEq]
    rw [h2] at h1; exact h1
  rcases List.getElem_of_mem hj with ⟨m, hm, hjm⟩
  have hjIdx : l₁.length + 1 + m < (List.finRange P).length := by rw [hEq]; simp; omega
  have hjVal : j.val = l₁.length + 1 + m := by
    have h1 := hget (l₁.length + 1 + m) hjIdx
    have h2 : (List.finRange P)[l₁.length + 1 + m] = j := by
      have hidx : (l₁ ++ i :: l₂)[l₁.length + 1 + m]'(by rw [← hEq]; exact hjIdx) = l₂[m] := by
        rw [List.getElem_append_right (by omega)]
        have hsub : l₁.length + 1 + m - l₁.length = m + 1 := by omega
        simp [hsub]
      rw [← hjm, ← hidx]
      simp [hEq]
    rw [h2] at h1; exact h1
  omega

/-- Keyed projection of all received records from sparse slots, in `(source, record_order)`. -/
def sparseKeyedRecords {P : Nat} {Payload : Type}
    (slots : Rank P → List (RoutedRecord P Payload)) :
    List (KeyedRecord P Payload) :=
  (List.finRange P).flatMap fun src => enumerateFrame src (slots src) 0

/-- `sparseKeyedRecords` is already sorted by `(source, record_order)`. -/
theorem sparseKeyedRecords_sorted {P : Nat} {Payload : Type}
    (slots : Rank P → List (RoutedRecord P Payload)) :
    IsSortedKeyed (sparseKeyedRecords slots) := by
  unfold sparseKeyedRecords
  suffices ∀ (pre suf : List (Fin P)),
      List.finRange P = pre ++ suf →
      IsSortedKeyed (suf.flatMap fun src => enumerateFrame src (slots src) 0) from
    this [] (List.finRange P) rfl
  intro pre suf
  induction suf generalizing pre with
  | nil => intro _; trivial
  | cons src rest ih =>
    intro hEq
    simp only [List.flatMap_cons]
    apply append_sorted (enumerateFrame_sorted src (slots src) 0)
    · exact ih (pre ++ [src]) (by simpa [List.append_assoc] using hEq)
    · intro x hx y hy
      rcases enumerateFrame_mem_src_and_order src (slots src) 0 hx with ⟨hxs, _⟩
      rw [List.mem_flatMap] at hy
      rcases hy with ⟨src', hsrc', hy'⟩
      rcases enumerateFrame_mem_src_and_order src' (slots src') 0 hy' with ⟨hys, _⟩
      have hlt : src.val < src'.val := finRange_sorted_aux P hEq hsrc'
      simp [keyedLe, hxs, hys, hlt]

theorem map_filterMap_byDestination {P : Nat} {Payload : Type}
    (l : List (RoutedRecord P Payload)) (src dst : Rank P) :
    (byDestination l dst).map (fun r => ReceivedRecord.mk src r.entityId r.payload) =
    l.filterMap (fun rec =>
      if rec.dst == dst then
        some (ReceivedRecord.mk src rec.entityId rec.payload)
      else none) := by
  induction l with
  | nil => rfl
  | cons rec rest ih =>
    unfold byDestination
    cases h : (rec.dst == dst)
    · simp only [List.filter_cons, h, List.filterMap_cons]
      exact ih
    · simp only [List.filter_cons, h, ↓reduceIte, List.filterMap_cons]
      exact congrArg (ReceivedRecord.mk src rec.entityId rec.payload :: ·) ih

/-- **Theorem (3b) — Sorted `(source, record_order)` Oracle Equivalence**:
    In any reachable terminal NBX state, sorting the destination's received records
    by `(source, record_order)` yields the exact `rootBridgeOracle` projection. -/
theorem nbx_sorted_received_eq_oracle {P : Nat} {Payload : Type}
    {outgoing : Rank P → List (RoutedRecord P Payload)} {tag : Nat}
    {Step : NbxState P Payload → NbxState P Payload → Prop}
    (hT : MpiTransportHypotheses P Payload outgoing tag Step)
    {s : NbxState P Payload}
    (hReach : Reachable Step (initNbxState outgoing tag) s)
    (hDone : allDone s)
    (dst : Rank P) :
    (sortBySourceOrder (sparseKeyedRecords (s.receivedSlots dst))).map dropOrder =
      rootBridgeOracle outgoing dst := by
  rw [sortBySourceOrder_of_sorted _ (sparseKeyedRecords_sorted _)]
  unfold sparseKeyedRecords rootBridgeOracle
  rw [List.map_flatMap]
  congr 1
  funext src
  rw [map_dropOrder_enumerateFrame, nbx_terminal_slots_exact hT hReach hDone src dst]
  exact map_filterMap_byDestination (outgoing src) src dst

/-! ## Section 8: Theorem (4) — Lockstep Failure Agreement -/

/-- Routed exchange errors (mirrors `RoutedExchangeError` in `routed_exchange.rs:383-406`). -/
inductive ExchangeError where
  | malformedFrame
  | epochMismatch (expected actual : Nat)
  | destinationOutOfRange (destination peerSize : Nat)
  | peerAborted
  | roleError (code : Nat)
  deriving DecidableEq, Repr

/-- Explicit MPI `Allreduce(MAX)` hypothesis record for failure agreement
    (mirrors `MpiSparseRoutedExchange::agree_failure`, `routed_exchange.rs:282-288`). -/
structure AllReduceMaxSpec (P : Nat) (agreeFailure : (Rank P → Bool) → Bool) : Prop where
  agree_iff : ∀ f : Rank P → Bool, agreeFailure f = true ↔ ∃ q : Rank P, f q = true

/-- Concrete `Allreduce(MAX)` over `u8::from(local_failed)` (0 or 1). -/
def mpiAllReduceMax {P : Nat} (localFailed : Rank P → Bool) : Bool :=
  ((List.finRange P).foldl (fun acc r => max acc (if localFailed r then 1 else 0)) 0) != 0

private theorem foldl_max_ne_zero_iff {α : Type} (l : List α) (f : α → Bool) (init : Nat) :
    (l.foldl (fun acc x => max acc (if f x then 1 else 0)) init != 0) = true ↔
      (init != 0) = true ∨ ∃ x ∈ l, f x = true := by
  induction l generalizing init with
  | nil => simp
  | cons a as ih =>
    simp only [List.foldl_cons, ih]
    constructor
    · intro h
      cases h with
      | inl h1 =>
        cases hfa : f a
        · simp [hfa] at h1
          exact Or.inl (by simp [h1])
        · exact Or.inr ⟨a, .head _, hfa⟩
      | inr h2 =>
        rcases h2 with ⟨x, hx, hfx⟩
        exact Or.inr ⟨x, .tail _ hx, hfx⟩
    · intro h
      cases h with
      | inl hinit =>
        left
        cases hfa : f a <;> simp_all <;> omega
      | inr hex =>
        rcases hex with ⟨x, hx, hfx⟩
        cases hx with
        | head =>
          left
          simp [hfx]
        | tail _ hmem =>
          exact Or.inr ⟨x, hmem, hfx⟩

/-- Consistency witness: `mpiAllReduceMax` satisfies `AllReduceMaxSpec`. -/
theorem mpiAllReduceMax_satisfies_spec (P : Nat) :
    AllReduceMaxSpec P (@mpiAllReduceMax P) where
  agree_iff := by
    intro f
    unfold mpiAllReduceMax
    rw [foldl_max_ne_zero_iff]
    constructor
    · intro h
      cases h with
      | inl h0 => simp at h0
      | inr hex =>
        rcases hex with ⟨q, _, hq⟩
        exact ⟨q, hq⟩
    · intro hex
      rcases hex with ⟨q, hq⟩
      exact Or.inr ⟨q, List.mem_finRange q, hq⟩

/-- Whether an `Except` outcome is an error. -/
def isErr {ε α : Type} : Except ε α → Bool
  | .error _ => true
  | .ok _ => false

/-- Lockstep failure resolution on one rank
    (mirrors `RoutedRoleExchange::exchange`, `routed_exchange.rs:127-133`). -/
def lockstepResolve {P : Nat} {α : Type}
    (agreeFailure : (Rank P → Bool) → Bool)
    (localOutcome : Rank P → Except ExchangeError α)
    (r : Rank P) : Except ExchangeError α :=
  let anyFailed := agreeFailure (fun q => isErr (localOutcome q))
  match localOutcome r with
  | .error e => .error e
  | .ok v => if anyFailed then .error .peerAborted else .ok v

/-- **Theorem (4a) — Lockstep Failure Agreement**: If *any* rank enters the
    failure-agreement collective with a local error, *every* rank returns `Except.error`
    (no partial success/hang split). -/
theorem lockstep_failure_agreement {P : Nat} {α : Type}
    {agreeFailure : (Rank P → Bool) → Bool}
    (hAgree : AllReduceMaxSpec P agreeFailure)
    (localOutcome : Rank P → Except ExchangeError α)
    (hSomeErr : ∃ q : Rank P, isErr (localOutcome q) = true) :
    ∀ r : Rank P, isErr (lockstepResolve agreeFailure localOutcome r) = true := by
  have hAny : agreeFailure (fun q => isErr (localOutcome q)) = true :=
    (hAgree.agree_iff _).2 hSomeErr
  intro r
  unfold lockstepResolve
  cases hr : localOutcome r with
  | error e => rfl
  | ok v =>
    dsimp only
    rw [hAny]
    rfl

/-- **Theorem (4b) — No Partial Success Split**: Every pair of ranks agrees on
    whether the round succeeded or failed. -/
theorem lockstep_no_partial_split {P : Nat} {α : Type}
    {agreeFailure : (Rank P → Bool) → Bool}
    (hAgree : AllReduceMaxSpec P agreeFailure)
    (localOutcome : Rank P → Except ExchangeError α)
    (r₁ r₂ : Rank P) :
    isErr (lockstepResolve agreeFailure localOutcome r₁) =
      isErr (lockstepResolve agreeFailure localOutcome r₂) := by
  by_cases hAny : ∃ q : Rank P, isErr (localOutcome q) = true
  · rw [lockstep_failure_agreement hAgree localOutcome hAny r₁,
        lockstep_failure_agreement hAgree localOutcome hAny r₂]
  · have hAgreeFalse : agreeFailure (fun q => isErr (localOutcome q)) = false := by
      cases hb : agreeFailure (fun q => isErr (localOutcome q))
      · rfl
      · exact absurd ((hAgree.agree_iff _).1 hb) hAny
    have hOk1 : isErr (localOutcome r₁) = false := by
      cases hb : isErr (localOutcome r₁)
      · rfl
      · exact absurd ⟨r₁, hb⟩ hAny
    have hOk2 : isErr (localOutcome r₂) = false := by
      cases hb : isErr (localOutcome r₂)
      · rfl
      · exact absurd ⟨r₂, hb⟩ hAny
    unfold lockstepResolve
    cases h1 : localOutcome r₁ <;> cases h2 : localOutcome r₂ <;>
      simp_all [isErr]

/-- **Theorem (4c) — Local Error Preservation**: A rank that failed locally always
    reports its own actionable error (never overwritten by `peerAborted`). -/
theorem lockstep_preserves_local_error {P : Nat} {α : Type}
    {agreeFailure : (Rank P → Bool) → Bool}
    (localOutcome : Rank P → Except ExchangeError α)
    (r : Rank P) (e : ExchangeError)
    (hLocal : localOutcome r = .error e) :
    lockstepResolve agreeFailure localOutcome r = .error e := by
  simp [lockstepResolve, hLocal]

/-- **Theorem (4d) — PeerAborted for Locally Valid Ranks**: When a rank succeeds
    locally but any peer fails, the valid rank returns `ExchangeError.peerAborted`. -/
theorem lockstep_valid_rank_gets_peer_aborted {P : Nat} {α : Type}
    {agreeFailure : (Rank P → Bool) → Bool}
    (hAgree : AllReduceMaxSpec P agreeFailure)
    (localOutcome : Rank P → Except ExchangeError α)
    (r : Rank P) (v : α) (hOk : localOutcome r = .ok v)
    (hPeerErr : ∃ q : Rank P, isErr (localOutcome q) = true) :
    lockstepResolve agreeFailure localOutcome r = .error .peerAborted := by
  have hAny : agreeFailure (fun q => isErr (localOutcome q)) = true :=
    (hAgree.agree_iff _).2 hPeerErr
  simp [lockstepResolve, hOk, hAny]

/-- **Theorem (4e) — Full Success Characterization**: Every rank returns `.ok`
    (with its exact local value) iff every rank succeeded locally. -/
theorem lockstep_all_ok_iff {P : Nat} {α : Type}
    {agreeFailure : (Rank P → Bool) → Bool}
    (hAgree : AllReduceMaxSpec P agreeFailure)
    (localOutcome : Rank P → Except ExchangeError α) :
    (∀ r : Rank P, isErr (lockstepResolve agreeFailure localOutcome r) = false) ↔
      (∀ r : Rank P, isErr (localOutcome r) = false) := by
  constructor
  · intro hAll r
    cases hr : isErr (localOutcome r)
    · rfl
    · have hFail := lockstep_failure_agreement hAgree localOutcome ⟨r, hr⟩ r
      rw [hAll r] at hFail
      cases hFail
  · intro hAllLocal r
    have hAgreeFalse : agreeFailure (fun q => isErr (localOutcome q)) = false := by
      cases hb : agreeFailure (fun q => isErr (localOutcome q))
      · rfl
      · rcases (hAgree.agree_iff _).1 hb with ⟨q, hq⟩
        rw [hAllLocal q] at hq
        cases hq
    unfold lockstepResolve
    have hr := hAllLocal r
    cases hloc : localOutcome r with
    | error e => simp [hloc, isErr] at hr
    | ok v =>
      dsimp only
      rw [hAgreeFalse]
      rfl

/-- **Theorem (4f) — End-to-End Deferred Local Error + NBX + Lockstep Agreement**:
    Because `exchange_local` defers returning local errors until after the NBX
    collective completes (`routed_exchange.rs:141-161`), the NBX round still
    terminates without deadlock, and if any rank recorded a local error, every rank
    returns `Except.error` after lockstep failure agreement. -/
theorem nbx_with_lockstep_failure_agreement {P : Nat} {Payload : Type} (hP : P ≥ 1)
    {outgoing : Rank P → List (RoutedRecord P Payload)} {tag : Nat}
    {Step : NbxState P Payload → NbxState P Payload → Prop}
    (hT : MpiTransportHypotheses P Payload outgoing tag Step)
    {agreeFailure : (Rank P → Bool) → Bool}
    (hAgree : AllReduceMaxSpec P agreeFailure)
    (localError : Rank P → Option ExchangeError) :
    ∃ s_final,
      Reachable Step (initNbxState outgoing tag) s_final ∧
      allDone s_final ∧
      let localOutcome : Rank P → Except ExchangeError (List (ReceivedRecord P Payload)) :=
        fun r =>
          match localError r with
          | some e => .error e
          | none => .ok (sparseDeliver (s_final.receivedSlots r) r)
      ((∃ q : Rank P, (localError q).isSome = true) →
        ∀ r : Rank P, isErr (lockstepResolve agreeFailure localOutcome r) = true) ∧
      ((∀ q : Rank P, localError q = none) →
        ∀ r : Rank P,
          lockstepResolve agreeFailure localOutcome r = .ok (rootBridgeOracle outgoing r)) := by
  rcases nbx_terminates hP hT (Reachable.refl _) with ⟨s_final, hReach, hDone⟩
  refine ⟨s_final, hReach, hDone, ?_, ?_⟩
  · intro hSomeErr
    apply lockstep_failure_agreement hAgree
    rcases hSomeErr with ⟨q, hq⟩
    cases hEq : localError q with
    | none => simp [hEq] at hq
    | some e => exact ⟨q, by simp [hEq, isErr]⟩
  · intro hAllNone r
    have hAllLocalOk : ∀ q : Rank P,
        isErr (match localError q with
          | some e => Except.error e
          | none => Except.ok (sparseDeliver (s_final.receivedSlots q) q)) = false := by
      intro q; simp [hAllNone q, isErr]
    have hAgreeFalse : agreeFailure (fun q =>
        isErr (match localError q with
          | some e => Except.error e
          | none => Except.ok (sparseDeliver (s_final.receivedSlots q) q))) = false := by
      cases hb : agreeFailure _
      · rfl
      · rcases (hAgree.agree_iff _).1 hb with ⟨q, hq⟩
        rw [hAllLocalOk q] at hq
        cases hq
    simp [lockstepResolve, hAllNone r, hAgreeFalse,
          nbx_oracle_equivalence hT hReach hDone r]

/-! ## Framed delivery at a completed receive boundary

As in the sparse oracle, P indexes both roles here. Source slots include
empty placeholders. The byte parser checks a complete frame before routing;
errors discard the entire staged result, including earlier sources.
-/
namespace Framed
open GrassProof.FrameDelivery

variable {P : Nat}

def wire (r : RoutedRecord P Bytes) : Record := ⟨r.dst.val, r.entityId, r.payload⟩

def route (src dst : Rank P) (rs : List Record) : List (ReceivedRecord P Bytes) :=
  rs.filterMap fun r =>
    if r.dst == dst.val then some ⟨src, r.id, r.payload⟩ else none

def deliver (m e : Nat) (frames : Rank P → Bytes) (dst : Rank P) :
    List (Rank P) → Except Failure (List (ReceivedRecord P Bytes))
  | [] => .ok []
  | src :: tail =>
    match checked m e P (frames src) with
    | .error err => .error err
    | .ok rs =>
      match deliver m e frames dst tail with
      | .error err => .error err
      | .ok more => .ok (route src dst rs ++ more)

theorem ordered {m e : Nat} {frames : Rank P → Bytes}
    {slots : Rank P → List (RoutedRecord P Bytes)} (dst : Rank P)
    (h : ∀ src, Valid m e (frames src) ((slots src).map wire)) :
    deliver m e frames dst (List.finRange P) = .ok (sparseDeliver slots dst) := by
  unfold sparseDeliver
  induction List.finRange P with
  | nil => rfl
  | cons src tail ih =>
    have hd := decode_iff.mpr (h src)
    have hf : ((slots src).map wire).find? (fun r => r.dst ≥ P) = none := by
      rw [List.find?_eq_none]
      simp [wire]
    simp [deliver, checked, hd, hf, ih, route, List.filterMap_map, wire, Function.comp_def, Fin.val_inj]

theorem terminal_oracle {m e tag : Nat} {frames : Rank P → Bytes}
    {outgoing : Rank P → List (RoutedRecord P Bytes)}
    {Step : NbxState P Bytes → NbxState P Bytes → Prop}
    (ht : MpiTransportHypotheses P Bytes outgoing tag Step)
    {s : NbxState P Bytes} (hr : Reachable Step (initNbxState outgoing tag) s)
    (done : allDone s) (dst : Rank P)
    (h : ∀ src, Valid m e (frames src) ((s.receivedSlots dst src).map wire)) :
    deliver m e frames dst (List.finRange P) = .ok (rootBridgeOracle outgoing dst) := by
  rw [ordered dst h, nbx_oracle_equivalence ht hr done dst]

def Accepts (m e size : Nat) (bs : Bytes) : Prop :=
  ∃ rs, Valid m e bs rs ∧ ∀ r ∈ rs, r.dst < size

theorem no_partial {m e : Nat} {frames : Rank P → Bytes} (dst src : Rank P)
    (bad : ¬Accepts m e P (frames src)) :
    isErr (deliver m e frames dst (List.finRange P)) = true := by
  have mem := List.mem_finRange src
  generalize List.finRange P = sources at mem ⊢
  induction sources with
  | nil => contradiction
  | cons q qs ih =>
    simp only [deliver]
    cases hc : checked m e P (frames q) with
    | error _ => rfl
    | ok rs =>
      have ne : src ≠ q := by
        rintro rfl
        apply bad
        unfold checked at hc
        split at hc
        · contradiction
        next rows hd =>
          split at hc
          · contradiction
          next hf =>
            exact ⟨rows, decode_iff.mp hd, by simpa using List.find?_eq_none.mp hf⟩
      have ht := ih ((List.mem_cons.mp mem).resolve_left ne)
      cases hd : deliver m e frames dst qs <;> simp [hd, isErr] at ht ⊢

theorem impossible_count {m e : Nat} {frames : Rank P → Bytes} (dst src : Rank P)
    (bad : field (frames src) 13 8 > m ∨
      field (frames src) 13 8 > ((frames src).length - 21) / 20) :
    isErr (deliver m e frames dst (List.finRange P)) = true := by
  apply no_partial dst src
  rintro ⟨_, valid, _⟩
  have := valid_bounds valid
  omega

/-- Only the failure bit crosses this boundary; the local diagnostic stays local. -/
theorem abort_all {m e : Nat} {frames : Rank P → Bytes} (dst src : Rank P)
    (bad : ¬Accepts m e P (frames src))
    {N : Nat} {α : Type} {agree : (Rank N → Bool) → Bool}
    (ha : AllReduceMaxSpec N agree) (outcomes : Rank N → Except ExchangeError α)
    (q : Rank N)
    (link : isErr (outcomes q) = isErr (deliver m e frames dst (List.finRange P))) :
    ∀ r, isErr (lockstepResolve agree outcomes r) = true :=
  lockstep_failure_agreement ha outcomes ⟨q, link.trans (no_partial dst src bad)⟩

end Framed

end GrassProof.RoutedExchange
