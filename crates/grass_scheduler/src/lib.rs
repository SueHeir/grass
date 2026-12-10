//! Dependency-injection scheduler with typed resources, phase ordering, run conditions, and hierarchical schedules.

#![allow(clippy::too_many_arguments)]
#![warn(missing_docs)]

pub mod coherence;
pub mod iterative;
pub mod log;
pub mod manager;
pub mod param;
pub mod schedule;
pub mod snapshot;

pub use coherence::{CoherenceRegistry, MirrorBridge, MirrorState};
pub use iterative::{
    conjugate_gradient, picard_iteration, ConvergenceState, IterationError, IterationReport,
    LinearOperator,
};
pub use manager::*;
pub use param::*;
pub use schedule::{BranchBuilder, OnMax, Schedule, ScheduleBuilder, ScheduleNode, ScheduleSeam};
pub use snapshot::{restore_resource, snapshot_resource, Snapshot};

/// Common scheduler imports.
pub mod prelude {
    pub use crate::{
        apply_state_transitions, chain_namespaces, check_stage_advance, conjugate_gradient,
        first_stage_only, in_stage, in_state, on_enter_stage, on_enter_state, picard_iteration,
        restore_resource, snapshot_resource, AccessKind, BranchBuilder, CoherenceRegistry,
        ConditionalSystem, ConvergenceState, CurrentState, IntoScheduledSystem, IntoSystemLabel,
        IterationError, IterationReport, LinearOperator, Local, MirrorBridge, MirrorState,
        NextState, OnMax, Res, ResMut, Schedule, ScheduleBuilder, ScheduleSeam, ScheduleSet,
        Scheduler, SchedulerManager, SchedulerState, Snapshot, StageName, StoredPhase,
        SystemDescriptor, SystemExt, SystemGroup, SystemGroupInfo, SystemKey, SystemLabel,
        SystemParam,
    };
    pub use grass_derive::ScheduleSet;
}

#[cfg(test)]
#[allow(
    clippy::field_reassign_with_default,
    clippy::manual_contains,
    dead_code
)]
mod tests {
    use super::*;
    use std::any::{Any, TypeId};
    use std::cell::RefCell;
    use std::collections::HashMap;

    #[derive(Clone, Copy, Debug)]
    enum TestSchedule {
        InitialIntegration,
        Exchange,
        Force,
        PostForce,
        FinalIntegration,
        PostFinalIntegration,
    }

