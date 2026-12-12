import GrassProof.Placement
import GrassProof.NbxPolling

namespace GrassProof.Placement
open RoutedExchange

variable {S D P : Nat} {α : Type}

/-- Role-local indices into the coupling communicator, for one direction of traffic. -/
structure RoleView (S D P : Nat) where
  src : Fin S → Rank P
  dst : Fin D → Rank P
  dst_inj : ∀ i j, dst i = dst j → i = j

def forward (S D : Nat) : RoleView S D (S+D) :=
  ⟨Fin.castAdd D, Fin.natAdd S, by intro i j h; apply Fin.ext; simp [Fin.ext_iff] at h; exact h⟩

def backward (S D : Nat) : RoleView D S (S+D) :=
  ⟨Fin.natAdd S, Fin.castAdd D, by intro i j h; apply Fin.ext; exact congrArg (Fin.val (n := S+D)) h⟩

/-- Translate valid role-local destinations, retaining source-local order. -/
def encodeRole (v : RoleView S D P) (xs : List (RoutedPayload α)) : List (RoutedRecord P α) :=
  xs.filterMap fun x =>
    if h : x.destination < D then some ⟨v.dst ⟨x.destination, h⟩, x.entityId, x.payload⟩ else none

/-- Pack both directions into one NBX round. -/
def packPair (left : Fin S → List (RoutedPayload α)) (right : Fin D → List (RoutedPayload α)) :
    Rank (S+D) → List (RoutedRecord (S+D) α) :=
  Fin.addCases (fun i => encodeRole (forward S D) (left i))
    (fun i => encodeRole (backward S D) (right i))

/-- Read one slot per peer source, not in probe arrival order. -/
def readSlots (v : RoleView S D P) (slots : Rank P → Rank P → List (RoutedRecord P α))
    (d : Fin D) : List (ReceivedPayload α) :=
  (List.finRange S).flatMap fun i =>
    (slots (v.dst d) (v.src i)).map fun x => ⟨i.val, x.entityId, x.payload⟩

private theorem bucket_eq (v : RoleView S D P) (i : Fin S) (d : Fin D)
    (xs : List (RoutedPayload α)) (valid : ∀ x ∈ xs, x.destination < D) :
    ((byDestination (encodeRole v xs) (v.dst d)).map fun x =>
      ReceivedPayload.mk i.val x.entityId x.payload) =
    xs.filterMap fun x => if x.destination = d.val then
      some (ReceivedPayload.mk i.val x.entityId x.payload) else none := by
  induction xs with
  | nil => rfl
  | cons x xs ih =>
    have hx := valid x (by simp)
    have tail := ih (fun y hy => valid y (by simp [hy]))
    have eq : v.dst ⟨x.destination, hx⟩ = v.dst d ↔ x.destination = d.val :=
      ⟨fun h => congrArg Fin.val (v.dst_inj _ _ h), fun h => congrArg v.dst (Fin.ext h)⟩
    unfold byDestination encodeRole at *
    simp only [List.filterMap_cons, dite_eq_left hx, List.filter_cons, beq_iff_eq, eq]
    split <;> simp_all

/-- Every completed NBX run supplies precisely the placement oracle's ordered records. -/
theorem terminal_delivery (v : RoleView S D P) (out : Fin S → List (RoutedPayload α))
    (valid : ValidOutgoing D out) {traffic : Rank P → List (RoutedRecord P α)}
    (packed : ∀ i, traffic (v.src i) = encodeRole v (out i))
    {tag : Nat} {s : NbxState P α}
    (reach : Reachable (NbxStep traffic tag) (initNbxState traffic tag) s)
    (done : allDone s) (d : Fin D) :
    readSlots v s.receivedSlots d = oracleRoutedExchange out d := by
  unfold readSlots oracleRoutedExchange
  congr 1
  funext i
  rw [nbx_terminal_slots_exact (nbxStep_satisfies_transport_hypotheses traffic tag) reach done,
      packed]
  exact bucket_eq v i d _ (valid i)

