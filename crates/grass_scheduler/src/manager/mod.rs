//! Scheduler runtime, lifecycle manager, and state/stage run conditions.

mod dispatch;

use crate::{
    schedule, AccessKind, CoherenceRegistry, Condition, IntoCondition, IntoScheduledSystem,
    IntoSystem, Local, OnMax, ResMut, Schedule, ScheduleNode, ScheduleSet, StoredPhase,
    StoredSystemEntry, System,
};
use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::HashMap;

use crate::param::{topo_sort_group, TieBreak};

/// Result of advancing a timestep to an exported schedule seam.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScheduleProgress {
    /// Execution paused immediately after the named seam.
    Yielded(crate::ScheduleSeam),
    /// The timestep finished; the next resume starts a fresh timestep.
    Complete,
}

fn validate_exported_seams(root: &ScheduleNode) {
    fn visit(node: &ScheduleNode, seen: &mut std::collections::HashSet<&'static str>) {
        match node {
            ScheduleNode::ExportedSeam(seam) => {
                assert!(
                    !seam.id().is_empty(),
                    "Schedule validation: exported seam ID must not be empty"
                );
                assert!(seen.insert(seam.id()), "Schedule validation: exported seam `{}` occurs more than once; use a distinct stable ID for every boundary", seam.id());
            }
            ScheduleNode::Sequence(nodes) => nodes.iter().for_each(|n| visit(n, seen)),
            ScheduleNode::Loop { body, on_max, .. } => {
                visit(body, seen);
                if let OnMax::Rollback(rb) = on_max {
                    visit(rb, seen);
                }
            }
            ScheduleNode::Branch { arms } => arms.iter().for_each(|(_, n)| visit(n, seen)),
            ScheduleNode::Phase { .. } => {}
        }
    }
    let mut seen = std::collections::HashSet::new();
    visit(root, &mut seen);
}

#[derive(Debug, Default)]
enum ExecutionState {
    #[default]
    NotStarted,
    Sequence {
        next: usize,
        child: Box<ExecutionState>,
    },
    Loop {
        iterations: usize,
        rollback: bool,
        child: Box<ExecutionState>,
    },
    Branch {
        selected: Option<usize>,
        evaluated: bool,
        child: Box<ExecutionState>,
    },
    SeamYielded,
    Complete,
}

enum NodeProgress {
    Yielded(crate::ScheduleSeam),
    Complete,
}

/// Resource holding the active simulation state; updated by [`apply_state_transitions`].
pub struct CurrentState<S: Clone + PartialEq + 'static>(pub S);

/// Resource holding a pending state transition applied by [`apply_state_transitions`].
pub struct NextState<S: Clone + PartialEq + 'static>(pub Option<S>);

impl<S: Clone + PartialEq + 'static> NextState<S> {
    /// Queues a transition to `state` at the end of the current step.
    pub fn set(&mut self, state: S) {
        self.0 = Some(state);
    }
    /// Clears any queued state transition.
    pub fn clear(&mut self) {
        self.0 = None;
    }
}

#[derive(Default)]
struct PredicateRead {
    access: Option<(usize, AccessKind)>,
}

impl PredicateRead {
    fn prepare<T: 'static>(&mut self, index: &HashMap<TypeId, usize>) -> Vec<String> {
        self.access = index
            .get(&TypeId::of::<T>())
            .map(|&slot| (slot, AccessKind::Read));
        if self.access.is_some() {
            vec![]
        } else {
            vec![std::any::type_name::<T>().to_string()]
        }
    }

    fn index(&self) -> usize {
        self.access.expect("condition not prepared").0
    }
}

/// Run condition returned by [`in_state`].
pub struct InStateCondition<S: Clone + PartialEq + 'static> {
    target: S,
    cond_name: String,
    read: PredicateRead,
}

/// Disambiguation marker for the [`InStateCondition`] [`IntoCondition`] impl.
pub struct InStateMarker;

impl<S: Clone + PartialEq + 'static> Condition for InStateCondition<S> {
    fn evaluate(&mut self, resources: &[RefCell<Box<dyn Any>>]) -> bool {
        let borrow = resources[self.read.index()].borrow();
        let current = borrow
            .downcast_ref::<CurrentState<S>>()
            .expect("in_state: CurrentState<S> resource type mismatch");
        current.0 == self.target
    }
    fn prepare(
        &mut self,
        index: &HashMap<TypeId, usize>,
        _resources: &[RefCell<Box<dyn Any>>],
    ) -> Vec<String> {
        self.read.prepare::<CurrentState<S>>(index)
    }
    fn accesses(&self) -> &[(usize, AccessKind)] {
        self.read.access.as_slice()
    }
    fn name(&self) -> &str {
        &self.cond_name
    }
}

impl<S: Clone + PartialEq + 'static> IntoCondition<InStateMarker> for InStateCondition<S> {
    type Condition = Self;
    fn into_condition(self) -> Self {
        self
    }
}

