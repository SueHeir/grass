//! Plugin-based application framework for explicit, time-stepping solvers.
//!
//! Provides [`App`] as the central container and [`Plugin`] / [`PluginGroup`] for
//! modular registration of resources and systems.

#![warn(missing_docs)]

mod app;
mod plugin;
mod setup;
mod sub_app;

pub use app::*;
pub use plugin::*;
pub use setup::ScheduleSetupSet;
pub use sub_app::*;

/// Re-exports of the most commonly used `grass_app` types.
pub mod prelude {
    pub use crate::{
        app::App, app::AppError, app::CapabilityProvider, app::ConfigSnippets,
        app::GenerateConfigFlag, app::MissingCapability, app::MissingPluginDependency,
        app::PluginContract, app::PluginContracts, app::PluginDependency, setup::ScheduleSetupSet,
        sub_app::SubApp, CapabilityId, FallibleSetupSystem, Plugin, PluginGroup,
        PluginGroupBuilder, StageAdvancePlugin, StageNames, StatesPlugin,
    };
}
