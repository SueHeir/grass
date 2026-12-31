//! Multi-stage run driver and stage-override merging.

use std::any::TypeId;
use std::fmt;

use grass_app::{
    App, AppError, ConfigDescription, Plugin, PrepareCheck, ScheduleSetupSet, StageNames,
};
use grass_derive::ConfigDescription as DeriveConfigDescription;
use grass_scheduler::{
    first_stage_only, prelude::*, AfterStageSetup, Res, ResMut, Scheduler, SchedulerManager,
    SchedulerState, SystemKey, SystemLabel,
};
use serde::{Deserialize, Serialize};

use crate::clock::SimClock;
use crate::config::{deep_merge, Config, DescribedConfig};
use crate::{advance_step, SimClockPlugin};

/// Schedule namespace for [`RunSchedule`] (runs after solver and observability phases).
pub const RUN_NAMESPACE: u32 = 1000;

/// Type-level label for [`update_cycle`].
pub struct UpdateCycleSystem;

impl SystemLabel for UpdateCycleSystem {
    const NAME: &'static str = "update_cycle";
}

/// Scheduler key for [`update_cycle`].
pub const UPDATE_CYCLE: SystemKey<UpdateCycleSystem> = SystemKey::new();

/// Schedule sets owned by [`RunPlugin`].
#[derive(Debug, Clone, Copy, ScheduleSet)]
pub enum RunSchedule {
    /// Runs [`advance_step`] and [`update_cycle`].
    Cycle,
}

fn default_steps() -> u32 {
    1000
}

/// Settings for one `[run]` / `[[run]]` stage.
#[derive(Serialize, Deserialize, Clone, Debug, DeriveConfigDescription)]
#[config_description(
    section = "run",
    narrative = "One run stage. Repeat [[run]] for multi-stage workflows; unrecognised keys are preserved as stage overrides.",
    array_table
)]
pub struct StageConfig {
    /// Optional stage name matched against [`StageNames`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Number of timesteps to run in this stage; `0` runs its setup only.
    #[serde(default = "default_steps")]
    pub steps: u32,
    /// Per-stage timestep size (`0.0` leaves the integrator default unchanged).
    #[serde(default)]
    pub dt: f64,
    /// Run the setup of this stage but none of its steps.
    #[serde(default)]
    pub skip: bool,
    /// Hint requesting a final dump or checkpoint at stage end.
    #[serde(default)]
    pub save_at_end: bool,
    /// Extra TOML keys deep-merged into [`StageOverrides`] for this stage.
    #[serde(flatten)]
    pub overrides: toml::Table,
}

impl Default for StageConfig {
    fn default() -> Self {
        Self {
            name: None,
            steps: default_steps(),
            dt: 0.0,
            skip: false,
            save_at_end: false,
            overrides: toml::Table::new(),
        }
    }
}

/// Ordered run stages parsed from `[run]` or `[[run]]`.
#[derive(Clone, Debug)]
pub struct RunConfig {
    /// Configured stages in execution order.
    pub stages: Vec<StageConfig>,
}

impl RunConfig {
    /// Returns the stage at `index`, clamped to the last stage; panics if `stages` is empty.
    pub fn current_stage(&self, index: usize) -> &StageConfig {
        assert!(!self.stages.is_empty(), "RunConfig has no stages");
        &self.stages[index.min(self.stages.len() - 1)]
    }
    /// Returns the number of configured stages.
    pub fn num_stages(&self) -> usize {
        self.stages.len()
    }

    /// Parses `[run]` or `[[run]]` from `config`, exiting on malformed `[[run]]` entries.
    pub fn from_config(config: &Config) -> Self {
        match config.table.get("run") {
            Some(toml::Value::Array(arr)) => {
                let stages: Vec<StageConfig> = arr
                    .iter()
                    .enumerate()
                    .map(|(idx, v)| match v.clone().try_into::<StageConfig>() {
                        Ok(s) => s,
                        Err(e) => {
                            eprintln!();
                            eprintln!(
                                "ERROR: Failed to parse [[run]] stage {} in config file.",
                                idx
                            );
                            eprintln!("  {}", e);
                            eprintln!();
                            eprintln!(
                                "  Hint: check that all field names are spelled correctly \
                                 and values have the right type."
                            );
                            std::process::exit(1);
                        }
                    })
                    .collect();
                if stages.is_empty() {
                    RunConfig::default()
                } else {
                    RunConfig { stages }
                }
            }
            Some(toml::Value::Table(_)) => {
                let stage: StageConfig = config.section("run");
                RunConfig {
                    stages: vec![stage],
                }
            }
            _ => RunConfig::default(),
        }
    }
}

impl Default for RunConfig {
    fn default() -> Self {
        Self {
            stages: vec![StageConfig::default()],
        }
    }
}

