import GrassProof.Dispatch

open GrassProof.Dispatch

private def plans : Nat → List String
  | 0 => [""]
  | n + 1 => (plans n).flatMap fun prior =>
      ["1", "2", "3", "S", "A"].filterMap fun key =>
        let plan := prior ++ key
        if plan.contains 'S' && plan.toList.any Char.isDigit then none else some plan

private def entries : List (Entry Char) :=
  [⟨"first", 'S', 0⟩, ⟨"second", 'S', 1⟩, ⟨"B", 'S', 1⟩, ⟨"third", 'S', 2⟩, ⟨"A", 'A', 0⟩]

private def selector : Char → Selector Char
  | '1' => ⟨'S', some 0⟩
  | '2' => ⟨'S', some 1⟩
  | '3' => ⟨'S', some 2⟩
  | key => ⟨key, none⟩

private def events (key : Char) : String :=
  let ids := expand entries selects [selector key]
  String.intercalate " " (ids.map fun i => (entries.map Entry.name)[i]!)

def main : IO Unit := do
  for plan in [1, 2, 3].flatMap plans do
    IO.println (plan ++ ":" ++ String.intercalate ";" (plan.toList.map events))
