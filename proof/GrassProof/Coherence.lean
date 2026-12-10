namespace GrassProof.Coherence

/-!
# Host–Device Coherence Formalization (`GrassProof.Coherence`)

Machine-checked formalization of `crates/grass_scheduler/src/coherence.rs`
(`MirrorState`, `CoherenceRegistry`, `ensure_coherent`, `mark_writes`,
`mark_device_dirty`, `take_host_dirty`) and `crates/grass_scheduler/src/param/mod.rs`
(`run_with_coherence`, `ConditionalSystem`, `SystemGroup`).

Proves over unbounded execution traces:
1. **Host-read/write safety**: no non-self-managed host reader, writer, or condition
   predicate ever observes a resource while its mirror is `DeviceDirty` without an
   immediately preceding download transition.
2. **Dirty-flag exactness**: `takeHostDirty` returns `true` iff at least one
   non-self-managed host writer executed since the previous sync/reset.
3. **Skipped-conditional non-interference**: a `ConditionalSystem` whose predicate
   evaluates `false` triggers zero downloads and zero `HostDirty` transitions for its
   guarded system.
4. **Self-managed producer invariance**: a self-managed GPU producer never triggers
   auto-download or flips `HostDirty`.
-/

/-- Scheduler resource slot index (`usize` in `grass_scheduler`). -/
abbrev ResId := Nat

/-- Coherence state of a single host-device mirror (`coherence.rs:MirrorState`). -/
inductive MirrorState where
  | Coherent
  | HostDirty
  | DeviceDirty
  deriving DecidableEq, Repr

/-- Resource access mode (`param/mod.rs:AccessKind`, non-`None` variants). -/
inductive AccessMode where
  | Read
  | Write
  deriving DecidableEq, Repr

/-- A single `(resource_index, AccessKind)` entry in a system or condition's access list. -/
structure ResourceAccess where
  res : ResId
  mode : AccessMode
  deriving DecidableEq, Repr

/-- Specification of a run condition or loop condition (`param/mod.rs:Condition`). -/
structure ConditionSpec where
  accesses : List ResourceAccess
  selfManaged : Bool := false
  deriving DecidableEq, Repr

/-- Specification of a scheduled system, optionally guarded by a run condition
    (`param/mod.rs:System`, `ConditionalSystem`). -/
structure SystemSpec where
  accesses : List ResourceAccess
  selfManaged : Bool := false
  condition : Option ConditionSpec := none
  deriving DecidableEq, Repr

/-- `coherence.rs:is_self_managed`: a system is self-managed iff it accesses the
    `CoherenceRegistry` resource slot itself. -/
def isSelfManaged (cohIndex : ResId) (accesses : List ResourceAccess) : Bool :=
  accesses.any (fun a => a.res == cohIndex)

/-- Constructs a `SystemSpec` deriving `selfManaged` from `cohIndex`. -/
def SystemSpec.ofCohIndex (cohIndex : ResId) (accesses : List ResourceAccess)
    (condition : Option ConditionSpec := none) : SystemSpec :=
  { accesses := accesses
    selfManaged := isSelfManaged cohIndex accesses
    condition := condition }

/-- Constructs a `ConditionSpec` deriving `selfManaged` from `cohIndex`. -/
def ConditionSpec.ofCohIndex (cohIndex : ResId) (accesses : List ResourceAccess) : ConditionSpec :=
  { accesses := accesses
    selfManaged := isSelfManaged cohIndex accesses }

/-- True iff `accesses` touches resource `r` in either `Read` or `Write` mode. -/
def accessesRes (accesses : List ResourceAccess) (r : ResId) : Bool :=
  accesses.any (fun a => a.res == r)

/-- True iff `accesses` writes to resource `r`. -/
def writesRes (accesses : List ResourceAccess) (r : ResId) : Bool :=
  accesses.any (fun a => a.res == r && a.mode == .Write)

/-- Per-mirror state tracked in `CoherenceRegistry` (`coherence.rs:MirrorEntry`). -/
structure MirrorEntry where
  state : MirrorState
  syncs : Nat
  deriving DecidableEq, Repr

/-- Scheduler resource tracking host-device mirrors (`coherence.rs:CoherenceRegistry`). -/
structure CoherenceRegistry where
  mirrors : ResId → Option MirrorEntry

namespace CoherenceRegistry

/-- Empty registry with no registered mirrors. -/
def empty : CoherenceRegistry :=
  { mirrors := fun _ => none }

/-- Registers or resets a mirror for resource `r` in state `Coherent`. -/
def register (reg : CoherenceRegistry) (r : ResId) : CoherenceRegistry :=
  { mirrors := fun id =>
      if id == r then
        match reg.mirrors id with
        | some m => some { m with state := .Coherent }
        | none => some { state := .Coherent, syncs := 0 }
      else
        reg.mirrors id }

/-- Current coherence state for `r`, if registered (`coherence.rs:state`). -/
def state (reg : CoherenceRegistry) (r : ResId) : Option MirrorState :=
  (reg.mirrors r).map (·.state)

/-- Number of device-to-host syncs forced on `r` (`coherence.rs:syncs`). -/
def syncs (reg : CoherenceRegistry) (r : ResId) : Nat :=
  match reg.mirrors r with
  | some m => m.syncs
  | none => 0

/-- True iff `r` has a registered mirror. -/
def isRegistered (reg : CoherenceRegistry) (r : ResId) : Bool :=
  (reg.mirrors r).isSome

/-- Marks the device copy authoritative for `r` (`coherence.rs:mark_device_dirty`). -/
def markDeviceDirty (reg : CoherenceRegistry) (r : ResId) : CoherenceRegistry :=
  { mirrors := fun id =>
      if id == r then
        (reg.mirrors id).map (fun m => { m with state := .DeviceDirty })
      else
        reg.mirrors id }

/-- Marks `r` coherent (explicit sync point). -/
def markCoherent (reg : CoherenceRegistry) (r : ResId) : CoherenceRegistry :=
  { mirrors := fun id =>
      if id == r then
        (reg.mirrors id).map (fun m => { m with state := .Coherent })
      else
        reg.mirrors id }

/-- Clears `HostDirty` to `Coherent` and returns `true` iff `r` was `HostDirty`
    (`coherence.rs:take_host_dirty`). -/
def takeHostDirty (reg : CoherenceRegistry) (r : ResId) : Bool × CoherenceRegistry :=
  match reg.mirrors r with
  | some m =>
      if m.state == .HostDirty then
        (true, { mirrors := fun id =>
          if id == r then some { m with state := .Coherent } else reg.mirrors id })
      else
        (false, reg)
  | none => (false, reg)

end CoherenceRegistry

/-- Fine-grained observable events emitted during coherence-mediated execution. -/
inductive TraceEvent where
  | download (r : ResId)
  | hostObserve (r : ResId) (mode : AccessMode) (observed : MirrorState) (selfManaged : Bool)
  | condObserve (r : ResId) (mode : AccessMode) (observed : MirrorState) (selfManaged : Bool)
  | markHostDirty (r : ResId)
  | markDeviceDirty (r : ResId)
  | takeHostDirty (r : ResId) (wasDirty : Bool)
  | markCoherent (r : ResId)
  deriving DecidableEq, Repr

