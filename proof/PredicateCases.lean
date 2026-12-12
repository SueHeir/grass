import GrassProof.PredicateCoherence

open GrassProof.Coherence GrassProof.PredicateCoherence

private def slots : Slots := ⟨0, 1, 2⟩

private def plans : Nat → List String
  | 0 => [""]
  | n + 1 => (plans n).flatMap fun prior => [".", "0", "1"].map (prior ++ ·)

private def mirror (reg : CoherenceRegistry) (r : ResId) : String :=
  let state := match reg.state r with
    | some .Coherent => "Coherent"
    | some .DeviceDirty => "DeviceDirty"
    | some .HostDirty => "HostDirty"
    | none => "None"
  s!"{state},{reg.syncs r}"

private def observations (p : Predicate) (initial : Bool) (plan : String) : List String := Id.run do
  let r := p.resource slots
  let other := if r == slots.currentState then slots.manager else slots.currentState
  let mut reg := ((CoherenceRegistry.empty.register r).register other).markDeviceDirty other
  let mut host := initial
  let mut wasActive := false
  let mut results := []
  for action in plan.toList do
    if action != '.' then reg := reg.markDeviceDirty r
    let result := evaluate p slots reg wasActive host (action == '1')
    reg := result.registry
    host := result.active
    wasActive := result.active
    results := s!"{result.passed},{mirror reg 1},{mirror reg 2}" :: results
  return results.reverse

def main : IO Unit := do
  let predicates : List (String × Predicate) := [
    ("in_state", .inState), ("on_enter_state", .onEnterState),
    ("in_stage", .inStage), ("on_enter_stage", .onEnterStage),
    ("first_stage_only", .firstStageOnly)]
  for (name, p) in predicates do
    for initial in [false, true] do
      for plan in plans 4 do
        let steps := observations p initial plan
        IO.println s!"{name} {initial} {plan}:{String.intercalate ";" steps}"