/// Run condition returning `true` while `CurrentState<S>` equals `target`.
pub fn in_state<S: Clone + PartialEq + std::fmt::Debug + 'static>(
    target: S,
) -> InStateCondition<S> {
    let cond_name = format!("in_state({:?})", target);
    InStateCondition {
        target,
        cond_name,
        read: PredicateRead::default(),
    }
}

/// Run condition returned by [`on_enter_state`].
pub struct OnEnterStateCondition<S: Clone + PartialEq + 'static> {
    target: S,
    cond_name: String,
    read: PredicateRead,
    was_active: bool,
}

/// Disambiguation marker for the [`OnEnterStateCondition`] [`IntoCondition`] impl.
pub struct OnEnterStateMarker;

impl<S: Clone + PartialEq + 'static> Condition for OnEnterStateCondition<S> {
    fn evaluate(&mut self, resources: &[RefCell<Box<dyn Any>>]) -> bool {
        let borrow = resources[self.read.index()].borrow();
        let current = borrow
            .downcast_ref::<CurrentState<S>>()
            .expect("on_enter_state: CurrentState<S> resource type mismatch");
        let is_active = current.0 == self.target;
        let just_entered = is_active && !self.was_active;
        self.was_active = is_active;
        just_entered
    }
    fn prepare(
        &mut self,
        index: &HashMap<TypeId, usize>,
        _resources: &[RefCell<Box<dyn Any>>],
    ) -> Vec<String> {
        self.read.prepare::<CurrentState<S>>(index)
    }
    fn accesses(&self) -> &[(usize, AccessKind)] {
        self.read.access.as_slice()
    }
    fn name(&self) -> &str {
        &self.cond_name
    }
}

impl<S: Clone + PartialEq + 'static> IntoCondition<OnEnterStateMarker>
    for OnEnterStateCondition<S>
{
    type Condition = Self;
    fn into_condition(self) -> Self {
        self
    }
}

/// Run condition returning `true` only on the first timestep after entering `target`.
///
/// It never fires for the state of a stage without steps.
pub fn on_enter_state<S: Clone + PartialEq + std::fmt::Debug + 'static>(
    target: S,
) -> OnEnterStateCondition<S> {
    let cond_name = format!("on_enter_state({:?})", target);
    OnEnterStateCondition {
        target,
        cond_name,
        read: PredicateRead::default(),
        was_active: false,
    }
}

/// Applies any queued [`NextState<S>`] transition to [`CurrentState<S>`].
pub fn apply_state_transitions<S: Clone + PartialEq + 'static>(
    mut current: ResMut<CurrentState<S>>,
    mut next: ResMut<NextState<S>>,
) {
    if let Some(new_state) = next.0.take() {
        current.0 = new_state;
    }
}

/// Maps enum variants 1:1 to named run stages; derive via `#[derive(StageEnum)]`.
pub trait StageName: Sized {
    /// Returns the stage name for this variant.
    fn stage_name(&self) -> &'static str;
    /// Returns all stage names in variant order.
    fn stage_names() -> &'static [&'static str];
    /// Returns the number of stages.
    fn num_stages() -> usize;
    /// Returns the variant for stage index `i`, or `None` if out of range.
    fn from_index(i: usize) -> Option<Self>;
}

/// Run condition returned by [`in_stage`].
pub struct InStageCondition {
    stage: String,
    cond_name: String,
    read: PredicateRead,
}

/// Disambiguation marker for the [`InStageCondition`] [`IntoCondition`] impl.
pub struct InStageMarker;

impl Condition for InStageCondition {
    fn evaluate(&mut self, resources: &[RefCell<Box<dyn Any>>]) -> bool {
        let borrow = resources[self.read.index()].borrow();
        let sm = borrow
            .downcast_ref::<SchedulerManager>()
            .expect("in_stage: SchedulerManager resource type mismatch");
        sm.stage_name.as_deref() == Some(self.stage.as_str())
    }
    fn prepare(
        &mut self,
        index: &HashMap<TypeId, usize>,
        _resources: &[RefCell<Box<dyn Any>>],
    ) -> Vec<String> {
        self.read.prepare::<SchedulerManager>(index)
    }
    fn accesses(&self) -> &[(usize, AccessKind)] {
        self.read.access.as_slice()
    }
    fn name(&self) -> &str {
        &self.cond_name
    }
}

impl IntoCondition<InStageMarker> for InStageCondition {
    type Condition = Self;
    fn into_condition(self) -> Self {
        self
    }
}

/// Run condition returning `true` while [`SchedulerManager::stage_name`] equals `name`.
pub fn in_stage(name: &str) -> InStageCondition {
    let cond_name = format!("in_stage({})", name);
    InStageCondition {
        stage: name.to_string(),
        cond_name,
        read: PredicateRead::default(),
    }
}

/// Run condition returned by [`on_enter_stage`].
pub struct OnEnterStageCondition {
    stage: String,
    cond_name: String,
    read: PredicateRead,
    /// Stage index of the last update, if the stage was active in it.
    active_index: Option<usize>,
}

/// Disambiguation marker for the [`OnEnterStageCondition`] [`IntoCondition`] impl.
pub struct OnEnterStageMarker;

