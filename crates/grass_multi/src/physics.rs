//! Uniform [`Physics`] trait for steppable local and remote sub-Apps.

use grass_app::App;
use std::any::{Any, TypeId};
use std::cell::RefCell;

/// Progress made while advancing one physics participant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhysicsProgress {
    /// A local participant yielded at an exported schedule seam.
    Yielded(grass_scheduler::ScheduleSeam),
    /// One complete participant timestep finished.
    Complete,
}

/// Outcome of one [`Physics::step`] call.
#[derive(Debug, Clone, Copy)]
pub struct StepResult {
    /// Reserved flag indicating whether the substep completed a full timestep (currently always `true`).
    pub completed_full_step: bool,
}

impl Default for StepResult {
    fn default() -> Self {
        Self {
            completed_full_step: true,
        }
    }
}

/// Uniform interface for a steppable physics subsystem managed by [`SubApps`](crate::SubApps).
pub trait Physics: 'static {
    /// Stable namespace identifier (e.g. `"cfd"`, `"dem"`).
    fn name(&self) -> &str;

    /// Run one-shot initialization before the first [`step`](Self::step).
    fn prepare(&mut self);

    /// Advance one internal substep.
    fn step(&mut self) -> StepResult;

    /// Advance to the next exported seam or finish one timestep (atomic by default).
    fn resume(&mut self) -> PhysicsProgress {
        self.step();
        PhysicsProgress::Complete
    }

    /// Returns `true` if this subsystem has signalled termination.
    fn is_done(&self) -> bool;

    /// Run cleanup hooks once after the simulation loop ends.
    fn cleanup(&mut self);

    /// Raw resource cell by [`TypeId`], or `None` if unregistered.
    fn resource_cell(&self, ty: TypeId) -> Option<&RefCell<Box<dyn Any>>>;

    /// Validate that a cross-namespace read may observe this resource.
    fn validate_resource_read(&self, _ty: TypeId, _type_name: &'static str) {}

    /// Record a cross-namespace mutable borrow of this resource.
    fn mark_resource_written(&self, _ty: TypeId) {}

    /// Mutable access to the underlying local [`App`], or `None` for remote mirrors.
    fn local_app_mut(&mut self) -> Option<&mut App> {
        None
    }
}

/// Wraps a local [`grass_app::App`] as a [`Physics`].
pub struct AppPhysics {
    name: String,
    app: App,
    prepared: bool,
}

impl AppPhysics {
    /// Wraps an existing [`App`] under `name`.
    pub fn new(name: impl Into<String>, app: App) -> Self {
        Self {
            name: name.into(),
            app,
            prepared: false,
        }
    }

    /// Borrows the underlying [`App`].
    pub fn app(&self) -> &App {
        &self.app
    }

    /// Mutably borrows the underlying [`App`].
    pub fn app_mut(&mut self) -> &mut App {
        &mut self.app
    }
}

impl Physics for AppPhysics {
    fn name(&self) -> &str {
        &self.name
    }

    fn prepare(&mut self) {
        if !self.prepared {
            self.app.prepare();
            self.prepared = true;
        }
    }

    fn step(&mut self) -> StepResult {
        self.app.run();
        StepResult {
            completed_full_step: true,
        }
    }

    fn resume(&mut self) -> PhysicsProgress {
        match self.app.resume() {
            grass_scheduler::ScheduleProgress::Yielded(seam) => PhysicsProgress::Yielded(seam),
            grass_scheduler::ScheduleProgress::Complete => PhysicsProgress::Complete,
        }
    }

    fn is_done(&self) -> bool {
        self.app.is_done()
    }

    fn cleanup(&mut self) {
        self.app.run_cleanup();
    }

    fn resource_cell(&self, ty: TypeId) -> Option<&RefCell<Box<dyn Any>>> {
        self.app.resource_cell(ty)
    }

    fn local_app_mut(&mut self) -> Option<&mut App> {
        Some(&mut self.app)
    }
}