/// Per-stage and total cycle counters maintained by [`update_cycle`].
pub struct RunState {
    /// Total cycles executed across all stages.
    pub total_cycle: usize,
    /// Cycles executed in each stage, indexed by stage.
    pub cycle_count: Vec<u32>,
    /// Target cycle count for each stage, indexed by stage.
    pub cycle_remaining: Vec<u32>,
}

impl Default for RunState {
    fn default() -> Self {
        Self::new()
    }
}

impl RunState {
    /// Creates a `RunState` with zeroed counters.
    pub fn new() -> Self {
        Self {
            total_cycle: 0,
            cycle_count: Vec::new(),
            cycle_remaining: Vec::new(),
        }
    }
}

/// Global config table deep-merged with the active stage's `overrides`.
pub struct StageOverrides {
    /// Merged TOML table for the active stage.
    pub table: toml::Table,
}

/// Error returned when a present [`StageOverrides`] section fails to deserialize.
#[derive(Debug)]
pub struct StageOverrideSectionError {
    key: String,
    source: toml::de::Error,
}

impl StageOverrideSectionError {
    /// Section key that failed to deserialize.
    pub fn key(&self) -> &str {
        &self.key
    }

    /// Underlying TOML deserialization error.
    pub fn source(&self) -> &toml::de::Error {
        &self.source
    }
}

impl fmt::Display for StageOverrideSectionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "failed to parse [{}] section in StageOverrides: {}",
            self.key, self.source
        )
    }
}

impl std::error::Error for StageOverrideSectionError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}

impl StageOverrides {
    /// Deserializes `[key]` from the merged table, returning `Ok(None)` if absent.
    pub fn try_section<T: serde::de::DeserializeOwned>(
        &self,
        key: &str,
    ) -> Result<Option<T>, StageOverrideSectionError> {
        match self.table.get(key) {
            None => Ok(None),
            Some(value) => value.clone().try_into::<T>().map(Some).map_err(|source| {
                StageOverrideSectionError {
                    key: key.to_string(),
                    source,
                }
            }),
        }
    }

    /// Deserializes `[key]` from the merged table, returning `T::default()` if absent and exiting on parse error.
    pub fn section<T: serde::de::DeserializeOwned + Default>(&self, key: &str) -> T {
        match self.try_section(key) {
            Ok(Some(value)) => value,
            Ok(None) => T::default(),
            Err(e) => {
                eprintln!();
                eprintln!(
                    "ERROR: Failed to parse [{}] section in StageOverrides.",
                    e.key()
                );
                eprintln!("  {}", e.source());
                eprintln!();
                eprintln!(
                    "  Hint: this section is the global config deep-merged with the current \
                     [[run]] stage overrides. Check per-stage override field names and value types."
                );
                eprintln!(
                    "  Run with --generate-config to see the base configuration, then compare \
                     the override shape for this stage."
                );
                std::process::exit(1);
            }
        }
    }

    /// Deserializes `[key]` from the merged table, returning `T::default()` if absent or malformed.
    pub fn section_or_default<T: serde::de::DeserializeOwned + Default>(&self, key: &str) -> T {
        self.try_section(key).ok().flatten().unwrap_or_default()
    }
}

/// `(section_key, description)` pairs that emit a warning when overridden after stage 0.
#[derive(Default)]
pub struct FirstStageOnlyConfigs(pub Vec<(String, String)>);

/// Error returned when TOML `[[run]]` stages do not match [`StageNames`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StageValidationError {
    /// The number of TOML stages differs from the number of `StageEnum` variants.
    StageCountMismatch {
        /// Number of `[run]` / `[[run]]` stages parsed from TOML.
        toml_count: usize,
        /// Number of variants in the `StageEnum`.
        enum_count: usize,
        /// Stage names declared by `StageEnum`, in order.
        expected_names: Vec<String>,
        /// Stage names found in TOML, in order. `None` means missing `name`.
        toml_names: Vec<Option<String>>,
    },
    /// A TOML stage has a `name`, but it does not match the enum at that index.
    StageNameMismatch {
        /// Zero-based stage index.
        index: usize,
        /// Name declared by `StageEnum` for this index.
        expected: String,
        /// Name found in TOML for this index.
        actual: String,
    },
    /// A TOML stage is missing `name` while `StageAdvancePlugin` is active.
    MissingStageName {
        /// Zero-based stage index.
        index: usize,
        /// Name declared by `StageEnum` for this index.
        expected: String,
    },
}

