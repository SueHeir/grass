//! Periodic aligned terminal output plugin.

use std::collections::HashMap;

use grass_app::{App, ConfigDescription, Plugin};
use grass_derive::ConfigDescription as DeriveConfigDescription;
use grass_scheduler::{prelude::*, Res, ResMut};
use serde::{Deserialize, Serialize};

use crate::{every_n_steps, Config, DescribedConfig, SimClock, SimClockPlugin};

/// Schedule namespace for [`TermOutSchedule`] (runs after solver phases and before [`crate::RUN_NAMESPACE`]).
pub const TERM_OUT_NAMESPACE: u32 = 100;

/// Runtime state and column values for periodic terminal output.
pub struct TermOut {
    /// Print cadence in steps (`0` disables output).
    pub every: u64,
    /// Ordered column names printed on each row.
    pub columns: Vec<String>,
    /// Field width applied to each column header and value.
    pub width: usize,
    /// Latest value for each column, keyed by column name.
    pub values: HashMap<String, f64>,
    header_printed: bool,
}

impl TermOut {
    /// Sets the value for `name`; values persist across steps until overwritten (unset columns print as `—`).
    pub fn set(&mut self, name: &str, value: f64) {
        self.values.insert(name.to_string(), value);
    }
}

fn default_every() -> u64 {
    100
}

fn default_width() -> usize {
    14
}

fn default_columns() -> Vec<String> {
    vec!["step".to_string(), "time".to_string()]
}

/// Configuration for the `[term_out]` TOML section.
#[derive(Debug, Clone, Deserialize, Serialize, DeriveConfigDescription)]
#[serde(deny_unknown_fields)]
#[config_description(
    section = "term_out",
    narrative = "Periodic terminal log line. `step` and `time` columns are filled by SimClock."
)]
pub struct TermOutConfig {
    /// Print every N steps (`0` disables output).
    #[serde(default = "default_every")]
    pub every: u64,
    /// Ordered column names (`step` and `time` are auto-populated).
    #[serde(default = "default_columns")]
    pub columns: Vec<String>,
    /// Per-column field width.
    #[serde(default = "default_width")]
    pub width: usize,
}

impl Default for TermOutConfig {
    fn default() -> Self {
        Self {
            every: default_every(),
            columns: default_columns(),
            width: default_width(),
        }
    }
}

/// Schedule sets for [`TermOutPlugin`].
#[derive(Debug, Clone, Copy, ScheduleSet)]
pub enum TermOutSchedule {
    /// Column-setter systems populate [`TermOut::values`] here.
    Compute,
    /// Prints the formatted row here.
    Print,
}

/// Installs [`TermOut`] (and [`SimClockPlugin`] if absent) and prints rows in [`TermOutSchedule::Print`].
pub struct TermOutPlugin;

impl Plugin for TermOutPlugin {
    fn build(&self, app: &mut App) {
        let cfg = Config::load_described::<TermOutConfig>(app);

        if app.get_resource_ref::<SimClock>().is_none() {
            app.add_plugins(SimClockPlugin);
        }

        app.add_resource(TermOut {
            every: cfg.every,
            columns: cfg.columns.clone(),
            width: cfg.width,
            values: HashMap::new(),
            header_printed: false,
        });

        app.set_schedule_namespace::<TermOutSchedule>(TERM_OUT_NAMESPACE);
        app.add_update_system(populate_builtin_columns, TermOutSchedule::Compute);
        app.add_update_system(
            print_term_out.run_if(every_n_steps(cfg.every)),
            TermOutSchedule::Print,
        );
    }

    fn config_description(&self) -> Option<ConfigDescription> {
        Some(TermOutConfig::description())
    }

    fn schedule_labels(&self) -> Vec<&'static str> {
        vec![
            "TermOutSchedule::Compute (namespace 100)",
            "TermOutSchedule::Print (namespace 100)",
        ]
    }

    fn extension_points(&self) -> Vec<&'static str> {
        vec!["TermOut::set(name, value)"]
    }
}

fn populate_builtin_columns(clock: Res<SimClock>, mut term_out: ResMut<TermOut>) {
    term_out.set("step", clock.step as f64);
    term_out.set("time", clock.time);
}

fn print_term_out(mut term_out: ResMut<TermOut>) {
    let width = term_out.width;
    if !term_out.header_printed {
        let header = term_out
            .columns
            .iter()
            .map(|c| format!("{:>w$}", c, w = width))
            .collect::<Vec<_>>()
            .join(" ");
        println!("{}", header);
        term_out.header_printed = true;
    }
    let line = term_out
        .columns
        .iter()
        .map(|c| match term_out.values.get(c) {
            Some(v) => format_value(c, *v, width),
            None => format!("{:>w$}", "—", w = width),
        })
        .collect::<Vec<_>>()
        .join(" ");
    println!("{}", line);
}

fn format_value(col: &str, v: f64, width: usize) -> String {
    if col == "step" {
        return format!("{:>w$}", v as u64, w = width);
    }
    let abs = v.abs();
    if abs != 0.0 && !(1e-3..1e6).contains(&abs) {
        format!("{:>w$.6e}", v, w = width)
    } else {
        format!("{:>w$.6}", v, w = width)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_installs_term_out_with_defaults() {
        let mut app = App::new();
        app.add_plugins(TermOutPlugin);
        let t = app.get_resource_ref::<TermOut>().expect("TermOut present");
        assert_eq!(t.every, 100);
        assert_eq!(t.columns, vec!["step".to_string(), "time".to_string()]);
        assert_eq!(t.width, 14);
        assert!(app.get_resource_ref::<SimClock>().is_some());
    }

    #[test]
    fn plugin_seeds_from_config() {
        let mut app = App::new();
        app.add_resource(Config::from_str(
            r#"
            [term_out]
            every = 50
            columns = ["step", "x", "v"]
            width = 10
            "#,
        ));
        app.add_plugins(TermOutPlugin);
        let t = app.get_resource_ref::<TermOut>().expect("TermOut present");
        assert_eq!(t.every, 50);
        assert_eq!(
            t.columns,
            vec!["step".to_string(), "x".to_string(), "v".to_string()]
        );
        assert_eq!(t.width, 10);
    }

    #[test]
    fn set_and_format_value() {
        let mut t = TermOut {
            every: 100,
            columns: vec!["step".into(), "x".into()],
            width: 14,
            values: HashMap::new(),
            header_printed: false,
        };
        t.set("step", 42.0);
        t.set("x", 1.5);
        assert_eq!(t.values.get("step"), Some(&42.0));
        assert_eq!(t.values.get("x"), Some(&1.5));
    }

    #[test]
    fn format_value_picks_format() {
        assert_eq!(format_value("step", 1234.0, 8), format!("{:>8}", 1234u64));
        assert!(format_value("x", 1.5, 14).contains("1.500000"));
        assert!(format_value("x", 1e10, 14).contains("e10"));
        assert!(format_value("x", 1e-8, 14).contains("e-8"));
        assert!(format_value("x", 0.0, 14).contains("0.000000"));
    }
}
