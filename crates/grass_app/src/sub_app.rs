//! Self-contained scheduler and resource store owned by an [`App`](crate::App).

use std::{
    any::{Any, TypeId},
    cell::RefCell,
    collections::{BTreeMap, HashSet},
};

use grass_scheduler::{IntoScheduledSystem, IntoSystem, ScheduleSet, Scheduler};

use crate::CapabilityId;

/// Self-contained simulation world pairing a [`Scheduler`] with its resource store and plugin registry.
#[derive(Default)]
pub struct SubApp {
    pub(crate) scheduler: Scheduler,
    pub(crate) plugin_names: HashSet<String>,
    pub(crate) plugin_type_ids: HashSet<TypeId>,
    pub(crate) capability_providers: BTreeMap<CapabilityId, Vec<String>>,
    pub(crate) capability_requirers: BTreeMap<CapabilityId, Vec<String>>,
    pub(crate) plugin_dependencies: BTreeMap<String, Vec<crate::PluginDependency>>,
    pub(crate) plugin_metadata: BTreeMap<String, crate::PluginMetadata>,
}

impl SubApp {
    /// Creates an empty [`SubApp`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Runs the full lifecycle: organize → setup → run.
    pub fn start(&mut self) {
        self.scheduler.start();
    }

    /// Sorts systems into schedule-set execution order.
    pub fn organize_systems(&mut self) {
        self.scheduler.organize_systems();
    }

    /// Runs all setup-phase systems.
    pub fn setup(&mut self) {
        self.scheduler.setup();
    }

    /// Runs one iteration of the update loop in schedule order.
    pub fn run(&mut self) {
        self.scheduler.run();
    }

    /// Advances the update schedule to its next exported seam or step completion.
    pub fn resume(&mut self) -> grass_scheduler::ScheduleProgress {
        self.scheduler.resume()
    }

    /// Runs one-shot preparation (`add_scheduler_manager` → `organize_systems` → `setup`) and transitions to `Run`.
    pub fn prepare(&mut self) {
        use grass_scheduler::{SchedulerManager, SchedulerState};
        self.scheduler.add_scheduler_manager();
        self.scheduler.organize_systems();
        self.scheduler.setup();
        // Match start() so systems gating on SchedulerState::Run execute.
        if let Some(cell) = self
            .scheduler
            .get_mut_resource(std::any::TypeId::of::<SchedulerManager>())
        {
            let mut br = cell.borrow_mut();
            if let Some(sm) = br.downcast_mut::<SchedulerManager>() {
                sm.state = SchedulerState::Run;
            }
        }
    }

    pub(crate) fn add_scheduler_manager(&mut self) {
        self.scheduler.add_scheduler_manager();
    }

    pub(crate) fn set_running(&mut self) {
        use grass_scheduler::{SchedulerManager, SchedulerState};
        if let Some(cell) = self
            .scheduler
            .get_mut_resource(TypeId::of::<SchedulerManager>())
        {
            let mut br = cell.borrow_mut();
            if let Some(sm) = br.downcast_mut::<SchedulerManager>() {
                sm.state = SchedulerState::Run;
            }
        }
    }

    /// Returns `true` if a system has signalled simulation end via [`SchedulerManager`](grass_scheduler::SchedulerManager).
    pub fn is_done(&self) -> bool {
        use grass_scheduler::{SchedulerManager, SchedulerState};
        self.scheduler
            .get_resource_ref::<SchedulerManager>()
            .map(|sm| matches!(sm.state, SchedulerState::End))
            .unwrap_or(false)
    }

    pub(crate) fn needs_setup(&self) -> bool {
        use grass_scheduler::{SchedulerManager, SchedulerState};
        self.scheduler
            .get_resource_ref::<SchedulerManager>()
            .map(|sm| matches!(sm.state, SchedulerState::Setup))
            .unwrap_or(false)
    }

    /// Returns a shared reference to the raw resource cell for `res`, or `None` if absent.
    pub fn resource_cell(&self, res: TypeId) -> Option<&RefCell<Box<dyn Any>>> {
        self.scheduler.resource_cell(res)
    }

    /// Registers a setup system at the given schedule phase.
    pub fn add_setup_system<M>(
        &mut self,
        system: impl IntoScheduledSystem<M>,
        schedule_set: impl ScheduleSet,
    ) {
        self.scheduler.add_setup_system(system, schedule_set);
    }

    /// Registers an update system at the given schedule phase.
    pub fn add_update_system<M>(
        &mut self,
        system: impl IntoScheduledSystem<M>,
        schedule_set: impl ScheduleSet,
    ) {
        self.scheduler.add_update_system(system, schedule_set);
    }

    /// Assigns a namespace to all systems registered under phase enum `P`.
    pub fn set_schedule_namespace<P: ScheduleSet + 'static>(&mut self, namespace: u32) {
        self.scheduler.set_schedule_namespace::<P>(namespace);
    }

    /// Installs a hierarchical [`grass_scheduler::Schedule`]; call after all systems are registered.
    pub fn set_schedule(&mut self, schedule: grass_scheduler::Schedule) {
        self.scheduler.set_schedule(schedule);
    }

    /// Inserts a resource, replacing any existing value of the same type.
    pub fn add_resource<R: 'static>(&mut self, res: R) {
        self.scheduler.add_resource(res);
    }

    /// Returns a reference to the raw resource cell for `res`, or `None` if absent.
    pub fn get_mut_resource(&mut self, res: TypeId) -> Option<&RefCell<Box<dyn Any>>> {
        self.scheduler.get_mut_resource(res)
    }

    /// Returns a shared borrow of resource `R`, or `None` if absent.
    pub fn get_resource_ref<R: 'static>(&self) -> Option<std::cell::Ref<'_, R>> {
        self.scheduler.get_resource_ref::<R>()
    }

    /// Returns a mutable borrow of resource `R`, or `None` if absent.
    pub fn get_resource_mut<R: 'static>(&self) -> Option<std::cell::RefMut<'_, R>> {
        self.scheduler.get_resource_mut::<R>()
    }

    /// Removes an update system by its concrete type.
    pub fn remove_update_system<I, S: grass_scheduler::System + 'static>(
        &mut self,
        system: impl IntoSystem<I, System = S>,
    ) {
        self.scheduler.remove_update_system(system);
    }

    /// Returns `true` if an update system with the same name as `system` is registered.
    pub fn has_update_system<I, S: grass_scheduler::System + 'static>(
        &self,
        system: impl IntoSystem<I, System = S>,
    ) -> bool {
        self.scheduler.has_update_system(system)
    }

    /// Removes an update system by its string label.
    pub fn remove_update_system_by_label(&mut self, label: &str) {
        self.scheduler.remove_update_system_by_label(label);
    }

    /// Enables printing the organized schedule to stdout during setup.
    pub fn enable_schedule_print(&mut self) {
        self.scheduler.enable_schedule_print();
    }

    /// Sets stage names for multi-stage simulations.
    pub fn set_stage_names(&mut self, names: &[&str]) {
        self.scheduler.set_stage_names(names);
    }

    /// Registers a callback that produces domain-specific schedule warnings.
    pub fn set_warning_fn(&mut self, f: impl Fn(&[&str]) -> Vec<String> + 'static) {
        self.scheduler.set_warning_fn(f);
    }
}

/// Collection of sub-apps belonging to an [`App`](crate::App).
#[derive(Default)]
pub struct SubApps {
    /// Primary sub-app containing the main world.
    pub main: SubApp,
}