impl fmt::Display for StageValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StageValidationError::StageCountMismatch {
                toml_count,
                enum_count,
                expected_names,
                toml_names,
            } => write!(
                f,
                "stage count mismatch: {} [[run]] stages in TOML, but StageEnum has {} variants. \
                 Expected stage names: {:?}. TOML stage names: {:?}.",
                toml_count, enum_count, expected_names, toml_names
            ),
            StageValidationError::StageNameMismatch {
                index,
                expected,
                actual,
            } => write!(
                f,
                "stage {} name mismatch: TOML has \"{}\", but StageEnum expects \"{}\".",
                index, actual, expected
            ),
            StageValidationError::MissingStageName { index, expected } => write!(
                f,
                "stage {} is missing a name in TOML. Expected name: \"{}\".",
                index, expected
            ),
        }
    }
}

impl std::error::Error for StageValidationError {}

/// Installs [`RunConfig`], [`RunState`], [`StageOverrides`], [`SimClockPlugin`] (if absent), and stage/cycle systems.
pub struct RunPlugin;

impl Plugin for RunPlugin {
    fn build(&self, app: &mut App) {
        let run_config = if let Some(cell) = app.get_mut_resource(TypeId::of::<Config>()) {
            let raw = cell.borrow();
            let cfg = raw
                .downcast_ref::<Config>()
                .expect("Config resource has wrong type — this is a bug in grass_io");
            RunConfig::from_config(cfg)
        } else {
            RunConfig::default()
        };

        app.add_resource(run_config);
        app.add_resource(StageOverrides {
            table: toml::Table::new(),
        });
        app.add_resource(RunState::new());
        app.add_resource(AfterStageSetup(leave_stage_without_steps));
        app.add_resource(PrepareCheck(refuse_stages_without_start));

        if app.get_resource_ref::<SimClock>().is_none() {
            app.add_plugins(SimClockPlugin);
        }

        app.set_schedule_namespace::<RunSchedule>(RUN_NAMESPACE);

        app.add_setup_system(set_stage_name, ScheduleSetupSet::PreSetup);
        app.add_setup_system(run_read_input, ScheduleSetupSet::Setup);

        if !app.has_update_system(advance_step) {
            app.add_update_system(advance_step, RunSchedule::Cycle);
        }
        app.add_update_system(update_cycle.label(UPDATE_CYCLE), RunSchedule::Cycle);

        app.add_setup_system(
            validate_stages.run_if(first_stage_only()),
            ScheduleSetupSet::PreSetup,
        );
    }

    fn config_description(&self) -> Option<ConfigDescription> {
        Some(StageConfig::description())
    }

    fn schedule_labels(&self) -> Vec<&'static str> {
        vec![
            "ScheduleSetupSet::PreSetup",
            "ScheduleSetupSet::Setup",
            "RunSchedule::Cycle (namespace 1000)",
            "update_cycle",
        ]
    }

    fn extension_points(&self) -> Vec<&'static str> {
        vec!["StageOverrides::section", "UPDATE_CYCLE"]
    }
}

/// Copies the active stage name into [`SchedulerManager`] and merges stage overrides.
pub fn set_stage_name(
    run_config: Res<RunConfig>,
    config: Option<Res<Config>>,
    first_stage_only: Option<Res<FirstStageOnlyConfigs>>,
    mut scheduler_manager: ResMut<SchedulerManager>,
    mut stage_overrides: ResMut<StageOverrides>,
) {
    let index = scheduler_manager.index;
    if index >= run_config.num_stages() {
        return;
    }
    let stage = run_config.current_stage(index);
    scheduler_manager.stage_name = stage.name.clone();

    if index > 0 {
        if let Some(list) = first_stage_only.as_deref() {
            for (section, description) in &list.0 {
                if stage.overrides.contains_key(section) {
                    let stage_label = stage.name.as_deref().unwrap_or("unnamed");
                    eprintln!(
                        "WARNING: Stage {} [{}] overrides [{}], but {} only runs in the first \
                         stage. This override will be ignored.",
                        index, stage_label, section, description
                    );
                }
            }
        }
    }

    let mut merged = config
        .as_deref()
        .map(|c| c.table.clone())
        .unwrap_or_default();
    merged.remove("run");
    deep_merge(&mut merged, &stage.overrides);
    stage_overrides.table = merged;
}

/// Initializes per-stage cycle counters and prints a run-start banner.
pub fn run_read_input(
    config: Res<RunConfig>,
    scheduler_manager: Res<SchedulerManager>,
    mut run_state: ResMut<RunState>,
) {
    let index = scheduler_manager.index;
    if index >= config.num_stages() {
        return;
    }

    let stage = config.current_stage(index);
    let stage_label = stage.name.as_deref().unwrap_or("(unnamed)");

    if stage.skip {
        println!("Skipping stage {} [{}]", index, stage_label);
        run_state.cycle_count.push(0);
        run_state.cycle_remaining.push(0);
        return;
    }

    if config.num_stages() > 1 {
        println!(
            "Run stage {} [{}]: {} steps",
            index, stage_label, stage.steps
        );
    } else {
        println!("Run: {} steps", stage.steps);
    }
    run_state.cycle_count.push(0);
    run_state.cycle_remaining.push(stage.steps);
}