/-- Single-access body of `coherence.rs:ensure_coherent`. -/
def ensureCoherentAccess (reg : CoherenceRegistry) (a : ResourceAccess) :
    CoherenceRegistry × List TraceEvent :=
  match reg.mirrors a.res with
  | some m =>
      if m.state == .DeviceDirty then
        let reg' : CoherenceRegistry :=
          { mirrors := fun id =>
              if id == a.res then some { state := .Coherent, syncs := m.syncs + 1 }
              else reg.mirrors id }
        (reg', [.download a.res])
      else
        (reg, [])
  | none => (reg, [])

/-- Left-to-right loop over `accesses` in `coherence.rs:ensure_coherent`. -/
def ensureCoherentLoop (reg : CoherenceRegistry) :
    List ResourceAccess → CoherenceRegistry × List TraceEvent
  | [] => (reg, [])
  | a :: rest =>
      let (reg1, ev1) := ensureCoherentAccess reg a
      let (reg2, ev2) := ensureCoherentLoop reg1 rest
      (reg2, ev1 ++ ev2)

/-- `coherence.rs:ensure_coherent`: skipped if `selfManaged` or `accesses` is empty. -/
def ensureCoherent (reg : CoherenceRegistry) (selfManaged : Bool)
    (accesses : List ResourceAccess) : CoherenceRegistry × List TraceEvent :=
  if selfManaged || accesses.isEmpty then
    (reg, [])
  else
    ensureCoherentLoop reg accesses

/-- Single-access body of `coherence.rs:mark_writes`. -/
def markWritesAccess (reg : CoherenceRegistry) (a : ResourceAccess) :
    CoherenceRegistry × List TraceEvent :=
  if a.mode == .Write then
    match reg.mirrors a.res with
    | some m =>
        let reg' : CoherenceRegistry :=
          { mirrors := fun id =>
              if id == a.res then some { m with state := .HostDirty }
              else reg.mirrors id }
        (reg', [.markHostDirty a.res])
    | none => (reg, [])
  else
    (reg, [])

/-- Left-to-right loop over `accesses` in `coherence.rs:mark_writes`. -/
def markWritesLoop (reg : CoherenceRegistry) :
    List ResourceAccess → CoherenceRegistry × List TraceEvent
  | [] => (reg, [])
  | a :: rest =>
      let (reg1, ev1) := markWritesAccess reg a
      let (reg2, ev2) := markWritesLoop reg1 rest
      (reg2, ev1 ++ ev2)

/-- `coherence.rs:mark_writes`: skipped if `selfManaged` or `accesses` is empty. -/
def markWrites (reg : CoherenceRegistry) (selfManaged : Bool)
    (accesses : List ResourceAccess) : CoherenceRegistry × List TraceEvent :=
  if selfManaged || accesses.isEmpty then
    (reg, [])
  else
    markWritesLoop reg accesses

/-- Observation events emitted when a system or condition body accesses its resources
    against the current registry state `reg`. -/
def observeAccesses (reg : CoherenceRegistry) (selfManaged : Bool) (isCond : Bool) :
    List ResourceAccess → List TraceEvent
  | [] => []
  | a :: rest =>
      let head :=
        match reg.state a.res with
        | some s =>
            if isCond then [.condObserve a.res a.mode s selfManaged]
            else [.hostObserve a.res a.mode s selfManaged]
        | none => []
      head ++ observeAccesses reg selfManaged isCond rest

/-- `param/mod.rs:Condition::evaluate_with_coherence`. -/
def evalConditionStep (reg : CoherenceRegistry) (cond : ConditionSpec) :
    CoherenceRegistry × List TraceEvent :=
  let (reg1, evPre) := ensureCoherent reg cond.selfManaged cond.accesses
  let evObs := observeAccesses reg1 cond.selfManaged true cond.accesses
  let (reg2, evPost) := markWrites reg1 cond.selfManaged cond.accesses
  (reg2, evPre ++ evObs ++ evPost)

/-- Unconditional `param/mod.rs:System::run_with_coherence` body. -/
def runSystemBodyStep (reg : CoherenceRegistry) (sys : SystemSpec) :
    CoherenceRegistry × List TraceEvent :=
  let (reg1, evPre) := ensureCoherent reg sys.selfManaged sys.accesses
  let evObs := observeAccesses reg1 sys.selfManaged false sys.accesses
  let (reg2, evPost) := markWrites reg1 sys.selfManaged sys.accesses
  (reg2, evPre ++ evObs ++ evPost)

/-- `param/mod.rs:System::run_with_coherence` and `ConditionalSystem::run_with_coherence`. -/
def runSystemStep (reg : CoherenceRegistry) (sys : SystemSpec) (condResult : Bool) :
    CoherenceRegistry × List TraceEvent :=
  match sys.condition with
  | none => runSystemBodyStep reg sys
  | some cond =>
      let (reg1, evCond) := evalConditionStep reg cond
      if condResult then
        let (reg2, evSys) := runSystemBodyStep reg1 sys
        (reg2, evCond ++ evSys)
      else
        (reg1, evCond)

/-- Top-level step in an unbounded scheduler/GPU execution trace. -/
inductive TraceStep where
  | runSystem (sys : SystemSpec) (condResult : Bool)
  | evalCondition (cond : ConditionSpec)
  | markDeviceDirty (r : ResId)
  | takeHostDirty (r : ResId)
  | markCoherent (r : ResId)
  deriving DecidableEq, Repr

/-- Single step transition on `CoherenceRegistry`. -/
def execStep (reg : CoherenceRegistry) : TraceStep → CoherenceRegistry × List TraceEvent
  | .runSystem sys condResult => runSystemStep reg sys condResult
  | .evalCondition cond => evalConditionStep reg cond
  | .markDeviceDirty r => (reg.markDeviceDirty r, [.markDeviceDirty r])
  | .takeHostDirty r =>
      let (wasDirty, reg') := reg.takeHostDirty r
      (reg', [.takeHostDirty r wasDirty])
  | .markCoherent r => (reg.markCoherent r, [.markCoherent r])

/-- Unbounded trace execution over an arbitrary finite sequence of steps. -/
def execTrace (reg : CoherenceRegistry) : List TraceStep → CoherenceRegistry × List TraceEvent
  | [] => (reg, [])
  | s :: rest =>
      let (reg1, ev1) := execStep reg s
      let (reg2, ev2) := execTrace reg1 rest
      (reg2, ev1 ++ ev2)

/-- Specification of `param/mod.rs:SystemGroup`. -/
structure SystemGroupSpec where
  innerSystems : List SystemSpec
  loopCondition : Option ConditionSpec := none
  maxIterations : Nat := 1
  deriving DecidableEq, Repr

/-- Expands one iteration of a `SystemGroup` into its `TraceStep` sequence:
    each inner system runs via `run_with_coherence`, followed by the optional
    `loop_condition` via `evaluate_with_coherence`. -/
def expandGroupIteration (grp : SystemGroupSpec) (innerConds : List Bool) : List TraceStep :=
  let sysSteps := (grp.innerSystems.zip innerConds).map (fun (s, b) => TraceStep.runSystem s b)
  match grp.loopCondition with
  | some cond => sysSteps ++ [.evalCondition cond]
  | none => sysSteps

/-- Expands `k` iterations of a `SystemGroup` into a flat `List TraceStep`. -/
def expandGroup (grp : SystemGroupSpec) (iterConds : List (List Bool)) : List TraceStep :=
  (iterConds.take grp.maxIterations).flatMap (expandGroupIteration grp)

/-! ## Pointwise Characterization Lemmas -/

theorem accessesRes_cons (a : ResourceAccess) (rest : List ResourceAccess) (r : ResId) :
    accessesRes (a :: rest) r = ((a.res == r) || accessesRes rest r) := rfl

theorem writesRes_cons (a : ResourceAccess) (rest : List ResourceAccess) (r : ResId) :
    writesRes (a :: rest) r = ((a.res == r && a.mode == .Write) || writesRes rest r) := rfl

theorem ensureCoherentAccess_mirrors (reg : CoherenceRegistry) (a : ResourceAccess) (r : ResId) :
    (ensureCoherentAccess reg a).1.mirrors r =
      if a.res == r then
        match reg.mirrors r with
        | some ⟨.DeviceDirty, k⟩ => some ⟨.Coherent, k + 1⟩
        | other => other
      else
        reg.mirrors r := by
  unfold ensureCoherentAccess
  cases h : reg.mirrors a.res with
  | none =>
      by_cases har : a.res = r
      · subst har; simp [h]
      · simp [beq_iff_eq, har]
  | some m =>
      cases m with
      | mk st k =>
          cases st with
          | Coherent =>
              by_cases har : a.res = r
              · subst har; simp [h]
              · simp [beq_iff_eq, har]
          | HostDirty =>
              by_cases har : a.res = r
              · subst har; simp [h]
              · simp [beq_iff_eq, har]
          | DeviceDirty =>
              by_cases har : a.res = r
              · subst har; simp [h]
              · have hne' : (a.res == r) = false := beq_false_of_ne har
                simp [hne', Ne.symm har]

theorem ensureCoherentLoop_mirrors (reg : CoherenceRegistry) (accesses : List ResourceAccess)
    (r : ResId) :
    (ensureCoherentLoop reg accesses).1.mirrors r =
      if accessesRes accesses r then
        match reg.mirrors r with
        | some ⟨.DeviceDirty, k⟩ => some ⟨.Coherent, k + 1⟩
        | other => other
      else
        reg.mirrors r := by
  induction accesses generalizing reg with
  | nil => simp [ensureCoherentLoop, accessesRes]
  | cons a rest ih =>
      simp only [ensureCoherentLoop, accessesRes_cons]
      rw [ih (ensureCoherentAccess reg a).1]
      rw [ensureCoherentAccess_mirrors]
      by_cases har : a.res == r
      · simp only [har, ↓reduceIte, Bool.true_or]
        cases hrest : accessesRes rest r <;> cases hm : reg.mirrors r with
        | none => simp
        | some m => cases m with | mk st k => cases st <;> simp
      · simp [har]

theorem ensureCoherent_mirrors (reg : CoherenceRegistry) (selfManaged : Bool)
    (accesses : List ResourceAccess) (r : ResId) :
    (ensureCoherent reg selfManaged accesses).1.mirrors r =
      if !selfManaged && accessesRes accesses r then
        match reg.mirrors r with
        | some ⟨.DeviceDirty, k⟩ => some ⟨.Coherent, k + 1⟩
        | other => other
      else
        reg.mirrors r := by
  unfold ensureCoherent
  cases selfManaged with
  | true => simp
  | false =>
      cases accesses with
      | nil => simp [accessesRes]
      | cons a rest =>
          simp only [Bool.false_or, List.isEmpty_cons, Bool.false_eq_true, ↓reduceIte,
            Bool.not_false, Bool.true_and]
          exact ensureCoherentLoop_mirrors reg (a :: rest) r

theorem ensureCoherent_state_ne_deviceDirty (reg : CoherenceRegistry)
    (accesses : List ResourceAccess) (r : ResId) (hacc : accessesRes accesses r = true) :
    (ensureCoherent reg false accesses).1.state r ≠ some .DeviceDirty := by
  unfold CoherenceRegistry.state
  rw [ensureCoherent_mirrors]
  simp only [Bool.not_false, hacc, Bool.and_self, ↓reduceIte]
  cases hm : reg.mirrors r with
  | none => simp
  | some m => cases m with | mk st k => cases st <;> simp

theorem ensureCoherentAccess_download_iff (reg : CoherenceRegistry) (a : ResourceAccess) (r : ResId) :
    TraceEvent.download r ∈ (ensureCoherentAccess reg a).2 ↔
      a.res = r ∧ reg.state r = some .DeviceDirty := by
  unfold ensureCoherentAccess CoherenceRegistry.state
  cases h : reg.mirrors a.res with
  | none =>
      constructor
      · intro hmem; simp at hmem
      · rintro ⟨rfl, hst⟩; simp [h] at hst
  | some m =>
      cases hm : m.state with
      | Coherent =>
          constructor
          · intro hmem; simp [hm] at hmem
          · rintro ⟨rfl, hst⟩; simp [h, hm] at hst
      | HostDirty =>
          constructor
          · intro hmem; simp [hm] at hmem
          · rintro ⟨rfl, hst⟩; simp [h, hm] at hst
      | DeviceDirty =>
          simp only [hm, beq_self_eq_true, ↓reduceIte, List.mem_singleton, TraceEvent.download.injEq]
          constructor
          · intro heq; subst heq; exact ⟨rfl, by simp [h, hm]⟩
          · rintro ⟨rfl, _⟩; rfl

theorem ensureCoherentLoop_download_iff (reg : CoherenceRegistry) (accesses : List ResourceAccess)
    (r : ResId) :
    TraceEvent.download r ∈ (ensureCoherentLoop reg accesses).2 ↔
      accessesRes accesses r = true ∧ reg.state r = some .DeviceDirty := by
  induction accesses generalizing reg with
  | nil => simp [ensureCoherentLoop, accessesRes]
  | cons a rest ih =>
      simp only [ensureCoherentLoop, List.mem_append, accessesRes_cons, Bool.or_eq_true, beq_iff_eq]
      rw [ensureCoherentAccess_download_iff, ih]
      unfold CoherenceRegistry.state
      rw [ensureCoherentAccess_mirrors]
      by_cases har : a.res = r
      · subst har
        simp only [beq_self_eq_true, ↓reduceIte, true_or, true_and]
        cases h : reg.mirrors a.res with
        | none => simp
        | some m =>
            cases m with
            | mk st k => cases st <;> simp
      · have hne : (a.res == r) = false := beq_false_of_ne har
        simp [har, hne]

theorem ensureCoherent_download_iff (reg : CoherenceRegistry) (selfManaged : Bool)
    (accesses : List ResourceAccess) (r : ResId) :
    TraceEvent.download r ∈ (ensureCoherent reg selfManaged accesses).2 ↔
      selfManaged = false ∧ accessesRes accesses r = true ∧ reg.state r = some .DeviceDirty := by
  unfold ensureCoherent
  cases selfManaged with
  | true => simp
  | false =>
      cases accesses with
      | nil => simp [accessesRes]
      | cons a rest =>
          simp only [Bool.false_or, List.isEmpty_cons, Bool.false_eq_true, ↓reduceIte, true_and]
          exact ensureCoherentLoop_download_iff reg (a :: rest) r

theorem ensureCoherentLoop_only_downloads (reg : CoherenceRegistry) (accesses : List ResourceAccess)
    {ev : TraceEvent} (hev : ev ∈ (ensureCoherentLoop reg accesses).2) :
    ∃ r, ev = .download r := by
  induction accesses generalizing reg with
  | nil => simp [ensureCoherentLoop] at hev
  | cons a rest ih =>
      simp only [ensureCoherentLoop, List.mem_append] at hev
      rcases hev with h1 | h2
      · unfold ensureCoherentAccess at h1
        cases h : reg.mirrors a.res with
        | none => simp [h] at h1
        | some m =>
            cases hm : m.state <;> simp [h, hm] at h1
            exact ⟨a.res, h1⟩
      · exact ih _ h2

theorem ensureCoherent_only_downloads (reg : CoherenceRegistry) (selfManaged : Bool)
    (accesses : List ResourceAccess) {ev : TraceEvent}
    (hev : ev ∈ (ensureCoherent reg selfManaged accesses).2) :
    ∃ r, ev = .download r := by
  unfold ensureCoherent at hev
  split at hev
  · simp at hev
  · exact ensureCoherentLoop_only_downloads reg accesses hev

theorem markWritesAccess_mirrors (reg : CoherenceRegistry) (a : ResourceAccess) (r : ResId) :
    (markWritesAccess reg a).1.mirrors r =
      if a.res == r && a.mode == .Write then
        (reg.mirrors r).map (fun m => { m with state := .HostDirty })
      else
        reg.mirrors r := by
  unfold markWritesAccess
  cases hmode : a.mode with
  | Read => simp
  | Write =>
      simp only [beq_self_eq_true, ↓reduceIte, Bool.and_true]
      cases h : reg.mirrors a.res with
      | none =>
          by_cases har : a.res = r
          · subst har; simp [h]
          · simp [beq_iff_eq, har]
      | some m =>
          by_cases har : a.res = r
          · subst har; simp [h]
          · have hne : (r == a.res) = false := beq_false_of_ne (Ne.symm har)
            have hne' : (a.res == r) = false := beq_false_of_ne har
            simp [hne, hne']

theorem markWritesLoop_mirrors (reg : CoherenceRegistry) (accesses : List ResourceAccess)
    (r : ResId) :
    (markWritesLoop reg accesses).1.mirrors r =
      if writesRes accesses r then
        (reg.mirrors r).map (fun m => { m with state := .HostDirty })
      else
        reg.mirrors r := by
  induction accesses generalizing reg with
  | nil => simp [markWritesLoop, writesRes]
  | cons a rest ih =>
      simp only [markWritesLoop, writesRes_cons]
      rw [ih (markWritesAccess reg a).1]
      rw [markWritesAccess_mirrors]
      by_cases haw : (a.res == r && a.mode == .Write) = true
      · simp only [haw, ↓reduceIte, Bool.true_or]
        cases writesRes rest r <;> cases reg.mirrors r <;> rfl
      · simp [haw]

theorem markWrites_mirrors (reg : CoherenceRegistry) (selfManaged : Bool)
    (accesses : List ResourceAccess) (r : ResId) :
    (markWrites reg selfManaged accesses).1.mirrors r =
      if !selfManaged && writesRes accesses r then
        (reg.mirrors r).map (fun m => { m with state := .HostDirty })
      else
        reg.mirrors r := by
  unfold markWrites
  cases selfManaged with
  | true => simp
  | false =>
      cases accesses with
      | nil => simp [writesRes]
      | cons a rest =>
          simp only [Bool.false_or, List.isEmpty_cons, Bool.false_eq_true, ↓reduceIte,
            Bool.not_false, Bool.true_and]
          exact markWritesLoop_mirrors reg (a :: rest) r

theorem markWritesLoop_only_hostDirty (reg : CoherenceRegistry) (accesses : List ResourceAccess)
    {ev : TraceEvent} (hev : ev ∈ (markWritesLoop reg accesses).2) :
    ∃ r, ev = .markHostDirty r := by
  induction accesses generalizing reg with
  | nil => simp [markWritesLoop] at hev
  | cons a rest ih =>
      simp only [markWritesLoop, List.mem_append] at hev
      rcases hev with h1 | h2
      · unfold markWritesAccess at h1
        cases hmode : a.mode with
        | Read => simp [hmode] at h1
        | Write =>
            cases h : reg.mirrors a.res with
            | none => simp [hmode, h] at h1
            | some m =>
                simp [hmode, h] at h1
                exact ⟨a.res, h1⟩
      · exact ih _ h2

theorem markWrites_only_hostDirty (reg : CoherenceRegistry) (selfManaged : Bool)
    (accesses : List ResourceAccess) {ev : TraceEvent}
    (hev : ev ∈ (markWrites reg selfManaged accesses).2) :
    ∃ r, ev = .markHostDirty r := by
  unfold markWrites at hev
  split at hev
  · simp at hev
  · exact markWritesLoop_only_hostDirty reg accesses hev

theorem execTrace_append (reg : CoherenceRegistry) (t1 t2 : List TraceStep) :
    execTrace reg (t1 ++ t2) =
      let (reg1, ev1) := execTrace reg t1
      let (reg2, ev2) := execTrace reg1 t2
      (reg2, ev1 ++ ev2) := by
  induction t1 generalizing reg with
  | nil => simp [execTrace]
  | cons s rest ih =>
      simp only [List.cons_append, execTrace]
      rw [ih (execStep reg s).1]
      simp [List.append_assoc]

/-! ## Theorem (1): Host-Read/Write Safety -/

/-- Predicate asserting an event is NOT a stale (`DeviceDirty`) observation by a
    non-self-managed host system or condition predicate. -/
def isSafeObservation : TraceEvent → Prop
  | .hostObserve _ _ .DeviceDirty false => False
  | .condObserve _ _ .DeviceDirty false => False
  | _ => True

theorem observeAccesses_mem (reg : CoherenceRegistry) (selfManaged isCond : Bool)
    (accesses : List ResourceAccess) {ev : TraceEvent}
    (hev : ev ∈ observeAccesses reg selfManaged isCond accesses) :
    ∃ a ∈ accesses, ∃ s, reg.state a.res = some s ∧
      ev = (if isCond then .condObserve a.res a.mode s selfManaged
            else .hostObserve a.res a.mode s selfManaged) := by
  induction accesses with
  | nil => simp [observeAccesses] at hev
  | cons a rest ih =>
      simp only [observeAccesses, List.mem_append] at hev
      rcases hev with hhead | htail
      · cases hs : reg.state a.res with
        | none => simp [hs] at hhead
        | some s =>
            simp only [hs] at hhead
            by_cases hc : isCond
            · simp only [hc, ↓reduceIte, List.mem_singleton] at hhead
              exact ⟨a, List.Mem.head rest, s, hs, by simp [hc, hhead]⟩
            · simp only [hc, Bool.false_eq_true, ↓reduceIte, List.mem_singleton] at hhead
              exact ⟨a, List.Mem.head rest, s, hs, by simp [hc, hhead]⟩
      · rcases ih htail with ⟨a', ha', s, hs, heq⟩
        exact ⟨a', List.Mem.tail a ha', s, hs, heq⟩

theorem accessesRes_of_mem {accesses : List ResourceAccess} {a : ResourceAccess} (ha : a ∈ accesses) :
    accessesRes accesses a.res = true := by
  unfold accessesRes
  exact List.any_eq_true.mpr ⟨a, ha, beq_self_eq_true _⟩

theorem observeAccesses_after_ensureCoherent_safe (reg : CoherenceRegistry)
    (selfManaged isCond : Bool) (accesses : List ResourceAccess) {ev : TraceEvent}
    (hev : ev ∈ observeAccesses (ensureCoherent reg selfManaged accesses).1
      selfManaged isCond accesses) :
    isSafeObservation ev := by
  rcases observeAccesses_mem _ _ _ _ hev with ⟨a, ha, s, hs, rfl⟩
  cases selfManaged with
  | true =>
      cases isCond <;> simp [isSafeObservation]
  | false =>
      have hne := ensureCoherent_state_ne_deviceDirty reg accesses a.res (accessesRes_of_mem ha)
      have hsne : s ≠ .DeviceDirty := by
        intro hEq; subst hEq; exact hne hs
      cases isCond <;> cases s <;> simp_all [isSafeObservation]

theorem evalConditionStep_safe (reg : CoherenceRegistry) (cond : ConditionSpec)
    {ev : TraceEvent} (hev : ev ∈ (evalConditionStep reg cond).2) :
    isSafeObservation ev := by
  unfold evalConditionStep at hev
  simp only [List.mem_append] at hev
  rcases hev with (hPre | hObs) | hPost
  · rcases ensureCoherent_only_downloads _ _ _ hPre with ⟨r, rfl⟩
    trivial
  · exact observeAccesses_after_ensureCoherent_safe reg cond.selfManaged true cond.accesses hObs
  · rcases markWrites_only_hostDirty _ _ _ hPost with ⟨r, rfl⟩
    trivial

theorem runSystemBodyStep_safe (reg : CoherenceRegistry) (sys : SystemSpec)
    {ev : TraceEvent} (hev : ev ∈ (runSystemBodyStep reg sys).2) :
    isSafeObservation ev := by
  unfold runSystemBodyStep at hev
  simp only [List.mem_append] at hev
  rcases hev with (hPre | hObs) | hPost
  · rcases ensureCoherent_only_downloads _ _ _ hPre with ⟨r, rfl⟩
    trivial
  · exact observeAccesses_after_ensureCoherent_safe reg sys.selfManaged false sys.accesses hObs
  · rcases markWrites_only_hostDirty _ _ _ hPost with ⟨r, rfl⟩
    trivial

theorem execStep_safe (reg : CoherenceRegistry) (step : TraceStep)
    {ev : TraceEvent} (hev : ev ∈ (execStep reg step).2) :
    isSafeObservation ev := by
  cases step with
  | runSystem sys condResult =>
      unfold execStep runSystemStep at hev
      cases hcond : sys.condition with
      | none =>
          simp only [hcond] at hev
          exact runSystemBodyStep_safe reg sys hev
      | some cond =>
          simp only [hcond] at hev
          cases condResult with
          | false =>
              simp only [Bool.false_eq_true, ↓reduceIte] at hev
              exact evalConditionStep_safe reg cond hev
          | true =>
              simp only [↓reduceIte, List.mem_append] at hev
              rcases hev with hc | hs
              · exact evalConditionStep_safe reg cond hc
              · exact runSystemBodyStep_safe _ sys hs
  | evalCondition cond =>
      exact evalConditionStep_safe reg cond hev
  | markDeviceDirty r =>
      simp [execStep] at hev; subst hev; trivial
  | takeHostDirty r =>
      simp [execStep] at hev; subst hev; trivial
  | markCoherent r =>
      simp [execStep] at hev; subst hev; trivial

/-- **Theorem 1a (Host-read/write safety — no stale observation over unbounded traces):**
    Over any unbounded trace of host systems, GPU kernels (`markDeviceDirty`),
    conditions, and sync points (`takeHostDirty` / `markCoherent`), no non-self-managed
    host reader, writer, or condition predicate ever observes a resource while its mirror
    is `DeviceDirty`. -/
theorem host_read_write_safety (reg : CoherenceRegistry) (trace : List TraceStep)
    {ev : TraceEvent} (hev : ev ∈ (execTrace reg trace).2) :
    isSafeObservation ev := by
  induction trace generalizing reg with
  | nil => simp [execTrace] at hev
  | cons s rest ih =>
      simp only [execTrace, List.mem_append] at hev
      rcases hev with h1 | h2
      · exact execStep_safe reg s h1
      · exact ih (execStep reg s).1 h2

/-- **Theorem 1b (Immediate preceding download transition for `DeviceDirty` access):**
    At any point in an unbounded trace (after any prefix `pfx`), if a non-self-managed
    host system body executes on a resource `r` whose mirror is `DeviceDirty` immediately
    prior to the system's pre-hook, then:
    1. a `TraceEvent.download r` occurs in the immediately preceding `ensureCoherent` phase,
    2. `syncs r` strictly increments by 1, and
    3. the mirror state observed by the system body is `MirrorState.Coherent`. -/
theorem deviceDirty_access_preceded_by_download_system
    (reg0 : CoherenceRegistry) (pfx : List TraceStep) (sys : SystemSpec) (r : ResId)
    (hnsm : sys.selfManaged = false)
    (hacc : accessesRes sys.accesses r = true)
    (hdirty : (execTrace reg0 pfx).1.state r = some .DeviceDirty) :
    let reg := (execTrace reg0 pfx).1
    let res := ensureCoherent reg sys.selfManaged sys.accesses
    TraceEvent.download r ∈ res.2 ∧
    res.1.syncs r = reg.syncs r + 1 ∧
    res.1.state r = some .Coherent := by
  dsimp only
  generalize (execTrace reg0 pfx).1 = reg at hdirty ⊢
  have hdl : TraceEvent.download r ∈ (ensureCoherent reg sys.selfManaged sys.accesses).2 :=
    (ensureCoherent_download_iff reg sys.selfManaged sys.accesses r).mpr ⟨hnsm, hacc, hdirty⟩
  unfold CoherenceRegistry.state at hdirty
  cases hm : reg.mirrors r with
  | none => rw [hm] at hdirty; cases hdirty
  | some m =>
      cases m with
      | mk st k =>
          rw [hm] at hdirty
          simp only [Option.map_some, Option.some.injEq] at hdirty
          subst hdirty
          have hmir : (ensureCoherent reg sys.selfManaged sys.accesses).1.mirrors r =
              some { state := .Coherent, syncs := k + 1 } := by
            rw [ensureCoherent_mirrors]
            simp [hnsm, hacc, hm]
          refine ⟨hdl, ?_, ?_⟩
          · simp [CoherenceRegistry.syncs, hmir, hm]
          · simp [CoherenceRegistry.state, hmir]

/-- **Theorem 1c (Immediate preceding download transition for `DeviceDirty` condition):**
    Symmetric guarantee for any non-self-managed condition predicate accessing a
    `DeviceDirty` mirror after any unbounded trace prefix `pfx`. -/
theorem deviceDirty_access_preceded_by_download_condition
    (reg0 : CoherenceRegistry) (pfx : List TraceStep) (cond : ConditionSpec) (r : ResId)
    (hnsm : cond.selfManaged = false)
    (hacc : accessesRes cond.accesses r = true)
    (hdirty : (execTrace reg0 pfx).1.state r = some .DeviceDirty) :
    let reg := (execTrace reg0 pfx).1
    let res := ensureCoherent reg cond.selfManaged cond.accesses
    TraceEvent.download r ∈ res.2 ∧
    res.1.syncs r = reg.syncs r + 1 ∧
    res.1.state r = some .Coherent := by
  exact deviceDirty_access_preceded_by_download_system reg0 pfx
    { accesses := cond.accesses, selfManaged := cond.selfManaged } r hnsm hacc hdirty

/-- **Corollary 1d (`SystemGroup` host-read/write safety):**
    Any `SystemGroup` execution (arbitrarily many iterations, inner conditional systems,
    and loop condition evaluations) satisfies host-read/write safety. -/
theorem systemGroup_host_read_write_safety (reg : CoherenceRegistry)
    (grp : SystemGroupSpec) (iterConds : List (List Bool))
    {ev : TraceEvent} (hev : ev ∈ (execTrace reg (expandGroup grp iterConds)).2) :
    isSafeObservation ev :=
  host_read_write_safety reg (expandGroup grp iterConds) hev

/-! ## Theorem (2): Dirty-Flag Exactness -/

/-- True iff `step` is a sync/reset operation on resource `r` that clears/overwrites
    any prior `HostDirty` state (`takeHostDirty`, `markCoherent`, or `markDeviceDirty`). -/
def isResetFor (r : ResId) : TraceStep → Bool
  | .takeHostDirty r' => r' == r
  | .markCoherent r' => r' == r
  | .markDeviceDirty r' => r' == r
  | _ => false

/-- True iff `step` executes at least one non-self-managed host writer on resource `r`
    (either a condition predicate or an executed system body). -/
def stepHasHostWriter (r : ResId) : TraceStep → Bool
  | .runSystem sys condResult =>
      match sys.condition with
      | none => !sys.selfManaged && writesRes sys.accesses r
      | some cond =>
          (!cond.selfManaged && writesRes cond.accesses r) ||
          (condResult && !sys.selfManaged && writesRes sys.accesses r)
  | .evalCondition cond => !cond.selfManaged && writesRes cond.accesses r
  | .markDeviceDirty _ => false
  | .takeHostDirty _ => false
  | .markCoherent _ => false

/-- Tracks whether at least one non-self-managed host writer for `r` executed since the
    most recent sync/reset for `r` in `trace` (starting from initial flag `init`). -/
def hostWriterSinceLastResetAux (r : ResId) (init : Bool) : List TraceStep → Bool
  | [] => init
  | s :: rest =>
      let next :=
        if isResetFor r s then false
        else init || stepHasHostWriter r s
      hostWriterSinceLastResetAux r next rest

/-- Tracks whether at least one non-self-managed host writer for `r` executed since the
    most recent sync/reset for `r` in `trace`, starting from a clean (non-`HostDirty`) state. -/
def hostWriterSinceLastReset (r : ResId) (trace : List TraceStep) : Bool :=
  hostWriterSinceLastResetAux r false trace

theorem takeHostDirty_result_iff (reg : CoherenceRegistry) (r : ResId) :
    (reg.takeHostDirty r).1 = true ↔ reg.state r = some .HostDirty := by
  unfold CoherenceRegistry.takeHostDirty CoherenceRegistry.state
  cases hm : reg.mirrors r with
  | none => simp
  | some m => cases m with | mk st k => cases st <;> simp

theorem takeHostDirty_clears (reg : CoherenceRegistry) (r : ResId) :
    (reg.takeHostDirty r).2.state r ≠ some .HostDirty := by
  unfold CoherenceRegistry.takeHostDirty CoherenceRegistry.state
  cases hm : reg.mirrors r with
  | none => simp [hm]
  | some m =>
      cases m with
      | mk st k => cases st <;> simp [hm]

/-- Calling `takeHostDirty` a second time immediately returns `false`. -/
theorem takeHostDirty_idempotent_false (reg : CoherenceRegistry) (r : ResId) :
    ((reg.takeHostDirty r).2.takeHostDirty r).1 = false := by
  have h := takeHostDirty_clears reg r
  cases h2 : ((reg.takeHostDirty r).2.takeHostDirty r).1 with
  | false => rfl
  | true => exact absurd ((takeHostDirty_result_iff _ r).mp h2) h

theorem evalConditionStep_registered (reg : CoherenceRegistry) (cond : ConditionSpec) (r : ResId) :
    (evalConditionStep reg cond).1.isRegistered r = reg.isRegistered r := by
  unfold evalConditionStep CoherenceRegistry.isRegistered
  rw [markWrites_mirrors, ensureCoherent_mirrors]
  cases (!cond.selfManaged && writesRes cond.accesses r) <;>
  cases (!cond.selfManaged && accessesRes cond.accesses r) <;>
  cases hm : reg.mirrors r with
  | none => simp
  | some m => cases m with | mk st k => cases st <;> simp

theorem runSystemBodyStep_registered (reg : CoherenceRegistry) (sys : SystemSpec) (r : ResId) :
    (runSystemBodyStep reg sys).1.isRegistered r = reg.isRegistered r := by
  unfold runSystemBodyStep CoherenceRegistry.isRegistered
  rw [markWrites_mirrors, ensureCoherent_mirrors]
  cases (!sys.selfManaged && writesRes sys.accesses r) <;>
  cases (!sys.selfManaged && accessesRes sys.accesses r) <;>
  cases hm : reg.mirrors r with
  | none => simp
  | some m => cases m with | mk st k => cases st <;> simp

theorem execStep_registered (reg : CoherenceRegistry) (s : TraceStep) (r : ResId) :
    (execStep reg s).1.isRegistered r = reg.isRegistered r := by
  cases s with
  | runSystem sys condResult =>
      unfold execStep runSystemStep
      cases hcond : sys.condition with
      | none =>
          simp only [hcond]
          exact runSystemBodyStep_registered reg sys r
      | some cond =>
          simp only [hcond]
          cases condResult with
          | false =>
              simp only [Bool.false_eq_true, ↓reduceIte]
              exact evalConditionStep_registered reg cond r
          | true =>
              simp only [↓reduceIte]
              rw [runSystemBodyStep_registered, evalConditionStep_registered]
  | evalCondition cond => exact evalConditionStep_registered reg cond r
  | markDeviceDirty r' =>
      unfold execStep CoherenceRegistry.markDeviceDirty CoherenceRegistry.isRegistered
      cases hm : reg.mirrors r <;> by_cases h : r == r' <;> simp [h, hm]
  | takeHostDirty r' =>
      unfold execStep CoherenceRegistry.takeHostDirty CoherenceRegistry.isRegistered
      cases hm : reg.mirrors r' with
      | none => simp [hm]
      | some m =>
          cases hst : (m.state == .HostDirty) with
          | false => simp [hm, hst]
          | true =>
              simp only [hm, hst, ↓reduceIte]
              by_cases h : r = r'
              · subst h; simp [hm]
              · simp [beq_false_of_ne h]
  | markCoherent r' =>
      unfold execStep CoherenceRegistry.markCoherent CoherenceRegistry.isRegistered
      cases hm : reg.mirrors r <;> by_cases h : r == r' <;> simp [h, hm]

theorem evalConditionStep_isHostDirty (reg : CoherenceRegistry) (cond : ConditionSpec) (r : ResId)
    (hreg : reg.isRegistered r = true) :
    ((evalConditionStep reg cond).1.state r == some .HostDirty) =
      ((reg.state r == some .HostDirty) || (!cond.selfManaged && writesRes cond.accesses r)) := by
  unfold evalConditionStep CoherenceRegistry.state
  rw [markWrites_mirrors, ensureCoherent_mirrors]
  unfold CoherenceRegistry.isRegistered at hreg
  cases hm : reg.mirrors r with
  | none => simp [hm] at hreg
  | some m =>
      cases m with
      | mk st k =>
          cases hw : (!cond.selfManaged && writesRes cond.accesses r) <;>
          cases ha : (!cond.selfManaged && accessesRes cond.accesses r) <;>
          cases st <;> simp <;> decide

theorem runSystemBodyStep_isHostDirty (reg : CoherenceRegistry) (sys : SystemSpec) (r : ResId)
    (hreg : reg.isRegistered r = true) :
    ((runSystemBodyStep reg sys).1.state r == some .HostDirty) =
      ((reg.state r == some .HostDirty) || (!sys.selfManaged && writesRes sys.accesses r)) := by
  unfold runSystemBodyStep CoherenceRegistry.state
  rw [markWrites_mirrors, ensureCoherent_mirrors]
  unfold CoherenceRegistry.isRegistered at hreg
  cases hm : reg.mirrors r with
  | none => simp [hm] at hreg
  | some m =>
      cases m with
      | mk st k =>
          cases hw : (!sys.selfManaged && writesRes sys.accesses r) <;>
          cases ha : (!sys.selfManaged && accessesRes sys.accesses r) <;>
          cases st <;> simp <;> decide

theorem execStep_isHostDirty (reg : CoherenceRegistry) (s : TraceStep) (r : ResId)
    (hreg : reg.isRegistered r = true) :
    ((execStep reg s).1.state r == some .HostDirty) =
      if isResetFor r s then false
      else ((reg.state r == some .HostDirty) || stepHasHostWriter r s) := by
  cases s with
  | runSystem sys condResult =>
      simp only [isResetFor, Bool.false_eq_true, ↓reduceIte, stepHasHostWriter]
      unfold execStep runSystemStep
      cases hcond : sys.condition with
      | none =>
          simp only [hcond]
          exact runSystemBodyStep_isHostDirty reg sys r hreg
      | some cond =>
          simp only [hcond]
          cases condResult with
          | false =>
              simp only [Bool.false_eq_true, ↓reduceIte, Bool.false_and, Bool.or_false]
              exact evalConditionStep_isHostDirty reg cond r hreg
          | true =>
              simp only [↓reduceIte, Bool.true_and]
              have hreg1 : (evalConditionStep reg cond).1.isRegistered r = true := by
                rw [evalConditionStep_registered]; exact hreg
              rw [runSystemBodyStep_isHostDirty _ sys r hreg1]
              rw [evalConditionStep_isHostDirty reg cond r hreg]
              rw [Bool.or_assoc]
  | evalCondition cond =>
      simp only [isResetFor, Bool.false_eq_true, ↓reduceIte, stepHasHostWriter]
      exact evalConditionStep_isHostDirty reg cond r hreg
  | markDeviceDirty r' =>
      simp only [isResetFor, stepHasHostWriter, Bool.or_false]
      unfold execStep CoherenceRegistry.markDeviceDirty CoherenceRegistry.state
      by_cases h : r' = r
      · subst h
        unfold CoherenceRegistry.isRegistered at hreg
        cases hm : reg.mirrors r' with
        | none => simp [hm] at hreg
        | some m => simp [hm]
      · have h1 : (r' == r) = false := beq_false_of_ne h
        have h2 : (r == r') = false := beq_false_of_ne (Ne.symm h)
        simp [h1, h2]
  | takeHostDirty r' =>
      simp only [isResetFor, stepHasHostWriter, Bool.or_false]
      unfold execStep CoherenceRegistry.takeHostDirty CoherenceRegistry.state
      by_cases h : r' = r
      · subst h
        simp only [beq_self_eq_true, ↓reduceIte]
        cases hm : reg.mirrors r' with
        | none => simp [hm]
        | some m => cases m with | mk st k => cases st <;> simp [hm]
      · have h1 : (r' == r) = false := beq_false_of_ne h
        simp only [h1, Bool.false_eq_true, ↓reduceIte]
        cases hm : reg.mirrors r' with
        | none => simp
        | some m => cases hst : (m.state == .HostDirty) <;> simp [hst, Ne.symm h]
  | markCoherent r' =>
      simp only [isResetFor, stepHasHostWriter, Bool.or_false]
      unfold execStep CoherenceRegistry.markCoherent CoherenceRegistry.state
      by_cases h : r' = r
      · subst h
        unfold CoherenceRegistry.isRegistered at hreg
        cases hm : reg.mirrors r' with
        | none => simp [hm] at hreg
        | some m => simp [hm]
      · have h1 : (r' == r) = false := beq_false_of_ne h
        have h2 : (r == r') = false := beq_false_of_ne (Ne.symm h)
        simp [h1, h2]

theorem execTrace_isHostDirty (reg : CoherenceRegistry) (trace : List TraceStep) (r : ResId)
    (hreg : reg.isRegistered r = true) :
    ((execTrace reg trace).1.state r == some .HostDirty) =
      hostWriterSinceLastResetAux r (reg.state r == some .HostDirty) trace := by
  induction trace generalizing reg with
  | nil => rfl
  | cons s rest ih =>
      simp only [execTrace, hostWriterSinceLastResetAux]
      have hreg1 : (execStep reg s).1.isRegistered r = true := by
        rw [execStep_registered]; exact hreg
      rw [ih (execStep reg s).1 hreg1]
      rw [execStep_isHostDirty reg s r hreg]

/-- **Theorem 2a (Dirty-flag exactness over unbounded traces):**
    Starting from any registry where resource `r` is registered and initially clean
    (not `HostDirty`, e.g. `Coherent`), for any unbounded execution trace `trace`,
    `takeHostDirty r` returns `true` iff at least one non-self-managed host writer for `r`
    executed since the previous sync/reset for `r`. -/
theorem dirty_flag_exactness (reg0 : CoherenceRegistry) (trace : List TraceStep) (r : ResId)
    (hreg : reg0.isRegistered r = true)
    (hclean : reg0.state r ≠ some .HostDirty) :
    ((execTrace reg0 trace).1.takeHostDirty r).1 = true ↔
      hostWriterSinceLastReset r trace = true := by
  rw [takeHostDirty_result_iff]
  have hbeq : (reg0.state r == some .HostDirty) = false := beq_false_of_ne hclean
  have htrack := execTrace_isHostDirty reg0 trace r hreg
  rw [hbeq] at htrack
  unfold hostWriterSinceLastReset
  rw [← htrack]
  exact beq_iff_eq.symm

theorem hostWriterSinceLastResetAux_no_reset (r : ResId) (seg : List TraceStep)
    (hnoReset : ∀ s ∈ seg, isResetFor r s = false) (init : Bool) :
    hostWriterSinceLastResetAux r init seg = (init || seg.any (stepHasHostWriter r)) := by
  induction seg generalizing init with
  | nil => simp [hostWriterSinceLastResetAux]
  | cons s rest ih =>
      have hs : isResetFor r s = false := hnoReset s (List.Mem.head rest)
      have hrest : ∀ s' ∈ rest, isResetFor r s' = false :=
        fun s' hs' => hnoReset s' (List.Mem.tail s hs')
      simp only [hostWriterSinceLastResetAux, hs, Bool.false_eq_true, ↓reduceIte, List.any_cons]
      rw [ih hrest]
      rw [Bool.or_assoc]

/-- **Theorem 2b (Dirty-flag exactness over any reset-free segment):**
    Starting from any post-sync/reset registry state (where `r` is registered and
    `Coherent` or `DeviceDirty`), after any trace segment `seg` containing no sync/reset
    for `r`, `takeHostDirty r` returns `true` iff some step in `seg` executed a
    non-self-managed host writer for `r`. -/
theorem dirty_flag_exactness_since_reset (reg : CoherenceRegistry) (seg : List TraceStep)
    (r : ResId)
    (hreg : reg.isRegistered r = true)
    (hclean : reg.state r ≠ some .HostDirty)
    (hnoReset : ∀ s ∈ seg, isResetFor r s = false) :
    ((execTrace reg seg).1.takeHostDirty r).1 = true ↔
      seg.any (stepHasHostWriter r) = true := by
  rw [dirty_flag_exactness reg seg r hreg hclean]
  unfold hostWriterSinceLastReset
  rw [hostWriterSinceLastResetAux_no_reset r seg hnoReset false]
  simp

/-! ## Theorem (3): Skipped-Conditional Non-Interference -/

/-- **Theorem 3a (Skipped conditional is identical to evaluating the predicate alone):**
    A `ConditionalSystem` whose predicate evaluates `false` produces the exact same
    registry state and event trace as evaluating the condition alone — the guarded system
    never runs, regardless of its accesses. -/
theorem skipped_conditional_eq_condition_only (reg : CoherenceRegistry)
    (cond : ConditionSpec) (sys : SystemSpec) :
    runSystemStep reg { sys with condition := some cond } false =
      evalConditionStep reg cond := rfl

/-- **Theorem 3b (Skipped conditional non-interference on guarded-system resources):**
    When a `ConditionalSystem`'s predicate evaluates `false`, for every resource `r` not
    accessed by the predicate itself (even if the guarded system reads/writes `r` and `r`
    is `DeviceDirty`), zero downloads occur (`syncs` unchanged) and zero `HostDirty`
    transitions occur (`state` unchanged, and neither `.download r` nor `.markHostDirty r`
    appears in the emitted events). -/
theorem skipped_conditional_non_interference (reg : CoherenceRegistry)
    (cond : ConditionSpec) (sys : SystemSpec) (r : ResId)
    (hdisj : accessesRes cond.accesses r = false) :
    let (reg', evs) := runSystemStep reg { sys with condition := some cond } false
    reg'.mirrors r = reg.mirrors r ∧
    reg'.syncs r = reg.syncs r ∧
    reg'.state r = reg.state r ∧
    TraceEvent.download r ∉ evs ∧
    TraceEvent.markHostDirty r ∉ evs := by
  have hnowrite : writesRes cond.accesses r = false := by
    cases hw : writesRes cond.accesses r with
    | false => rfl
    | true =>
        rcases List.any_eq_true.mp hw with ⟨a, ha, hpred⟩
        simp only [Bool.and_eq_true, beq_iff_eq] at hpred
        have hacc : accessesRes cond.accesses r = true :=
          List.any_eq_true.mpr ⟨a, ha, by simp [hpred.1]⟩
        rw [hdisj] at hacc
        contradiction
  have hmir : (evalConditionStep reg cond).1.mirrors r = reg.mirrors r := by
    unfold evalConditionStep
    rw [markWrites_mirrors, ensureCoherent_mirrors]
    simp [hdisj, hnowrite]
  have hnodl : TraceEvent.download r ∉ (evalConditionStep reg cond).2 := by
    unfold evalConditionStep
    simp only [List.mem_append, not_or]
    refine ⟨⟨?_, ?_⟩, ?_⟩
    · rw [ensureCoherent_download_iff]
      intro ⟨_, hacc, _⟩; rw [hdisj] at hacc; contradiction
    · intro hobs
      rcases observeAccesses_mem _ _ _ _ hobs with ⟨_, _, _, _, heq⟩
      simp at heq
    · intro hpost
      rcases markWrites_only_hostDirty _ _ _ hpost with ⟨_, heq⟩
      cases heq
  have hnohd : TraceEvent.markHostDirty r ∉ (evalConditionStep reg cond).2 := by
    unfold evalConditionStep
    simp only [List.mem_append, not_or]
    refine ⟨⟨?_, ?_⟩, ?_⟩
    · intro hpre
      rcases ensureCoherent_only_downloads _ _ _ hpre with ⟨_, heq⟩
      cases heq
    · intro hobs
      rcases observeAccesses_mem _ _ _ _ hobs with ⟨_, _, _, _, heq⟩
      simp at heq
    · intro hpost
      unfold markWrites at hpost
      split at hpost
      · simp at hpost
      · have hloop : ∀ (reg1 : CoherenceRegistry) (acc : List ResourceAccess),
            writesRes acc r = false →
            TraceEvent.markHostDirty r ∉ (markWritesLoop reg1 acc).2 := by
          intro reg1 acc
          induction acc generalizing reg1 with
          | nil => intro _; simp [markWritesLoop]
          | cons a rest ih =>
              intro hwr
              simp only [writesRes_cons, Bool.or_eq_false_iff] at hwr
              simp only [markWritesLoop, List.mem_append, not_or]
              refine ⟨?_, ih _ hwr.2⟩
              unfold markWritesAccess
              cases hmode : a.mode with
              | Read => simp
              | Write =>
                  cases hmr : reg1.mirrors a.res with
                  | none => simp
                  | some m =>
                      simp only [beq_self_eq_true, ↓reduceIte, List.mem_singleton,
                        TraceEvent.markHostDirty.injEq]
                      intro heq
                      have : (a.res == r && a.mode == .Write) = true := by
                        simp [heq, hmode]
                      rw [hwr.1] at this
                      contradiction
        exact hloop _ _ hnowrite hpost
  change (evalConditionStep reg cond).1.mirrors r = reg.mirrors r ∧
    (evalConditionStep reg cond).1.syncs r = reg.syncs r ∧
    (evalConditionStep reg cond).1.state r = reg.state r ∧
    TraceEvent.download r ∉ (evalConditionStep reg cond).2 ∧
    TraceEvent.markHostDirty r ∉ (evalConditionStep reg cond).2
  exact ⟨hmir, by simp [CoherenceRegistry.syncs, hmir], by simp [CoherenceRegistry.state, hmir],
    hnodl, hnohd⟩

/-- **Theorem 3c (Skipped conditional with pure/self-managed predicate is a total no-op):**
    When the predicate has no resource accesses (`cond.accesses = []`) or is self-managed,
    evaluating the `ConditionalSystem` with predicate `false` leaves the entire
    `CoherenceRegistry` untouched and triggers zero downloads and zero `HostDirty` events. -/
theorem skipped_conditional_pure_predicate_noop (reg : CoherenceRegistry)
    (cond : ConditionSpec) (sys : SystemSpec)
    (hpure : cond.selfManaged = true ∨ cond.accesses = []) :
    let (reg', evs) := runSystemStep reg { sys with condition := some cond } false
    reg' = reg ∧
    (∀ r, TraceEvent.download r ∉ evs) ∧
    (∀ r, TraceEvent.markHostDirty r ∉ evs) := by
  change (evalConditionStep reg cond).1 = reg ∧
    (∀ r, TraceEvent.download r ∉ (evalConditionStep reg cond).2) ∧
    (∀ r, TraceEvent.markHostDirty r ∉ (evalConditionStep reg cond).2)
  rcases hpure with hsm | hemp
  · refine ⟨?_, ?_, ?_⟩
    · simp [evalConditionStep, ensureCoherent, markWrites, hsm]
    · intro r hev
      simp only [evalConditionStep, ensureCoherent, markWrites, hsm, Bool.true_or, ↓reduceIte,
        List.nil_append, List.append_nil] at hev
      rcases observeAccesses_mem _ _ _ _ hev with ⟨_, _, _, _, heq⟩
      simp at heq
    · intro r hev
      simp only [evalConditionStep, ensureCoherent, markWrites, hsm, Bool.true_or, ↓reduceIte,
        List.nil_append, List.append_nil] at hev
      rcases observeAccesses_mem _ _ _ _ hev with ⟨_, _, _, _, heq⟩
      simp at heq
  · simp [evalConditionStep, ensureCoherent, markWrites, observeAccesses, hemp]

/-! ## Theorem (4): Self-Managed Producer Invariance -/

theorem selfManaged_ensureCoherent_noop (reg : CoherenceRegistry)
    (accesses : List ResourceAccess) :
    ensureCoherent reg true accesses = (reg, []) := by
  simp [ensureCoherent]

theorem selfManaged_markWrites_noop (reg : CoherenceRegistry)
    (accesses : List ResourceAccess) :
    markWrites reg true accesses = (reg, []) := by
  simp [markWrites]

/-- **Theorem 4a (Self-managed system body invariance):**
    Any self-managed system (`sys.selfManaged = true`, e.g. a GPU producer holding
    `ResMut<CoherenceRegistry>`) leaves the entire `CoherenceRegistry` invariant,
    triggers zero auto-downloads, and emits zero `HostDirty` transitions. -/
theorem self_managed_producer_invariance (reg : CoherenceRegistry) (sys : SystemSpec)
    (hsm : sys.selfManaged = true) :
    let res := runSystemBodyStep reg sys
    res.1 = reg ∧
    (∀ r, res.1.syncs r = reg.syncs r) ∧
    (∀ r, res.1.state r = reg.state r) ∧
    (∀ r, TraceEvent.download r ∉ res.2) ∧
    (∀ r, TraceEvent.markHostDirty r ∉ res.2) := by
  dsimp only
  have hreg : (runSystemBodyStep reg sys).1 = reg := by
    simp [runSystemBodyStep, ensureCoherent, markWrites, hsm]
  have hnodl : ∀ r, TraceEvent.download r ∉ (runSystemBodyStep reg sys).2 := by
    intro r hev
    simp only [runSystemBodyStep, ensureCoherent, markWrites, hsm, Bool.true_or, ↓reduceIte,
      List.nil_append, List.append_nil] at hev
    rcases observeAccesses_mem _ _ _ _ hev with ⟨_, _, _, _, heq⟩
    simp at heq
  have hnohd : ∀ r, TraceEvent.markHostDirty r ∉ (runSystemBodyStep reg sys).2 := by
    intro r hev
    simp only [runSystemBodyStep, ensureCoherent, markWrites, hsm, Bool.true_or, ↓reduceIte,
      List.nil_append, List.append_nil] at hev
    rcases observeAccesses_mem _ _ _ _ hev with ⟨_, _, _, _, heq⟩
    simp at heq
  exact ⟨hreg, fun r => by rw [hreg], fun r => by rw [hreg], hnodl, hnohd⟩

/-- **Theorem 4b (Coherence-slot self-management correspondence):**
    A system constructed via `SystemSpec.ofCohIndex` whose access list includes `cohIndex`
    (matching `coherence.rs:is_self_managed`) automatically satisfies self-managed
    producer invariance. -/
theorem self_managed_ofCohIndex_invariance (reg : CoherenceRegistry)
    (cohIndex : ResId) (accesses : List ResourceAccess)
    (hcoh : accessesRes accesses cohIndex = true) :
    let sys := SystemSpec.ofCohIndex cohIndex accesses none
    let res := runSystemStep reg sys true
    res.1 = reg ∧
    (∀ r, TraceEvent.download r ∉ res.2) ∧
    (∀ r, TraceEvent.markHostDirty r ∉ res.2) := by
  have hsm : (SystemSpec.ofCohIndex cohIndex accesses none).selfManaged = true := hcoh
  have h := self_managed_producer_invariance reg (SystemSpec.ofCohIndex cohIndex accesses none) hsm
  exact ⟨h.1, h.2.2.2.1, h.2.2.2.2⟩

/-- **Theorem 4c (Self-managed GPU producer + `markDeviceDirty` invariance):**
    Executing a self-managed GPU producer (`sys.selfManaged = true`, `sys.condition = none`)
    followed by `markDeviceDirty target` triggers zero auto-downloads (`syncs` unchanged for
    all resources), never flips any resource to `HostDirty`, sets `target` to `DeviceDirty`
    (if registered), and leaves every other resource untouched. -/
theorem self_managed_gpu_producer_step_invariance (reg : CoherenceRegistry)
    (sys : SystemSpec) (target : ResId)
    (hsm : sys.selfManaged = true) (hnocond : sys.condition = none) :
    let trace : List TraceStep := [.runSystem sys true, .markDeviceDirty target]
    let res := execTrace reg trace
    (∀ r, res.1.syncs r = reg.syncs r) ∧
    (∀ r, TraceEvent.download r ∉ res.2) ∧
    (∀ r, TraceEvent.markHostDirty r ∉ res.2) ∧
    (∀ r, r ≠ target → res.1.mirrors r = reg.mirrors r) ∧
    (reg.isRegistered target = true → res.1.state target = some .DeviceDirty) ∧
    (∀ r, reg.state r ≠ some .HostDirty → res.1.state r ≠ some .HostDirty) := by
  dsimp only
  have hbody := self_managed_producer_invariance reg sys hsm
  have hreg' : (execTrace reg [.runSystem sys true, .markDeviceDirty target]).1 =
      reg.markDeviceDirty target := by
    simp only [execTrace, execStep, runSystemStep, hnocond]
    rw [hbody.1]
  have hevs : (execTrace reg [.runSystem sys true, .markDeviceDirty target]).2 =
      (runSystemBodyStep reg sys).2 ++ [.markDeviceDirty target] := by
    simp [execTrace, execStep, runSystemStep, hnocond]
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_⟩
  · intro r
    rw [hreg']
    unfold CoherenceRegistry.syncs CoherenceRegistry.markDeviceDirty
    cases hm : reg.mirrors r <;> by_cases h : r == target <;> simp [h, hm]
  · intro r hmem
    rw [hevs, List.mem_append] at hmem
    rcases hmem with h1 | h2
    · exact hbody.2.2.2.1 r h1
    · simp at h2
  · intro r hmem
    rw [hevs, List.mem_append] at hmem
    rcases hmem with h1 | h2
    · exact hbody.2.2.2.2 r h1
    · simp at h2
  · intro r hne
    rw [hreg']
    unfold CoherenceRegistry.markDeviceDirty
    simp [beq_false_of_ne hne]
  · intro hreg
    rw [hreg']
    unfold CoherenceRegistry.state CoherenceRegistry.markDeviceDirty
    unfold CoherenceRegistry.isRegistered at hreg
    cases hm : reg.mirrors target with
    | none => simp [hm] at hreg
    | some m => simp [hm]
  · intro r hne
    rw [hreg']
    by_cases h : r = target
    · subst h
      unfold CoherenceRegistry.state CoherenceRegistry.markDeviceDirty
      cases hm : reg.mirrors r <;> simp [hm]
    · have hmir : (reg.markDeviceDirty target).mirrors r = reg.mirrors r := by
        unfold CoherenceRegistry.markDeviceDirty
        simp [beq_false_of_ne h]
      unfold CoherenceRegistry.state
      rw [hmir]
      exact hne

end GrassProof.Coherence