impl Condition for OnEnterStageCondition {
    fn evaluate(&mut self, resources: &[RefCell<Box<dyn Any>>]) -> bool {
        let borrow = resources[self.read.index()].borrow();
        let sm = borrow
            .downcast_ref::<SchedulerManager>()
            .expect("on_enter_stage: SchedulerManager resource type mismatch");
        let is_active = sm.stage_name.as_deref() == Some(self.stage.as_str());
        // A stage without steps in between has no update that would show it.
        let stayed = self.active_index.is_some_and(|last| sm.index <= last + 1);
        self.active_index = is_active.then_some(sm.index);
        is_active && !stayed
    }
    fn prepare(
        &mut self,
        index: &HashMap<TypeId, usize>,
        _resources: &[RefCell<Box<dyn Any>>],
    ) -> Vec<String> {
        self.read.prepare::<SchedulerManager>(index)
    }
    fn accesses(&self) -> &[(usize, AccessKind)] {
        self.read.access.as_slice()
    }
    fn name(&self) -> &str {
        &self.cond_name
    }
}

impl IntoCondition<OnEnterStageMarker> for OnEnterStageCondition {
    type Condition = Self;
    fn into_condition(self) -> Self {
        self
    }
}

/// Run condition returning `true` only on the first timestep after entering stage `name`.
///
/// It never fires for a stage without steps, and fires again if one lies between two stages `name`.
pub fn on_enter_stage(name: &str) -> OnEnterStageCondition {
    let cond_name = format!("on_enter_stage({})", name);
    OnEnterStageCondition {
        stage: name.to_string(),
        cond_name,
        read: PredicateRead::default(),
        active_index: None,
    }
}

/// Run condition returned by [`first_stage_only`].
pub struct FirstStageOnlyCondition {
    read: PredicateRead,
}

/// Disambiguation marker for the [`FirstStageOnlyCondition`] [`IntoCondition`] impl.
pub struct FirstStageOnlyMarker;

impl Condition for FirstStageOnlyCondition {
    fn evaluate(&mut self, resources: &[RefCell<Box<dyn Any>>]) -> bool {
        let borrow = resources[self.read.index()].borrow();
        let sm = borrow
            .downcast_ref::<SchedulerManager>()
            .expect("first_stage_only: SchedulerManager resource type mismatch");
        sm.index == 0
    }
    fn prepare(
        &mut self,
        index: &HashMap<TypeId, usize>,
        _resources: &[RefCell<Box<dyn Any>>],
    ) -> Vec<String> {
        self.read.prepare::<SchedulerManager>(index)
    }
    fn accesses(&self) -> &[(usize, AccessKind)] {
        self.read.access.as_slice()
    }
    fn name(&self) -> &str {
        "first_stage_only()"
    }
}

impl IntoCondition<FirstStageOnlyMarker> for FirstStageOnlyCondition {
    type Condition = Self;
    fn into_condition(self) -> Self {
        self
    }
}

/// Run condition returning `true` only during stage index `0`.
///
/// Update systems with it never run if that stage has no steps.
pub fn first_stage_only() -> FirstStageOnlyCondition {
    FirstStageOnlyCondition {
        read: PredicateRead::default(),
    }
}

/// Synchronizes [`CurrentState<S>`] with [`SchedulerManager::index`] and requests stage advancement on state changes.
pub fn check_stage_advance<S: StageName + Clone + PartialEq + 'static>(
    mut current: ResMut<CurrentState<S>>,
    mut next: ResMut<NextState<S>>,
    mut sm: ResMut<SchedulerManager>,
    mut prev: Local<Option<S>>,
    mut prev_index: Local<Option<usize>>,
) {
    let idx = sm.index;
    if prev_index.as_ref() != Some(&idx) {
        // The state can already be this stage's if a stage without steps queued it.
        let jumped = prev_index.map_or(idx > 0, |last| idx > last + 1);
        if prev_index.is_some() || jumped {
            if let Some(target) = S::from_index(idx) {
                if jumped || current.0 != target {
                    current.0 = target.clone();
                    next.clear();
                    *prev = Some(target);
                }
            }
        } else if let Some(initial) = S::from_index(idx) {
            *prev = Some(initial);
        }
        *prev_index = Some(idx);
    }

    if prev.as_ref() != Some(&current.0) {
        if prev.is_some() {
            sm.advance_requested = true;
        }
        *prev = Some(current.0.clone());
    }
}

/// Central dependency-injection scheduler managing resources, system ordering, and timestep execution.
///
/// Honors `SIM_TRACE` (stderr system trace) and `SIM_SUPPRESS_WARNINGS` (suppresses schedule warnings).
pub struct Scheduler {
    pub(crate) setup_systems: Vec<(StoredSystemEntry, StoredPhase)>,
    pub(crate) update_systems: Vec<(StoredSystemEntry, StoredPhase)>,
    pub(crate) phase_namespaces: HashMap<TypeId, u32>,
    /// Flat resource storage indexed by registration slot.
    pub resources: Vec<RefCell<Box<dyn Any>>>,
    pub(crate) resource_index: HashMap<TypeId, usize>,
    pub(crate) print_schedule: bool,
    pub(crate) system_timings: Vec<f64>,
    pub(crate) timing_steps: usize,
    pub(crate) trace: bool,
    pub(crate) suppress_warnings: bool,
    pub(crate) stage_names: Vec<String>,
    #[allow(clippy::type_complexity)]
    pub(crate) warning_fn: Option<Box<dyn Fn(&[&str]) -> Vec<String>>>,
    pub(crate) schedule: Option<Schedule>,
    schedule_execution: ExecutionState,
    pub(crate) coherence_index: Option<usize>,
}

