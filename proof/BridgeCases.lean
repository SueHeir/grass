import GrassProof.BridgeFailure

open GrassProof.BridgeFailure

private def word (n : Nat) : Frame :=
  (List.range 8).map fun i => UInt8.ofNat (n / 256 ^ i)

private def shard (len : Nat) (bytes : Frame) : Frame :=
  word 1 ++ word len ++ bytes

private def frames : List Frame :=
  [shard 2 [7, 9], shard 2 [7], [], List.replicate 7 1, word 1,
   shard (2 ^ 64 - 1) [], shard 0 [7], word 0, word 2, shard 0 []]

private def describe : Outcome → String
  | .ok shards => s!"ok {shards}"
  | .malformed => "malformed"
  | .count expected actual => s!"count {expected} {actual}"

def main : IO Unit := do
  for frame in frames do
    match agree .forwardFirst 1 2 frame false with
    | none => IO.println s!"{frame} => blocked"
    | some (role, failed) =>
      let ranks := role.map fun outcome => s!"{describe outcome}:{failed}"
      IO.println s!"{frame} => {String.intercalate "|" ranks}|{failed}"
