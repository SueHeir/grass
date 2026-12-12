namespace GrassProof

/-- One opted-in resource. Rust's clone must preserve its value independently of
later mutations; shared interior mutability need not satisfy this assumption.
This models neither other resources nor persistent restart. -/
structure Snapshot (α : Type) where
  live : α
  saved : Option α
  deriving Repr, DecidableEq

namespace Snapshot
variable {α : Type}

def save (s : Snapshot α) : Snapshot α := ⟨s.live, some s.live⟩

def clear (s : Snapshot α) : Snapshot α := ⟨s.live, none⟩

def restore (s : Snapshot α) : Snapshot α :=
  match s.saved with
  | none => s
  | some v => ⟨v, none⟩

theorem save_overwrites (x : α) (old : Option α) :
    save ⟨x, old⟩ = ⟨x, some x⟩ := rfl

theorem restore_empty (x : α) : restore ⟨x, none⟩ = ⟨x, none⟩ := rfl

theorem restore_consumes (x v : α) :
    restore ⟨x, some v⟩ = ⟨v, none⟩ := rfl

/-- An intervening write cannot be undone by reusing a consumed save. -/
theorem restore_once (s : Snapshot α) (x : α) :
    restore { restore s with live := x } = ⟨x, none⟩ := by
  obtain ⟨_, _ | _⟩ := s <;> rfl

theorem clear_discards (s : Snapshot α) :
    clear s = ⟨s.live, none⟩ ∧ restore (clear s) = clear s := ⟨rfl, rfl⟩

end Snapshot
end GrassProof