/// Refuses stages that only `App::start` handles; `App::run` neither sets up a later stage nor skips one.
fn refuse_stages_without_start(app: &App) -> Result<(), AppError> {
    let Some(config) = app.get_resource_ref::<RunConfig>() else {
        return Ok(());
    };
    let reason = match config.stages.as_slice() {
        [stage] if stage.skip => "skips its only stage".to_string(),
        [stage] if stage.steps == 0 => "has a stage of 0 steps".to_string(),
        [_] => return Ok(()),
        stages => format!("has {} [[run]] stages", stages.len()),
    };
    Err(AppError::SetupSystem {
        system_name: "RunPlugin".to_string(),
        message: format!(
            "App::prepare runs a single stage, but the configuration {reason}. Configure one stage \
             with at least one step, or use App::start"
        ),
    })
}

/// Leaves a stage that has no steps before its first update.
fn leave_stage_without_steps(scheduler: &Scheduler) {
    let (Some(state), Some(config), Some(mut manager)) = (
        scheduler.get_resource_ref::<RunState>(),
        scheduler.get_resource_ref::<RunConfig>(),
        scheduler.get_resource_mut::<SchedulerManager>(),
    ) else {
        return;
    };
    let empty = state.cycle_remaining.get(manager.index) == Some(&0);
    if empty && matches!(manager.state, SchedulerState::Run) {
        next_stage(&mut manager, &config);
    }
}

/// Moves on to the setup of the next stage, or ends the run after the last one.
fn next_stage(manager: &mut SchedulerManager, config: &RunConfig) {
    manager.advance_requested = false;
    manager.index += 1;
    manager.state = if manager.index >= config.num_stages() {
        SchedulerState::End
    } else {
        SchedulerState::Setup
    };
}

/// Increments cycle counters, advances stages on completion or [`SchedulerManager::advance_requested`], and ends after the last stage.
pub fn update_cycle(
    mut run_state: ResMut<RunState>,
    mut scheduler_manager: ResMut<SchedulerManager>,
    run_config: Res<RunConfig>,
) {
    let index = scheduler_manager.index;
    let Some(&remaining) = run_state.cycle_remaining.get(index) else {
        scheduler_manager.state = SchedulerState::End;
        return;
    };

    // Only a caller that drives `run` itself gets here without steps left.
    if remaining == 0 {
        next_stage(&mut scheduler_manager, &run_config);
        return;
    }

    run_state.cycle_count[index] += 1;
    run_state.total_cycle += 1;

    let steps_done = run_state.cycle_count[index] == run_state.cycle_remaining[index];
    let advance = scheduler_manager.advance_requested;

    if steps_done || advance {
        next_stage(&mut scheduler_manager, &run_config);
    }
}

/// Validates that TOML `[[run]]` stage count and names match [`StageNames`].
pub fn try_validate_stages(
    run_config: &RunConfig,
    stage_names: &StageNames,
) -> Result<(), StageValidationError> {
    let expected = stage_names.0;
    let actual: Vec<Option<String>> = run_config
        .stages
        .iter()
        .map(|s| s.name.as_deref().map(str::to_string))
        .collect();

    if run_config.stages.len() != expected.len() {
        return Err(StageValidationError::StageCountMismatch {
            toml_count: run_config.stages.len(),
            enum_count: expected.len(),
            expected_names: expected.iter().map(|name| (*name).to_string()).collect(),
            toml_names: actual,
        });
    }

    for (i, (expected_name, stage)) in expected.iter().zip(run_config.stages.iter()).enumerate() {
        match &stage.name {
            Some(name) if name != expected_name => {
                return Err(StageValidationError::StageNameMismatch {
                    index: i,
                    expected: (*expected_name).to_string(),
                    actual: name.clone(),
                });
            }
            None => {
                return Err(StageValidationError::MissingStageName {
                    index: i,
                    expected: (*expected_name).to_string(),
                });
            }
            _ => {}
        }
    }

    Ok(())
}

fn report_stage_validation_error(error: &StageValidationError) -> ! {
    eprintln!();
    eprintln!("ERROR: Failed to validate [[run]] stages against StageEnum.");
    eprintln!("  {}", error);
    eprintln!();
    eprintln!(
        "  Hint: when using StageAdvancePlugin, every [[run]] stage must have a \
         `name`, and the stage count and names must match the #[stage(\"...\")] \
         declarations in order."
    );
    eprintln!("  Run with --generate-config to inspect the expected run-stage shape.");
    std::process::exit(1);
}

