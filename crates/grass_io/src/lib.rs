//! TOML configuration loading, simulation clock, run driver, and periodic output plugins for `grass`.

#![warn(missing_docs)]

// Required so `#[derive(ConfigDescription)]` resolves `grass_io::...` inside this crate.
extern crate self as grass_io;

/// Internal re-exports used by `#[derive(ConfigDescription)]`.
#[doc(hidden)]
pub mod __private {
    /// Re-exported for `ConfigDescription` derive expansion.
    pub use grass_app;
    /// Re-exported for `ConfigDescription` derive expansion.
    pub use serde;
    /// Re-exported for `ConfigDescription` derive expansion.
    pub use toml;
}

mod clock;
mod config;
mod dump;
mod run;
mod term_out;

pub use clock::{advance_step, every_n_steps, ClockConfig, SimClock, SimClockPlugin};
pub use config::{
    deep_merge, load_toml, try_load_toml, Config, ConfigChoices, ConfigError, DescribedConfig,
    Input, InputPlugin, MultiIoExt,
};
pub use dump::{
    DumpBuffer, DumpConfig, DumpFormat, DumpPlugin, DumpSchedule, RawFrameWriter, DUMP_NAMESPACE,
};
pub use run::{
    run_read_input, set_stage_name, try_validate_stages, update_cycle, validate_stages,
    FirstStageOnlyConfigs, RunConfig, RunPlugin, RunSchedule, RunState, StageConfig,
    StageOverrideSectionError, StageOverrides, StageValidationError, UpdateCycleSystem,
    RUN_NAMESPACE, UPDATE_CYCLE,
};
pub use term_out::{TermOut, TermOutConfig, TermOutPlugin, TermOutSchedule, TERM_OUT_NAMESPACE};

/// Common `grass_io` plugins, configuration types, and [`MultiIoExt`].
pub mod prelude {
    pub use crate::{
        ClockConfig, Config, DumpConfig, DumpPlugin, Input, InputPlugin, MultiIoExt, RunConfig,
        RunPlugin, SimClock, SimClockPlugin, StageConfig, TermOutConfig, TermOutPlugin,
    };
}
