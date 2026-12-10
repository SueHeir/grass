/-
  GrassProof.Placement
  ====================
  Machine-checked Lean 4 (v4.36.0, pure std/Init) formalization of GRASS coupled
  multi-physics execution, proving:

  (1) Placement Invariance (`Local SubApps` == `Split MPI`):
      Given deterministic per-solver step functions, deterministic order-canonical
      interface reduction, seam-transparent schedule resumption, and oracle-equivalent
      routed exchange, the coupled state trajectory across arbitrary N coupling steps
      under Split P-rank MPI execution equals the Local in-process SubApp trajectory
      identically.

  (2) Multi-Solver Coupling Universality:
      Explicit faithful embeddings proving that:
        - Lie-Trotter splitting (2-solver and general K-solver),
        - Strang splitting (via exported schedule seams),
        - m:n multi-rate subcycling, and
        - bounded Picard / Aitken Δ² fixed-point outer iteration with snapshot rollback
      all instantiate the GRASS seam-and-port coupling model with exact step-by-step
      trajectory preservation.

  Rust anchors:
    - crates/grass_multi/src/multi.rs (SubApps, Multi, tick_n_times, advance_to_seam)
    - crates/grass_multi/src/physics.rs (Physics, PhysicsProgress, AppPhysics)
    - crates/grass_multi/src/port.rs (Port<T>, expose_field, consume_field)
    - crates/grass_multi/src/remote.rs (RemoteMirrorPhysics)
    - crates/grass_multi/src/routed_exchange.rs (RoutedPayload, ReceivedPayload, CouplingEpoch)
    - crates/grass_multi/src/runner.rs (CoupledPairRunner, PairRun::Local / PairRun::Split)
    - crates/grass_multi/src/snapshot.rs (snapshot_subapp_resource, restore_subapp_resource)
    - crates/grass_multi/src/outer_iter.rs & relax.rs (OuterIteration, Relaxation::Fixed / Aitken)
-/

namespace GrassProof.Placement

/-! ## Section 1: Core GRASS Multi-Physics Domain Model -/

/-- Monotonic identifier for one coupling exchange (`CouplingEpoch` in `routed_exchange.rs`). -/
abbrev CouplingEpoch := Nat

/-- Stable identifier for one exchanged entity (`EntityId` in `routed_exchange.rs`). -/
abbrev EntityId := Nat

/-- Rank index within a role or world communicator. -/
abbrev RankId := Nat

/-- Progress outcome of advancing a participant (`PhysicsProgress` in `physics.rs`). -/
inductive PhysicsProgress where
  | yielded (seamId : Nat)
  | complete
  deriving DecidableEq, Repr

/-- Typed signature for a coupled multi-physics system of `K` solvers and `M` ports. -/
structure CoupledSignature (K M : Nat) where
  SolverState : Fin K → Type
  PortVal : Fin M → Type

/-- Collection of all `K` logical solver states (`SubApps` in `multi.rs`). -/
abbrev SubAppStates {K M : Nat} (sig : CoupledSignature K M) :=
  (k : Fin K) → sig.SolverState k

/-- Collection of all `M` parent-side last-writer-wins ports (`Port<T>` in `port.rs`). -/
abbrev PortStore {K M : Nat} (sig : CoupledSignature K M) :=
  (m : Fin M) → Option (sig.PortVal m)

/-- Collection of per-solver rollback snapshots (`Snapshot<T>` in `snapshot.rs`). -/
abbrev SnapshotStore {K M : Nat} (sig : CoupledSignature K M) :=
  (k : Fin K) → Option (sig.SolverState k)

/-- Empty port store (`Port::default()` for every port). -/
def PortStore.empty {K M : Nat} (sig : CoupledSignature K M) : PortStore sig :=
  fun _ => none

/-- Publish a value to port `m`, replacing any previous value (`Port::set`). -/
def PortStore.set {K M : Nat} {sig : CoupledSignature K M}
    (ps : PortStore sig) (m : Fin M) (v : sig.PortVal m) : PortStore sig :=
  fun m' => if h : m' = m then h ▸ some v else ps m'

/-- Replace the raw `Option` slot of port `m`. -/
def PortStore.setOpt {K M : Nat} {sig : CoupledSignature K M}
    (ps : PortStore sig) (m : Fin M) (v : Option (sig.PortVal m)) : PortStore sig :=
  fun m' => if h : m' = m then h ▸ v else ps m'

/-- Read the latest published value on port `m` (`Port::get`). -/
def PortStore.get {K M : Nat} {sig : CoupledSignature K M}
    (ps : PortStore sig) (m : Fin M) : Option (sig.PortVal m) :=
  ps m

/-- Update solver `k`'s state in `SubAppStates`. -/
def SubAppStates.update {K M : Nat} {sig : CoupledSignature K M}
    (ss : SubAppStates sig) (k : Fin K) (v : sig.SolverState k) : SubAppStates sig :=
  fun k' => if h : k' = k then h ▸ v else ss k'

/-- Empty snapshot store. -/
def SnapshotStore.empty {K M : Nat} (sig : CoupledSignature K M) : SnapshotStore sig :=
  fun _ => none

/-- Save a snapshot for solver `k` (`snapshot_subapp_resource`). -/
def SnapshotStore.save {K M : Nat} {sig : CoupledSignature K M}
    (sn : SnapshotStore sig) (k : Fin K) (v : sig.SolverState k) : SnapshotStore sig :=
  fun k' => if h : k' = k then h ▸ some v else sn k'

/-- Clear the snapshot slot for solver `k` (the `.take()` half of `restore_subapp_resource`). -/
def SnapshotStore.clear {K M : Nat} {sig : CoupledSignature K M}
    (sn : SnapshotStore sig) (k : Fin K) : SnapshotStore sig :=
  fun k' => if k' = k then none else sn k'

@[simp] theorem PortStore.set_self {K M : Nat} {sig : CoupledSignature K M}
    (ps : PortStore sig) (m : Fin M) (v : sig.PortVal m) :
    (ps.set m v) m = some v := by
  simp [PortStore.set]

@[simp] theorem PortStore.set_ne {K M : Nat} {sig : CoupledSignature K M}
    (ps : PortStore sig) {m m' : Fin M} (h : m' ≠ m) (v : sig.PortVal m) :
    (ps.set m v) m' = ps m' := by
  simp [PortStore.set, h]

@[simp] theorem PortStore.setOpt_self {K M : Nat} {sig : CoupledSignature K M}
    (ps : PortStore sig) (m : Fin M) (v : Option (sig.PortVal m)) :
    (ps.setOpt m v) m = v := by
  simp [PortStore.setOpt]

@[simp] theorem PortStore.setOpt_ne {K M : Nat} {sig : CoupledSignature K M}
    (ps : PortStore sig) {m m' : Fin M} (h : m' ≠ m) (v : Option (sig.PortVal m)) :
    (ps.setOpt m v) m' = ps m' := by
  simp [PortStore.setOpt, h]

@[simp] theorem SubAppStates.update_self {K M : Nat} {sig : CoupledSignature K M}
    (ss : SubAppStates sig) (k : Fin K) (v : sig.SolverState k) :
    (ss.update k v) k = v := by
  simp [SubAppStates.update]

@[simp] theorem SubAppStates.update_ne {K M : Nat} {sig : CoupledSignature K M}
    (ss : SubAppStates sig) {k k' : Fin K} (h : k' ≠ k) (v : sig.SolverState k) :
    (ss.update k v) k' = ss k' := by
  simp [SubAppStates.update, h]

@[simp] theorem SnapshotStore.save_self {K M : Nat} {sig : CoupledSignature K M}
    (sn : SnapshotStore sig) (k : Fin K) (v : sig.SolverState k) :
    (sn.save k v) k = some v := by
  simp [SnapshotStore.save]

@[simp] theorem SnapshotStore.save_ne {K M : Nat} {sig : CoupledSignature K M}
    (sn : SnapshotStore sig) {k k' : Fin K} (h : k' ≠ k) (v : sig.SolverState k) :
    (sn.save k v) k' = sn k' := by
  simp [SnapshotStore.save, h]

@[simp] theorem SnapshotStore.clear_self {K M : Nat} {sig : CoupledSignature K M}
    (sn : SnapshotStore sig) (k : Fin K) :
    (sn.clear k) k = none := by
  simp [SnapshotStore.clear]

@[simp] theorem SnapshotStore.clear_ne {K M : Nat} {sig : CoupledSignature K M}
    (sn : SnapshotStore sig) {k k' : Fin K} (h : k' ≠ k) :
    (sn.clear k) k' = sn k' := by
  simp [SnapshotStore.clear, h]

/-- Complete logical state of a locally composed GRASS parent App. -/
structure CoupledConfig {K M : Nat} (sig : CoupledSignature K M) where
  solvers : SubAppStates sig
  ports : PortStore sig
  snapshots : SnapshotStore sig

/-! ## Section 2: Routed Exchange & Order-Canonical Interface Reduction -/

/-- One routed opaque record addressed to a peer role-rank (`RoutedPayload` in `routed_exchange.rs`). -/
structure RoutedPayload (α : Type) where
  destination : RankId
  entityId : EntityId
  payload : α
  deriving DecidableEq, Repr

/-- One delivered record tagged with its producer role-rank (`ReceivedPayload` in `routed_exchange.rs`). -/
structure ReceivedPayload (α : Type) where
  source : RankId
  entityId : EntityId
  payload : α
  deriving DecidableEq, Repr

/-- Every outgoing record addresses a valid rank `< peerSize`. -/
def ValidOutgoing {P_src : Nat} {α : Type} (peerSize : Nat)
    (outgoing : Fin P_src → List (RoutedPayload α)) : Prop :=
  ∀ (src : Fin P_src) (rec : RoutedPayload α),
    rec ∈ outgoing src → rec.destination < peerSize

/-- Canonical oracle specification of `RoutedRoleExchange::exchange`:
    delivers all records addressed to `dst` in `(source_rank, record_order)` order. -/
def oracleRoutedExchange {P_src P_dst : Nat} {α : Type}
    (outgoing : Fin P_src → List (RoutedPayload α)) (dst : Fin P_dst) :
    List (ReceivedPayload α) :=
  (List.finRange P_src).flatMap fun src =>
    (outgoing src).filterMap fun rec =>
      if rec.destination = dst.val then
        some { source := src.val, entityId := rec.entityId, payload := rec.payload }
      else
        none

/-- Abstract MPI routed transport backend (models `MpiSparseRoutedExchange` / `RootBridge`). -/
structure MpiTransport where
  exchange :
    {P_src P_dst : Nat} → {α : Type} →
    CouplingEpoch →
    (Fin P_src → List (RoutedPayload α)) →
    (Fin P_dst → List (ReceivedPayload α))

/-- Hypothesis: the MPI transport is oracle-equivalent to `oracleRoutedExchange`
    for every coupling epoch and every valid outgoing batch. -/
def OracleEquivalentTransport (tr : MpiTransport) : Prop :=
  ∀ {P_src P_dst : Nat} {α : Type} (epoch : CouplingEpoch)
    (outgoing : Fin P_src → List (RoutedPayload α)),
    ValidOutgoing P_dst outgoing →
    ∀ dst : Fin P_dst,
      tr.exchange epoch outgoing dst = oracleRoutedExchange outgoing dst

/-- Strict lexicographic order on canonical `(entityId, source)` keys. -/
def keyLt (a b : EntityId × RankId) : Bool :=
  decide (a.1 < b.1 ∨ (a.1 = b.1 ∧ a.2 < b.2))

/-- Canonical key of a received payload. -/
def recKey {α : Type} (r : ReceivedPayload α) : EntityId × RankId :=
  (r.entityId, r.source)

/-- Pairwise predicate: keys are strictly increasing in the list. -/
def StrictlySortedByKey {α : Type} : List (ReceivedPayload α) → Prop
  | [] => True
  | x :: xs => (∀ y ∈ xs, keyLt (recKey x) (recKey y) = true) ∧ StrictlySortedByKey xs

/-- Insertion into a key-sorted list. -/
def canonInsert {α : Type} (x : ReceivedPayload α) :
    List (ReceivedPayload α) → List (ReceivedPayload α)
  | [] => [x]
  | y :: ys =>
      if keyLt (recKey x) (recKey y) then
        x :: y :: ys
      else
        y :: canonInsert x ys

/-- Canonical insertion sort of received payloads by `(entityId, source)`. -/
def canonSort {α : Type} : List (ReceivedPayload α) → List (ReceivedPayload α)
  | [] => []
  | x :: xs => canonInsert x (canonSort xs)

theorem keyLt_irrefl (a : EntityId × RankId) : keyLt a a = false := by
  simp [keyLt]

theorem keyLt_trans {a b c : EntityId × RankId}
    (hab : keyLt a b = true) (hbc : keyLt b c = true) :
    keyLt a c = true := by
  simp only [keyLt, decide_eq_true_eq] at hab hbc ⊢
  rcases hab with h1 | ⟨h1, h2⟩
  · rcases hbc with h3 | ⟨h3, _⟩
    · exact Or.inl (Nat.lt_trans h1 h3)
    · exact Or.inl (h3 ▸ h1)
  · rcases hbc with h3 | ⟨h3, h4⟩
    · exact Or.inl (h1.symm ▸ h3)
    · exact Or.inr ⟨h1.trans h3, Nat.lt_trans h2 h4⟩

theorem keyLt_trichotomy (a b : EntityId × RankId) :
    keyLt a b = true ∨ a = b ∨ keyLt b a = true := by
  rcases a with ⟨a1, a2⟩
  rcases b with ⟨b1, b2⟩
  simp only [keyLt, decide_eq_true_eq, Prod.mk.injEq]
  rcases Nat.lt_trichotomy a1 b1 with h1 | rfl | h1
  · exact Or.inl (Or.inl h1)
  · rcases Nat.lt_trichotomy a2 b2 with h2 | rfl | h2
    · exact Or.inl (Or.inr ⟨rfl, h2⟩)
    · exact Or.inr (Or.inl ⟨rfl, rfl⟩)
    · exact Or.inr (Or.inr (Or.inr ⟨rfl, h2⟩))
  · exact Or.inr (Or.inr (Or.inl h1))

