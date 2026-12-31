//! Simulation step/time clock and periodic step-gating predicate.

use grass_app::{App, ConfigDescription, Plugin};
use grass_derive::ConfigDescription as DeriveConfigDescription;
use grass_scheduler::{Res, ResMut, SchedulerManager};
use serde::{Deserialize, Serialize};

use crate::{Config, DescribedConfig, RunConfig};

/// Simulation step counter and accumulated time.
#[derive(Debug, Default, Clone, Copy)]
pub struct SimClock {
    /// Outer-iteration step counter incremented by [`advance_step`].
    pub step: u64,
    /// Accumulated simulation time.
    pub time: f64,
}

/// Configuration for the `[clock]` TOML section.
#[derive(Debug, Default, Clone, Deserialize, Serialize, DeriveConfigDescription)]
#[serde(deny_unknown_fields)]
#[config_description(
    section = "clock",
    narrative = "Simulation step + time accumulator. Set non-zero values to resume a saved state."
)]
pub struct ClockConfig {
    /// Starting step count (default `0`).
    #[serde(default)]
    pub start_step: u64,
    /// Starting simulated time (default `0.0`).
    #[serde(default)]
    pub start_time: f64,
}

/// Installs [`SimClock`] seeded from `[clock]`; does not register [`advance_step`].
pub struct SimClockPlugin;

impl Plugin for SimClockPlugin {
    fn build(&self, app: &mut App) {
        let cfg = Config::load_described::<ClockConfig>(app);
        app.add_resource(SimClock {
            step: cfg.start_step,
            time: cfg.start_time,
        });
    }

    fn config_description(&self) -> Option<ConfigDescription> {
        Some(ClockConfig::description())
    }

    fn extension_points(&self) -> Vec<&'static str> {
        vec!["advance_step", "every_n_steps"]
    }
}

/// Increments [`SimClock::step`] and adds the active run stage's configured timestep to [`SimClock::time`].
///
/// An app that chooses its own timestep must set the time itself.
pub fn advance_step(
    mut clock: ResMut<SimClock>,
    run: Option<Res<RunConfig>>,
    manager: Res<SchedulerManager>,
) {
    clock.step += 1;
    if let Some(run) = run {
        clock.time += run.current_stage(manager.index).dt;
    }
}

/// Condition that returns `true` when `clock.step % n == 0` (always `false` when `n == 0`).
pub fn every_n_steps(n: u64) -> impl Fn(Res<SimClock>) -> bool + Send + Sync + 'static {
    move |clock: Res<SimClock>| n > 0 && clock.step.is_multiple_of(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use grass_app::App;

    #[test]
    fn time_advances_by_run_dt() {
        let mut app = App::new();
        app.add_resource(Config::from_str("[run]\nsteps = 10\ndt = 0.5"));
        app.add_plugins(crate::RunPlugin);
        app.start();
        let clock = app.get_resource_ref::<SimClock>().unwrap();
        assert_eq!(clock.step, 10);
        assert_eq!(clock.time, 5.0);
    }

    #[test]
    fn time_accumulates_from_start_only_for_stages_with_dt() {
        let mut app = App::new();
        app.add_resource(Config::from_str(
            r#"
            [clock]
            start_step = 100
            start_time = 12.5
            [[run]]
            steps = 2
            dt = 0.25
            [[run]]
            steps = 1
            [[run]]
            steps = 3
            dt = 0.5
            "#,
        ));
        app.add_plugins(crate::RunPlugin);
        app.start();
        let clock = app.get_resource_ref::<SimClock>().unwrap();
        assert_eq!(clock.step, 106);
        assert_eq!(clock.time, 14.5);
    }

    #[test]
    fn plugin_installs_clock_with_defaults() {
        let mut app = App::new();
        app.add_plugins(SimClockPlugin);
        let clock = app
            .get_resource_ref::<SimClock>()
            .expect("SimClock present");
        assert_eq!(clock.step, 0);
        assert_eq!(clock.time, 0.0);
    }

    #[test]
    fn plugin_seeds_from_config() {
        let mut app = App::new();
        app.add_resource(Config::from_str(
            r#"
            [clock]
            start_step = 1000
            start_time = 12.5
            "#,
        ));
        app.add_plugins(SimClockPlugin);
        let clock = app
            .get_resource_ref::<SimClock>()
            .expect("SimClock present");
        assert_eq!(clock.step, 1000);
        assert_eq!(clock.time, 12.5);
    }

    #[test]
    fn every_n_steps_gates_correctly() {
        use grass_scheduler::{Condition, IntoCondition};
        use std::any::{Any, TypeId};
        use std::cell::RefCell;
        use std::collections::HashMap;

        let resources: Vec<RefCell<Box<dyn Any>>> =
            vec![RefCell::new(Box::new(SimClock::default()))];
        let mut index = HashMap::new();
        index.insert(TypeId::of::<SimClock>(), 0);

        let mut cond_100 = every_n_steps(100).into_condition();
        assert!(cond_100.prepare(&index, &resources).is_empty());
        let mut cond_0 = every_n_steps(0).into_condition();
        assert!(cond_0.prepare(&index, &resources).is_empty());

        for s in 0..=300 {
            resources[0]
                .borrow_mut()
                .downcast_mut::<SimClock>()
                .unwrap()
                .step = s;
            assert_eq!(cond_100.evaluate(&resources), s % 100 == 0, "at step {s}");
            assert!(!cond_0.evaluate(&resources), "n=0 must always be false");
        }
    }
}