/// Validates TOML `[[run]]` stages against [`StageNames`] when present.
pub fn validate_stages(
    run_config: Res<RunConfig>,
    stage_names: Option<Res<StageNames>>,
    scheduler_manager: Res<SchedulerManager>,
) {
    let Some(stage_names) = stage_names else {
        return;
    };
    if scheduler_manager.index != 0 {
        return;
    }

    try_validate_stages(&run_config, &stage_names)
        .unwrap_or_else(|error| report_stage_validation_error(&error));
}

#[cfg(test)]
mod tests {
    use super::*;
    use grass_app::{StageAdvancePlugin, StatesPlugin};

    /// Runs before [`RunSchedule`], like the phases of a solver.
    #[derive(Debug, Clone, Copy, ScheduleSet)]
    enum Physics {
        Step,
    }

    #[derive(Default, Debug, PartialEq)]
    struct Counts {
        setup: usize,
        first: usize,
        updates: usize,
    }

    fn staged_app(stages: &str) -> App {
        let mut app = App::new();
        app.add_resource(Config::from_str(stages));
        app.add_resource(Counts::default());
        app.add_plugins(RunPlugin);
        app.add_setup_system(
            |mut counts: ResMut<Counts>, manager: Res<SchedulerManager>| {
                assert_eq!(manager.index, counts.setup);
                counts.setup += 1;
            },
            ScheduleSetupSet::PostSetup,
        );
        app.add_setup_system(
            (|mut counts: ResMut<Counts>| counts.first += 1).run_if(first_stage_only()),
            ScheduleSetupSet::Setup,
        );
        app.add_update_system(
            |mut counts: ResMut<Counts>| counts.updates += 1,
            Physics::Step,
        );
        app
    }

    /// Both loops: `start` of a plain app, and of one with a fallible setup system.
    const LOOPS: [fn(&mut App); 2] = [App::start, |app| {
        app.add_fallible_setup_system("input", |_: &mut App| Ok(()), ScheduleSetupSet::PreSetup);
        app.try_start().unwrap();
    }];

    #[test]
    fn stages_without_steps_run_setup_but_no_update() {
        for start in LOOPS {
            for (stages, updates, setup, cycles) in [
                (
                    "[[run]]\nsteps = 2\n[[run]]\nskip = true\n[[run]]\nsteps = 0",
                    2,
                    3,
                    vec![2, 0, 0],
                ),
                ("[[run]]\nskip = true\n[[run]]\nsteps = 3", 3, 2, vec![0, 3]),
                ("[[run]]\nsteps = 0", 0, 1, vec![0]),
                ("[[run]]\nsteps = 0\n[[run]]\nsteps = 2", 2, 2, vec![0, 2]),
                ("[[run]]\nsteps = 1\n[[run]]\nsteps = 2", 3, 2, vec![1, 2]),
            ] {
                let mut app = staged_app(stages);
                start(&mut app);
                let counts = Counts {
                    setup,
                    first: 1,
                    updates,
                };
                assert_eq!(*app.get_resource_ref::<Counts>().unwrap(), counts);
                let run = app.get_resource_ref::<RunState>().unwrap();
                assert_eq!((run.total_cycle, &run.cycle_count), (updates, &cycles));
                let clock = app.get_resource_ref::<SimClock>().unwrap();
                assert_eq!(clock.step, updates as u64);
                let manager = app.get_resource_ref::<SchedulerManager>().unwrap();
                assert!(matches!(manager.state, SchedulerState::End));
                assert_eq!(manager.index, setup);
            }
        }
    }