impl Default for Scheduler {
    fn default() -> Self {
        Scheduler {
            setup_systems: Vec::new(),
            update_systems: Vec::new(),
            phase_namespaces: HashMap::new(),
            resources: Vec::new(),
            resource_index: HashMap::new(),
            print_schedule: false,
            system_timings: Vec::new(),
            timing_steps: 0,
            trace: std::env::var("SIM_TRACE").is_ok(),
            suppress_warnings: std::env::var("SIM_SUPPRESS_WARNINGS").is_ok(),
            stage_names: Vec::new(),
            warning_fn: None,
            schedule: None,
            schedule_execution: ExecutionState::NotStarted,
            coherence_index: None,
        }
    }
}

impl Scheduler {
    /// Returns the number of completed update timesteps (partial progress to an exported seam is not counted).
    pub fn timing_steps(&self) -> usize {
        self.timing_steps
    }

    fn sort_and_validate_phase_groups(
        systems: &mut Vec<(StoredSystemEntry, StoredPhase)>,
        tie_break: TieBreak,
        errors: &mut Vec<String>,
    ) {
        systems.sort_by_key(|(_, phase)| phase.sort_key());
        let all = std::mem::take(systems);
        let mut groups: Vec<Vec<(StoredSystemEntry, StoredPhase)>> = Vec::new();
        for entry in all {
            let key = entry.1.sort_key();
            if let Some(last) = groups.last_mut() {
                if last[0].1.sort_key() == key {
                    last.push(entry);
                    continue;
                }
            }
            groups.push(vec![entry]);
        }

        for mut group in groups {
            let mut explicit_labels: HashMap<&str, &str> = HashMap::new();
            for (entry, phase) in &group {
                if let Some(label) = entry.label.as_deref() {
                    if let Some(previous) = explicit_labels.insert(label, entry.name.as_str()) {
                        errors.push(format!(
                            "  Duplicate system label \"{}\" in {}: systems \"{}\" and \"{}\". Give each system a distinct `.label(...)` key.",
                            label,
                            phase.phase_name(),
                            previous,
                            entry.name,
                        ));
                    }
                }
            }

            let mut known_labels: Vec<&str> = Vec::new();
            for (entry, _) in &group {
                known_labels.push(&entry.name);
                if let Some(lbl) = &entry.label {
                    known_labels.push(lbl);
                }
            }
            for (entry, phase) in &group {
                for req in &entry.requires {
                    if !known_labels.contains(&req.as_str()) {
                        errors.push(format!(
                            "  System \"{}\" in {} requires label \"{}\", but no such system label is present in that ScheduleSet. Add `.label(...)` to the target, correct the key, or use `.after(...)` for optional ordering.",
                            entry.name, phase.phase_name(), req,
                        ));
                    }
                }
            }

            topo_sort_group(&mut group, tie_break);
            systems.extend(group);
        }
    }

    /// Sorts systems by phase and constraints, resolves resource indices, and validates the schedule.
    pub fn organize_systems(&mut self) {
        let mut errors: Vec<String> = Vec::new();
        let (setup, update) = (&mut self.setup_systems, &mut self.update_systems);
        Self::sort_and_validate_phase_groups(setup, TieBreak::Registration, &mut errors);
        Self::sort_and_validate_phase_groups(update, TieBreak::Readiness, &mut errors);

        for (entry, _) in &mut self.setup_systems {
            for missing in entry.system.prepare(&self.resource_index, &self.resources) {
                errors.push(format!(
                    "  System \"{}\" requires `{}`",
                    entry.name, missing
                ));
            }
        }
        for (entry, _) in &mut self.update_systems {
            for missing in entry.system.prepare(&self.resource_index, &self.resources) {
                errors.push(format!(
                    "  System \"{}\" requires `{}`",
                    entry.name, missing
                ));
            }
        }
        if !errors.is_empty() {
            panic!("Schedule validation errors:\n{}", errors.join("\n"));
        }

        self.coherence_index = self
            .resource_index
            .get(&TypeId::of::<CoherenceRegistry>())
            .copied();
        if let Some(ci) = self.coherence_index {
            let mut guard = self.resources[ci].borrow_mut();
            guard
                .downcast_mut::<CoherenceRegistry>()
                .expect("coherence: slot is not a CoherenceRegistry")
                .resolve_indices(&self.resource_index);
        }

        self.system_timings = vec![0.0; self.update_systems.len()];
        self.validate_schedule();
    }