theorem keyLt_asymm {a b : EntityId × RankId}
    (h : keyLt a b = true) : keyLt b a = false := by
  cases hba : keyLt b a with
  | false => rfl
  | true =>
      have hcontr := keyLt_trans h hba
      rw [keyLt_irrefl] at hcontr
      contradiction

theorem mem_canonInsert {α : Type} (x z : ReceivedPayload α) (xs : List (ReceivedPayload α)) :
    z ∈ canonInsert x xs ↔ z = x ∨ z ∈ xs := by
  induction xs with
  | nil => simp [canonInsert]
  | cons y ys ih =>
      unfold canonInsert
      split
      · simp
      · simp only [List.mem_cons, ih]
        constructor
        · rintro (rfl | rfl | h)
          · exact Or.inr (Or.inl rfl)
          · exact Or.inl rfl
          · exact Or.inr (Or.inr h)
        · rintro (rfl | rfl | h)
          · exact Or.inr (Or.inl rfl)
          · exact Or.inl rfl
          · exact Or.inr (Or.inr h)

theorem mem_canonSort {α : Type} (z : ReceivedPayload α) (xs : List (ReceivedPayload α)) :
    z ∈ canonSort xs ↔ z ∈ xs := by
  induction xs with
  | nil => simp [canonSort]
  | cons x xs ih =>
      simp [canonSort, mem_canonInsert, ih]

/-- All records in a list have pairwise distinct `(entityId, source)` keys. -/
def DistinctKeys {α : Type} : List (ReceivedPayload α) → Prop
  | [] => True
  | x :: xs => (∀ y ∈ xs, recKey x ≠ recKey y) ∧ DistinctKeys xs

theorem canonInsert_strictlySorted {α : Type} {x : ReceivedPayload α}
    {xs : List (ReceivedPayload α)}
    (hxs : StrictlySortedByKey xs)
    (hfresh : ∀ y ∈ xs, recKey x ≠ recKey y) :
    StrictlySortedByKey (canonInsert x xs) := by
  induction xs with
  | nil =>
      simp [canonInsert, StrictlySortedByKey]
  | cons y ys ih =>
      unfold canonInsert
      rcases hxs with ⟨hy_lt, hys_sorted⟩
      have hxy_ne : recKey x ≠ recKey y := hfresh y (List.mem_cons_self ..)
      have hx_ys : ∀ z ∈ ys, recKey x ≠ recKey z :=
        fun z hz => hfresh z (List.mem_cons_of_mem y hz)
      cases hlt : keyLt (recKey x) (recKey y) with
      | true =>
          simp only [↓reduceIte, StrictlySortedByKey]
          refine ⟨?_, hy_lt, hys_sorted⟩
          intro z hz
          rcases List.mem_cons.mp hz with rfl | hzys
          · exact hlt
          · exact keyLt_trans hlt (hy_lt z hzys)
      | false =>
          simp only [Bool.false_eq_true, ↓reduceIte, StrictlySortedByKey]
          have hyx : keyLt (recKey y) (recKey x) = true := by
            rcases keyLt_trichotomy (recKey x) (recKey y) with h | h | h
            · rw [h] at hlt; contradiction
            · exact absurd h hxy_ne
            · exact h
          refine ⟨?_, ih hys_sorted hx_ys⟩
          intro z hz
          rw [mem_canonInsert] at hz
          rcases hz with rfl | hzys
          · exact hyx
          · exact hy_lt z hzys

theorem canonSort_strictlySorted {α : Type} {xs : List (ReceivedPayload α)}
    (huniq : DistinctKeys xs) :
    StrictlySortedByKey (canonSort xs) := by
  induction xs with
  | nil => simp [canonSort, StrictlySortedByKey]
  | cons x xs ih =>
      rcases huniq with ⟨hx_fresh, hxs_uniq⟩
      apply canonInsert_strictlySorted (ih hxs_uniq)
      intro y hy
      rw [mem_canonSort] at hy
      exact hx_fresh y hy

/-- Two strictly key-sorted lists with the same membership are identical. -/
theorem strictlySorted_eq_of_mem_iff {α : Type} {l1 l2 : List (ReceivedPayload α)}
    (h1 : StrictlySortedByKey l1) (h2 : StrictlySortedByKey l2)
    (hmem : ∀ z, z ∈ l1 ↔ z ∈ l2) :
    l1 = l2 := by
  induction l1 generalizing l2 with
  | nil =>
      cases l2 with
      | nil => rfl
      | cons y ys =>
          have : y ∈ ([] : List (ReceivedPayload α)) := (hmem y).mpr (List.mem_cons_self ..)
          cases this
  | cons x xs ih =>
      cases l2 with
      | nil =>
          have : x ∈ ([] : List (ReceivedPayload α)) := (hmem x).mp (List.mem_cons_self ..)
          cases this
      | cons y ys =>
          rcases h1 with ⟨hx_lt, hxs_s⟩
          rcases h2 with ⟨hy_lt, hys_s⟩
          have hxy : x = y := by
            have hx_in : x ∈ y :: ys := (hmem x).mp (List.mem_cons_self ..)
            have hy_in : y ∈ x :: xs := (hmem y).mpr (List.mem_cons_self ..)
            rcases List.mem_cons.mp hx_in with rfl | hx_ys
            · rfl
            · rcases List.mem_cons.mp hy_in with rfl | hy_xs
              · rfl
              · have hlt1 := hx_lt y hy_xs
                have hlt2 := hy_lt x hx_ys
                have hcontr := keyLt_asymm hlt1
                rw [hlt2] at hcontr
                contradiction
          subst hxy
          congr 1
          apply ih hxs_s hys_s
          intro z
          constructor
          · intro hz
            have hz2 : z ∈ x :: ys := (hmem z).mp (List.mem_cons_of_mem x hz)
            rcases List.mem_cons.mp hz2 with rfl | hzys
            · have hlt := hx_lt z hz
              rw [keyLt_irrefl] at hlt
              contradiction
            · exact hzys
          · intro hz
            have hz1 : z ∈ x :: xs := (hmem z).mpr (List.mem_cons_of_mem x hz)
            rcases List.mem_cons.mp hz1 with rfl | hzxs
            · have hlt := hy_lt z hz
              rw [keyLt_irrefl] at hlt
              contradiction
            · exact hzxs

/-- Order-canonical interface reduction invariance: any two arrival-order permutations
    with distinct `(entityId, source)` keys produce the exact same canonically sorted
    list and therefore the exact same reduced port value for any deterministic reducer. -/
theorem canonical_reduction_order_invariant {α β : Type}
    (reduce : List (ReceivedPayload α) → β)
    {l1 l2 : List (ReceivedPayload α)}
    (h1 : DistinctKeys l1) (h2 : DistinctKeys l2)
    (hmem : ∀ z, z ∈ l1 ↔ z ∈ l2) :
    reduce (canonSort l1) = reduce (canonSort l2) := by
  have heq : canonSort l1 = canonSort l2 := by
    apply strictlySorted_eq_of_mem_iff
      (canonSort_strictlySorted h1)
      (canonSort_strictlySorted h2)
    intro z
    rw [mem_canonSort, mem_canonSort]
    exact hmem z
  rw [heq]

/-! ## Section 3: GRASS Coupling Programs & Local SubApps Semantics -/

/-- A declarative GRASS parent-App coupling program over `K` solvers and `M` ports.
    Operations are referenced by integer IDs so the exact same program can be executed
    under either `LocalRuntime` (`SubApps`) or `SplitMpiRuntime` (`Split MPI`). -/
inductive CouplingProgram (K M : Nat) where
  | noop
  | tick (k : Fin K) (opId : Nat)
  | resumeSeam (k : Fin K) (opId : Nat) (segIdx : Nat)
  | expose (k : Fin K) (m : Fin M) (opId : Nat)
  | consume (k : Fin K) (m : Fin M) (opId : Nat)
  | updatePort (m : Fin M) (opId : Nat)
  | transferPort (src dst : Fin M) (opId : Nat)
  | snapshot (k : Fin K)
  | restore (k : Fin K)
  | seq (first second : CouplingProgram K M)
  | outerLoop (maxIters : Nat) (doneId : Nat) (body : CouplingProgram K M)
  deriving Repr

/-- Sequentially compose a list of coupling actions into a single `CouplingProgram`. -/
def CouplingProgram.ofList {K M : Nat} : List (CouplingProgram K M) → CouplingProgram K M
  | [] => .noop
  | a :: as => .seq a (CouplingProgram.ofList as)

/-- Execute a solver's exported-seam segment list sequentially (`advance_to_seam` ... `complete_subapp_step`). -/
def runSegments {S : Type} (segs : List (S → S)) (s : S) : S :=
  segs.foldl (fun acc f => f acc) s

/-- Local in-process `SubApps` runtime semantics (`multi.rs`, `port.rs`, `snapshot.rs`). -/
structure LocalRuntime {K M : Nat} (sig : CoupledSignature K M) where
  stepOp : (k : Fin K) → Nat → sig.SolverState k → sig.SolverState k
  seamSegments : (k : Fin K) → Nat → List (sig.SolverState k → sig.SolverState k)
  exposeOp : (k : Fin K) → (m : Fin M) → Nat → sig.SolverState k → Option (sig.PortVal m)
  consumeOp : (k : Fin K) → (m : Fin M) → Nat → sig.SolverState k → sig.PortVal m → sig.SolverState k
  updatePortOp : (m : Fin M) → Nat → Option (sig.PortVal m) → Option (sig.PortVal m)
  transferPortOp :
    (src dst : Fin M) → Nat →
    Option (sig.PortVal src) → Option (sig.PortVal dst) → Option (sig.PortVal dst)
  donePred : Nat → CoupledConfig sig → Bool

/-- Bounded outer-iteration loop driver (models `OuterIteration::done` + `max_iters`). -/
def execBoundedLoop {α : Type} (body : α → α) (done : α → Bool) : Nat → α → α
  | 0, s => s
  | n + 1, s =>
      if done s then s
      else execBoundedLoop body done n (body s)

/-- Execute a `CouplingProgram` under `LocalRuntime` (`SubApps`). -/
def execLocal {K M : Nat} {sig : CoupledSignature K M}
    (rt : LocalRuntime sig) : CouplingProgram K M → CoupledConfig sig → CoupledConfig sig
  | .noop, c => c
  | .tick k opId, c =>
      { c with solvers := c.solvers.update k (rt.stepOp k opId (c.solvers k)) }
  | .resumeSeam k opId segIdx, c =>
      let f := (rt.seamSegments k opId).getD segIdx id
      { c with solvers := c.solvers.update k (f (c.solvers k)) }
  | .expose k m opId, c =>
      match rt.exposeOp k m opId (c.solvers k) with
      | none => c
      | some v => { c with ports := c.ports.set m v }
  | .consume k m opId, c =>
      match c.ports.get m with
      | none => c
      | some v =>
          { c with solvers := c.solvers.update k (rt.consumeOp k m opId (c.solvers k) v) }
  | .updatePort m opId, c =>
      { c with ports := c.ports.setOpt m (rt.updatePortOp m opId (c.ports m)) }
  | .transferPort src dst opId, c =>
      { c with ports := c.ports.setOpt dst (rt.transferPortOp src dst opId (c.ports src) (c.ports dst)) }
  | .snapshot k, c =>
      { c with snapshots := c.snapshots.save k (c.solvers k) }
  | .restore k, c =>
      match c.snapshots k with
      | none => c
      | some s =>
          { c with
            solvers := c.solvers.update k s
            snapshots := c.snapshots.clear k }
  | .seq p1 p2, c =>
      execLocal rt p2 (execLocal rt p1 c)
  | .outerLoop maxIters doneId body, c =>
      execBoundedLoop (execLocal rt body) (rt.donePred doneId) maxIters c

/-- State after `n` coupling steps under `LocalRuntime`. -/
def localStateAt {K M : Nat} {sig : CoupledSignature K M}
    (rt : LocalRuntime sig) (prog : CouplingProgram K M) (c0 : CoupledConfig sig) :
    Nat → CoupledConfig sig
  | 0 => c0
  | n + 1 => execLocal rt prog (localStateAt rt prog c0 n)

/-- Full trajectory `[c_0, c_1, ..., c_N]` across `N` coupling steps under `LocalRuntime`. -/
def localTrajectory {K M : Nat} {sig : CoupledSignature K M}
    (rt : LocalRuntime sig) (prog : CouplingProgram K M) (c0 : CoupledConfig sig) :
    Nat → List (CoupledConfig sig)
  | 0 => [c0]
  | n + 1 =>
      let prev := localTrajectory rt prog c0 n
      prev ++ [localStateAt rt prog c0 (n + 1)]

/-- Seam-transparent resumption hypothesis on a `LocalRuntime`:
    executing all exported-seam segments of `(k, opId)` equals its atomic `stepOp`. -/
def LocalSeamTransparent {K M : Nat} {sig : CoupledSignature K M}
    (rt : LocalRuntime sig) : Prop :=
  ∀ (k : Fin K) (opId : Nat) (s : sig.SolverState k),
    runSegments (rt.seamSegments k opId) s = rt.stepOp k opId s

/-- Build the `CouplingProgram` that resumes every exported seam segment `0 .. numSegs-1` in order. -/
def resumeAllSeams {K M : Nat} (k : Fin K) (opId : Nat) (numSegs : Nat) : CouplingProgram K M :=
  CouplingProgram.ofList ((List.range numSegs).map fun i => .resumeSeam k opId i)

theorem execLocal_ofList_append {K M : Nat} {sig : CoupledSignature K M}
    (rt : LocalRuntime sig) (xs ys : List (CouplingProgram K M)) (c : CoupledConfig sig) :
    execLocal rt (CouplingProgram.ofList (xs ++ ys)) c =
      execLocal rt (CouplingProgram.ofList ys) (execLocal rt (CouplingProgram.ofList xs) c) := by
  induction xs generalizing c with
  | nil => rfl
  | cons x xs ih =>
      simp only [List.cons_append, CouplingProgram.ofList, execLocal]
      exact ih (execLocal rt x c)

