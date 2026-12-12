import GrassProof.StatefulSchedule

open GrassProof.Schedule GrassProof.StatefulSchedule

private structure Memory where
  calls : Char → Nat := fun _ => 0
  log : String := ""

private def effects (a b u : Nat) : Effects Memory Char Char where
  phase p s := { s with log := s.log.push p }
  check g s :=
    let mask := if g == 'x' then a else if g == 'y' then b else u
    let count := s.calls g
    let result := mask.testBit (count % 2)
    let next := { calls := fun key => if key == g then count+1 else s.calls key
                  log := (s.log.push g).push (if result then '1' else '0') : Memory }
    (next, result)

private def program (limit : Nat) : Program Char Char :=
  let pick := Program.choice 'x' (.seq (.seam "left") (.phase 'A'))
    (.choice 'y' (.seq (.seam "right") (.phase 'B')) .skip)
  let body := Program.seq pick (.seq (.phase 'C') (.seam "body"))
  let rollback := Program.seq (.seam "undo") (.seq (.phase 'R') (.seam "restored"))
  .repeatUntil body 'u' limit rollback

private def observe (e : Effects Memory Char Char) (node : Node Memory Char Char) :
    Nat → ExecutionState → Memory × Bool → IO (List String × (Memory × Bool))
  | 0, _, _ => throw (IO.userError "exceeded yield bound")
  | n+1, cursor, s => do
    match advanceNode (semantics e) node cursor s with
    | .yielded id c t _ =>
      let (rest, final) ← observe e node n c t
      return ((id ++ "=" ++ t.1.log) :: rest, final)
    | .complete t _ => return (["done=" ++ t.1.log], t)
    | _ => throw (IO.userError "unexpected schedule outcome")

def main : IO Unit := do
  for id in [0:256] do
    let e := effects (id % 4) (id / 4 % 4) (id / 16 % 4)
    let p := program (id / 64)
    let node := lower p
    let mut s : Memory × Bool := ({}, false)
    let mut steps := []
    for _ in [0:2] do
      let (stops, final) ← observe e node (maxYields node + 1) .notStarted s
      let .complete direct _ := run e p s | throw (IO.userError "expected completion")
      unless direct.1.log == final.1.log do throw (IO.userError "trace mismatch")
      steps := steps ++ [String.intercalate ";" stops]
      s := final
    IO.println s!"{id}|{String.intercalate "|" steps}"