    /// Returns warnings produced by the registered [`set_warning_fn`](Self::set_warning_fn) callback, if any.
    pub fn schedule_warnings(&self) -> Vec<String> {
        if self.update_systems.is_empty() {
            return Vec::new();
        }
        match &self.warning_fn {
            Some(f) => {
                let phase_names: Vec<&str> = self
                    .update_systems
                    .iter()
                    .map(|(_, phase)| phase.phase_name())
                    .collect();
                f(&phase_names)
            }
            None => Vec::new(),
        }
    }

    fn validate_schedule(&self) {
        if self.suppress_warnings {
            return;
        }
        for warning in self.schedule_warnings() {
            eprintln!("{}", warning);
        }
    }

    /// Runs all setup systems in order.
    pub fn setup(&mut self) {
        let coh = self.coherence_index;
        for (entry, _) in self.setup_systems.iter_mut() {
            entry.system.run_with_coherence(&self.resources, coh);
        }
    }

    /// Executes one timestep using the installed [`Schedule`], or flat phase order if none is set.
    pub fn run(&mut self) {
        if self.schedule.is_some() {
            self.run_with_schedule();
        } else {
            self.run_flat();
        }
    }

    fn run_update_entry(&mut self, idx: usize) {
        let coh = self.coherence_index;
        let (entry, phase) = &mut self.update_systems[idx];
        if self.trace {
            eprintln!(
                "[step {}] {}: {}",
                self.timing_steps,
                phase.phase_name(),
                entry.name
            );
        }
        let t0 = std::time::Instant::now();
        entry.system.run_with_coherence(&self.resources, coh);
        self.system_timings[idx] += t0.elapsed().as_secs_f64();
    }

    /// Executes one flat `(namespace, index)`-sorted pass over all update systems.
    pub fn run_flat(&mut self) {
        for idx in 0..self.update_systems.len() {
            self.run_update_entry(idx);
        }
        self.timing_steps += 1;
    }

    /// Executes one timestep following the installed [`Schedule`].
    pub fn run_with_schedule(&mut self) {
        let sched = self
            .schedule
            .as_ref()
            .expect("Scheduler::run_with_schedule called without an installed Schedule");
        assert!(
            !schedule::contains_exported_seam(&sched.root),
            "Scheduler::run() cannot cross exported schedule seams; drive this schedule with `resume()` until ScheduleProgress::Complete"
        );
        assert!(matches!(
            self.schedule_execution,
            ExecutionState::NotStarted
        ));
        let mut sched = self.schedule.take().unwrap();
        let mut state = ExecutionState::NotStarted;
        let progress = self.advance_node(&mut sched.root, &mut state);
        debug_assert!(matches!(progress, NodeProgress::Complete));
        self.timing_steps += 1;
        self.schedule = Some(sched);
    }

    /// Advances execution to the next exported seam, or finishes the timestep if none remain.
    pub fn resume(&mut self) -> ScheduleProgress {
        let mut sched = self
            .schedule
            .take()
            .expect("Scheduler::resume called without an installed Schedule");
        let mut state = std::mem::take(&mut self.schedule_execution);
        let progress = match self.advance_node(&mut sched.root, &mut state) {
            NodeProgress::Yielded(seam) => ScheduleProgress::Yielded(seam),
            NodeProgress::Complete => {
                state = ExecutionState::NotStarted;
                self.timing_steps += 1;
                ScheduleProgress::Complete
            }
        };
        self.schedule_execution = state;
        self.schedule = Some(sched);
        progress
    }

