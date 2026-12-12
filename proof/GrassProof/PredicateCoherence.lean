import GrassProof.Coherence

namespace GrassProof.PredicateCoherence

open Coherence

inductive Predicate where
  | inState
  | onEnterState
  | inStage
  | onEnterStage
  | firstStageOnly
  deriving Repr

structure Slots where
  registry : ResId
  currentState : ResId
  manager : ResId

def Predicate.resource (slots : Slots) : Predicate → ResId
  | .inState | .onEnterState => slots.currentState
  | .inStage | .onEnterStage | .firstStageOnly => slots.manager

def Predicate.condition (p : Predicate) (slots : Slots) : ConditionSpec :=
  .ofCohIndex slots.registry [⟨p.resource slots, .Read⟩]

/-- Activity means matching the target state, matching the stage name, or having index zero. -/
def Predicate.test (p : Predicate) (wasActive active : Bool) : Bool :=
  match p with
  | .onEnterState | .onEnterStage => active && !wasActive
  | _ => active

structure Result where
  registry : CoherenceRegistry
  events : List TraceEvent
  active : Bool
  passed : Bool

/-- A bridge copies the device's activity bit to the host on download. -/
def evaluate (p : Predicate) (slots : Slots) (reg : CoherenceRegistry)
    (wasActive host device : Bool) : Result :=
  let (next, events) := evalConditionStep reg (p.condition slots)
  let active := if TraceEvent.download (p.resource slots) ∈ events then device else host
  ⟨next, events, active, p.test wasActive active⟩

theorem dirty_read (p : Predicate) (slots : Slots) (reg : CoherenceRegistry)
    (wasActive host device : Bool) (n : Nat)
    (distinct : p.resource slots ≠ slots.registry)
    (dirty : reg.mirrors (p.resource slots) = some ⟨.DeviceDirty, n⟩) :
    let r := p.resource slots
    let result := evaluate p slots reg wasActive host device
    result.events = [.download r, .condObserve r .Read .Coherent false] ∧
    result.registry.mirrors r = some ⟨.Coherent, n + 1⟩ ∧
    result.active = device ∧ result.passed = p.test wasActive device ∧
    ∀ other, other ≠ r → result.registry.mirrors other = reg.mirrors other := by
  simp [evaluate, Predicate.condition, ConditionSpec.ofCohIndex, isSelfManaged, distinct,
    evalConditionStep, ensureCoherent, ensureCoherentLoop, ensureCoherentAccess, dirty,
    observeAccesses, CoherenceRegistry.state, markWrites, markWritesLoop, markWritesAccess]
  intro other h
  simp [h]

theorem clean_read (p : Predicate) (slots : Slots) (reg : CoherenceRegistry)
    (wasActive host device : Bool) (entry : MirrorEntry)
    (distinct : p.resource slots ≠ slots.registry)
    (registered : reg.mirrors (p.resource slots) = some entry)
    (clean : entry.state ≠ .DeviceDirty) :
    let result := evaluate p slots reg wasActive host device
    result.events = [.condObserve (p.resource slots) .Read entry.state false] ∧
    result.registry = reg ∧ result.active = host ∧ result.passed = p.test wasActive host := by
  simp [evaluate, Predicate.condition, ConditionSpec.ofCohIndex, isSelfManaged, distinct,
    evalConditionStep, ensureCoherent, ensureCoherentLoop, ensureCoherentAccess, registered, clean,
    observeAccesses, CoherenceRegistry.state, markWrites, markWritesLoop, markWritesAccess]

end GrassProof.PredicateCoherence
