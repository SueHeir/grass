import GrassProof.Oscillator

open GrassProof.Placement GrassProof.Oscillator

private def params (_ : Fin 2) : Params := ⟨1.0, 0.0, 0.2, 1.0, 0.0025⟩

private def initial (ensemble : Bool) : CoupledConfig signature where
  solvers k :=
    if k == 0 then
      if ensemble then
        [⟨18014398509481984.0, 0, -0.5⟩, ⟨-18014398509481984.0, 0, -0.5⟩, ⟨1, 0, -0.5⟩]
      else [⟨1, 0, -0.5⟩]
    else
      if ensemble then
        [⟨-0.5, 0, 1⟩, ⟨-0.5, 0, 1⟩, ⟨0.25, 0.5, 1⟩, ⟨0.25, -0.5, 1⟩, ⟨0, 0, 1⟩]
      else [⟨-0.5, 0, 1⟩]
  ports := PortStore.empty signature
  snapshots := SnapshotStore.empty signature

private def bits (s : State) : String := s!"{s.x.toBits},{s.v.toBits},{s.peer.toBits}"

def main : IO Unit := do
  for ensemble in [false, true] do
    let states := localTrajectory (serial params) coupled (initial ensemble) 40
    for (c, step) in states.zipIdx do
      for k in List.finRange 2 do
        let name := if ensemble then "ensemble" else "pair"
        let role := if k == 0 then "a" else "b"
        let data := String.intercalate ";" ((c.solvers k).map bits)
        IO.println s!"{name}:{role}:{step}|{data}"