    fn advance_node(
        &mut self,
        node: &mut ScheduleNode,
        state: &mut ExecutionState,
    ) -> NodeProgress {
        match node {
            ScheduleNode::Phase {
                type_id, variant, ..
            } => {
                if !matches!(state, ExecutionState::Complete) {
                    self.run_phase(*type_id, *variant);
                    *state = ExecutionState::Complete;
                }
                NodeProgress::Complete
            }
            ScheduleNode::ExportedSeam(seam) => match state {
                ExecutionState::NotStarted => {
                    *state = ExecutionState::SeamYielded;
                    NodeProgress::Yielded(*seam)
                }
                ExecutionState::SeamYielded | ExecutionState::Complete => {
                    *state = ExecutionState::Complete;
                    NodeProgress::Complete
                }
                _ => unreachable!("invalid exported seam execution state"),
            },
            ScheduleNode::Sequence(children) => {
                if matches!(state, ExecutionState::NotStarted) {
                    *state = ExecutionState::Sequence {
                        next: 0,
                        child: Box::default(),
                    };
                }
                let ExecutionState::Sequence { next, child } = state else {
                    unreachable!("invalid Sequence execution state")
                };
                while *next < children.len() {
                    match self.advance_node(&mut children[*next], child) {
                        NodeProgress::Yielded(s) => return NodeProgress::Yielded(s),
                        NodeProgress::Complete => {
                            *next += 1;
                            **child = ExecutionState::NotStarted;
                        }
                    }
                }
                *state = ExecutionState::Complete;
                NodeProgress::Complete
            }
            ScheduleNode::Branch { arms } => {
                if matches!(state, ExecutionState::NotStarted) {
                    *state = ExecutionState::Branch {
                        selected: None,
                        evaluated: false,
                        child: Box::default(),
                    };
                }
                let ExecutionState::Branch {
                    selected,
                    evaluated,
                    child,
                } = state
                else {
                    unreachable!("invalid Branch execution state")
                };
                if !*evaluated {
                    let coh = self.coherence_index;
                    *selected = arms
                        .iter_mut()
                        .position(|(cond, _)| cond.evaluate_with_coherence(&self.resources, coh));
                    *evaluated = true;
                }
                let Some(index) = *selected else {
                    *state = ExecutionState::Complete;
                    return NodeProgress::Complete;
                };
                match self.advance_node(&mut arms[index].1, child) {
                    NodeProgress::Yielded(s) => NodeProgress::Yielded(s),
                    NodeProgress::Complete => {
                        *state = ExecutionState::Complete;
                        NodeProgress::Complete
                    }
                }
            }
            ScheduleNode::Loop {
                body,
                until,
                max_iters,
                on_max,
            } => {
                if matches!(state, ExecutionState::NotStarted) {
                    *state = ExecutionState::Loop {
                        iterations: 0,
                        rollback: false,
                        child: Box::default(),
                    };
                }
                loop {
                    let ExecutionState::Loop {
                        iterations,
                        rollback,
                        child,
                    } = state
                    else {
                        unreachable!("invalid Loop execution state")
                    };
                    if *iterations == 0 && *max_iters == 0 && !*rollback {
                        match on_max {
                            OnMax::AcceptUnconverged => {
                                *state = ExecutionState::Complete;
                                return NodeProgress::Complete;
                            }
                            OnMax::Panic => panic!(
                                "Schedule Loop did not converge in 0 iterations (until = `{}`)",
                                until.name()
                            ),
                            OnMax::Rollback(_) => {
                                *rollback = true;
                            }
                        }
                    }
                    let target = if *rollback {
                        match on_max {
                            OnMax::Rollback(rb) => &mut **rb,
                            _ => unreachable!(),
                        }
                    } else {
                        &mut **body
                    };
                    match self.advance_node(target, child) {
                        NodeProgress::Yielded(s) => return NodeProgress::Yielded(s),
                        NodeProgress::Complete if *rollback => {
                            *state = ExecutionState::Complete;
                            return NodeProgress::Complete;
                        }
                        NodeProgress::Complete => {}
                    }
                    *iterations += 1;
                    **child = ExecutionState::NotStarted;
                    if until.evaluate_with_coherence(&self.resources, self.coherence_index) {
                        *state = ExecutionState::Complete;
                        return NodeProgress::Complete;
                    }
                    if *iterations >= *max_iters {
                        match on_max {
                            OnMax::AcceptUnconverged => {
                                *state = ExecutionState::Complete;
                                return NodeProgress::Complete;
                            }
                            OnMax::Panic => panic!(
                                "Schedule Loop did not converge in {} iterations (until = `{}`)",
                                max_iters,
                                until.name()
                            ),
                            OnMax::Rollback(_) => {
                                *rollback = true;
                            }
                        }
                    }
                }
            }
        }
    }

    /// Installs a hierarchical [`Schedule`] and assigns namespaces to matching phases.
    pub fn set_schedule(&mut self, mut schedule: Schedule) {
        assert!(
            matches!(self.schedule_execution, ExecutionState::NotStarted),
            "cannot replace a hierarchical Schedule while a timestep is suspended at an exported seam; finish the timestep with `resume()` first"
        );
        validate_exported_seams(&schedule.root);

        let mut counter: u32 = 0;
        let mut seen: HashMap<(TypeId, Option<u32>), u32> = HashMap::new();
        schedule::assign_namespaces(&mut schedule.root, &mut counter, &mut seen);

        let mut assignments: Vec<schedule::PhaseAssignment> = Vec::new();
        schedule::collect_phase_assignments(&schedule.root, &mut assignments);

        // Reject mixing whole-enum and per-variant references for one TypeId.
        for a in &assignments {
            if a.variant.is_none() {
                if let Some(other) = assignments
                    .iter()
                    .find(|b| b.type_id == a.type_id && b.variant.is_some())
                {
                    panic!(
                        "Schedule validation: phase type appears both as whole-enum \
                         (`then::<E>()`) and per-variant (`then_variant(E::V)`) \
                         in one tree. namespaces {} and {} would both claim systems.",
                        a.namespace, other.namespace,
                    );
                }
            }
        }

        for a in &assignments {
            if a.variant.is_none() {
                self.phase_namespaces.insert(a.type_id, a.namespace);
            }
            for (_, phase) in &mut self.setup_systems {
                if phase.schedule_type_id == a.type_id
                    && match a.variant {
                        Some(v) => phase.index == v,
                        None => true,
                    }
                {
                    phase.namespace = a.namespace;
                }
            }
            for (_, phase) in &mut self.update_systems {
                if phase.schedule_type_id == a.type_id
                    && match a.variant {
                        Some(v) => phase.index == v,
                        None => true,
                    }
                {
                    phase.namespace = a.namespace;
                }
            }
        }

        let errors =
            schedule::prepare_conditions(&mut schedule.root, &self.resource_index, &self.resources);
        if !errors.is_empty() {
            panic!(
                "Schedule validation errors (schedule conditions):\n  {}",
                errors.join("\n  ")
            );
        }

        self.schedule = Some(schedule);
        self.schedule_execution = ExecutionState::NotStarted;
    }