    /// A stop requested in a stage ends that stage only, and each stage sees its own overrides.
    #[test]
    fn a_requested_advance_and_overrides_stay_in_their_stage() {
        #[derive(Default)]
        struct Seen(Vec<(&'static str, u32)>);
        let stages = "[solver]\nevery = 1\n\
             [[run]]\nskip = true\nsolver = { every = 2 }\n\
             [[run]]\nsteps = 5\nsolver = { every = 3 }\n\
             [[run]]\nsteps = 0\nsolver = { every = 4 }\n\
             [[run]]\nsteps = 2";
        for start in LOOPS {
            let mut app = staged_app(stages);
            app.add_resource(Seen::default());
            app.add_setup_system(
                |mut seen: ResMut<Seen>,
                 table: Res<StageOverrides>,
                 mut manager: ResMut<SchedulerManager>| {
                    let knobs: SolverKnobs = table.section("solver");
                    seen.0.push(("setup", knobs.every));
                    // Stages 0 and 2 have no step in which this could take effect.
                    manager.advance_requested = manager.index % 2 == 0;
                },
                ScheduleSetupSet::PostSetup,
            );
            app.add_update_system(
                |mut seen: ResMut<Seen>,
                 table: Res<StageOverrides>,
                 run: Res<RunState>,
                 mut manager: ResMut<SchedulerManager>| {
                    let knobs: SolverKnobs = table.section("solver");
                    seen.0.push(("update", knobs.every));
                    manager.advance_requested |=
                        manager.index == 1 && run.cycle_count.get(1) == Some(&1);
                },
                Physics::Step,
            );
            start(&mut app);
            let seen = [
                ("setup", 2),
                ("setup", 3),
                ("update", 3),
                ("update", 3),
                ("setup", 4),
                ("setup", 1),
                ("update", 1),
                ("update", 1),
            ];
            assert_eq!(app.get_resource_ref::<Seen>().unwrap().0, seen);
            let run = app.get_resource_ref::<RunState>().unwrap();
            assert_eq!((run.total_cycle, &run.cycle_count), (4, &vec![0, 2, 0, 2]));
        }
    }

    #[derive(Clone, Debug, Default, PartialEq)]
    enum Stage {
        #[default]
        Fill,
        Settle,
        Flow,
        Drain,
    }

    impl StageName for Stage {
        fn stage_name(&self) -> &'static str {
            Self::stage_names()[self.clone() as usize]
        }
        fn stage_names() -> &'static [&'static str] {
            &["fill", "settle", "flow", "drain"]
        }
        fn num_stages() -> usize {
            4
        }
        fn from_index(index: usize) -> Option<Self> {
            [Self::Fill, Self::Settle, Self::Flow, Self::Drain]
                .get(index)
                .cloned()
        }
    }

    /// A setup system that ends the run ends it in both loops, also in a stage without steps.
    #[test]
    fn a_setup_system_can_end_the_run() {
        for start in LOOPS {
            for (steps, cycles) in [([2, 3, 4], vec![2, 0]), ([2, 0, 4], vec![2, 0])] {
                let stages = steps.map(|n| format!("[[run]]\nsteps = {n}\n"));
                let mut app = staged_app(&stages.concat());
                app.add_setup_system(
                    |mut manager: ResMut<SchedulerManager>| {
                        if manager.index == 1 {
                            manager.state = SchedulerState::End;
                        }
                    },
                    ScheduleSetupSet::PostSetup,
                );
                start(&mut app);
                let run = app.get_resource_ref::<RunState>().unwrap();
                assert_eq!(run.cycle_count, cycles);
            }
        }
    }

    fn typed_app(steps: [u32; 4], advance_first: bool) -> App {
        let stages = Stage::stage_names().iter().zip(steps);
        let stages = stages.map(|(name, n)| format!("[[run]]\nname = \"{name}\"\nsteps = {n}\n"));
        let mut app = staged_app(&stages.collect::<String>());
        if advance_first {
            app.add_plugins(StageAdvancePlugin::<Stage>::new(Physics::Step));
        }
        app.add_plugins(StatesPlugin::new(Stage::Fill, Physics::Step));
        if !advance_first {
            app.add_plugins(StageAdvancePlugin::<Stage>::new(Physics::Step));
        }
        app
    }

    fn check_typed_run(mut app: App, cycles: [u32; 4]) {
        app.start();
        let run = app.get_resource_ref::<RunState>().unwrap();
        assert_eq!(run.cycle_count, cycles);
        let state = app.get_resource_ref::<CurrentState<Stage>>().unwrap();
        assert_eq!(state.0, Stage::Drain);
    }

    /// The typed state follows the stage index over a skipped stage without ending the next one.
    #[test]
    fn typed_stages_follow_skipped_ones() {
        for steps in [[0, 3, 2, 1], [2, 0, 3, 1], [0, 0, 3, 2], [2, 0, 0, 3]] {
            for advance_first in [false, true] {
                check_typed_run(typed_app(steps, advance_first), steps);
            }
        }
    }

    /// A transition queued in the setup of a stage without steps does not end the next one.
    #[test]
    fn a_transition_queued_in_an_empty_stage_does_not_end_the_next() {
        for (steps, empty, target) in [
            ([2, 0, 2, 2], 1, Stage::Flow),
            ([2, 0, 2, 2], 1, Stage::Drain),
            ([0, 2, 2, 2], 0, Stage::Settle),
            ([2, 0, 0, 2], 1, Stage::Drain),
        ] {
            for advance_first in [false, true] {
                let (mut app, target) = (typed_app(steps, advance_first), target.clone());
                app.add_setup_system(
                    move |manager: Res<SchedulerManager>, mut next: ResMut<NextState<Stage>>| {
                        if manager.index == empty {
                            next.set(target.clone());
                        }
                    },
                    ScheduleSetupSet::Setup,
                );
                check_typed_run(app, steps);
            }
        }
    }

