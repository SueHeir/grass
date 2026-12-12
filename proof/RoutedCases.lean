import GrassProof.NbxPlacement

open GrassProof.Placement

abbrev Bytes := Nat × Nat

private def plan (caseId side src : Nat) (size : Nat) : List (RoutedPayload Bytes) :=
  let dst := (src + caseId) % size
  let byte := 40 * side + 10 * src + caseId
  match caseId with
  | 0 => []
  | 1 => if side = 0 ∧ src = 1 then [⟨size - 1, 99, (255, 262144)⟩] else []
  | 2 => [⟨0, 3, (byte, 2)⟩, ⟨0, 3, (byte+1, 1)⟩, ⟨0, 3, (byte, 2)⟩]
  | 3 => (List.range size).reverse.map fun d => ⟨d, src, (byte+d, d+1)⟩
  | 4 => if src = 0 then [] else [⟨dst, 0, (0, 0)⟩]
  | 5 => [⟨dst, 9, (byte, 7)⟩, ⟨(dst+1)%size, 8, (byte, 1)⟩, ⟨dst, 7, (byte, 3)⟩]
  | _ => if side = 1 then [⟨0, 1, (byte, 17)⟩] else []

private def record (rank id : Nat) (bytes : Bytes) : String :=
  s!"{rank},{id},{bytes.1},{bytes.2}"

private def emit (c side : Nat) (s d : Nat) : IO Unit := do
  for i in List.finRange s do
    let out := plan c side i.val d
    let peer := fun r : Fin d => plan c (1-side) r.val s
    let incoming := slotTransport.exchange c peer i
    let sent := out.map fun x => record x.destination x.entityId x.payload
    let got := incoming.map fun x => record x.source x.entityId x.payload
    IO.println s!"{c}:{side}:{i.val}|{String.intercalate ";" sent}|{String.intercalate ";" got}"

def main : IO Unit := do
  for c in [0:7] do
    emit c 0 2 3
    emit c 1 3 2
