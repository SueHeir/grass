import GrassProof.TopoLabels

open GrassProof.TopoLabels GrassProof.TopoSort

private abbrev Constraints := String × String

private def graph (n mask : Nat) (after : Bool) : List Constraints :=
  (List.range n).map fun i =>
    let keys := String.join ((List.range n).filterMap fun j =>
      if mask.testBit (i * n + j) then some (toString j) else none)
    if after then ("", keys) else (keys, "")

private def emit (rows : List Constraints) : IO Unit := do
  let group := fun i : Fin rows.length =>
    let (bs, as) := rows[i]
    Entry.mk "n" (some (toString i.val)) (bs.toList.map String.singleton) (as.toList.map String.singleton)
  let input := String.intercalate ";" (rows.map fun (bs, as) => bs ++ "," ++ as)
  let result := match topoSort (adjacency group) with
    | none => "cycle"
    | some order => String.join (order.map fun i => toString i.val)
  IO.println (input ++ ":" ++ result)

def main : IO Unit := do
  for n in [1, 2, 3] do
    for mask in [:2 ^ (n * n)] do
      emit (graph n mask false)
      if mask != 0 then emit (graph n mask true)
  for rows in [
    [("x", "x")],
    [("", "n")],
    [("n", ""), ("", "")],
    [("", "n"), ("", "")],
    [("21", ""), ("", ""), ("", "")],
    [("112", ""), ("", ""), ("", "")],
    [("12", ""), ("", "0"), ("", "")],
    [("", "2"), ("", ""), ("1", "")]] do
    emit rows
