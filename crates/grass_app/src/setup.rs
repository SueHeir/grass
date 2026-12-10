//! Generic 3-phase ordering for one-time setup systems.

use grass_scheduler::ScheduleSet;

/// Execution phase during one-time setup (before the run loop begins).
#[derive(Debug, Clone, Copy)]
pub enum ScheduleSetupSet {
    /// Runs before the main setup phase.
    PreSetup,
    /// Main setup phase.
    Setup,
    /// Runs after the main setup phase.
    PostSetup,
}

impl ScheduleSet for ScheduleSetupSet {
    fn to_index(&self) -> u32 {
        match self {
            ScheduleSetupSet::PreSetup => 0,
            ScheduleSetupSet::Setup => 1,
            ScheduleSetupSet::PostSetup => 2,
        }
    }
    fn name(&self) -> &'static str {
        match self {
            ScheduleSetupSet::PreSetup => "PreSetup",
            ScheduleSetupSet::Setup => "Setup",
            ScheduleSetupSet::PostSetup => "PostSetup",
        }
    }
}