    #[test]
    fn a_stage_is_entered_again_after_a_skipped_one() {
        #[derive(Default)]
        struct Entered(Vec<usize>);
        let mut app = staged_app(
            "[[run]]\nname = \"flow\"\nsteps = 2\n[[run]]\nname = \"pause\"\nskip = true\n\
             [[run]]\nname = \"flow\"\nsteps = 2",
        );
        app.add_resource(Entered::default());
        app.add_update_system(
            (|mut entered: ResMut<Entered>, run: Res<RunState>| entered.0.push(run.total_cycle))
                .run_if(on_enter_stage("flow")),
            Physics::Step,
        );
        app.start();
        assert_eq!(app.get_resource_ref::<Entered>().unwrap().0, [0, 2]);
    }

    #[test]
    fn prepare_refuses_stages_that_run_would_ignore() {
        for (stages, reason) in [
            (
                "[[run]]\nsteps = 2\n[[run]]\nsteps = 3",
                "has 2 [[run]] stages",
            ),
            (
                "[[run]]\nskip = true\n[[run]]\nsteps = 3",
                "has 2 [[run]] stages",
            ),
            ("[[run]]\nskip = true\nsteps = 3", "skips its only stage"),
            ("[[run]]\nsteps = 0", "has a stage of 0 steps"),
            ("[run]\nsteps = 0", "has a stage of 0 steps"),
        ] {
            for fallible in [false, true] {
                let cleaned = std::rc::Rc::new(std::cell::Cell::new(0));
                let mut app = staged_app(stages);
                if fallible {
                    app.add_fallible_setup_system(
                        "input",
                        |_: &mut App| panic!("setup ran"),
                        ScheduleSetupSet::PreSetup,
                    );
                }
                let count = cleaned.clone();
                app.add_cleanup(move || count.set(count.get() + 1));
                let error = app.try_prepare().err().expect(stages).to_string();
                assert!(error.contains(reason), "{error}");
                assert!(
                    error.contains("one stage with at least one step, or use App::start"),
                    "{error}"
                );
                assert_eq!(
                    *app.get_resource_ref::<Counts>().unwrap(),
                    Counts::default()
                );
                assert_eq!(cleaned.get(), 1);
            }
        }
    }

    #[test]
    #[should_panic(expected = "has 2 [[run]] stages")]
    fn prepare_panics_with_the_reason() {
        staged_app("[[run]]\nsteps = 2\n[[run]]\nsteps = 3").prepare();
    }

    /// Callers with their own step count rely on `run` past the configured steps.
    #[test]
    fn prepared_apps_run_one_stage_and_past_its_steps() {
        let configured = ["[[run]]\nsteps = 3", "[run]\nsteps = 3"].map(staged_app);
        let unconfigured = staged_app("");
        let mut without_config = App::new();
        without_config.add_resource(Counts::default());
        without_config.add_plugins(RunPlugin);
        without_config.add_update_system(
            |mut counts: ResMut<Counts>| counts.updates += 1,
            Physics::Step,
        );
        let mut without_stages = App::new();
        without_stages.add_resource(Counts::default());
        without_stages.add_update_system(
            |mut counts: ResMut<Counts>| counts.updates += 1,
            Physics::Step,
        );
        let apps = configured
            .into_iter()
            .zip([3, 3])
            .chain([(unconfigured, 1000), (without_config, 1000)])
            .chain([(without_stages, usize::MAX)]);
        for (mut app, steps) in apps {
            app.prepare();
            for updates in 1..=5 {
                app.run();
                assert_eq!(app.get_resource_ref::<Counts>().unwrap().updates, updates);
                assert_eq!(app.is_done(), updates >= steps);
            }
        }
    }

    #[test]
    fn update_cycle_has_a_stable_typed_system_key() {
        assert_eq!(UPDATE_CYCLE.name(), "update_cycle");
    }

    #[test]
    fn multistage_boundary_waits_for_next_stage_setup() {
        let mut app = App::new();
        app.add_resource(Config::from_str(
            r#"
            [[run]]
            name = "first"
            steps = 1

            [[run]]
            name = "second"
            steps = 1
            "#,
        ));
        app.add_plugins(RunPlugin);
        app.add_fallible_setup_system(
            "fallible-input",
            |_app: &mut App| Ok(()),
            ScheduleSetupSet::PreSetup,
        );
        app.try_start().expect("multi-stage fallible lifecycle");

        let state = app.get_resource_ref::<RunState>().expect("RunState");
        assert_eq!(state.total_cycle, 2);
        assert_eq!(state.cycle_count, vec![1, 1]);
    }

    #[derive(Debug, Default, Deserialize, PartialEq)]
    #[serde(deny_unknown_fields)]
    struct SolverKnobs {
        every: u32,
    }

