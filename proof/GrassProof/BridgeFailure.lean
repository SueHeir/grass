namespace GrassProof.BridgeFailure

abbrev Frame := List UInt8

inductive Outcome where
  | ok (shards : List Frame)
  | malformed
  | count (expected actual : Nat)
  deriving Repr, DecidableEq

def Outcome.failed : Outcome → Bool
  | .ok _ => false
  | _ => true

private def readWord (frame : Frame) : Option (Nat × Frame) := do
  guard (frame.length ≥ 8)
  let word := (frame.take 8).foldr (fun byte n => byte.toNat + 256 * n) 0
  return (word, frame.drop 8)

private def readShards : Nat → Frame → Option (List Frame)
  | 0, frame => if frame.isEmpty then some [] else none
  | n + 1, frame => do
    let (len, bytes) ← readWord frame
    guard (len ≤ bytes.length)
    let rest ← readShards n (bytes.drop len)
    return bytes.take len :: rest

def decode (expected : Nat) (frame : Frame) : Outcome :=
  match readWord frame with
  | none => .malformed
  | some (count, bytes) =>
    if count ≠ expected then .count expected count
    else match readShards count bytes with
      | none => .malformed
      | some shards => .ok shards

inductive Order where
  | forwardFirst
  | validateFirst

/-- Frames sent to waiting ranks in destination order after the root-to-root transfer. -/
def fanout (order : Order) (expected workers : Nat) (frame : Frame) : List Frame :=
  match order with
  | .forwardFirst => List.replicate workers frame
  | .validateFirst =>
    if (decode expected frame).failed then [] else List.replicate workers frame

/-- Reliable in-order delivery; a missing send leaves a receive pending. -/
def receive (expected : Nat) : Nat → List Frame → Option (List Outcome)
  | 0, _ => some []
  | _ + 1, [] => none
  | n + 1, frame :: rest => do
    let others ← receive expected n rest
    return decode expected frame :: others

/-- The other role has entered MAX; this role enters only when every exchange returns. -/
def agree (order : Order) (expected workers : Nat) (frame : Frame) (peerFailed : Bool) :
    Option (List Outcome × Bool) := do
  let sent := fanout order expected workers frame
  let others ← receive expected workers sent
  let role := decode expected frame :: others
  return (role, peerFailed || role.any Outcome.failed)

theorem receive_all (expected workers : Nat) (frame : Frame) :
    receive expected workers (List.replicate workers frame) =
      some (List.replicate workers (decode expected frame)) := by
  induction workers with
  | zero => rfl
  | succ n ih => simp [List.replicate_succ, receive, ih]

theorem forward_first_agrees (expected workers : Nat) (frame : Frame) (peerFailed : Bool) :
    agree .forwardFirst expected workers frame peerFailed =
      some (List.replicate (workers + 1) (decode expected frame),
        peerFailed || (decode expected frame).failed) := by
  unfold agree
  simp only [fanout, receive_all, List.replicate_succ]
  cases h : (decode expected frame).failed <;> simp [h]

theorem validate_first_blocks (expected workers : Nat) (frame : Frame) (peerFailed : Bool)
    (bad : (decode expected frame).failed = true) :
    agree .validateFirst expected (workers + 1) frame peerFailed = none := by
  simp [agree, fanout, bad, receive]

end GrassProof.BridgeFailure