    impl ScheduleSet for TestSchedule {
        fn to_index(&self) -> u32 {
            match self {
                TestSchedule::InitialIntegration => 2,
                TestSchedule::Exchange => 5,
                TestSchedule::Force => 9,
                TestSchedule::PostForce => 10,
                TestSchedule::FinalIntegration => 12,
                TestSchedule::PostFinalIntegration => 13,
            }
        }
        fn name(&self) -> &'static str {
            match self {
                TestSchedule::InitialIntegration => "InitialIntegration",
                TestSchedule::Exchange => "Exchange",
                TestSchedule::Force => "Force",
                TestSchedule::PostForce => "PostForce",
                TestSchedule::FinalIntegration => "FinalIntegration",
                TestSchedule::PostFinalIntegration => "PostFinalIntegration",
            }
        }
    }

    struct MyResource(i32);

    fn system_requiring_resource(_res: Res<MyResource>) {}

    #[test]
    #[should_panic(expected = "Schedule validation errors")]
    fn missing_resource_panics_at_organize() {
        let mut scheduler = Scheduler::default();
        scheduler.add_update_system(system_requiring_resource, TestSchedule::Force);
        scheduler.organize_systems();
    }

    fn system_with_optional_resource(res: Option<Res<MyResource>>) {
        assert!(res.is_none());
    }

    #[test]
    fn optional_resource_works_when_missing() {
        let mut scheduler = Scheduler::default();
        scheduler.add_update_system(system_with_optional_resource, TestSchedule::Force);
        scheduler.organize_systems();
        scheduler.add_scheduler_manager();
        scheduler.organize_systems();
        scheduler.run();
    }

    fn system_with_optional_present(res: Option<Res<MyResource>>) {
        assert!(res.is_some());
        assert_eq!(res.unwrap().0, 42);
    }

    #[test]
    fn access_kind_reported_for_res_resmut_and_local() {
        struct A(i32);
        struct B(i32);
        fn sys(_a: Res<A>, _b: ResMut<B>, _l: Local<u32>) {}
        let mut s = sys.into_system();
        let mut index = HashMap::new();
        index.insert(TypeId::of::<A>(), 7usize);
        index.insert(TypeId::of::<B>(), 3usize);
        let resources = Vec::new();
        let missing = s.prepare(&index, &resources);
        assert!(missing.is_empty());
        let acc = s.accesses();
        assert_eq!(acc.len(), 2);
        assert!(acc.contains(&(7, AccessKind::Read)));
        assert!(acc.contains(&(3, AccessKind::Write)));
    }

    #[test]
    fn optional_access_present_recorded_missing_skipped_and_reprepare_is_idempotent() {
        struct C(i32);
        fn sys(_c: Option<ResMut<C>>) {}
        let mut s = sys.into_system();
        let empty = HashMap::new();
        let resources = Vec::new();
        assert!(s.prepare(&empty, &resources).is_empty());
        assert!(s.accesses().is_empty());
        let mut index = HashMap::new();
        index.insert(TypeId::of::<C>(), 1usize);
        s.prepare(&index, &resources);
        assert_eq!(s.accesses(), &[(1, AccessKind::Write)]);
        s.prepare(&index, &resources);
        assert_eq!(s.accesses(), &[(1, AccessKind::Write)]);
    }

    #[test]
    fn same_phase_res_resmut_conflict_is_ordered_not_rejected() {
        #[derive(Default)]
        struct Shared(i32);
        #[derive(Default)]
        struct BorrowLog(Vec<i32>);

        fn write_shared(mut shared: ResMut<Shared>) {
            shared.0 = 7;
        }

        fn read_shared(shared: Res<Shared>, mut log: ResMut<BorrowLog>) {
            log.0.push(shared.0);
        }

        let mut scheduler = Scheduler::default();
        scheduler.add_resource(Shared::default());
        scheduler.add_resource(BorrowLog::default());
        scheduler.add_update_system(write_shared.label("write_shared"), TestSchedule::Force);
        scheduler.add_update_system(read_shared.after("write_shared"), TestSchedule::Force);

        scheduler.organize_systems();
        scheduler.run();

        let cell = scheduler
            .resource_cell(TypeId::of::<BorrowLog>())
            .expect("BorrowLog should be registered");
        let guard = cell.borrow();
        assert_eq!(guard.downcast_ref::<BorrowLog>().unwrap().0, vec![7]);
    }

    #[test]
    #[should_panic(expected = "composite parameter validation failed")]
    fn composite_system_param_validation_runs_during_organization() {
        struct Probe(bool);
        struct Validated<'a>(Res<'a, Probe>);

        impl SystemParam for Validated<'_> {
            type Item<'new> = Validated<'new>;
            fn retrieve<'r>(
                resources: &'r [RefCell<Box<dyn Any>>],
                index: usize,
                local: &'r RefCell<Option<Box<dyn Any>>>,
            ) -> Self::Item<'r> {
                Validated(Res::<Probe>::retrieve(resources, index, local))
            }
            fn resource_type_id() -> Option<(TypeId, &'static str)> {
                Some((TypeId::of::<Probe>(), std::any::type_name::<Probe>()))
            }
            fn access_kind() -> AccessKind {
                AccessKind::Read
            }
            fn validate(resources: &[RefCell<Box<dyn Any>>], index: usize) -> Vec<String> {
                let guard = resources[index].borrow();
                (!guard.downcast_ref::<Probe>().unwrap().0)
                    .then(|| "composite parameter validation failed".to_string())
                    .into_iter()
                    .collect()
            }
        }

        fn system(_probe: Validated<'_>) {}
        let mut scheduler = Scheduler::default();
        scheduler.add_resource(Probe(false));
        scheduler.add_update_system(system, TestSchedule::Force);
        scheduler.organize_systems();
    }

    #[test]
    fn optional_resource_works_when_present() {
        let mut scheduler = Scheduler::default();
        scheduler.add_resource(MyResource(42));
        scheduler.add_update_system(system_with_optional_present, TestSchedule::Force);
        scheduler.add_scheduler_manager();
        scheduler.organize_systems();
        scheduler.run();
    }

    #[test]
    fn remove_update_system_by_label() {
        let mut scheduler = Scheduler::default();
        scheduler.add_update_system(
            system_requiring_resource.label("my_system"),
            TestSchedule::Force,
        );
        assert_eq!(scheduler.update_systems.len(), 1);
        scheduler.remove_update_system_by_label("my_system");
        assert_eq!(scheduler.update_systems.len(), 0);
    }

    fn dummy_system(_res: Res<MyResource>) {}

    #[test]
    fn remove_update_system_by_function() {
        let mut scheduler = Scheduler::default();
        scheduler.add_update_system(dummy_system, TestSchedule::Force);
        assert_eq!(scheduler.update_systems.len(), 1);
        scheduler.remove_update_system(dummy_system);
        assert_eq!(scheduler.update_systems.len(), 0);
    }

    fn force_a() {}
    fn force_b() {}

    #[test]
    #[should_panic(expected = "requires label")]
    fn requires_label_panics_when_missing() {
        let mut scheduler = Scheduler::default();
        scheduler.suppress_warnings = true;
        scheduler.add_update_system(
            force_b.label("force_b").requires_label("force_a"),
            TestSchedule::Force,
        );
        scheduler.organize_systems();
    }

    #[test]
    fn requires_label_passes_when_present() {
        let mut scheduler = Scheduler::default();
        scheduler.suppress_warnings = true;
        scheduler.add_update_system(force_a.label("force_a"), TestSchedule::Force);
        scheduler.add_update_system(
            force_b.label("force_b").requires_label("force_a"),
            TestSchedule::Force,
        );
        scheduler.organize_systems();
    }

    #[test]
    fn ordering_cycle_panic_names_systems_labels_and_phase() {
        let mut scheduler = Scheduler::default();
        scheduler.suppress_warnings = true;
        scheduler.add_update_system(
            force_a.label("force_a").before("force_b").after("force_b"),
            TestSchedule::Force,
        );
        scheduler.add_update_system(force_b.label("force_b"), TestSchedule::Force);

        let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            scheduler.organize_systems();
        }))
        .expect_err("cycle should panic during schedule validation");

        let msg = panic
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| panic.downcast_ref::<&str>().copied())
            .expect("panic payload should be a string");

        assert!(msg.contains("Cycle detected"));
        assert!(msg.contains("phase \"Force\""), "{msg}");
        assert!(msg.contains("force_a"), "{msg}");
        assert!(msg.contains("force_b"), "{msg}");
        assert!(msg.contains("label: \"force_a\""), "{msg}");
        assert!(msg.contains("label: \"force_b\""), "{msg}");
        assert!(msg.contains("before [force_b]"), "{msg}");
        assert!(msg.contains("after [force_b]"), "{msg}");
    }

    fn always_true() -> bool {
        true
    }

    #[test]
    #[should_panic(expected = "requires label")]
    fn requires_label_works_with_run_if() {
        let mut scheduler = Scheduler::default();
        scheduler.suppress_warnings = true;
        scheduler.add_update_system(
            force_b
                .label("force_b")
                .requires_label("force_a")
                .run_if(always_true),
            TestSchedule::Force,
        );
        scheduler.organize_systems();
    }

    #[test]
    fn requires_label_passes_with_run_if() {
        let mut scheduler = Scheduler::default();
        scheduler.suppress_warnings = true;
        scheduler.add_update_system(force_a.label("force_a"), TestSchedule::Force);
        scheduler.add_update_system(
            force_b
                .label("force_b")
                .requires_label("force_a")
                .run_if(always_true),
            TestSchedule::Force,
        );
        scheduler.organize_systems();
    }

    #[test]
    fn no_warnings_without_callback() {
        let mut scheduler = Scheduler::default();
        scheduler.add_update_system(force_a, TestSchedule::InitialIntegration);
        scheduler.organize_systems();
        let warnings = scheduler.schedule_warnings();
        assert!(
            warnings.is_empty(),
            "Expected no warnings without callback, got: {:?}",
            warnings
        );
    }

    #[test]
    fn warning_callback_receives_phase_names() {
        let mut scheduler = Scheduler::default();
        scheduler.set_warning_fn(|phases: &[&str]| {
            if phases.iter().any(|p| *p == "Force") {
                vec!["found Force".to_string()]
            } else {
                vec!["no Force".to_string()]
            }
        });
        scheduler.add_update_system(force_a, TestSchedule::Force);
        scheduler.organize_systems();
        let warnings = scheduler.schedule_warnings();
        assert_eq!(warnings, vec!["found Force"]);
    }

    struct Counter(i32);

    fn sys_first(mut c: ResMut<Counter>) {
        assert_eq!(c.0, 0, "sys_first should run first");
        c.0 = 1;
    }

    fn sys_second(mut c: ResMut<Counter>) {
        assert_eq!(c.0, 1, "sys_second should run after sys_first");
        c.0 = 2;
    }

    #[test]
    fn fn_handle_after_ordering() {
        let mut scheduler = Scheduler::default();
        scheduler.suppress_warnings = true;
        scheduler.add_resource(Counter(0));
        scheduler.add_update_system(sys_second.after(sys_first), TestSchedule::Force);
        scheduler.add_update_system(sys_first, TestSchedule::Force);
        scheduler.add_scheduler_manager();
        scheduler.organize_systems();
        scheduler.run();
        let c = scheduler.get_resource_ref::<Counter>().unwrap();
        assert_eq!(c.0, 2);
    }

    #[test]
    fn fn_handle_before_ordering() {
        let mut scheduler = Scheduler::default();
        scheduler.suppress_warnings = true;
        scheduler.add_resource(Counter(0));
        scheduler.add_update_system(sys_second, TestSchedule::Force);
        scheduler.add_update_system(sys_first.before(sys_second), TestSchedule::Force);
        scheduler.add_scheduler_manager();
        scheduler.organize_systems();
        scheduler.run();
        let c = scheduler.get_resource_ref::<Counter>().unwrap();
        assert_eq!(c.0, 2);
    }

    #[test]
    fn fn_handle_requires_label_passes() {
        let mut scheduler = Scheduler::default();
        scheduler.suppress_warnings = true;
        scheduler.add_update_system(force_a, TestSchedule::Force);
        scheduler.add_update_system(force_b.requires_label(force_a), TestSchedule::Force);
        scheduler.organize_systems();
    }

    #[test]
    #[should_panic(expected = "requires label")]
    fn fn_handle_requires_label_panics_when_missing() {
        let mut scheduler = Scheduler::default();
        scheduler.suppress_warnings = true;
        scheduler.add_update_system(force_b.requires_label(force_a), TestSchedule::Force);
        scheduler.organize_systems();
    }

    #[test]
    fn string_labels_still_work() {
        let mut scheduler = Scheduler::default();
        scheduler.suppress_warnings = true;
        scheduler.add_resource(Counter(0));
        scheduler.add_update_system(sys_second.after("first"), TestSchedule::Force);
        scheduler.add_update_system(sys_first.label("first"), TestSchedule::Force);
        scheduler.add_scheduler_manager();
        scheduler.organize_systems();
        scheduler.run();
        let c = scheduler.get_resource_ref::<Counter>().unwrap();
        assert_eq!(c.0, 2);
    }

    struct TypedFirst;
    impl SystemLabel for TypedFirst {
        const NAME: &'static str = "typed_first";
    }
    struct TypedSecond;
    impl SystemLabel for TypedSecond {
        const NAME: &'static str = "typed_second";
    }
    const TYPED_FIRST: SystemKey<TypedFirst> = SystemKey::new();
    const TYPED_SECOND: SystemKey<TypedSecond> = SystemKey::new();

    #[test]
    fn typed_constants_label_and_order_systems() {
        let mut scheduler = Scheduler::default();
        scheduler.suppress_warnings = true;
        scheduler.add_resource(Counter(0));
        scheduler.add_update_system(
            sys_second.label(TYPED_SECOND).requires(TYPED_FIRST),
            TestSchedule::Force,
        );
        scheduler.add_update_system(sys_first.label(TYPED_FIRST), TestSchedule::Force);
        scheduler.add_scheduler_manager();
        scheduler.organize_systems();
        scheduler.run();
        assert_eq!(scheduler.get_resource_ref::<Counter>().unwrap().0, 2);
    }

    #[test]
    fn required_typed_label_typo_is_actionable() {
        let mut scheduler = Scheduler::default();
        scheduler.suppress_warnings = true;
        scheduler.add_update_system(force_b.requires(TYPED_SECOND), TestSchedule::Force);

        let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            scheduler.organize_systems();
        }))
        .expect_err("missing required typed key must fail validation");
        let message = panic_message(panic);
        assert!(
            message.contains("requires label \"typed_second\""),
            "{message}"
        );
        assert!(message.contains(".after(...)"), "{message}");
    }

    #[test]
    fn optional_after_missing_target_is_allowed() {
        let mut scheduler = Scheduler::default();
        scheduler.suppress_warnings = true;
        scheduler.add_update_system(force_b.after(TYPED_SECOND), TestSchedule::Force);
        scheduler.organize_systems();
    }

    #[test]
    fn duplicate_typed_labels_are_rejected() {
        let mut scheduler = Scheduler::default();
        scheduler.suppress_warnings = true;
        scheduler.add_update_system(force_a.label(TYPED_FIRST), TestSchedule::Force);
        scheduler.add_update_system(force_b.label(TYPED_FIRST), TestSchedule::Force);

        let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            scheduler.organize_systems();
        }))
        .expect_err("duplicate labels must fail validation");
        let message = panic_message(panic);
        assert!(
            message.contains("Duplicate system label \"typed_first\""),
            "{message}"
        );
    }

    fn panic_message(panic: Box<dyn std::any::Any + Send>) -> String {
        panic
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).to_string()))
            .expect("panic payload should be a string")
    }

    #[derive(Clone, Copy, Debug)]
    enum CustomSchedule {
        PhaseA,
        PhaseB,
        PhaseC,
    }

    impl ScheduleSet for CustomSchedule {
        fn to_index(&self) -> u32 {
            match self {
                CustomSchedule::PhaseA => 0,
                CustomSchedule::PhaseB => 1,
                CustomSchedule::PhaseC => 2,
            }
        }
        fn name(&self) -> &'static str {
            match self {
                CustomSchedule::PhaseA => "PhaseA",
                CustomSchedule::PhaseB => "PhaseB",
                CustomSchedule::PhaseC => "PhaseC",
            }
        }
    }

    struct ExecutionLog(Vec<&'static str>);

    fn custom_phase_a(mut log: ResMut<ExecutionLog>) {
        log.0.push("A");
    }

    fn custom_phase_b(mut log: ResMut<ExecutionLog>) {
        log.0.push("B");
    }

    fn custom_phase_c(mut log: ResMut<ExecutionLog>) {
        log.0.push("C");
    }

    #[test]
    fn custom_schedule_phase_ordering() {
        let mut scheduler = Scheduler::default();
        scheduler.suppress_warnings = true;
        scheduler.add_resource(ExecutionLog(Vec::new()));
        scheduler.add_update_system(custom_phase_c, CustomSchedule::PhaseC);
        scheduler.add_update_system(custom_phase_a, CustomSchedule::PhaseA);
        scheduler.add_update_system(custom_phase_b, CustomSchedule::PhaseB);
        scheduler.add_scheduler_manager();
        scheduler.organize_systems();
        scheduler.run();
        let log = scheduler.get_resource_ref::<ExecutionLog>().unwrap();
        assert_eq!(log.0, vec!["A", "B", "C"]);
    }

    #[test]
    fn custom_schedule_no_warnings_without_callback() {
        let mut scheduler = Scheduler::default();
        scheduler.add_resource(ExecutionLog(Vec::new()));
        scheduler.add_update_system(custom_phase_a, CustomSchedule::PhaseA);
        scheduler.add_update_system(custom_phase_b, CustomSchedule::PhaseB);
        let warnings = scheduler.schedule_warnings();
        assert!(
            warnings.is_empty(),
            "Expected no warnings without callback, got: {:?}",
            warnings
        );
    }

    #[derive(Clone, Copy, Debug)]
    enum GroupPhase {
        First,
        Second,
        Third,
    }

    impl ScheduleSet for GroupPhase {
        fn to_index(&self) -> u32 {
            match self {
                GroupPhase::First => 0,
                GroupPhase::Second => 1,
                GroupPhase::Third => 2,
            }
        }
        fn name(&self) -> &'static str {
            match self {
                GroupPhase::First => "First",
                GroupPhase::Second => "Second",
                GroupPhase::Third => "Third",
            }
        }
    }

    fn group_sys_a(mut log: ResMut<ExecutionLog>) {
        log.0.push("A");
    }
    fn group_sys_b(mut log: ResMut<ExecutionLog>) {
        log.0.push("B");
    }
    fn group_sys_c(mut log: ResMut<ExecutionLog>) {
        log.0.push("C");
    }

    #[test]
    fn system_group_basic_execution_order() {
        let mut scheduler = Scheduler::default();
        scheduler.suppress_warnings = true;
        scheduler.add_resource(ExecutionLog(Vec::new()));
        let group = SystemGroup::new("test_group")
            .add_system(group_sys_c, GroupPhase::Third)
            .add_system(group_sys_a, GroupPhase::First)
            .add_system(group_sys_b, GroupPhase::Second);
        scheduler.add_update_system(group, CustomSchedule::PhaseA);
        scheduler.add_scheduler_manager();
        scheduler.organize_systems();
        scheduler.run();
        let log = scheduler.get_resource_ref::<ExecutionLog>().unwrap();
        assert_eq!(log.0, vec!["A", "B", "C"]);
    }

    struct LoopCounter(usize);

    fn loop_condition(counter: Res<LoopCounter>) -> bool {
        counter.0 < 3
    }

    fn increment_counter(mut counter: ResMut<LoopCounter>, mut log: ResMut<ExecutionLog>) {
        counter.0 += 1;
        log.0.push("tick");
    }

    #[test]
    fn system_group_looping() {
        let mut scheduler = Scheduler::default();
        scheduler.suppress_warnings = true;
        scheduler.add_resource(ExecutionLog(Vec::new()));
        scheduler.add_resource(LoopCounter(0));
        let group = SystemGroup::new("loop_group")
            .add_system(increment_counter, GroupPhase::First)
            .loop_while(loop_condition, 10);
        scheduler.add_update_system(group, CustomSchedule::PhaseA);
        scheduler.add_scheduler_manager();
        scheduler.organize_systems();
        scheduler.run();
        let log = scheduler.get_resource_ref::<ExecutionLog>().unwrap();
        assert_eq!(log.0, vec!["tick", "tick", "tick"]);
        let counter = scheduler.get_resource_ref::<LoopCounter>().unwrap();
        assert_eq!(counter.0, 3);
    }

    fn always_true_condition() -> bool {
        true
    }

    #[test]
    fn system_group_max_iterations_cap() {
        let mut scheduler = Scheduler::default();
        scheduler.suppress_warnings = true;
        scheduler.add_resource(ExecutionLog(Vec::new()));
        let group = SystemGroup::new("capped_group")
            .add_system(group_sys_a, GroupPhase::First)
            .loop_while(always_true_condition, 5);
        scheduler.add_update_system(group, CustomSchedule::PhaseA);
        scheduler.add_scheduler_manager();
        scheduler.organize_systems();
        scheduler.run();
        let log = scheduler.get_resource_ref::<ExecutionLog>().unwrap();
        assert_eq!(log.0, vec!["A", "A", "A", "A", "A"]);
    }

    #[test]
    fn system_group_no_loop_single_pass() {
        let mut scheduler = Scheduler::default();
        scheduler.suppress_warnings = true;
        scheduler.add_resource(ExecutionLog(Vec::new()));
        let group = SystemGroup::new("single_pass")
            .add_system(group_sys_a, GroupPhase::First)
            .add_system(group_sys_b, GroupPhase::Second);
        scheduler.add_update_system(group, CustomSchedule::PhaseA);
        scheduler.add_scheduler_manager();
        scheduler.organize_systems();
        scheduler.run();
        let log = scheduler.get_resource_ref::<ExecutionLog>().unwrap();
        assert_eq!(log.0, vec!["A", "B"]);
    }

    #[test]
    fn system_group_nested() {
        let mut scheduler = Scheduler::default();
        scheduler.suppress_warnings = true;
        scheduler.add_resource(ExecutionLog(Vec::new()));
        let inner = SystemGroup::new("inner")
            .add_system(group_sys_a, GroupPhase::First)
            .add_system(group_sys_b, GroupPhase::Second);
        let outer = SystemGroup::new("outer")
            .add_group(inner, GroupPhase::First)
            .add_system(group_sys_c, GroupPhase::Second);
        scheduler.add_update_system(outer, CustomSchedule::PhaseA);
        scheduler.add_scheduler_manager();
        scheduler.organize_systems();
        scheduler.run();
        let log = scheduler.get_resource_ref::<ExecutionLog>().unwrap();
        assert_eq!(log.0, vec!["A", "B", "C"]);
    }

    fn never_run_condition() -> bool {
        false
    }

    #[test]
    fn system_group_composability_run_if() {
        let mut scheduler = Scheduler::default();
        scheduler.suppress_warnings = true;
        scheduler.add_resource(ExecutionLog(Vec::new()));
        let group = SystemGroup::new("conditional_group")
            .add_system(group_sys_a, GroupPhase::First)
            .add_system(group_sys_b, GroupPhase::Second)
            .run_if(never_run_condition);
        scheduler.add_update_system(group, CustomSchedule::PhaseA);
        scheduler.add_scheduler_manager();
        scheduler.organize_systems();
        scheduler.run();
        let log = scheduler.get_resource_ref::<ExecutionLog>().unwrap();
        assert!(
            log.0.is_empty(),
            "Group should not run when condition is false"
        );
    }

    #[test]
    fn system_group_timing() {
        let mut scheduler = Scheduler::default();
        scheduler.suppress_warnings = true;
        scheduler.add_resource(ExecutionLog(Vec::new()));
        let group = SystemGroup::new("timed_group")
            .add_system(group_sys_a, GroupPhase::First)
            .add_system(group_sys_b, GroupPhase::Second);
        scheduler.add_update_system(group, CustomSchedule::PhaseA);
        scheduler.add_scheduler_manager();
        scheduler.organize_systems();
        scheduler.run();
        let info = scheduler.update_systems[0].0.system.group_info().unwrap();
        assert_eq!(info.inner_systems.len(), 2);
        assert_eq!(info.inner_timings.len(), 2);
        assert_eq!(info.total_iterations, 1);
        assert!(info.inner_timings.iter().all(|t| *t >= 0.0));
    }

    #[test]
    #[cfg_attr(miri, ignore = "requires host filesystem")]
    fn system_group_dot_output_contains_subgraph() {
        let mut scheduler = Scheduler::default();
        scheduler.suppress_warnings = true;
        scheduler.add_resource(ExecutionLog(Vec::new()));
        let group = SystemGroup::new("dot_group")
            .add_system(group_sys_a, GroupPhase::First)
            .add_system(group_sys_b, GroupPhase::Second)
            .loop_while(always_true_condition, 5);
        scheduler.add_update_system(group, CustomSchedule::PhaseA);
        scheduler.add_scheduler_manager();
        scheduler.organize_systems();

        let path = "/tmp/test_group_schedule.dot";
        scheduler.write_dot(path);
        let dot_content = std::fs::read_to_string(path).unwrap();
        assert!(
            dot_content.contains("subgraph cluster_group_"),
            "DOT should contain group subgraph"
        );
        assert!(
            dot_content.contains("loop while"),
            "DOT should contain loop back-edge"
        );
        std::fs::remove_file(path).ok();
    }

    #[test]
    fn system_group_label_and_before() {
        let mut scheduler = Scheduler::default();
        scheduler.suppress_warnings = true;
        scheduler.add_resource(ExecutionLog(Vec::new()));
        let group = SystemGroup::new("labeled_group")
            .add_system(group_sys_a, GroupPhase::First)
            .label("my_group");
        scheduler.add_update_system(group, CustomSchedule::PhaseA);
        scheduler.add_update_system(group_sys_b.after("my_group"), CustomSchedule::PhaseA);
        scheduler.add_scheduler_manager();
        scheduler.organize_systems();
        scheduler.run();
        let log = scheduler.get_resource_ref::<ExecutionLog>().unwrap();
        assert_eq!(log.0, vec!["A", "B"]);
    }

    #[test]
    fn multiple_same_type_locals_are_independent_and_safe() {
        fn two_locals(mut a: Local<u32>, mut b: Local<u32>, mut out: ResMut<MyResource>) {
            *a += 1;
            *b += 10;
            out.0 = (*a + *b) as i32;
        }
        let mut scheduler = Scheduler::default();
        scheduler.add_resource(MyResource(0));
        scheduler.add_update_system(two_locals, TestSchedule::Force);
        scheduler.organize_systems();
        scheduler.run();
        assert_eq!(scheduler.get_resource_ref::<MyResource>().unwrap().0, 11);
        scheduler.run();
        assert_eq!(scheduler.get_resource_ref::<MyResource>().unwrap().0, 22);
    }

    #[test]
    fn run_if_supports_label_and_after_chaining() {
        fn first(mut log: ResMut<ExecutionLog>) {
            log.0.push("first");
        }
        fn second(mut log: ResMut<ExecutionLog>) {
            log.0.push("second");
        }
        let mut scheduler = Scheduler::default();
        scheduler.add_resource(ExecutionLog(Vec::new()));
        scheduler.add_update_system(
            second.run_if(|| true).after("first_lbl"),
            TestSchedule::Force,
        );
        scheduler.add_update_system(
            first.run_if(|| true).label("first_lbl"),
            TestSchedule::Force,
        );
        scheduler.organize_systems();
        scheduler.run();
        assert_eq!(
            scheduler.get_resource_ref::<ExecutionLog>().unwrap().0,
            vec!["first", "second"]
        );
    }

    #[test]
    fn skipped_conditional_system_does_not_trigger_coherence_sync() {
        struct NoopBridge;
        impl MirrorBridge for NoopBridge {
            fn download(&self, _resources: &[RefCell<Box<dyn Any>>]) {}
        }
        fn reader(_res: Res<MyResource>) {}

        let mut reg = CoherenceRegistry::new();
        reg.suppress_warnings = true;
        reg.register(TypeId::of::<MyResource>(), Box::new(NoopBridge));
        reg.mark_device_dirty(TypeId::of::<MyResource>());

        let mut scheduler = Scheduler::default();
        scheduler.add_resource(MyResource(0));
        scheduler.add_resource(reg);
        scheduler.add_update_system(reader.run_if(|| false), TestSchedule::Force);
        scheduler.organize_systems();
        scheduler.run();

        let coh = scheduler.get_resource_ref::<CoherenceRegistry>().unwrap();
        assert_eq!(coh.syncs(TypeId::of::<MyResource>()), 0);
        assert_eq!(
            coh.state(TypeId::of::<MyResource>()),
            Some(MirrorState::DeviceDirty)
        );
    }

    #[test]
    fn repeated_phase_in_schedule_runs_every_occurrence() {
        fn bump(mut res: ResMut<MyResource>) {
            res.0 += 1;
        }
        let mut scheduler = Scheduler::default();
        scheduler.add_resource(MyResource(0));
        scheduler.add_update_system(bump, TestSchedule::Force);
        let sched = Schedule::builder()
            .then::<TestSchedule>()
            .then::<TestSchedule>()
            .build();
        scheduler.set_schedule(sched);
        scheduler.organize_systems();
        scheduler.run();
        assert_eq!(scheduler.get_resource_ref::<MyResource>().unwrap().0, 2);
    }

    #[test]
    fn res_resmut_local_disjoint_shared_and_nested_borrows() {
        struct A(i32);
        struct B(Vec<i32>);
        struct C(i32);
        struct Absent;

        fn consume_handles(
            a1: Res<A>,
            a2: Res<A>,
            mut b: ResMut<B>,
            c: Option<Res<C>>,
            absent: Option<ResMut<Absent>>,
            mut loc1: Local<i32>,
            mut loc2: Local<i32>,
        ) {
            assert!(absent.is_none());
            let c_val = c.as_ref().map(|r| r.0).unwrap_or(0);
            *loc1 += a1.0 + a2.0;
            *loc2 += c_val;
            let b_ref: &B = &b;
            let prev_len = b_ref.0.len();
            b.0.push(*loc1 + *loc2 + prev_len as i32);
            // Re-read shared handles after mutating disjoint ResMut and Locals.
            assert_eq!(a1.0, a2.0);
        }

        fn cond_read(a: Res<A>, mut calls: Local<u32>) -> bool {
            *calls += 1;
            a.0 > 0 && *calls <= 2
        }

        let mut scheduler = Scheduler::default();
        scheduler.add_resource(A(5));
        scheduler.add_resource(B(Vec::new()));
        scheduler.add_resource(C(3));
        let group = SystemGroup::new("nested")
            .add_system(consume_handles, GroupPhase::First)
            .loop_while(cond_read, 4);
        scheduler.add_update_system(group, CustomSchedule::PhaseA);
        scheduler.add_scheduler_manager();
        scheduler.organize_systems();
        scheduler.run();

        let b = scheduler.get_resource_ref::<B>().unwrap();
        assert_eq!(b.0, vec![13, 27, 41]);
    }

    #[test]
    fn res_resmut_local_release_borrows_on_panic_unwind() {
        fn panicking_sys(a: Res<MyResource>, mut b: ResMut<ExecutionLog>, mut loc: Local<u32>) {
            *loc += 1;
            b.0.push("before_panic");
            if a.0 == 1 {
                panic!("intentional unwind while holding Res/ResMut/Local");
            }
        }

        let mut scheduler = Scheduler::default();
        scheduler.add_resource(MyResource(1));
        scheduler.add_resource(ExecutionLog(Vec::new()));
        scheduler.add_update_system(panicking_sys, TestSchedule::Force);
        scheduler.organize_systems();

        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            scheduler.run();
        }));
        assert!(res.is_err());

        // Borrows must be cleanly released after unwind; mutating and re-running must succeed.
        scheduler.get_resource_mut::<MyResource>().unwrap().0 = 2;
        scheduler.run();
        assert_eq!(
            scheduler.get_resource_ref::<ExecutionLog>().unwrap().0,
            vec!["before_panic", "before_panic"]
        );
    }

    #[test]
    fn res_and_resmut_same_resource_conflict_panics_cleanly() {
        fn conflicting(_r: Res<MyResource>, _w: ResMut<MyResource>) {}

        let mut scheduler = Scheduler::default();
        scheduler.add_resource(MyResource(7));
        scheduler.add_update_system(conflicting, TestSchedule::Force);
        scheduler.organize_systems();

        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            scheduler.run();
        }));
        assert!(res.is_err());
        assert_eq!(scheduler.get_resource_ref::<MyResource>().unwrap().0, 7);
    }
}
