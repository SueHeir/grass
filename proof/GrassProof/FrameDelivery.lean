/-!
GRRT v1, after transport. Bytes are little-endian; a destination is kept as
its unsigned bit pattern until validation (role sizes are positive i32).
The slice is assumed addressable, and successful allocation is assumed for
the success direction. No claim about MPI progress or Rust compilation.
-/
namespace GrassProof.FrameDelivery

abbrev Bytes := List UInt8

def word (bs : Bytes) : Nat :=
  bs.foldr (fun b acc => b.toNat + 256 * acc) 0

def field (bs : Bytes) (offset width : Nat) : Nat :=
  word ((bs.drop offset).take width)

structure Record where
  dst : Nat
  id : Nat
  payload : Bytes
  deriving Repr, DecidableEq

def record (bs : Bytes) : Record :=
  ⟨field bs 0 4, field bs 4 8, (bs.drop 20).take (field bs 12 8)⟩

def fits (limit : Nat) (bs : Bytes) : Prop :=
  20 ≤ bs.length ∧ field bs 12 8 ≤ limit ∧ 20 + field bs 12 8 ≤ bs.length

instance (limit : Nat) (bs : Bytes) : Decidable (fits limit bs) := by
  unfold fits
  infer_instance

def rest (bs : Bytes) := bs.drop (20 + field bs 12 8)

def body (limit : Nat) : Nat → Bytes → Option (List Record)
  | 0, bs => if bs.isEmpty then some [] else none
  | n+1, bs =>
    if fits limit bs then
      (body limit n (rest bs)).map (record bs :: ·)
    else none

/-- Exact consumption; no trailing bytes, and every declared payload fits. -/
inductive Layout (limit : Nat) : Bytes → List Record → Prop where
  | empty : Layout limit [] []
  | next {bs rs} : fits limit bs → Layout limit (rest bs) rs →
      Layout limit bs (record bs :: rs)

theorem layout_bounds {m bs rs} (h : Layout m bs rs) :
    rs.length * 20 ≤ bs.length ∧ body m rs.length bs = some rs := by
  induction h with
  | empty => exact ⟨Nat.le_refl _, rfl⟩
  | @next bs rs fit _ ih =>
    constructor
    · have h := ih.1
      simp only [rest, List.length_drop] at h
      have := fit.1
      simp only [List.length_cons]
      omega
    · simp [body, fit, ih.2]

theorem body_sound {m bs n rs} (h : body m n bs = some rs) :
    n = rs.length ∧ Layout m bs rs := by
  induction n generalizing bs rs with
  | zero =>
    cases bs <;> simp [body] at h
    subst rs
    exact ⟨rfl, .empty⟩
  | succ n ih =>
    by_cases fit : fits m bs
    · simp [body, fit] at h
      obtain ⟨tail, ht, rfl⟩ := h
      obtain ⟨hn, hl⟩ := ih ht
      exact ⟨by simp [hn], .next fit hl⟩
    · simp [body, fit] at h

def magic : Bytes := [71, 82, 82, 84, 1]

inductive Failure where
  | malformed
  | epoch (actual : Nat)
  | destination (bits : Nat)
  deriving Repr, DecidableEq

def decode (m epoch : Nat) (bs : Bytes) : Except Failure (List Record) :=
  if bs.take 5 ≠ magic ∨ bs.length < 13 then .error .malformed
  else if field bs 5 8 ≠ epoch then .error (.epoch (field bs 5 8))
  else if 21 ≤ bs.length ∧ field bs 13 8 ≤ m ∧ field bs 13 8 ≤ (bs.drop 21).length / 20 then
    match body m (field bs 13 8) (bs.drop 21) with
    | some rs => .ok rs
    | none => .error .malformed
  else .error .malformed

def Valid (m epoch : Nat) (bs : Bytes) (rs : List Record) : Prop :=
  bs.take 5 = magic ∧ 21 ≤ bs.length ∧ field bs 5 8 = epoch ∧
  field bs 13 8 = rs.length ∧ rs.length ≤ m ∧ Layout m (bs.drop 21) rs

theorem decode_iff {m e bs rs} : decode m e bs = .ok rs ↔ Valid m e bs rs := by
  constructor
  · unfold decode
    split
    · intro h; contradiction
    next hh =>
      split
      · intro h; contradiction
      next he =>
        split
        next hc =>
          split
          next ht =>
            intro h
            cases h
            obtain ⟨hn, hl⟩ := body_sound ht
            exact ⟨by simp at hh; exact hh.1, hc.1, by simpa using he, hn,
              hn ▸ hc.2.1, hl⟩
          · intro h; contradiction
        · intro h; contradiction
  · rintro ⟨hm, hs, he, hn, hl, layout⟩
    obtain ⟨hb, hd⟩ := layout_bounds layout
    have bound : rs.length ≤ (bs.drop 21).length / 20 := by omega
    have h13 : ¬bs.length < 13 := by omega
    simp only [List.length_drop] at bound
    simp [decode, hm, h13, he, hn, hs, hl, bound, hd]

/-- Validate destinations only after the entire frame has decoded. -/
def checked (m e size : Nat) (bs : Bytes) : Except Failure (List Record) :=
  match decode m e bs with
  | .error err => .error err
  | .ok rs =>
    match rs.find? (fun r => r.dst ≥ size) with
    | some r => .error (.destination r.dst)
    | none => .ok rs

theorem valid_bounds {m e bs rs} (h : Valid m e bs rs) :
    field bs 13 8 ≤ m ∧ field bs 13 8 ≤ (bs.length - 21) / 20 := by
  obtain ⟨_, _, _, hn, hm, hl⟩ := h
  have hb := (layout_bounds hl).1
  simp only [List.length_drop] at hb
  omega

/-- With an addressable slice, a fitting header and payload cannot wrap the cursor. -/
theorem cursor_bound {m bs start} (h : fits m bs) (addr : start + bs.length ≤ m) :
    field bs 12 8 ≤ m ∧ start + 20 + field bs 12 8 ≤ m := by
  unfold fits at h
  omega

end GrassProof.FrameDelivery
