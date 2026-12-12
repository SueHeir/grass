import GrassProof.NbxPlacement

namespace GrassProof.Oscillator
open Placement

structure Params where
  stiffness : Float
  damping : Float
  coupling : Float
  mass : Float
  dt : Float

structure State where
  x : Float
  v : Float
  peer : Float

/-- Semi-implicit Euler in the operation order of oscillator_demo::integrate. -/
def integrate (p : Params) (s : State) : State :=
  let a := (-p.stiffness * s.x - p.damping * s.v - p.coupling * (s.x - s.peer)) / p.mass
  let v := s.v + a * p.dt
  { s with v, x := s.x + v * p.dt }

def receive (peer : Float) (s : State) : State := { s with peer }

/-- The logical ensemble is the concatenation of contiguous rank shards. -/
def assemble {n : Nat} (d : Fin n → List State) := (List.finRange n).flatMap d

def pack (xs : List State) : List (RoutedPayload Float) :=
  xs.map fun s => ⟨0, 0, s.x⟩

def collect (xs : List (ReceivedPayload Float)) := xs.map ReceivedPayload.payload

/-- Preserve input order and multiplicity, not just set membership or a checksum. -/
theorem ordered_inputs {n : Nat} (d : Fin n → List State) :
    collect (oracleRoutedExchange (fun r => pack (d r)) (0 : Fin 1)) =
      (assemble d).map State.x := by
  unfold collect oracleRoutedExchange assemble
  rw [List.map_flatMap, List.map_flatMap]
  congr 1
  funext r
  dsimp only
  generalize d r = xs
  induction xs with
  | nil => rfl
  | cons x xs ih =>
    change x.x :: _ = x.x :: _
    exact congrArg (List.cons x.x) ih

/-- No associativity, commutativity or exact-arithmetic premise is needed. -/
theorem ordered_reduction {n : Nat} (d : Fin n → List State) {β : Type}
    (reduce : List Float → β) :
    reduce (collect (oracleRoutedExchange (fun r => pack (d r)) (0 : Fin 1))) =
      reduce ((assemble d).map State.x) := congrArg reduce (ordered_inputs d)

def positionSum : List Float → Float
  | [] => 0
  | x :: xs => xs.foldl (· + ·) x

theorem singleton_position (x : Float) : positionSum [x] = x := rfl

abbrev signature : CoupledSignature 2 2 :=
  { SolverState := fun _ => List State, PortVal := fun _ => Float }

def serial (p : Fin 2 → Params) : LocalRuntime signature where
  stepOp k _ := List.map (integrate (p k))
  seamSegments k _ := [List.map (integrate (p k))]
  exposeOp _ _ _ xs := some (positionSum (xs.map State.x))
  consumeOp _ _ _ xs peer := xs.map (receive peer)
  updatePortOp _ _ := id
  transferPortOp _ _ _ src _ := src
  donePred _ _ := false

def distributed (p : Fin 2 → Params) (pl : MpiPlacement 2) :
    SplitMpiRuntime signature pl where
  RankState _ := List State
  Contrib _ := Float
  reassemble _ := assemble
  distStepOp k _ d r := (d r).map (integrate (p k))
  distSeamSegments k _ := [fun d r => (d r).map (integrate (p k))]
  packExpose _ _ _ _ := pack
  reducePort _ _ xs := some (positionSum (collect xs))
  distConsumeOp _ _ _ d peer r := (d r).map (receive peer)
  updatePortOp _ _ := id
  transferPortOp _ _ _ src _ := src
  transport := slotTransport
  splitDonePred _ _ _ _ := false

private theorem map_shards {n : Nat} (d : Fin n → List State) (f : State → State) :
    assemble (fun r => (d r).map f) = (assemble d).map f := by
  unfold assemble
  rw [List.map_flatMap]

/-- Concrete discharge of step, seam, reduction, consumption and NBX obligations. -/
theorem oscillator_hyp (p : Fin 2 → Params) (pl : MpiPlacement 2) :
    PlacementInvarianceHyp (serial p) (distributed p pl) := by
  apply placement_of_nbx _ _ slotTransport_backed
  · constructor
    · intro k _ d
      exact map_shards d (integrate (p k))
    · intro k _ idx d
      cases idx with
      | zero => exact map_shards d (integrate (p k))
      | succ i => rfl
  · constructor
    · intro k m op d r x hx
      change x ∈ pack (d r) at hx
      obtain ⟨s, _, rfl⟩ := List.mem_map.mp hx
      exact Nat.zero_lt_one
    · intro k _ _ d
      exact congrArg some (ordered_reduction d positionSum)
    · intro k _ _ d peer
      exact map_shards d (receive peer)
    · intros; rfl
    · intros; rfl
    · intros; rfl

/-- Tick both ensembles before exchanging and consuming their new positions. -/
def coupled : CouplingProgram 2 2 :=
  .ofList [.tick 0 0, .tick 1 0, .expose 0 0 0, .expose 1 1 0, .consume 0 1 0, .consume 1 0 0]

/-- One exchange observes both new ensembles, never a just-updated peer during integration. -/
theorem simultaneous (p : Fin 2 → Params) (c : CoupledConfig signature) :
    let a := (c.solvers 0).map (integrate (p 0))
    let b := (c.solvers 1).map (integrate (p 1))
    let xa := positionSum (a.map State.x)
    let xb := positionSum (b.map State.x)
    let next := execLocal (serial p) coupled c
    next.solvers 0 = a.map (receive xb) ∧ next.solvers 1 = b.map (receive xa) ∧
      next.ports 0 = some xa ∧ next.ports 1 = some xb := by
  exact ⟨rfl, rfl, rfl, rfl⟩

/-- Every projected state, including both ports, agrees at every coupling step. -/
theorem trajectory (p : Fin 2 → Params) (pl : MpiPlacement 2)
    (start : SplitConfig (distributed p pl)) (steps : Nat) :
    (splitTrajectory (distributed p pl) coupled start steps).map (projectConfig (distributed p pl)) =
      localTrajectory (serial p) coupled (projectConfig (distributed p pl) start) steps :=
  placement_invariance_trajectory _ _ (oscillator_hyp p pl) coupled start _ rfl steps

/-- Changing shard boundaries or rank counts is invisible if logical order is unchanged. -/
theorem repartition (p : Fin 2 → Params) {a b : MpiPlacement 2}
    (sa : SplitConfig (distributed p a)) (sb : SplitConfig (distributed p b))
    (same : projectConfig (distributed p a) sa = projectConfig (distributed p b) sb)
    (steps : Nat) :
    (splitTrajectory (distributed p a) coupled sa steps).map (projectConfig (distributed p a)) =
    (splitTrajectory (distributed p b) coupled sb steps).map (projectConfig (distributed p b)) := by
  rw [trajectory, trajectory, same]

end GrassProof.Oscillator