private theorem runSegments_take_succ {S : Type} (segs : List (S → S)) (i : Nat) (s : S) :
    runSegments (segs.take (i + 1)) s =
      if i < segs.length then
        (segs.getD i id) (runSegments (segs.take i) s)
      else
        runSegments (segs.take i) s := by
  induction segs generalizing i s with
  | nil => simp [runSegments]
  | cons f fs ih =>
      cases i with
      | zero =>
          simp [runSegments, List.getD]
      | succ j =>
          simp only [List.take_succ_cons, runSegments, List.foldl_cons, List.length_cons,
            Nat.succ_lt_succ_iff, List.getD_cons_succ]
          exact ih j (f s)

/-- Resuming all exported seams of solver `k` sequentially produces the exact same
    `CoupledConfig` as `tick k opId` when `LocalSeamTransparent` holds. -/
theorem seam_transparent_local_step {K M : Nat} {sig : CoupledSignature K M}
    (rt : LocalRuntime sig) (hseam : LocalSeamTransparent rt)
    (k : Fin K) (opId : Nat) (c : CoupledConfig sig) :
    execLocal rt (resumeAllSeams k opId (rt.seamSegments k opId).length) c =
      execLocal rt (.tick k opId) c := by
  suffices h : ∀ n, n ≤ (rt.seamSegments k opId).length →
      execLocal rt (resumeAllSeams k opId n) c =
        { c with solvers := c.solvers.update k (runSegments ((rt.seamSegments k opId).take n) (c.solvers k)) } by
    have hfull := h (rt.seamSegments k opId).length (Nat.le_refl _)
    rw [List.take_length, hseam k opId (c.solvers k)] at hfull
    exact hfull
  intro n hn
  induction n with
  | zero =>
      simp only [resumeAllSeams, List.range_zero, List.map_nil, CouplingProgram.ofList,
        execLocal, List.take_zero, runSegments, List.foldl_nil]
      cases c with
      | mk solvers ports snapshots =>
          simp only [CoupledConfig.mk.injEq, and_true]
          funext k'
          by_cases hk : k' = k
          · subst hk; simp [SubAppStates.update]
          · simp [SubAppStates.update, hk]
  | succ m ih =>
      have hm : m < (rt.seamSegments k opId).length := hn
      unfold resumeAllSeams
      rw [List.range_succ, List.map_append, execLocal_ofList_append]
      have hprev := ih (Nat.le_of_lt hm)
      unfold resumeAllSeams at hprev
      rw [hprev]
      simp only [List.map_singleton, CouplingProgram.ofList, execLocal, SubAppStates.update_self]
      rw [runSegments_take_succ]
      simp only [hm, ↓reduceIte]
      congr 1
      funext k'
      by_cases hk : k' = k
      · subst hk; simp [SubAppStates.update]
      · simp [SubAppStates.update, hk]

/-! ## Section 4: Split P-Rank MPI Placement Semantics & Placement Invariance -/

/-- Partition of `P = ∑ roleSize k` MPI ranks across `K` solver roles
    (models `RoleTopology` in `grass_mpi` / `runner.rs`). -/
structure MpiPlacement (K : Nat) where
  roleSize : Fin K → Nat
  roleSize_pos : ∀ k : Fin K, 0 < roleSize k

/-- Starting world rank of solver role `k` (prefix sum of preceding role sizes). -/
def MpiPlacement.roleStart {K : Nat} (pl : MpiPlacement K) (k : Fin K) : RankId :=
  ((List.finRange K).filter (fun j => decide (j.val < k.val))).foldl
    (fun acc j => acc + pl.roleSize j) 0

/-- Exclusive ending world rank of solver role `k`. -/
def MpiPlacement.roleEnd {K : Nat} (pl : MpiPlacement K) (k : Fin K) : RankId :=
  pl.roleStart k + pl.roleSize k

/-- Total MPI world size `P = ∑ k, roleSize k`. -/
def MpiPlacement.totalRanks {K : Nat} (pl : MpiPlacement K) : Nat :=
  (List.finRange K).foldl (fun acc j => acc + pl.roleSize j) 0

private theorem foldl_add_shift {α : Type} (f : α → Nat) (xs : List α) (a : Nat) :
    xs.foldl (fun acc x => acc + f x) a = a + xs.foldl (fun acc x => acc + f x) 0 := by
  induction xs generalizing a with
  | nil => simp
  | cons x xs ih =>
      simp only [List.foldl_cons, Nat.zero_add]
      rw [ih (a + f x), ih (f x), Nat.add_assoc]

private theorem foldl_add_filter_split {K : Nat} (f : Fin K → Nat)
    (k1 k2 : Fin K) (hlt : k1.val < k2.val) :
    ((List.finRange K).filter (fun j => decide (j.val < k1.val))).foldl (fun acc j => acc + f j) 0
      + f k1 ≤
    ((List.finRange K).filter (fun j => decide (j.val < k2.val))).foldl (fun acc j => acc + f j) 0 := by
  suffices h : ∀ (xs : List (Fin K)),
      (k1 ∈ xs →
        (xs.filter (fun j => decide (j.val < k1.val))).foldl (fun acc j => acc + f j) 0 + f k1 ≤
          (xs.filter (fun j => decide (j.val < k2.val))).foldl (fun acc j => acc + f j) 0) ∧
      (xs.filter (fun j => decide (j.val < k1.val))).foldl (fun acc j => acc + f j) 0 ≤
        (xs.filter (fun j => decide (j.val < k2.val))).foldl (fun acc j => acc + f j) 0 by
    exact (h (List.finRange K)).1 (List.mem_finRange k1)
  intro xs
  induction xs with
  | nil =>
      exact ⟨fun h => absurd h (List.not_mem_nil), Nat.le_refl 0⟩
  | cons x xs ih =>
      rcases ih with ⟨ih_mem, ih_le⟩
      constructor
      · intro hxmem
        rcases List.mem_cons.mp hxmem with rfl | hmem_tail
        · have hx1 : decide (k1.val < k1.val) = false := by simp
          have hx2 : decide (k1.val < k2.val) = true := decide_eq_true hlt
          simp only [List.filter_cons, hx1, hx2, Bool.false_eq_true, ↓reduceIte,
            List.foldl_cons, Nat.zero_add]
          rw [foldl_add_shift f _ (f k1), Nat.add_comm (f k1)]
          exact Nat.add_le_add_right ih_le (f k1)
        · have hstep := ih_mem hmem_tail
          by_cases h1 : x.val < k1.val
          · have h2 : x.val < k2.val := Nat.lt_trans h1 hlt
            simp only [List.filter_cons, decide_eq_true h1, decide_eq_true h2, ↓reduceIte,
              List.foldl_cons, Nat.zero_add]
            rw [foldl_add_shift f _ (f x), foldl_add_shift f _ (f x), Nat.add_assoc]
            exact Nat.add_le_add_left hstep (f x)
          · have h1f : decide (x.val < k1.val) = false := decide_eq_false h1
            by_cases h2 : x.val < k2.val
            · simp only [List.filter_cons, h1f, decide_eq_true h2, Bool.false_eq_true,
                ↓reduceIte, List.foldl_cons, Nat.zero_add]
              rw [foldl_add_shift f _ (f x)]
              exact Nat.le_trans hstep (Nat.le_add_left _ (f x))
            · have h2f : decide (x.val < k2.val) = false := decide_eq_false h2
              simp only [List.filter_cons, h1f, h2f, Bool.false_eq_true, ↓reduceIte]
              exact hstep
      · by_cases h1 : x.val < k1.val
        · have h2 : x.val < k2.val := Nat.lt_trans h1 hlt
          simp only [List.filter_cons, decide_eq_true h1, decide_eq_true h2, ↓reduceIte,
            List.foldl_cons, Nat.zero_add]
          rw [foldl_add_shift f _ (f x), foldl_add_shift f _ (f x)]
          exact Nat.add_le_add_left ih_le (f x)
        · have h1f : decide (x.val < k1.val) = false := decide_eq_false h1
          by_cases h2 : x.val < k2.val
          · simp only [List.filter_cons, h1f, decide_eq_true h2, Bool.false_eq_true,
              ↓reduceIte, List.foldl_cons, Nat.zero_add]
            rw [foldl_add_shift f _ (f x)]
            exact Nat.le_trans ih_le (Nat.le_add_left _ (f x))
          · have h2f : decide (x.val < k2.val) = false := decide_eq_false h2
            simp only [List.filter_cons, h1f, h2f, Bool.false_eq_true, ↓reduceIte]
            exact ih_le

/-- Distinct solver roles occupy disjoint world-rank intervals `[roleStart k, roleEnd k)`. -/
theorem role_ranges_disjoint {K : Nat} (pl : MpiPlacement K) {k1 k2 : Fin K} (hne : k1 ≠ k2) :
    pl.roleEnd k1 ≤ pl.roleStart k2 ∨ pl.roleEnd k2 ≤ pl.roleStart k1 := by
  rcases Nat.lt_trichotomy k1.val k2.val with hlt | heq | hgt
  · exact Or.inl (foldl_add_filter_split pl.roleSize k1 k2 hlt)
  · exact absurd (Fin.ext heq) hne
  · exact Or.inr (foldl_add_filter_split pl.roleSize k2 k1 hgt)

/-- Split P-rank MPI runtime semantics for a coupled system (`runner.rs`, `remote.rs`, `routed_exchange.rs`). -/
structure SplitMpiRuntime {K M : Nat} (sig : CoupledSignature K M) (pl : MpiPlacement K) where
  /-- Per-rank local state type for solver `k`. -/
  RankState : Fin K → Type
  /-- Per-port routed contribution payload type. -/
  Contrib : Fin M → Type
  /-- Reassemble solver `k`'s distributed rank states into its logical `SubApp` state. -/
  reassemble : (k : Fin K) → (Fin (pl.roleSize k) → RankState k) → sig.SolverState k
  /-- Distributed per-solver atomic step across `roleSize k` ranks. -/
  distStepOp : (k : Fin K) → Nat →
    (Fin (pl.roleSize k) → RankState k) → (Fin (pl.roleSize k) → RankState k)
  /-- Distributed exported-seam segments for solver `k`. -/
  distSeamSegments : (k : Fin K) → Nat →
    List ((Fin (pl.roleSize k) → RankState k) → (Fin (pl.roleSize k) → RankState k))
  /-- Per-rank outgoing `RoutedPayload` packing for `expose k m opId` (addressed to collector rank 0). -/
  packExpose : (k : Fin K) → (m : Fin M) → Nat →
    (r : Fin (pl.roleSize k)) → RankState k → List (RoutedPayload (Contrib m))
  /-- Deterministic order-canonical reduction from received payloads to `Option (PortVal m)`. -/
  reducePort : (m : Fin M) → Nat → List (ReceivedPayload (Contrib m)) → Option (sig.PortVal m)
  /-- Distributed consume applying a port value across solver `k`'s ranks. -/
  distConsumeOp : (k : Fin K) → (m : Fin M) → Nat →
    (Fin (pl.roleSize k) → RankState k) → sig.PortVal m → (Fin (pl.roleSize k) → RankState k)
  /-- Parent/coordinator port update. -/
  updatePortOp : (m : Fin M) → Nat → Option (sig.PortVal m) → Option (sig.PortVal m)
  /-- Parent/coordinator port-to-port transfer. -/
  transferPortOp :
    (src dst : Fin M) → Nat →
    Option (sig.PortVal src) → Option (sig.PortVal dst) → Option (sig.PortVal dst)
  /-- Underlying MPI routed transport backend. -/
  transport : MpiTransport
  /-- Collective outer-loop termination predicate. -/
  splitDonePred : Nat →
    ((k : Fin K) → (Fin (pl.roleSize k) → RankState k)) →
    PortStore sig →
    ((k : Fin K) → Option (Fin (pl.roleSize k) → RankState k)) →
    Bool

/-- Full distributed state of a Split P-rank MPI execution. -/
structure SplitConfig {K M : Nat} {sig : CoupledSignature K M} {pl : MpiPlacement K}
    (srt : SplitMpiRuntime sig pl) where
  distSolvers : (k : Fin K) → (Fin (pl.roleSize k) → srt.RankState k)
  ports : PortStore sig
  distSnapshots : (k : Fin K) → Option (Fin (pl.roleSize k) → srt.RankState k)
  epoch : CouplingEpoch

/-- Project a distributed `SplitConfig` onto its logical `CoupledConfig`. -/
def projectConfig {K M : Nat} {sig : CoupledSignature K M} {pl : MpiPlacement K}
    (srt : SplitMpiRuntime sig pl) (sc : SplitConfig srt) : CoupledConfig sig where
  solvers := fun k => srt.reassemble k (sc.distSolvers k)
  ports := sc.ports
  snapshots := fun k => (sc.distSnapshots k).map (srt.reassemble k)

/-- Update distributed state of solver `k`. -/
def updateDistSolver {K M : Nat} {sig : CoupledSignature K M} {pl : MpiPlacement K}
    {srt : SplitMpiRuntime sig pl}
    (ds : (k : Fin K) → (Fin (pl.roleSize k) → srt.RankState k))
    (k : Fin K) (v : Fin (pl.roleSize k) → srt.RankState k) :
    (k' : Fin K) → (Fin (pl.roleSize k') → srt.RankState k') :=
  fun k' => if h : k' = k then h ▸ v else ds k'

/-- Save distributed snapshot for solver `k`. -/
def saveDistSnapshot {K M : Nat} {sig : CoupledSignature K M} {pl : MpiPlacement K}
    {srt : SplitMpiRuntime sig pl}
    (sn : (k : Fin K) → Option (Fin (pl.roleSize k) → srt.RankState k))
    (k : Fin K) (v : Fin (pl.roleSize k) → srt.RankState k) :
    (k' : Fin K) → Option (Fin (pl.roleSize k') → srt.RankState k') :=
  fun k' => if h : k' = k then h ▸ some v else sn k'