/-- A fair bidirectional exchange eventually delivers both full role projections together. -/
theorem pair_delivery (hp : S+D ≥ 1)
    {left : Fin S → List (RoutedPayload α)} {right : Fin D → List (RoutedPayload α)}
    (hl : ValidOutgoing D left) (hr : ValidOutgoing S right)
    {tag : Nat} {run : Nat → NbxState (S+D) α}
    (poll : PollRun (NbxStep (packPair left right) tag) (initNbxState (packPair left right) tag) run)
    (fair : PollFair (NbxStep (packPair left right) tag) run) :
    ∃ i, ∀ j, i ≤ j → allDone (run j) ∧
      (∀ d : Fin D, readSlots (forward S D) (run j).receivedSlots d = oracleRoutedExchange left d) ∧
      (∀ d : Fin S, readSlots (backward S D) (run j).receivedSlots d = oracleRoutedExchange right d) := by
  obtain ⟨i, hi⟩ := fair_poll_terminates hp (nbxStep_satisfies_transport_hypotheses _ _) poll fair
  refine ⟨i, fun j hj => ⟨hi j hj, ?_, ?_⟩⟩
  · exact terminal_delivery (forward S D) left hl (by intro k; simp [packPair, forward])
      (poll.reachable j) (hi j hj)
  · exact terminal_delivery (backward S D) right hr (by intro k; simp [packPair, backward])
      (poll.reachable j) (hi j hj)

/-- Transport evidence can be an actual completed NBX round rather than oracle equality. -/
def NbxBacked (tr : MpiTransport) : Prop :=
  ∀ {S D : Nat} {α : Type} (epoch : CouplingEpoch) (out : Fin S → List (RoutedPayload α)),
    ValidOutgoing D out → D ≥ 1 →
    ∃ (P tag : Nat) (v : RoleView S D P) (traffic : Rank P → List (RoutedRecord P α))
      (s : NbxState P α),
      (∀ i, traffic (v.src i) = encodeRole v (out i)) ∧
      Reachable (NbxStep traffic tag) (initNbxState traffic tag) s ∧ allDone s ∧
      ∀ d : Fin D, tr.exchange epoch out d = readSlots v s.receivedSlots d

theorem NbxBacked.oracle {tr : MpiTransport} (h : NbxBacked tr) :
    OracleEquivalentTransport tr := by
  intro S D α epoch out valid d
  obtain ⟨_, _, v, _, _, packed, reach, done, read⟩ := h epoch out valid (by have := d.isLt; omega)
  exact (read d).trans (terminal_delivery v out valid packed reach done d)

/-- Executable projection of sparse buckets in peer-source order. -/
def slotTransport : MpiTransport where
  exchange := fun {S D} {_} _ out =>
    readSlots (forward S D) (fun d i => byDestination (packPair out (fun _ : Fin D => []) i) d)

theorem slotTransport_backed : NbxBacked slotTransport := by
  intro S D α _ out _ hd
  let traffic := packPair out (fun _ : Fin D => [])
  have ht := nbxStep_satisfies_transport_hypotheses traffic 0
  obtain ⟨s, reach, done⟩ := nbx_terminates (by omega) ht (.refl _)
  refine ⟨_, _, forward S D, traffic, s, ?_, reach, done, ?_⟩
  · intro i; simp [traffic, packPair, forward]
  · intro d
    have slots : s.receivedSlots = fun dst src => byDestination (traffic src) dst :=
      funext fun dst => funext fun src => nbx_terminal_slots_exact ht reach done src dst
    rw [slots]
    rfl

/-- Discharge the transport field of placement invariance from NBX execution evidence. -/
theorem placement_of_nbx {K M : Nat} {sig : CoupledSignature K M} {pl : MpiPlacement K}
    {lrt : LocalRuntime sig} {srt : SplitMpiRuntime sig pl}
    (steps : DeterministicDistSteps lrt srt) (ports : CanonicalInterfaceReduction lrt srt)
    (transport : NbxBacked srt.transport) : PlacementInvarianceHyp lrt srt :=
  ⟨steps, ports, transport.oracle⟩

end GrassProof.Placement