    fn stage_overrides_for(config: &Config, stage_index: usize) -> StageOverrides {
        let run_config = RunConfig::from_config(config);
        let stage = run_config.current_stage(stage_index);
        let mut merged = config.table.clone();
        merged.remove("run");
        deep_merge(&mut merged, &stage.overrides);
        StageOverrides { table: merged }
    }

    #[test]
    fn stage_overrides_try_section_distinguishes_absent_section() {
        let overrides = StageOverrides {
            table: toml::Table::new(),
        };

        let result = overrides.try_section::<SolverKnobs>("solver").unwrap();
        assert_eq!(result, None);

        let value: SolverKnobs = overrides.section("solver");
        assert_eq!(value, SolverKnobs::default());
    }

    #[test]
    fn stage_overrides_try_section_reads_valid_multistage_overrides() {
        let config = Config::from_str(
            r#"
            [solver]
            every = 10

            [[run]]
            name = "settle"
            steps = 100
            solver = { every = 25 }

            [[run]]
            name = "flow"
            steps = 200
            solver = { every = 50 }
            "#,
        );

        let settle = stage_overrides_for(&config, 0);
        let flow = stage_overrides_for(&config, 1);

        assert_eq!(
            settle.try_section::<SolverKnobs>("solver").unwrap(),
            Some(SolverKnobs { every: 25 })
        );
        assert_eq!(
            flow.try_section::<SolverKnobs>("solver").unwrap(),
            Some(SolverKnobs { every: 50 })
        );
    }

    #[test]
    fn stage_overrides_try_section_reports_malformed_per_stage_override() {
        let config = Config::from_str(
            r#"
            [solver]
            every = 10

            [[run]]
            name = "bad-stage"
            steps = 100
            solver = { evrey = 25 }
            "#,
        );
        let overrides = stage_overrides_for(&config, 0);

        let err = overrides.try_section::<SolverKnobs>("solver").unwrap_err();
        assert_eq!(err.key(), "solver");
        assert!(err.to_string().contains("StageOverrides"));
        assert!(err.source().to_string().contains("unknown field `evrey`"));

        let silent: SolverKnobs = overrides.section_or_default("solver");
        assert_eq!(silent, SolverKnobs::default());
    }

    fn run_config(toml: &str) -> RunConfig {
        RunConfig::from_config(&Config::from_str(toml))
    }

    fn expected_stages() -> StageNames {
        StageNames(&["settle", "flow"])
    }

    #[test]
    fn stage_validation_reports_stage_count_mismatch() {
        let run_config = run_config(
            r#"
            [[run]]
            name = "settle"
            steps = 100
            "#,
        );

        let err = try_validate_stages(&run_config, &expected_stages()).unwrap_err();
        assert_eq!(
            err,
            StageValidationError::StageCountMismatch {
                toml_count: 1,
                enum_count: 2,
                expected_names: vec!["settle".to_string(), "flow".to_string()],
                toml_names: vec![Some("settle".to_string())],
            }
        );
        assert!(err.to_string().contains("stage count mismatch"));
        assert!(err.to_string().contains("StageEnum has 2 variants"));
    }

    #[test]
    fn stage_validation_reports_wrong_stage_name() {
        let run_config = run_config(
            r#"
            [[run]]
            name = "settle"
            steps = 100

            [[run]]
            name = "production"
            steps = 200
            "#,
        );

        let err = try_validate_stages(&run_config, &expected_stages()).unwrap_err();
        assert_eq!(
            err,
            StageValidationError::StageNameMismatch {
                index: 1,
                expected: "flow".to_string(),
                actual: "production".to_string(),
            }
        );
        assert!(err.to_string().contains("stage 1 name mismatch"));
        assert!(err.to_string().contains("StageEnum expects \"flow\""));
    }

    #[test]
    fn stage_validation_reports_missing_stage_name() {
        let run_config = run_config(
            r#"
            [[run]]
            name = "settle"
            steps = 100

            [[run]]
            steps = 200
            "#,
        );

        let err = try_validate_stages(&run_config, &expected_stages()).unwrap_err();
        assert_eq!(
            err,
            StageValidationError::MissingStageName {
                index: 1,
                expected: "flow".to_string(),
            }
        );
        assert!(err.to_string().contains("stage 1 is missing a name"));
        assert!(err.to_string().contains("Expected name: \"flow\""));
    }

    #[test]
    fn stage_validation_accepts_valid_multistage_run() {
        let run_config = run_config(
            r#"
            [[run]]
            name = "settle"
            steps = 100

            [[run]]
            name = "flow"
            steps = 200
            "#,
        );

        assert!(try_validate_stages(&run_config, &expected_stages()).is_ok());
    }
}
