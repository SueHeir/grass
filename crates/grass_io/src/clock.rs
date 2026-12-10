//! [`SimClock`] — `step` / `time` accumulator that everything periodic
//! gates against.
//!
//! Add [`SimClockPlugin`] to install the resource. Add [`advance_step`]
//! as a system in whichever phase you want the counter to tick (typically
//! one per outer iter, late in the schedule). Wire your domain's `time`
//! advance manually — the dt source is application-specific and the
//! framework can't guess which resource owns it.
//!
//! ```rust,ignore
//! app.add_plugins(SimClockPlugin);
//! app.add_update_system(advance_step, MyPhase::EndOfIter);
//! app.add_update_system(
//!     |mut clock: ResMut<SimClock>, dt: Res<MyDtSource>| {
//!         clock.time += dt.0;
//!     },
//!     MyPhase::EndOfIter,
//! );
//! ```
//!
//! Use [`every_n_steps`] as a `.run_if(...)` predicate to gate periodic
//! work (thermo prints, dump writes, status logs):
//!
//! ```rust,ignore
//! app.add_update_system(
//!     dump_state.run_if(every_n_steps(100)),
//!     MyPhase::Output,
//! );
//! ```

use grass_app::{App, ConfigDescription, Plugin};
use grass_derive::ConfigDescription as DeriveConfigDescription;
use grass_scheduler::{Res, ResMut};
use serde::{Deserialize, Serialize};

use crate::{Config, DescribedConfig};

// ─── Resource ───────────────────────────────────────────────────────────────

/// Simulation step + time accumulator. `step` ticks once per outer iter
/// (when [`advance_step`] runs); `time` is whatever your dt-source
/// system has accumulated.
#[derive(Debug, Default, Clone, Copy)]
pub struct SimClock {
    /// Outer-iteration counter; incremented once per step by `advance_step`.
    pub step: u64,
    /// Accumulated simulation time, in whatever units the dt source uses.
    pub time: f64,
}

// ─── Config ─────────────────────────────────────────────────────────────────

/// `[clock]` section of the input TOML — optional starting values for
/// restart scenarios. Both default to zero.
#[derive(Debug, Default, Clone, Deserialize, Serialize, DeriveConfigDescription)]
#[serde(deny_unknown_fields)]
#[config_description(
    section = "clock",
    narrative = "Simulation step + time accumulator. Set non-zero values to resume a saved state."
)]
pub struct ClockConfig {
    /// Starting step count. Default: 0.
    #[serde(default)]
    pub start_step: u64,
    /// Starting simulated time (in whatever units the app uses). Default: 0.0.
    #[serde(default)]
    pub start_time: f64,
}

// ─── Plugin ─────────────────────────────────────────────────────────────────

/// Installs [`SimClock`] on the App, optionally seeded from a `[clock]`
/// TOML section. Does **not** register [`advance_step`] — the user
/// places it in whichever phase they want the counter to tick.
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

// ─── Systems / helpers ──────────────────────────────────────────────────────

/// System: `clock.step += 1`. Add to whichever phase should tick the
/// counter (typically once per outer iter).
pub fn advance_step(mut clock: ResMut<SimClock>) {
    clock.step += 1;
}

/// `.run_if()` predicate: fires every `n` steps (i.e. when
/// `clock.step % n == 0`). Returns `false` if `n == 0` so the gate can
/// be statically disabled.
pub fn every_n_steps(n: u64) -> impl Fn(Res<SimClock>) -> bool + Send + Sync + 'static {
    move |clock: Res<SimClock>| n > 0 && clock.step.is_multiple_of(n)
}

// ─── Tests ──────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use grass_app::App;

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

        let resources: Vec<RefCell<Box<dyn Any>>> = vec![RefCell::new(Box::new(SimClock::default()))];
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