/-- Clear distributed snapshot for solver `k`. -/
def clearDistSnapshot {K M : Nat} {sig : CoupledSignature K M} {pl : MpiPlacement K}
    {srt : SplitMpiRuntime sig pl}
    (sn : (k : Fin K) → Option (Fin (pl.roleSize k) → srt.RankState k))
    (k : Fin K) :
    (k' : Fin K) → Option (Fin (pl.roleSize k') → srt.RankState k') :=
  fun k' => if k' = k then none else sn k'

/-- Execute a `CouplingProgram` under `SplitMpiRuntime` (`Split MPI`). -/
def execSplit {K M : Nat} {sig : CoupledSignature K M} {pl : MpiPlacement K}
    (srt : SplitMpiRuntime sig pl) :
    CouplingProgram K M → SplitConfig srt → SplitConfig srt
  | .noop, sc => sc
  | .tick k opId, sc =>
      { sc with distSolvers := updateDistSolver sc.distSolvers k (srt.distStepOp k opId (sc.distSolvers k)) }
  | .resumeSeam k opId segIdx, sc =>
      let f := (srt.distSeamSegments k opId).getD segIdx id
      { sc with distSolvers := updateDistSolver sc.distSolvers k (f (sc.distSolvers k)) }
  | .expose k m opId, sc =>
      let outgoing : Fin (pl.roleSize k) → List (RoutedPayload (srt.Contrib m)) :=
        fun r => srt.packExpose k m opId r (sc.distSolvers k r)
      let delivered : Fin 1 → List (ReceivedPayload (srt.Contrib m)) :=
        srt.transport.exchange sc.epoch outgoing
      match srt.reducePort m opId (delivered ⟨0, Nat.zero_lt_one⟩) with
      | none => { sc with epoch := sc.epoch + 1 }
      | some v =>
          { sc with
            ports := sc.ports.set m v
            epoch := sc.epoch + 1 }
  | .consume k m opId, sc =>
      match sc.ports.get m with
      | none => sc
      | some v =>
          { sc with
            distSolvers := updateDistSolver sc.distSolvers k (srt.distConsumeOp k m opId (sc.distSolvers k) v) }
  | .updatePort m opId, sc =>
      { sc with ports := sc.ports.setOpt m (srt.updatePortOp m opId (sc.ports m)) }
  | .transferPort src dst opId, sc =>
      { sc with ports := sc.ports.setOpt dst (srt.transferPortOp src dst opId (sc.ports src) (sc.ports dst)) }
  | .snapshot k, sc =>
      { sc with distSnapshots := saveDistSnapshot sc.distSnapshots k (sc.distSolvers k) }
  | .restore k, sc =>
      match sc.distSnapshots k with
      | none => sc
      | some d =>
          { sc with
            distSolvers := updateDistSolver sc.distSolvers k d
            distSnapshots := clearDistSnapshot sc.distSnapshots k }
  | .seq p1 p2, sc =>
      execSplit srt p2 (execSplit srt p1 sc)
  | .outerLoop maxIters doneId body, sc =>
      execBoundedLoop (execSplit srt body)
        (fun s => srt.splitDonePred doneId s.distSolvers s.ports s.distSnapshots)
        maxIters sc

/-- Distributed state after `n` coupling steps under `SplitMpiRuntime`. -/
def splitStateAt {K M : Nat} {sig : CoupledSignature K M} {pl : MpiPlacement K}
    (srt : SplitMpiRuntime sig pl) (prog : CouplingProgram K M) (sc0 : SplitConfig srt) :
    Nat → SplitConfig srt
  | 0 => sc0
  | n + 1 => execSplit srt prog (splitStateAt srt prog sc0 n)

/-- Full distributed trajectory `[sc_0, sc_1, ..., sc_N]` across `N` coupling steps. -/
def splitTrajectory {K M : Nat} {sig : CoupledSignature K M} {pl : MpiPlacement K}
    (srt : SplitMpiRuntime sig pl) (prog : CouplingProgram K M) (sc0 : SplitConfig srt) :
    Nat → List (SplitConfig srt)
  | 0 => [sc0]
  | n + 1 =>
      let prev := splitTrajectory srt prog sc0 n
      prev ++ [splitStateAt srt prog sc0 (n + 1)]

/-! ### Placement Invariance Hypotheses -/

/-- Hypothesis 1: Deterministic per-solver step functions commute with `reassemble`. -/
structure DeterministicDistSteps {K M : Nat} {sig : CoupledSignature K M} {pl : MpiPlacement K}
    (lrt : LocalRuntime sig) (srt : SplitMpiRuntime sig pl) : Prop where
  step_commutes :
    ∀ (k : Fin K) (opId : Nat) (d : Fin (pl.roleSize k) → srt.RankState k),
      srt.reassemble k (srt.distStepOp k opId d) = lrt.stepOp k opId (srt.reassemble k d)
  seam_seg_commutes :
    ∀ (k : Fin K) (opId segIdx : Nat) (d : Fin (pl.roleSize k) → srt.RankState k),
      srt.reassemble k (((srt.distSeamSegments k opId).getD segIdx id) d) =
        ((lrt.seamSegments k opId).getD segIdx id) (srt.reassemble k d)

/-- Hypothesis 2: Deterministic order-canonical interface reduction & port operator agreement. -/
structure CanonicalInterfaceReduction {K M : Nat} {sig : CoupledSignature K M} {pl : MpiPlacement K}
    (lrt : LocalRuntime sig) (srt : SplitMpiRuntime sig pl) : Prop where
  pack_valid :
    ∀ (k : Fin K) (m : Fin M) (opId : Nat) (d : Fin (pl.roleSize k) → srt.RankState k),
      ValidOutgoing 1 (fun r => srt.packExpose k m opId r (d r))
  reduce_sound :
    ∀ (k : Fin K) (m : Fin M) (opId : Nat) (d : Fin (pl.roleSize k) → srt.RankState k),
      srt.reducePort m opId
        (oracleRoutedExchange (fun r => srt.packExpose k m opId r (d r)) ⟨0, Nat.zero_lt_one⟩) =
      lrt.exposeOp k m opId (srt.reassemble k d)
  consume_commutes :
    ∀ (k : Fin K) (m : Fin M) (opId : Nat)
      (d : Fin (pl.roleSize k) → srt.RankState k) (v : sig.PortVal m),
      srt.reassemble k (srt.distConsumeOp k m opId d v) =
        lrt.consumeOp k m opId (srt.reassemble k d) v
  updatePort_eq :
    ∀ (m : Fin M) (opId : Nat) (v : Option (sig.PortVal m)),
      srt.updatePortOp m opId v = lrt.updatePortOp m opId v
  transferPort_eq :
    ∀ (src dst : Fin M) (opId : Nat)
      (vSrc : Option (sig.PortVal src)) (vDst : Option (sig.PortVal dst)),
      srt.transferPortOp src dst opId vSrc vDst = lrt.transferPortOp src dst opId vSrc vDst
  donePred_eq :
    ∀ (doneId : Nat) (sc : SplitConfig srt),
      srt.splitDonePred doneId sc.distSolvers sc.ports sc.distSnapshots =
        lrt.donePred doneId (projectConfig srt sc)

/-- Hypothesis 3: Seam-transparent schedule resumption on the distributed runtime. -/
def SplitSeamTransparent {K M : Nat} {sig : CoupledSignature K M} {pl : MpiPlacement K}
    (srt : SplitMpiRuntime sig pl) : Prop :=
  ∀ (k : Fin K) (opId : Nat) (d : Fin (pl.roleSize k) → srt.RankState k),
    runSegments (srt.distSeamSegments k opId) d = srt.distStepOp k opId d

/-- Bundled placement-invariance assumptions. -/
structure PlacementInvarianceHyp {K M : Nat} {sig : CoupledSignature K M} {pl : MpiPlacement K}
    (lrt : LocalRuntime sig) (srt : SplitMpiRuntime sig pl) : Prop where
  detSteps : DeterministicDistSteps lrt srt
  canonReduction : CanonicalInterfaceReduction lrt srt
  oracleTransport : OracleEquivalentTransport srt.transport