    /// Returns `true` if a [`Schedule`] is installed.
    pub fn has_schedule(&self) -> bool {
        self.schedule.is_some()
    }

    /// Runs the full simulation lifecycle: organize -> setup -> run loop -> timing summary.
    pub fn start(&mut self) {
        if !self
            .resource_index
            .contains_key(&TypeId::of::<SchedulerManager>())
        {
            self.add_scheduler_manager();
        }
        let mut schedule_state = SchedulerState::Setup;
        while !matches!(schedule_state, SchedulerState::End) {
            if matches!(schedule_state, SchedulerState::Setup) {
                self.organize_systems();
                if self.print_schedule {
                    self.write_dot("schedule.dot");
                }
                self.setup();

                let mut sm = self
                    .get_resource_mut::<SchedulerManager>()
                    .expect("SchedulerManager resource missing or wrong type");
                if matches!(sm.state, SchedulerState::Setup) {
                    sm.state = SchedulerState::Run;
                }
                drop(sm);
                self.after_stage_setup();
            }

            if matches!(schedule_state, SchedulerState::Run) {
                self.run();
            }

            let sm_idx = self.resource_index[&TypeId::of::<SchedulerManager>()];
            let mut binding = self.resources[sm_idx].borrow_mut();
            let sm = binding
                .downcast_mut::<SchedulerManager>()
                .expect("SchedulerManager resource missing or wrong type");
            schedule_state = sm.state;
        }

        if self.timing_steps > 0 && !self.system_timings.is_empty() {
            let total: f64 = self.system_timings.iter().sum();
            let pct_of = |t: f64| if total > 0.0 { t / total * 100.0 } else { 0.0 };
            let mut sorted: Vec<_> = self
                .update_systems
                .iter()
                .zip(self.system_timings.iter())
                .map(|((entry, _), &time)| (&entry.name, time, entry.system.group_info()))
                .collect::<Vec<_>>();
            sorted.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
            println!("\n--- Per-system timing ({} steps) ---", self.timing_steps);
            println!("{:<50} {:>10} {:>8}", "System", "Time(s)", "%");
            println!("{}", "-".repeat(70));
            for (name, time, group_info) in &sorted {
                println!("{:<50} {:>10.4} {:>7.1}%", name, time, pct_of(*time));
                if let Some(info) = group_info {
                    for ((sys_name, phase_name), inner_time) in
                        info.inner_systems.iter().zip(info.inner_timings.iter())
                    {
                        let label = format!("  {}: {}", phase_name, sys_name);
                        println!(
                            "{:<50} {:>10.4} {:>7.1}%",
                            label,
                            inner_time,
                            pct_of(*inner_time)
                        );
                    }
                }
            }
            println!("{}", "-".repeat(70));
            println!("{:<50} {:>10.4} {:>7.1}%", "TOTAL", total, 100.0);
        }
    }

    /// Registers a system to run once during the setup phase.
    ///
    /// Setup systems of a phase run in registration order. `.before()` and `.after()` move one
    /// only as far as they ask, and like for update systems have no effect without their target.
    pub fn add_setup_system<M>(
        &mut self,
        system: impl IntoScheduledSystem<M>,
        schedule_set: impl ScheduleSet,
    ) {
        let mut phase = StoredPhase::new(schedule_set);
        if let Some(&ns) = self.phase_namespaces.get(&phase.schedule_type_id) {
            phase.namespace = ns;
        }
        self.setup_systems.push((system.into_stored(), phase));
    }

    /// Registers a system to run every timestep in the given schedule set phase.
    ///
    /// Update systems of a phase without a constraint run in registration order, followed by those
    /// that wait for another one.
    pub fn add_update_system<M>(
        &mut self,
        system: impl IntoScheduledSystem<M>,
        schedule_set: impl ScheduleSet,
    ) {
        let mut phase = StoredPhase::new(schedule_set);
        if let Some(&ns) = self.phase_namespaces.get(&phase.schedule_type_id) {
            phase.namespace = ns;
        }
        self.update_systems.push((system.into_stored(), phase));
    }