private theorem project_updateDistSolver {K M : Nat} {sig : CoupledSignature K M} {pl : MpiPlacement K}
    (srt : SplitMpiRuntime sig pl)
    (ds : (k : Fin K) → (Fin (pl.roleSize k) → srt.RankState k))
    (k : Fin K) (v : Fin (pl.roleSize k) → srt.RankState k) :
    (fun k' => srt.reassemble k' (updateDistSolver ds k v k')) =
      SubAppStates.update (fun k' => srt.reassemble k' (ds k')) k (srt.reassemble k v) := by
  funext k'
  by_cases h : k' = k
  · subst h; simp [updateDistSolver, SubAppStates.update]
  · simp [updateDistSolver, SubAppStates.update, h]

private theorem project_saveDistSnapshot {K M : Nat} {sig : CoupledSignature K M} {pl : MpiPlacement K}
    (srt : SplitMpiRuntime sig pl)
    (sn : (k : Fin K) → Option (Fin (pl.roleSize k) → srt.RankState k))
    (k : Fin K) (v : Fin (pl.roleSize k) → srt.RankState k) :
    (fun k' => (saveDistSnapshot sn k v k').map (srt.reassemble k')) =
      SnapshotStore.save (fun k' => (sn k').map (srt.reassemble k')) k (srt.reassemble k v) := by
  funext k'
  by_cases h : k' = k
  · subst h; simp [saveDistSnapshot, SnapshotStore.save]
  · simp [saveDistSnapshot, SnapshotStore.save, h]

private theorem project_clearDistSnapshot {K M : Nat} {sig : CoupledSignature K M} {pl : MpiPlacement K}
    (srt : SplitMpiRuntime sig pl)
    (sn : (k : Fin K) → Option (Fin (pl.roleSize k) → srt.RankState k))
    (k : Fin K) :
    (fun k' => (clearDistSnapshot sn k k').map (srt.reassemble k')) =
      SnapshotStore.clear (fun k' => (sn k').map (srt.reassemble k')) k := by
  funext k'
  by_cases h : k' = k
  · subst h; simp [clearDistSnapshot, SnapshotStore.clear]
  · simp [clearDistSnapshot, SnapshotStore.clear, h]

private theorem execBoundedLoop_commute {α β : Type} (proj : α → β)
    (fA : α → α) (fB : β → β) (doneA : α → Bool) (doneB : β → Bool)
    (hf : ∀ a, proj (fA a) = fB (proj a))
    (hd : ∀ a, doneA a = doneB (proj a)) :
    ∀ n a, proj (execBoundedLoop fA doneA n a) = execBoundedLoop fB doneB n (proj a)
  | 0, _ => rfl
  | n + 1, a => by
      simp only [execBoundedLoop, hd a]
      cases doneB (proj a) with
      | true => rfl
      | false =>
          simp only [Bool.false_eq_true, ↓reduceIte]
          rw [execBoundedLoop_commute proj fA fB doneA doneB hf hd n (fA a), hf a]

/-- **Main Theorem 1a (Single-Program Placement Invariance)**:
    Executing any `CouplingProgram` under Split P-rank MPI and projecting via `reassemble`
    equals executing the exact same program under Local in-process `SubApps`. -/
theorem placement_invariance_program {K M : Nat} {sig : CoupledSignature K M} {pl : MpiPlacement K}
    (lrt : LocalRuntime sig) (srt : SplitMpiRuntime sig pl)
    (hyp : PlacementInvarianceHyp lrt srt)
    (prog : CouplingProgram K M) (sc : SplitConfig srt) :
    projectConfig srt (execSplit srt prog sc) = execLocal lrt prog (projectConfig srt sc) := by
  induction prog generalizing sc with
  | noop => rfl
  | tick k opId =>
      simp only [execSplit, execLocal, projectConfig]
      congr 1
      rw [project_updateDistSolver, hyp.detSteps.step_commutes]
  | resumeSeam k opId segIdx =>
      simp only [execSplit, execLocal, projectConfig]
      congr 1
      rw [project_updateDistSolver, hyp.detSteps.seam_seg_commutes]
  | expose k m opId =>
      simp only [execSplit, execLocal, projectConfig]
      have hvalid := hyp.canonReduction.pack_valid k m opId (sc.distSolvers k)
      have horacle := hyp.oracleTransport sc.epoch _ hvalid ⟨0, Nat.zero_lt_one⟩
      rw [horacle, hyp.canonReduction.reduce_sound]
      cases lrt.exposeOp k m opId (srt.reassemble k (sc.distSolvers k)) <;> rfl
  | consume k m opId =>
      simp only [execSplit, execLocal, projectConfig, PortStore.get]
      cases hport : sc.ports m with
      | none => rfl
      | some v =>
          simp only [CoupledConfig.mk.injEq, and_true]
          rw [project_updateDistSolver, hyp.canonReduction.consume_commutes]
  | updatePort m opId =>
      simp only [execSplit, execLocal, projectConfig]
      rw [hyp.canonReduction.updatePort_eq]
  | transferPort src dst opId =>
      simp only [execSplit, execLocal, projectConfig]
      rw [hyp.canonReduction.transferPort_eq]
  | snapshot k =>
      simp only [execSplit, execLocal, projectConfig]
      congr 1
      exact project_saveDistSnapshot srt sc.distSnapshots k (sc.distSolvers k)
  | restore k =>
      simp only [execSplit, execLocal, projectConfig]
      cases hsn : sc.distSnapshots k with
      | none => rfl
      | some d =>
          simp only [Option.map_some, CoupledConfig.mk.injEq, true_and]
          exact ⟨project_updateDistSolver srt sc.distSolvers k d,
                 project_clearDistSnapshot srt sc.distSnapshots k⟩
  | seq p1 p2 ih1 ih2 =>
      simp only [execSplit, execLocal]
      rw [ih2 (execSplit srt p1 sc), ih1 sc]
  | outerLoop maxIters doneId body ih =>
      simp only [execSplit, execLocal]
      exact execBoundedLoop_commute
        (projectConfig srt)
        (execSplit srt body)
        (execLocal lrt body)
        (fun s => srt.splitDonePred doneId s.distSolvers s.ports s.distSnapshots)
        (lrt.donePred doneId)
        ih
        (hyp.canonReduction.donePred_eq doneId)
        maxIters sc

/-- **Main Theorem 1b (Arbitrary-Step State Invariance)**:
    At every coupling step `t : Nat`, the projected Split P-rank MPI state equals the
    Local in-process `SubApp` state identically. -/
theorem placement_invariance_state_at {K M : Nat} {sig : CoupledSignature K M} {pl : MpiPlacement K}
    (lrt : LocalRuntime sig) (srt : SplitMpiRuntime sig pl)
    (hyp : PlacementInvarianceHyp lrt srt)
    (prog : CouplingProgram K M) (sc0 : SplitConfig srt) (c0 : CoupledConfig sig)
    (hinit : projectConfig srt sc0 = c0) :
    ∀ t : Nat, projectConfig srt (splitStateAt srt prog sc0 t) = localStateAt lrt prog c0 t
  | 0 => hinit
  | t + 1 => by
      simp only [splitStateAt, localStateAt]
      rw [placement_invariance_program lrt srt hyp prog (splitStateAt srt prog sc0 t),
          placement_invariance_state_at lrt srt hyp prog sc0 c0 hinit t]

/-- **Main Theorem 1c (Full N-Step Trajectory Placement Invariance)**:
    Across arbitrary `N` coupling steps, the projected Split P-rank MPI trajectory
    equals the Local in-process `SubApp` trajectory identically. -/
theorem placement_invariance_trajectory {K M : Nat} {sig : CoupledSignature K M} {pl : MpiPlacement K}
    (lrt : LocalRuntime sig) (srt : SplitMpiRuntime sig pl)
    (hyp : PlacementInvarianceHyp lrt srt)
    (prog : CouplingProgram K M) (sc0 : SplitConfig srt) (c0 : CoupledConfig sig)
    (hinit : projectConfig srt sc0 = c0) :
    ∀ N : Nat,
      (splitTrajectory srt prog sc0 N).map (projectConfig srt) =
        localTrajectory lrt prog c0 N
  | 0 => by
      simp [splitTrajectory, localTrajectory, hinit]
  | N + 1 => by
      simp only [splitTrajectory, localTrajectory, List.map_append, List.map_singleton]
      rw [placement_invariance_trajectory lrt srt hyp prog sc0 c0 hinit N,
          placement_invariance_state_at lrt srt hyp prog sc0 c0 hinit (N + 1)]

/-- **Main Theorem 1d (Pointwise Solver & Port Invariance)**:
    At every step `t`, every solver `k : Fin K` and every port `m : Fin M` match identically
    between Split P-rank MPI and Local `SubApps`. -/
theorem placement_invariance_solver_and_port
    {K M : Nat} {sig : CoupledSignature K M} {pl : MpiPlacement K}
    (lrt : LocalRuntime sig) (srt : SplitMpiRuntime sig pl)
    (hyp : PlacementInvarianceHyp lrt srt)
    (prog : CouplingProgram K M) (sc0 : SplitConfig srt) (c0 : CoupledConfig sig)
    (hinit : projectConfig srt sc0 = c0) (t : Nat) :
    (∀ k : Fin K,
      srt.reassemble k ((splitStateAt srt prog sc0 t).distSolvers k) =
        (localStateAt lrt prog c0 t).solvers k) ∧
    (∀ m : Fin M,
      (splitStateAt srt prog sc0 t).ports m =
        (localStateAt lrt prog c0 t).ports m) := by
  have h := placement_invariance_state_at lrt srt hyp prog sc0 c0 hinit t
  constructor
  · intro k
    exact congrArg (fun c => c.solvers k) h
  · intro m
    exact congrArg (fun c => c.ports m) h

/-- **Main Theorem 1e (Seam-Resumption Split-vs-Local Equivalence)**:
    Resuming all exported seams of solver `k` under Split P-rank MPI equals an atomic
    `tick` under Local `SubApps` when seam transparency holds. -/
theorem placement_invariance_seam_resumption
    {K M : Nat} {sig : CoupledSignature K M} {pl : MpiPlacement K}
    (lrt : LocalRuntime sig) (srt : SplitMpiRuntime sig pl)
    (hyp : PlacementInvarianceHyp lrt srt)
    (hseam : LocalSeamTransparent lrt)
    (k : Fin K) (opId : Nat) (sc : SplitConfig srt) :
    projectConfig srt (execSplit srt (resumeAllSeams k opId (lrt.seamSegments k opId).length) sc) =
      execLocal lrt (.tick k opId) (projectConfig srt sc) := by
  rw [placement_invariance_program lrt srt hyp, seam_transparent_local_step lrt hseam]

/-! ## Section 5: Multi-Solver Coupling Universality (Explicit Faithful Embeddings) -/

/-- Iterate a native step function `n` times. -/
def iterStep {α : Type} (f : α → α) : Nat → α → α
  | 0, x => x
  | n + 1, x => f (iterStep f n x)

/-- Native N-step trajectory `[x_0, x_1, ..., x_N]` of an arbitrary transition function `f`. -/
def nativeTrajectory {α : Type} (f : α → α) (x0 : α) : Nat → List α
  | 0 => [x0]
  | n + 1 => nativeTrajectory f x0 n ++ [iterStep f (n + 1) x0]

/-- Helper: if single-step execution preserves state extraction, then the full N-step
    trajectory is preserved identically. -/
theorem trajectory_preservation_of_step {K M : Nat} {sig : CoupledSignature K M} {α : Type}
    (rt : LocalRuntime sig) (prog : CouplingProgram K M)
    (step : α → α) (extract : CoupledConfig sig → α)
    (hstep : ∀ c, extract (execLocal rt prog c) = step (extract c))
    (c0 : CoupledConfig sig) (x0 : α) (hinit : extract c0 = x0) :
    ∀ N : Nat,
      (localTrajectory rt prog c0 N).map extract = nativeTrajectory step x0 N := by
  have hstate : ∀ t, extract (localStateAt rt prog c0 t) = iterStep step t x0 := by
    intro t
    induction t with
    | zero => exact hinit
    | succ t ih =>
        simp only [localStateAt, iterStep]
        rw [hstep, ih]
  intro N
  induction N with
  | zero =>
      simp [localTrajectory, nativeTrajectory, hinit]
  | succ N ih =>
      simp only [localTrajectory, nativeTrajectory, List.map_append, List.map_singleton, ih, hstate]

/-- Helper: 2-solver signature with solver 0 (`SA`), solver 1 (`SB`), port 0 (`PAB`), port 1 (`PBA`). -/
def twoSolverSig (SA SB PAB PBA : Type) : CoupledSignature 2 2 where
  SolverState := fun k => match k with
    | ⟨0, _⟩ => SA
    | ⟨1, _⟩ => SB
  PortVal := fun m => match m with
    | ⟨0, _⟩ => PAB
    | ⟨1, _⟩ => PBA

/-- Extract the pair `(a, b)` from a 2-solver `CoupledConfig`. -/
def extractPair {SA SB PAB PBA : Type}
    (c : CoupledConfig (twoSolverSig SA SB PAB PBA)) : SA × SB :=
  (c.solvers ⟨0, by decide⟩, c.solvers ⟨1, by decide⟩)

/-- Embed an initial pair `(a0, b0)` into a 2-solver `CoupledConfig`. -/
def embedPair {SA SB PAB PBA : Type} (a0 : SA) (b0 : SB) :
    CoupledConfig (twoSolverSig SA SB PAB PBA) where
  solvers := fun k => match k with
    | ⟨0, _⟩ => a0
    | ⟨1, _⟩ => b0
  ports := PortStore.empty _
  snapshots := SnapshotStore.empty _

/-! ### 5.1 Lie-Trotter Splitting (2-Solver and General K-Solver) -/

/-- Native specification of 2-solver Lie-Trotter coupled splitting. -/
structure LieTrotterSpec where
  SA : Type
  SB : Type
  PAB : Type
  PBA : Type
  stepA : SA → SA
  stepB : SB → SB
  extractA : SA → PAB
  applyB : SB → PAB → SB
  extractB : SB → PBA
  applyA : SA → PBA → SA

/-- Native one-step Lie-Trotter transition. -/
def lieTrotterStep (spec : LieTrotterSpec) (st : spec.SA × spec.SB) : spec.SA × spec.SB :=
  let a1 := spec.stepA st.1
  let b1 := spec.applyB st.2 (spec.extractA a1)
  let b2 := spec.stepB b1
  let a2 := spec.applyA a1 (spec.extractB b2)
  (a2, b2)

/-- Explicit GRASS `LocalRuntime` embedding for 2-solver Lie-Trotter splitting. -/
def lieTrotterRuntime (spec : LieTrotterSpec) :
    LocalRuntime (twoSolverSig spec.SA spec.SB spec.PAB spec.PBA) where
  stepOp := fun k _ => match k with
    | ⟨0, _⟩ => spec.stepA
    | ⟨1, _⟩ => spec.stepB
  seamSegments := fun _ _ => []
  exposeOp := fun k m _ => match k, m with
    | ⟨0, _⟩, ⟨0, _⟩ => fun a => some (spec.extractA a)
    | ⟨1, _⟩, ⟨1, _⟩ => fun b => some (spec.extractB b)
    | _, _ => fun _ => none
  consumeOp := fun k m _ => match k, m with
    | ⟨1, _⟩, ⟨0, _⟩ => spec.applyB
    | ⟨0, _⟩, ⟨1, _⟩ => spec.applyA
    | ⟨0, _⟩, ⟨0, _⟩ => fun a _ => a
    | ⟨1, _⟩, ⟨1, _⟩ => fun b _ => b
  updatePortOp := fun _ _ v => v
  transferPortOp := fun _ _ _ _ v => v
  donePred := fun _ _ => true

/-- Explicit GRASS `CouplingProgram` for 2-solver Lie-Trotter splitting. -/
def lieTrotterProgram : CouplingProgram 2 2 :=
  CouplingProgram.ofList [
    .tick ⟨0, by decide⟩ 0,
    .expose ⟨0, by decide⟩ ⟨0, by decide⟩ 0,
    .consume ⟨1, by decide⟩ ⟨0, by decide⟩ 0,
    .tick ⟨1, by decide⟩ 0,
    .expose ⟨1, by decide⟩ ⟨1, by decide⟩ 0,
    .consume ⟨0, by decide⟩ ⟨1, by decide⟩ 0
  ]

theorem lieTrotter_step_preserved (spec : LieTrotterSpec)
    (c : CoupledConfig (twoSolverSig spec.SA spec.SB spec.PAB spec.PBA)) :
    extractPair (execLocal (lieTrotterRuntime spec) lieTrotterProgram c) =
      lieTrotterStep spec (extractPair c) := by
  dsimp [lieTrotterProgram, CouplingProgram.ofList, execLocal, lieTrotterRuntime,
    extractPair, lieTrotterStep, PortStore.get, PortStore.set, SubAppStates.update]
  rfl

/-- **Main Theorem 2a (Lie-Trotter Universality)**:
    2-solver Lie-Trotter splitting embeds faithfully into the GRASS seam-and-port model
    with exact step-by-step trajectory preservation across arbitrary `N` coupling steps. -/
theorem lieTrotter_universality (spec : LieTrotterSpec)
    (a0 : spec.SA) (b0 : spec.SB) (N : Nat) :
    (localTrajectory (lieTrotterRuntime spec) lieTrotterProgram (embedPair a0 b0) N).map extractPair =
      nativeTrajectory (lieTrotterStep spec) (a0, b0) N := by
  exact trajectory_preservation_of_step
    (lieTrotterRuntime spec) lieTrotterProgram
    (lieTrotterStep spec) extractPair
    (lieTrotter_step_preserved spec)
    (embedPair a0 b0) (a0, b0) rfl N

/-- Native specification of general `K`-solver cyclic Lie-Trotter sequential splitting
    where each solver `k` steps, exposes to port `k`, and feeds the next solver `(k + 1) mod K`. -/
structure LieTrotterKSpec (K : Nat) (hK : 0 < K) where
  State : Fin K → Type
  PortTy : Fin K → Type
  step : (k : Fin K) → State k → State k
  extract : (k : Fin K) → State k → PortTy k
  applyFrom : (k : Fin K) → State ⟨(k.val + 1) % K, Nat.mod_lt _ hK⟩ →
    PortTy k → State ⟨(k.val + 1) % K, Nat.mod_lt _ hK⟩

/-- Signature for general `K`-solver Lie-Trotter splitting. -/
def lieTrotterKSig {K : Nat} {hK : 0 < K} (spec : LieTrotterKSpec K hK) :
    CoupledSignature K K where
  SolverState := spec.State
  PortVal := spec.PortTy

/-- Native single-stage update for solver `k` in `K`-solver Lie-Trotter splitting. -/
def lieTrotterKStage {K : Nat} {hK : 0 < K} (spec : LieTrotterKSpec K hK)
    (ss : SubAppStates (lieTrotterKSig spec)) (k : Fin K) :
    SubAppStates (lieTrotterKSig spec) :=
  let s1 := ss.update k (spec.step k (ss k))
  let nextIdx : Fin K := ⟨(k.val + 1) % K, Nat.mod_lt _ hK⟩
  let p := spec.extract k (s1 k)
  s1.update nextIdx (spec.applyFrom k (s1 nextIdx) p)

/-- Native one-step `K`-solver Lie-Trotter transition sweeping `k = 0 .. K-1`. -/
def lieTrotterKStep {K : Nat} {hK : 0 < K} (spec : LieTrotterKSpec K hK)
    (ss : SubAppStates (lieTrotterKSig spec)) : SubAppStates (lieTrotterKSig spec) :=
  (List.finRange K).foldl (lieTrotterKStage spec) ss

/-- Explicit GRASS `LocalRuntime` for `K`-solver Lie-Trotter splitting. -/
def lieTrotterKRuntime {K : Nat} {hK : 0 < K} (spec : LieTrotterKSpec K hK) :
    LocalRuntime (lieTrotterKSig spec) where
  stepOp := fun k _ => spec.step k
  seamSegments := fun _ _ => []
  exposeOp := fun k m _ s =>
    if h : k = m then some (h ▸ spec.extract k s) else none
  consumeOp := fun k m _ s v =>
    if h : k = ⟨(m.val + 1) % K, Nat.mod_lt _ hK⟩ then
      h ▸ spec.applyFrom m (h ▸ s) v
    else s
  updatePortOp := fun _ _ v => v
  transferPortOp := fun _ _ _ _ v => v
  donePred := fun _ _ => true

/-- Single stage of `K`-solver Lie-Trotter as a GRASS `CouplingProgram`. -/
def lieTrotterKStageProg {K : Nat} (hK : 0 < K) (k : Fin K) : CouplingProgram K K :=
  CouplingProgram.ofList [
    .tick k 0,
    .expose k k 0,
    .consume ⟨(k.val + 1) % K, Nat.mod_lt _ hK⟩ k 0
  ]

/-- Full `K`-solver Lie-Trotter `CouplingProgram`. -/
def lieTrotterKProgram {K : Nat} (hK : 0 < K) : CouplingProgram K K :=
  CouplingProgram.ofList ((List.finRange K).map (lieTrotterKStageProg hK))

private theorem lieTrotterK_stage_preserved {K : Nat} {hK : 0 < K}
    (spec : LieTrotterKSpec K hK) (k : Fin K)
    (c : CoupledConfig (lieTrotterKSig spec)) :
    (execLocal (lieTrotterKRuntime spec) (lieTrotterKStageProg hK k) c).solvers =
      lieTrotterKStage spec c.solvers k := by
  simp [lieTrotterKStageProg, CouplingProgram.ofList, execLocal, lieTrotterKRuntime,
    lieTrotterKStage, PortStore.get, PortStore.set]

/-- **Main Theorem 2a' (General K-Solver Lie-Trotter Universality)**:
    General `K`-solver cyclic Lie-Trotter splitting embeds faithfully into GRASS with
    exact step-by-step trajectory preservation for arbitrary `K > 0` and `N : Nat`. -/
theorem lieTrotterK_universality {K : Nat} (hK : 0 < K) (spec : LieTrotterKSpec K hK)
    (s0 : SubAppStates (lieTrotterKSig spec)) (N : Nat) :
    let c0 : CoupledConfig (lieTrotterKSig spec) :=
      { solvers := s0, ports := PortStore.empty _, snapshots := SnapshotStore.empty _ }
    (localTrajectory (lieTrotterKRuntime spec) (lieTrotterKProgram hK) c0 N).map (fun c => c.solvers) =
      nativeTrajectory (lieTrotterKStep spec) s0 N := by
  intro c0
  apply trajectory_preservation_of_step
    (lieTrotterKRuntime spec) (lieTrotterKProgram hK)
    (lieTrotterKStep spec) (fun c => c.solvers)
  · intro c
    suffices h : ∀ (ks : List (Fin K)) (cfg : CoupledConfig (lieTrotterKSig spec)),
        (execLocal (lieTrotterKRuntime spec) (CouplingProgram.ofList (ks.map (lieTrotterKStageProg hK))) cfg).solvers =
          ks.foldl (lieTrotterKStage spec) cfg.solvers from h (List.finRange K) c
    intro ks
    induction ks with
    | nil => intro cfg; rfl
    | cons k ks ih =>
        intro cfg
        simp only [List.map_cons, CouplingProgram.ofList, execLocal, List.foldl_cons]
        rw [ih, lieTrotterK_stage_preserved]
  · rfl

/-! ### 5.2 Strang Splitting (Second-Order Symmetric Splitting via Exported Seams) -/

/-- Native specification of second-order Strang splitting (`Δt/2` A → B → `Δt/2` A). -/
structure StrangSpec where
  SA : Type
  SB : Type
  PAB : Type
  PBA : Type
  halfStepA1 : SA → SA
  halfStepA2 : SA → SA
  fullStepB : SB → SB
  extractA : SA → PAB
  applyB : SB → PAB → SB
  extractB : SB → PBA
  applyA : SA → PBA → SA

/-- Native one-step Strang splitting transition. -/
def strangStep (spec : StrangSpec) (st : spec.SA × spec.SB) : spec.SA × spec.SB :=
  let a1 := spec.halfStepA1 st.1
  let b1 := spec.applyB st.2 (spec.extractA a1)
  let b2 := spec.fullStepB b1
  let a2 := spec.applyA a1 (spec.extractB b2)
  let a3 := spec.halfStepA2 a2
  (a3, b2)

/-- Explicit GRASS `LocalRuntime` embedding for Strang splitting, exposing solver A's
    two half-steps as exported schedule seams `[halfStepA1, halfStepA2]` (`advance_to_seam`
    and `complete_subapp_step`). -/
def strangRuntime (spec : StrangSpec) :
    LocalRuntime (twoSolverSig spec.SA spec.SB spec.PAB spec.PBA) where
  stepOp := fun k _ => match k with
    | ⟨0, _⟩ => fun a => spec.halfStepA2 (spec.halfStepA1 a)
    | ⟨1, _⟩ => spec.fullStepB
  seamSegments := fun k _ => match k with
    | ⟨0, _⟩ => [spec.halfStepA1, spec.halfStepA2]
    | ⟨1, _⟩ => [spec.fullStepB]
  exposeOp := fun k m _ => match k, m with
    | ⟨0, _⟩, ⟨0, _⟩ => fun a => some (spec.extractA a)
    | ⟨1, _⟩, ⟨1, _⟩ => fun b => some (spec.extractB b)
    | _, _ => fun _ => none
  consumeOp := fun k m _ => match k, m with
    | ⟨1, _⟩, ⟨0, _⟩ => spec.applyB
    | ⟨0, _⟩, ⟨1, _⟩ => spec.applyA
    | ⟨0, _⟩, ⟨0, _⟩ => fun a _ => a
    | ⟨1, _⟩, ⟨1, _⟩ => fun b _ => b
  updatePortOp := fun _ _ v => v
  transferPortOp := fun _ _ _ _ v => v
  donePred := fun _ _ => true

/-- The Strang runtime is seam-transparent for uncoupled single-solver resumption. -/
theorem strangRuntime_seamTransparent (spec : StrangSpec) :
    LocalSeamTransparent (strangRuntime spec) := by
  intro k opId s
  match k with
  | ⟨0, _⟩ => rfl
  | ⟨1, _⟩ => rfl

/-- Explicit GRASS `CouplingProgram` for Strang splitting using exported seams
    (`resumeSeam 0 0 0` = `advance_to_seam<A>("midpoint")`,
     `resumeSeam 0 0 1` = `complete_subapp_step<A>()`). -/
def strangProgram : CouplingProgram 2 2 :=
  CouplingProgram.ofList [
    .resumeSeam ⟨0, by decide⟩ 0 0,
    .expose ⟨0, by decide⟩ ⟨0, by decide⟩ 0,
    .consume ⟨1, by decide⟩ ⟨0, by decide⟩ 0,
    .tick ⟨1, by decide⟩ 0,
    .expose ⟨1, by decide⟩ ⟨1, by decide⟩ 0,
    .consume ⟨0, by decide⟩ ⟨1, by decide⟩ 0,
    .resumeSeam ⟨0, by decide⟩ 0 1
  ]

theorem strang_step_preserved (spec : StrangSpec)
    (c : CoupledConfig (twoSolverSig spec.SA spec.SB spec.PAB spec.PBA)) :
    extractPair (execLocal (strangRuntime spec) strangProgram c) =
      strangStep spec (extractPair c) := by
  dsimp [strangProgram, CouplingProgram.ofList, execLocal, strangRuntime,
    extractPair, strangStep, PortStore.get, PortStore.set, SubAppStates.update, List.getD]
  rfl

/-- **Main Theorem 2b (Strang Splitting Universality)**:
    Second-order Strang splitting embeds faithfully into the GRASS exported-seam and
    typed-port model with exact step-by-step trajectory preservation across arbitrary `N` steps. -/
theorem strang_universality (spec : StrangSpec)
    (a0 : spec.SA) (b0 : spec.SB) (N : Nat) :
    (localTrajectory (strangRuntime spec) strangProgram (embedPair a0 b0) N).map extractPair =
      nativeTrajectory (strangStep spec) (a0, b0) N := by
  exact trajectory_preservation_of_step
    (strangRuntime spec) strangProgram
    (strangStep spec) extractPair
    (strang_step_preserved spec)
    (embedPair a0 b0) (a0, b0) rfl N

/-! ### 5.3 `m : n` Multi-Rate Subcycling -/

/-- Native one-step `m : n` multi-rate subcycling transition:
    solver A takes `m` substeps, publishes to B, solver B takes `n` substeps, publishes to A. -/
def multirateStep (spec : LieTrotterSpec) (m n : Nat)
    (st : spec.SA × spec.SB) : spec.SA × spec.SB :=
  let a1 := iterStep spec.stepA m st.1
  let b1 := spec.applyB st.2 (spec.extractA a1)
  let b2 := iterStep spec.stepB n b1
  let a2 := spec.applyA a1 (spec.extractB b2)
  (a2, b2)

/-- Explicit GRASS `CouplingProgram` for `m : n` multi-rate subcycling
    (models `tick_n_times<A>(m)` and `tick_n_times<B>(n)` in `multi.rs`). -/
def multirateProgram (m n : Nat) : CouplingProgram 2 2 :=
  CouplingProgram.ofList (
    List.replicate m (.tick ⟨0, by decide⟩ 0) ++
    [ .expose ⟨0, by decide⟩ ⟨0, by decide⟩ 0,
      .consume ⟨1, by decide⟩ ⟨0, by decide⟩ 0 ] ++
    List.replicate n (.tick ⟨1, by decide⟩ 0) ++
    [ .expose ⟨1, by decide⟩ ⟨1, by decide⟩ 0,
      .consume ⟨0, by decide⟩ ⟨1, by decide⟩ 0 ]
  )

/-- Repeating `tick k opId` `m` times advances solver `k` by `iterStep (rt.stepOp k opId) m`
    while leaving all other solvers, ports, and snapshots unchanged. -/
theorem execLocal_replicate_tick {K M : Nat} {sig : CoupledSignature K M}
    (rt : LocalRuntime sig) (k : Fin K) (opId : Nat) (m : Nat) (c : CoupledConfig sig) :
    execLocal rt (CouplingProgram.ofList (List.replicate m (.tick k opId))) c =
      { c with solvers := c.solvers.update k (iterStep (rt.stepOp k opId) m (c.solvers k)) } := by
  have hcomm : ∀ n (s : sig.SolverState k),
      iterStep (rt.stepOp k opId) n (rt.stepOp k opId s) =
        rt.stepOp k opId (iterStep (rt.stepOp k opId) n s) := by
    intro n
    induction n with
    | zero => intro s; rfl
    | succ n ihn => intro s; simp only [iterStep, ihn s]
  induction m generalizing c with
  | zero =>
      simp only [List.replicate_zero, CouplingProgram.ofList, execLocal, iterStep]
      cases c with
      | mk solvers ports snapshots =>
          simp only [CoupledConfig.mk.injEq, and_true]
          funext k'
          by_cases hk : k' = k
          · subst hk; simp [SubAppStates.update]
          · simp [SubAppStates.update, hk]
  | succ m ih =>
      simp only [List.replicate_succ, CouplingProgram.ofList, execLocal]
      rw [ih]
      simp only [SubAppStates.update_self, iterStep, hcomm]
      congr 1
      funext k'
      by_cases hk : k' = k
      · subst hk; simp [SubAppStates.update]
      · simp [SubAppStates.update, hk]

theorem multirate_step_preserved (spec : LieTrotterSpec) (m n : Nat)
    (c : CoupledConfig (twoSolverSig spec.SA spec.SB spec.PAB spec.PBA)) :
    extractPair (execLocal (lieTrotterRuntime spec) (multirateProgram m n) c) =
      multirateStep spec m n (extractPair c) := by
  unfold multirateProgram
  rw [execLocal_ofList_append, execLocal_ofList_append, execLocal_ofList_append]
  rw [execLocal_replicate_tick, execLocal_replicate_tick]
  dsimp [CouplingProgram.ofList, execLocal, lieTrotterRuntime, extractPair, multirateStep,
    PortStore.get, PortStore.set, SubAppStates.update]
  rfl

/-- **Main Theorem 2c (`m : n` Multi-Rate Subcycling Universality)**:
    `m : n` multi-rate subcycling embeds faithfully into the GRASS seam-and-port model
    with exact step-by-step trajectory preservation for arbitrary `m`, `n`, and `N`. -/
theorem multirate_universality (spec : LieTrotterSpec) (m n : Nat)
    (a0 : spec.SA) (b0 : spec.SB) (N : Nat) :
    (localTrajectory (lieTrotterRuntime spec) (multirateProgram m n) (embedPair a0 b0) N).map extractPair =
      nativeTrajectory (multirateStep spec m n) (a0, b0) N := by
  exact trajectory_preservation_of_step
    (lieTrotterRuntime spec) (multirateProgram m n)
    (multirateStep spec m n) extractPair
    (multirate_step_preserved spec m n)
    (embedPair a0 b0) (a0, b0) rfl N

/-- `1 : 1` multi-rate subcycling reduces identically to Lie-Trotter splitting. -/
theorem multirate_one_one_eq_lieTrotter (spec : LieTrotterSpec) (a0 : spec.SA) (b0 : spec.SB) (N : Nat) :
    nativeTrajectory (multirateStep spec 1 1) (a0, b0) N =
      nativeTrajectory (lieTrotterStep spec) (a0, b0) N := by
  rfl

/-! ### 5.4 Bounded Picard / Aitken Δ² Fixed-Point Outer Iteration with Snapshot Rollback -/

/-- Abstract relaxation controller matching `OuterIteration` in `crates/grass_multi/src/relax.rs`. -/
structure RelaxScheme (X : Type) where
  State : Type
  init : X → State
  current : State → X
  observe : State → X → State
  done : State → Bool

/-- Minimal algebraic interface for instantiating both fixed-ω Picard and Aitken Δ² relaxation
    (mirrors `Relaxation::Fixed` and `Relaxation::Aitken` in `relax.rs` without floating-point
    non-determinism). -/
structure RelaxAlgebra (Vec Scalar : Type) where
  sub : Vec → Vec → Vec
  add : Vec → Vec → Vec
  smul : Scalar → Vec → Vec
  dot : Vec → Vec → Scalar
  neg : Scalar → Scalar
  mul : Scalar → Scalar → Scalar
  div : Scalar → Scalar → Scalar
  isSmall : Scalar → Bool
  isPosDenom : Scalar → Bool

/-- Concrete state for `Relaxation::Fixed(ω)` (Picard) and `Relaxation::Aitken { omega0 }`
    matching `OuterIteration` fields in `crates/grass_multi/src/relax.rs`. -/
structure OuterIterState (Vec Scalar : Type) where
  x : Vec
  omega : Scalar
  prevRes : Option Vec
  iters : Nat
  maxIters : Nat
  converged : Bool

/-- Concrete `RelaxScheme` for fixed-ω Picard under-relaxation (`Relaxation::Fixed(ω)`). -/
def fixedPicardScheme {Vec Scalar : Type} (alg : RelaxAlgebra Vec Scalar)
    (omega : Scalar) (maxIters : Nat) : RelaxScheme Vec where
  State := OuterIterState Vec Scalar
  init := fun x0 => {
    x := x0, omega := omega, prevRes := none,
    iters := 0, maxIters := maxIters, converged := false
  }
  current := fun st => st.x
  observe := fun st xTilde =>
    let res := alg.sub xTilde st.x
    let conv := alg.isSmall (alg.dot res res)
    let xNext := alg.add st.x (alg.smul omega res)
    { st with
      x := xNext
      omega := omega
      prevRes := some res
      iters := st.iters + 1
      converged := conv }
  done := fun st => st.converged || decide (st.iters ≥ st.maxIters)

/-- Concrete `RelaxScheme` for Aitken Δ² dynamic relaxation (`Relaxation::Aitken { omega0 }`,
    Irons–Tuck / Küttler–Wall, matching `relax.rs` lines 75–95). -/
def aitkenDelta2Scheme {Vec Scalar : Type} (alg : RelaxAlgebra Vec Scalar)
    (omega0 : Scalar) (maxIters : Nat) : RelaxScheme Vec where
  State := OuterIterState Vec Scalar
  init := fun x0 => {
    x := x0, omega := omega0, prevRes := none,
    iters := 0, maxIters := maxIters, converged := false
  }
  current := fun st => st.x
  observe := fun st xTilde =>
    let res := alg.sub xTilde st.x
    let conv := alg.isSmall (alg.dot res res)
    let omegaNext :=
      match st.prevRes with
      | none => st.omega
      | some prev =>
          let dr := alg.sub res prev
          let denom := alg.dot dr dr
          if alg.isPosDenom denom then
            alg.div (alg.mul (alg.neg st.omega) (alg.dot prev dr)) denom
          else
            st.omega
    let xNext := alg.add st.x (alg.smul omegaNext res)
    { st with
      x := xNext
      omega := omegaNext
      prevRes := some res
      iters := st.iters + 1
      converged := conv }
  done := fun st => st.converged || decide (st.iters ≥ st.maxIters)

/-- Native specification of strongly coupled bounded Picard / Aitken outer iteration
    with snapshot rollback on every trial iteration. -/
structure PicardAitkenSpec where
  SA : Type
  SB : Type
  PAB : Type
  X : Type
  relax : RelaxScheme X
  maxIters : Nat
  initInterface : SA → X
  applyInterfaceA : SA → X → SA
  stepA : SA → SA
  extractA : SA → PAB
  applyB : SB → PAB → SB
  stepB : SB → SB
  extractOutputB : SB → X

/-- One trial outer iteration starting from snapshotted `(aSnap, bSnap)`. -/
def picardAitkenTrial (spec : PicardAitkenSpec) (aSnap : spec.SA) (bSnap : spec.SB)
    (r : spec.relax.State) : (spec.SA × spec.SB) × spec.relax.State :=
  let a0 := spec.applyInterfaceA aSnap (spec.relax.current r)
  let a1 := spec.stepA a0
  let b1 := spec.applyB bSnap (spec.extractA a1)
  let b2 := spec.stepB b1
  let xTilde := spec.extractOutputB b2
  let rNext := spec.relax.observe r xTilde
  ((a1, b2), rNext)

/-- Native bounded outer-iteration loop with snapshot rollback. -/
def picardAitkenLoop (spec : PicardAitkenSpec) (aSnap : spec.SA) (bSnap : spec.SB) :
    Nat → (spec.SA × spec.SB) × spec.relax.State → (spec.SA × spec.SB) × spec.relax.State
  | 0, st => st
  | k + 1, (ab, r) =>
      if spec.relax.done r then (ab, r)
      else picardAitkenLoop spec aSnap bSnap k (picardAitkenTrial spec aSnap bSnap r)

/-- Native one-step strongly coupled Picard / Aitken transition. -/
def picardAitkenStep (spec : PicardAitkenSpec) (st : spec.SA × spec.SB) : spec.SA × spec.SB :=
  let r0 := spec.relax.init (spec.initInterface st.1)
  (picardAitkenLoop spec st.1 st.2 spec.maxIters (st, r0)).1

/-- 2-solver, 3-port signature for Picard / Aitken outer iteration:
    - Port 0: `PAB` (A → B coupling field)
    - Port 1: `X` (B → parent raw fixed-point output `x̃ₖ`)
    - Port 2: `relax.State` (parent-side `OuterIteration` state). -/
abbrev picardAitkenSig (spec : PicardAitkenSpec) : CoupledSignature 2 3 where
  SolverState := fun k => match k with
    | ⟨0, _⟩ => spec.SA
    | ⟨1, _⟩ => spec.SB
  PortVal := fun m => match m with
    | ⟨0, _⟩ => spec.PAB
    | ⟨1, _⟩ => spec.X
    | ⟨2, _⟩ => spec.relax.State

/-- Extract `(a, b)` from a Picard / Aitken `CoupledConfig`. -/
def extractPicardPair (spec : PicardAitkenSpec)
    (c : CoupledConfig (picardAitkenSig spec)) : spec.SA × spec.SB :=
  (c.solvers ⟨0, by decide⟩, c.solvers ⟨1, by decide⟩)

/-- Embed an initial pair `(a0, b0)` into a Picard / Aitken `CoupledConfig`. -/
def embedPicardPair (spec : PicardAitkenSpec) (a0 : spec.SA) (b0 : spec.SB) :
    CoupledConfig (picardAitkenSig spec) where
  solvers := fun k => match k with
    | ⟨0, _⟩ => a0
    | ⟨1, _⟩ => b0
  ports := PortStore.empty _
  snapshots := SnapshotStore.empty _

/-- Explicit GRASS `LocalRuntime` embedding for bounded Picard / Aitken outer iteration
    with `Snapshot<T>` rollback. -/
def picardAitkenRuntime (spec : PicardAitkenSpec) :
    LocalRuntime (picardAitkenSig spec) where
  stepOp := fun k _ => match k with
    | ⟨0, _⟩ => spec.stepA
    | ⟨1, _⟩ => spec.stepB
  seamSegments := fun _ _ => []
  exposeOp := fun k m opId => match k, m with
    | ⟨0, _⟩, ⟨0, _⟩ => fun a => some (spec.extractA a)
    | ⟨1, _⟩, ⟨1, _⟩ => fun b => some (spec.extractOutputB b)
    | ⟨0, _⟩, ⟨2, _⟩ =>
        if opId = 1 then fun a => some (spec.relax.init (spec.initInterface a))
        else fun _ => none
    | _, _ => fun _ => none
  consumeOp := fun k m _ => match k, m with
    | ⟨1, _⟩, ⟨0, _⟩ => spec.applyB
    | ⟨0, _⟩, ⟨2, _⟩ => fun a r => spec.applyInterfaceA a (spec.relax.current r)
    | ⟨0, _⟩, ⟨0, _⟩ => fun a _ => a
    | ⟨0, _⟩, ⟨1, _⟩ => fun a _ => a
    | ⟨1, _⟩, ⟨1, _⟩ => fun b _ => b
    | ⟨1, _⟩, ⟨2, _⟩ => fun b _ => b
  updatePortOp := fun _ _ v => v
  transferPortOp := fun src dst _ =>
    match src, dst with
    | ⟨1, _⟩, ⟨2, _⟩ => fun vSrc vDst =>
        match vSrc, vDst with
        | some xTilde, some r => some (spec.relax.observe r xTilde)
        | _, _ => vDst
    | _, _ => fun _ vDst => vDst
  donePred := fun _ c =>
    (c.ports ⟨2, by decide⟩).elim true spec.relax.done

/-- Body of one Picard / Aitken outer iteration in GRASS:
    restore both solvers from `Snapshot<T>`, immediately re-snapshot (matching
    `restore_subapp_resource`'s `.take()` semantics in `snapshot.rs`), apply current
    interface iterate, advance A → port 0 → B → port 1, and update `OuterIteration` on port 2. -/
def picardAitkenBody : CouplingProgram 2 3 :=
  CouplingProgram.ofList [
    .restore ⟨0, by decide⟩,
    .snapshot ⟨0, by decide⟩,
    .restore ⟨1, by decide⟩,
    .snapshot ⟨1, by decide⟩,
    .consume ⟨0, by decide⟩ ⟨2, by decide⟩ 0,
    .tick ⟨0, by decide⟩ 0,
    .expose ⟨0, by decide⟩ ⟨0, by decide⟩ 0,
    .consume ⟨1, by decide⟩ ⟨0, by decide⟩ 0,
    .tick ⟨1, by decide⟩ 0,
    .expose ⟨1, by decide⟩ ⟨1, by decide⟩ 0,
    .transferPort ⟨1, by decide⟩ ⟨2, by decide⟩ 0
  ]

/-- Full GRASS `CouplingProgram` for one strongly coupled Picard / Aitken timestep. -/
def picardAitkenProgram (maxIters : Nat) : CouplingProgram 2 3 :=
  CouplingProgram.ofList [
    .snapshot ⟨0, by decide⟩,
    .snapshot ⟨1, by decide⟩,
    .expose ⟨0, by decide⟩ ⟨2, by decide⟩ 1,
    .outerLoop maxIters 0 picardAitkenBody
  ]

/-- Snapshot rollback invariant: every outer-iteration body execution preserves the saved
    snapshots `(aSnap, bSnap)` and executes one exact `picardAitkenTrial`. -/
theorem picardAitken_body_preserves_snapshot (spec : PicardAitkenSpec)
    (c : CoupledConfig (picardAitkenSig spec))
    (aSnap : spec.SA) (bSnap : spec.SB) (r : spec.relax.State)
    (hsn0 : c.snapshots ⟨0, by decide⟩ = some aSnap)
    (hsn1 : c.snapshots ⟨1, by decide⟩ = some bSnap)
    (hr : c.ports ⟨2, by decide⟩ = some r) :
    let c' := execLocal (picardAitkenRuntime spec) picardAitkenBody c
    let trial := picardAitkenTrial spec aSnap bSnap r
    c'.snapshots ⟨0, by decide⟩ = some aSnap ∧
    c'.snapshots ⟨1, by decide⟩ = some bSnap ∧
    c'.ports ⟨2, by decide⟩ = some trial.2 ∧
    extractPicardPair spec c' = trial.1 := by
  let rt := picardAitkenRuntime spec
  -- Step 1: restore 0 & re-snapshot 0
  have h1 : execLocal rt (.restore ⟨0, by decide⟩) c =
      { c with
        solvers := c.solvers.update ⟨0, by decide⟩ aSnap
        snapshots := c.snapshots.clear ⟨0, by decide⟩ } := by
    simp only [execLocal, hsn0]
  let c1 := { c with
    solvers := c.solvers.update ⟨0, by decide⟩ aSnap
    snapshots := (c.snapshots.clear ⟨0, by decide⟩).save ⟨0, by decide⟩ aSnap }
  have h12 : execLocal rt (.snapshot ⟨0, by decide⟩) (execLocal rt (.restore ⟨0, by decide⟩) c) = c1 := by
    rw [h1]
    simp only [execLocal, SubAppStates.update_self, c1]
  -- Step 2: restore 1 & re-snapshot 1
  have hc1_sn1 : c1.snapshots ⟨1, by decide⟩ = some bSnap := by
    dsimp only [c1]
    rw [SnapshotStore.save_ne _ (by decide), SnapshotStore.clear_ne _ (by decide), hsn1]
  let c2 := { c1 with
    solvers := c1.solvers.update ⟨1, by decide⟩ bSnap
    snapshots := (c1.snapshots.clear ⟨1, by decide⟩).save ⟨1, by decide⟩ bSnap }
  have h34 : execLocal rt (.snapshot ⟨1, by decide⟩) (execLocal rt (.restore ⟨1, by decide⟩) c1) = c2 := by
    simp only [execLocal, hc1_sn1, SubAppStates.update_self, c2]
  have hc2_sn0 : c2.snapshots ⟨0, by decide⟩ = some aSnap := by
    dsimp only [c2, c1]
    rw [SnapshotStore.save_ne _ (by decide), SnapshotStore.clear_ne _ (by decide),
      SnapshotStore.save_self]
  have hc2_sn1 : c2.snapshots ⟨1, by decide⟩ = some bSnap := by
    dsimp only [c2]
    rw [SnapshotStore.save_self]
  have hc2_p2 : c2.ports ⟨2, by decide⟩ = some r := hr
  have hc2_s0 : c2.solvers ⟨0, by decide⟩ = aSnap := by
    dsimp only [c2, c1]
    rw [SubAppStates.update_ne _ (by decide), SubAppStates.update_self]
  have hc2_s1 : c2.solvers ⟨1, by decide⟩ = bSnap := by
    dsimp only [c2]
    rw [SubAppStates.update_self]
  -- Steps 3..11: consume port 2 -> tick 0 -> expose 0->0 -> consume 1<-0 -> tick 1 -> expose 1->1 -> transfer 1->2
  have hsplit : picardAitkenBody = CouplingProgram.ofList (
      [.restore ⟨0, by decide⟩, .snapshot ⟨0, by decide⟩,
       .restore ⟨1, by decide⟩, .snapshot ⟨1, by decide⟩] ++
      [.consume ⟨0, by decide⟩ ⟨2, by decide⟩ 0,
       .tick ⟨0, by decide⟩ 0,
       .expose ⟨0, by decide⟩ ⟨0, by decide⟩ 0,
       .consume ⟨1, by decide⟩ ⟨0, by decide⟩ 0,
       .tick ⟨1, by decide⟩ 0,
       .expose ⟨1, by decide⟩ ⟨1, by decide⟩ 0,
       .transferPort ⟨1, by decide⟩ ⟨2, by decide⟩ 0]) := rfl
  have hcons : ∀ (a : CouplingProgram 2 3) (as : List (CouplingProgram 2 3))
      (cfg : CoupledConfig (picardAitkenSig spec)),
      execLocal rt (CouplingProgram.ofList (a :: as)) cfg =
        execLocal rt (CouplingProgram.ofList as) (execLocal rt a cfg) := fun _ _ _ => rfl
  have hnil : ∀ (cfg : CoupledConfig (picardAitkenSig spec)),
      execLocal rt (CouplingProgram.ofList []) cfg = cfg := fun _ => rfl
  have hprefix :
      execLocal rt (CouplingProgram.ofList [
        .restore ⟨0, by decide⟩, .snapshot ⟨0, by decide⟩,
        .restore ⟨1, by decide⟩, .snapshot ⟨1, by decide⟩]) c = c2 := by
    rw [hcons, hcons, h12, hcons, hcons, h34, hnil]
  have hrest : execLocal rt picardAitkenBody c =
      execLocal rt (CouplingProgram.ofList [
        .consume ⟨0, by decide⟩ ⟨2, by decide⟩ 0,
        .tick ⟨0, by decide⟩ 0,
        .expose ⟨0, by decide⟩ ⟨0, by decide⟩ 0,
        .consume ⟨1, by decide⟩ ⟨0, by decide⟩ 0,
        .tick ⟨1, by decide⟩ 0,
        .expose ⟨1, by decide⟩ ⟨1, by decide⟩ 0,
        .transferPort ⟨1, by decide⟩ ⟨2, by decide⟩ 0
      ]) c2 := by
    rw [hsplit, execLocal_ofList_append, hprefix]
  change let c' := execLocal rt picardAitkenBody c; _
  rw [hrest]
  -- Evaluate the 7 remaining steps cleanly one by one
  let a0 := spec.applyInterfaceA aSnap (spec.relax.current r)
  let a1 := spec.stepA a0
  let pab := spec.extractA a1
  let b1 := spec.applyB bSnap pab
  let b2 := spec.stepB b1
  let xTilde := spec.extractOutputB b2
  let rNext := spec.relax.observe r xTilde
  let c3 := { c2 with solvers := c2.solvers.update ⟨0, by decide⟩ a0 }
  have hs3 : execLocal rt (.consume ⟨0, by decide⟩ ⟨2, by decide⟩ 0) c2 = c3 := by
    dsimp only [execLocal, PortStore.get, rt]
    rw [hc2_p2]
    dsimp only [picardAitkenRuntime, c3, a0]
    rw [hc2_s0]
  let c4 := { c3 with solvers := c3.solvers.update ⟨0, by decide⟩ a1 }
  have hs4 : execLocal rt (.tick ⟨0, by decide⟩ 0) c3 = c4 := by
    dsimp only [execLocal, rt, picardAitkenRuntime, c4, a1, c3]
    rw [SubAppStates.update_self]
  let c5 := { c4 with ports := c4.ports.set ⟨0, by decide⟩ pab }
  have hs5 : execLocal rt (.expose ⟨0, by decide⟩ ⟨0, by decide⟩ 0) c4 = c5 := by
    dsimp only [execLocal, rt, picardAitkenRuntime, c5, pab, c4]
    rw [SubAppStates.update_self]
    rfl
  let c6 := { c5 with solvers := c5.solvers.update ⟨1, by decide⟩ b1 }
  have hs6 : execLocal rt (.consume ⟨1, by decide⟩ ⟨0, by decide⟩ 0) c5 = c6 := by
    dsimp only [execLocal, PortStore.get, rt, picardAitkenRuntime, c6, b1, c5, c4, c3]
    rw [PortStore.set_self]
    dsimp only
    rw [SubAppStates.update_ne _ (by decide), SubAppStates.update_ne _ (by decide), hc2_s1]
  let c7 := { c6 with solvers := c6.solvers.update ⟨1, by decide⟩ b2 }
  have hs7 : execLocal rt (.tick ⟨1, by decide⟩ 0) c6 = c7 := by
    dsimp only [execLocal, rt, picardAitkenRuntime, c7, b2, c6]
    rw [SubAppStates.update_self]
  let c8 := { c7 with ports := c7.ports.set ⟨1, by decide⟩ xTilde }
  have hs8 : execLocal rt (.expose ⟨1, by decide⟩ ⟨1, by decide⟩ 0) c7 = c8 := by
    dsimp only [execLocal, rt, picardAitkenRuntime, c8, xTilde, c7]
    rw [SubAppStates.update_self]
    rfl
  let c9 := { c8 with ports := c8.ports.setOpt ⟨2, by decide⟩ (some rNext) }
  have hs9 : execLocal rt (.transferPort ⟨1, by decide⟩ ⟨2, by decide⟩ 0) c8 = c9 := by
    dsimp only [execLocal, rt, picardAitkenRuntime, c9, rNext, c8, c7, c6, c5, c4, c3]
    rw [PortStore.set_self, PortStore.set_ne _ (by decide), PortStore.set_ne _ (by decide), hc2_p2]
    rfl
  have hall :
      execLocal rt (CouplingProgram.ofList [
        .consume ⟨0, by decide⟩ ⟨2, by decide⟩ 0,
        .tick ⟨0, by decide⟩ 0,
        .expose ⟨0, by decide⟩ ⟨0, by decide⟩ 0,
        .consume ⟨1, by decide⟩ ⟨0, by decide⟩ 0,
        .tick ⟨1, by decide⟩ 0,
        .expose ⟨1, by decide⟩ ⟨1, by decide⟩ 0,
        .transferPort ⟨1, by decide⟩ ⟨2, by decide⟩ 0
      ]) c2 = c9 := by
    rw [hcons, hs3, hcons, hs4, hcons, hs5, hcons, hs6, hcons, hs7, hcons, hs8, hcons, hs9, hnil]
  rw [hall]
  refine ⟨hc2_sn0, hc2_sn1, ?_, ?_⟩
  · dsimp only [c9]
    exact PortStore.setOpt_self _ _ _
  · dsimp only [extractPicardPair, picardAitkenTrial, c9, c8, c7, c6, c5, c4, c3]
    rw [SubAppStates.update_ne _ (by decide), SubAppStates.update_ne _ (by decide),
      SubAppStates.update_self, SubAppStates.update_self]

private theorem picardAitken_loop_preserved (spec : PicardAitkenSpec)
    (aSnap : spec.SA) (bSnap : spec.SB) :
    ∀ (k : Nat) (c : CoupledConfig (picardAitkenSig spec)) (r : spec.relax.State),
      c.snapshots ⟨0, by decide⟩ = some aSnap →
      c.snapshots ⟨1, by decide⟩ = some bSnap →
      c.ports ⟨2, by decide⟩ = some r →
      extractPicardPair spec
        (execBoundedLoop
          (execLocal (picardAitkenRuntime spec) picardAitkenBody)
          ((picardAitkenRuntime spec).donePred 0)
          k c) =
      (picardAitkenLoop spec aSnap bSnap k (extractPicardPair spec c, r)).1
  | 0, _, _, _, _, _ => rfl
  | k + 1, c, r, hsn0, hsn1, hr => by
      dsimp only [execBoundedLoop, picardAitkenLoop]
      have hdone : (picardAitkenRuntime spec).donePred 0 c = spec.relax.done r := by
        dsimp only [picardAitkenRuntime]
        rw [hr]
        rfl
      rw [hdone]
      cases spec.relax.done r with
      | true => rfl
      | false =>
          simp only [Bool.false_eq_true, ↓reduceIte]
          have hbody := picardAitken_body_preserves_snapshot spec c aSnap bSnap r hsn0 hsn1 hr
          rcases hbody with ⟨hsn0', hsn1', hr', hpair'⟩
          have ih := picardAitken_loop_preserved spec aSnap bSnap k
            (execLocal (picardAitkenRuntime spec) picardAitkenBody c)
            (picardAitkenTrial spec aSnap bSnap r).2
            hsn0' hsn1' hr'
          rw [ih, hpair']

theorem picardAitken_step_preserved (spec : PicardAitkenSpec)
    (c : CoupledConfig (picardAitkenSig spec)) :
    extractPicardPair spec (execLocal (picardAitkenRuntime spec) (picardAitkenProgram spec.maxIters) c) =
      picardAitkenStep spec (extractPicardPair spec c) := by
  let c1 := execLocal (picardAitkenRuntime spec) (.expose ⟨0, by decide⟩ ⟨2, by decide⟩ 1)
    (execLocal (picardAitkenRuntime spec) (.snapshot ⟨1, by decide⟩)
      (execLocal (picardAitkenRuntime spec) (.snapshot ⟨0, by decide⟩) c))
  have hsn0 : c1.snapshots ⟨0, by decide⟩ = some (c.solvers ⟨0, by decide⟩) := rfl
  have hsn1 : c1.snapshots ⟨1, by decide⟩ = some (c.solvers ⟨1, by decide⟩) := rfl
  have hr : c1.ports ⟨2, by decide⟩ = some (spec.relax.init (spec.initInterface (c.solvers ⟨0, by decide⟩))) := rfl
  have hpair : extractPicardPair spec c1 = extractPicardPair spec c := rfl
  have hloop := picardAitken_loop_preserved spec
    (c.solvers ⟨0, by decide⟩) (c.solvers ⟨1, by decide⟩)
    spec.maxIters c1 _ hsn0 hsn1 hr
  change extractPicardPair spec
    (execBoundedLoop
      (execLocal (picardAitkenRuntime spec) picardAitkenBody)
      ((picardAitkenRuntime spec).donePred 0)
      spec.maxIters c1) =
    (picardAitkenLoop spec (c.solvers ⟨0, by decide⟩) (c.solvers ⟨1, by decide⟩)
      spec.maxIters (extractPicardPair spec c, spec.relax.init (spec.initInterface (c.solvers ⟨0, by decide⟩)))).1
  rw [hloop, hpair]

/-- **Main Theorem 2d (Bounded Picard / Aitken Δ² Outer-Iteration Universality)**:
    Bounded Picard and Aitken Δ² fixed-point outer iteration with snapshot rollback
    embed faithfully into the GRASS seam-and-port model with exact step-by-step trajectory
    preservation across arbitrary `N` coupling steps. -/
theorem picardAitken_universality (spec : PicardAitkenSpec)
    (a0 : spec.SA) (b0 : spec.SB) (N : Nat) :
    (localTrajectory (picardAitkenRuntime spec) (picardAitkenProgram spec.maxIters)
      (embedPicardPair spec a0 b0) N).map (extractPicardPair spec) =
      nativeTrajectory (picardAitkenStep spec) (a0, b0) N := by
  exact trajectory_preservation_of_step
    (picardAitkenRuntime spec) (picardAitkenProgram spec.maxIters)
    (picardAitkenStep spec) (extractPicardPair spec)
    (picardAitken_step_preserved spec)
    (embedPicardPair spec a0 b0) (a0, b0) rfl N

/-! ### 5.5 Grand Unification: Split P-Rank MPI Preserves Native Scheme Trajectories -/

/-- **Combined Corollary (Universal Split MPI Trajectory Equivalence)**:
    For ANY faithfully embedded coupling scheme (Lie-Trotter, Strang, `m:n` multi-rate,
    or bounded Picard / Aitken Δ² with rollback), executing its GRASS `CouplingProgram`
    under Split P-rank MPI reproduces the exact native mathematical trajectory identically
    across arbitrary `N` coupling steps. -/
theorem universal_split_mpi_equivalence
    {K M : Nat} {sig : CoupledSignature K M} {pl : MpiPlacement K} {α : Type}
    (lrt : LocalRuntime sig) (srt : SplitMpiRuntime sig pl)
    (hyp : PlacementInvarianceHyp lrt srt)
    (prog : CouplingProgram K M)
    (nativeStep : α → α) (extract : CoupledConfig sig → α)
    (hstep : ∀ c, extract (execLocal lrt prog c) = nativeStep (extract c))
    (sc0 : SplitConfig srt) (x0 : α)
    (hinit : extract (projectConfig srt sc0) = x0)
    (N : Nat) :
    (splitTrajectory srt prog sc0 N).map (fun sc => extract (projectConfig srt sc)) =
      nativeTrajectory nativeStep x0 N := by
  have hcomp :
      (splitTrajectory srt prog sc0 N).map (fun sc => extract (projectConfig srt sc)) =
        ((splitTrajectory srt prog sc0 N).map (projectConfig srt)).map extract := by
    rw [List.map_map]
    rfl
  rw [hcomp]
  rw [placement_invariance_trajectory lrt srt hyp prog sc0 (projectConfig srt sc0) rfl N]
  exact trajectory_preservation_of_step lrt prog nativeStep extract hstep
    (projectConfig srt sc0) x0 hinit N

end GrassProof.Placement