    /// Returns `true` if an update system with the same type name is already registered.
    pub fn has_update_system<I, S: System + 'static>(
        &self,
        system: impl IntoSystem<I, System = S>,
    ) -> bool {
        let sys = system.into_system();
        let name = sys.name();
        self.update_systems
            .iter()
            .any(|(entry, _)| entry.name == name)
    }

    /// Assigns `namespace` to all past and future systems registered under [`ScheduleSet`] type `P`.
    pub fn set_schedule_namespace<P: ScheduleSet + 'static>(&mut self, namespace: u32) {
        let target = TypeId::of::<P>();
        self.phase_namespaces.insert(target, namespace);
        for (_, phase) in &mut self.setup_systems {
            if phase.schedule_type_id == target {
                phase.namespace = namespace;
            }
        }
        for (_, phase) in &mut self.update_systems {
            if phase.schedule_type_id == target {
                phase.namespace = namespace;
            }
        }
    }

    /// Removes an update system matching the function's type name.
    pub fn remove_update_system<I, S: System + 'static>(
        &mut self,
        system: impl IntoSystem<I, System = S>,
    ) {
        let sys = system.into_system();
        let name = sys.name();
        self.update_systems.retain(|(entry, _)| entry.name != name);
    }

    /// Removes all update systems whose explicit label matches `label`.
    pub fn remove_update_system_by_label(&mut self, label: &str) {
        self.update_systems
            .retain(|(entry, _)| entry.label.as_deref() != Some(label));
    }

    /// Calls the [`AfterStageSetup`] hook, if one is registered.
    pub fn after_stage_setup(&self) {
        let hook = self
            .get_resource_ref::<AfterStageSetup>()
            .map(|hook| hook.0);
        if let Some(hook) = hook {
            hook(self);
        }
    }

    /// Registers a default [`SchedulerManager`] resource (called automatically by [`start`](Self::start)).
    pub fn add_scheduler_manager(&mut self) {
        self.add_resource(SchedulerManager::new());
    }

    /// Inserts or replaces a typed resource in place.
    pub fn add_resource<R: 'static>(&mut self, res: R) {
        let type_id = TypeId::of::<R>();
        if let Some(&idx) = self.resource_index.get(&type_id) {
            self.resources[idx] = RefCell::new(Box::new(res));
        } else {
            let idx = self.resources.len();
            self.resources.push(RefCell::new(Box::new(res)));
            self.resource_index.insert(type_id, idx);
        }
    }

    /// Returns the [`RefCell`] slot for `res`, or `None` if unregistered.
    pub fn get_mut_resource(&mut self, res: TypeId) -> Option<&RefCell<Box<dyn Any>>> {
        self.resource_index
            .get(&res)
            .map(|&idx| &self.resources[idx])
    }

    /// Returns the [`RefCell`] slot for `res` via shared `&self`, or `None` if unregistered.
    pub fn resource_cell(&self, res: TypeId) -> Option<&RefCell<Box<dyn Any>>> {
        self.resource_index
            .get(&res)
            .map(|&idx| &self.resources[idx])
    }

    /// Returns a shared borrow of resource `R`, or `None` if unregistered.
    pub fn get_resource_ref<R: 'static>(&self) -> Option<std::cell::Ref<'_, R>> {
        self.resource_index.get(&TypeId::of::<R>()).map(|&idx| {
            std::cell::Ref::map(self.resources[idx].borrow(), |b| {
                b.downcast_ref::<R>()
                    .expect("get_resource_ref: resource type mismatch during downcast")
            })
        })
    }

    /// Returns a mutable borrow of resource `R`, or `None` if unregistered.
    pub fn get_resource_mut<R: 'static>(&self) -> Option<std::cell::RefMut<'_, R>> {
        self.resource_index.get(&TypeId::of::<R>()).map(|&idx| {
            std::cell::RefMut::map(self.resources[idx].borrow_mut(), |b| {
                b.downcast_mut::<R>()
                    .expect("get_resource_mut: resource type mismatch during downcast")
            })
        })
    }

    /// Enables writing `schedule.dot` after organizing systems.
    pub fn enable_schedule_print(&mut self) {
        self.print_schedule = true;
    }

    /// Sets stage names for multi-stage runs and per-stage DOT output.
    pub fn set_stage_names(&mut self, names: &[&str]) {
        self.stage_names = names.iter().map(|s| s.to_string()).collect();
    }

    /// Registers a callback that inspects update phase names and returns schedule warning strings.
    pub fn set_warning_fn(&mut self, f: impl Fn(&[&str]) -> Vec<String> + 'static) {
        self.warning_fn = Some(Box::new(f));
    }
}

/// Lifecycle phase of the scheduler's main loop.
#[derive(Debug, Clone, Copy)]
pub enum SchedulerState {
    /// Organizing systems and running setup systems.
    Setup,
    /// Running update systems each timestep.
    Run,
    /// Exiting the main loop and printing timing results.
    End,
}

/// Hook that `start` calls after the setup of each stage; it may leave a stage that needs no update.
///
/// Callers that drive `run` or `resume` themselves do not call it.
pub struct AfterStageSetup(pub fn(&Scheduler));

/// Resource tracking the scheduler lifecycle state and active run stage.
pub struct SchedulerManager {
    /// Current lifecycle phase.
    pub state: SchedulerState,
    /// Active run stage index.
    pub index: usize,
    /// Active run stage name, if set.
    pub stage_name: Option<String>,
    /// Requests advancing to the next stage at end of step when `true`.
    pub advance_requested: bool,
}

impl Default for SchedulerManager {
    fn default() -> Self {
        SchedulerManager {
            state: SchedulerState::Setup,
            index: 0,
            stage_name: None,
            advance_requested: false,
        }
    }
}

impl SchedulerManager {
    /// Creates a `SchedulerManager` in `Setup` state at stage `0`.
    pub fn new() -> Self {
        Self::default()
    }
}
