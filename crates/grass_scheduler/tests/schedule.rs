//! Integration tests for [`Schedule`].

use grass_scheduler::prelude::*;
use grass_scheduler::{restore_resource, OnMax, Schedule, ScheduleProgress, Snapshot};

#[derive(Debug, Clone, Copy)]
enum A {
    Run,
}
impl ScheduleSet for A {
    fn to_index(&self) -> u32 {
        0
    }
    fn name(&self) -> &'static str {
        "A"
    }
}

#[derive(Debug, Clone, Copy)]
enum B {
    Run,
}
impl ScheduleSet for B {
    fn to_index(&self) -> u32 {
        0
    }
    fn name(&self) -> &'static str {
        "B"
    }
}

#[derive(Debug, Clone, Copy)]
enum C {
    Run,
}
impl ScheduleSet for C {
    fn to_index(&self) -> u32 {
        0
    }
    fn name(&self) -> &'static str {
        "C"
    }
}

#[derive(Debug, Clone, Copy)]
enum BodyPhase {
    Run,
}
impl ScheduleSet for BodyPhase {
    fn to_index(&self) -> u32 {
        0
    }
    fn name(&self) -> &'static str {
        "Body"
    }
}

#[derive(Default)]
struct EventLog(Vec<&'static str>);

#[derive(Default)]
struct Counter(u32);

fn push_a(mut log: ResMut<EventLog>) {
    log.0.push("A");
}
fn push_b(mut log: ResMut<EventLog>) {
    log.0.push("B");
}
fn push_c(mut log: ResMut<EventLog>) {
    log.0.push("C");
}
fn body_tick(mut log: ResMut<EventLog>, mut counter: ResMut<Counter>) {
    counter.0 += 1;
    log.0.push("body");
}
fn converged_at_3(counter: Res<Counter>) -> bool {
    counter.0 >= 3
}
fn never_converges(_counter: Res<Counter>) -> bool {
    false
}

fn drain_log(scheduler: &Scheduler) -> Vec<&'static str> {
    let cell = scheduler
        .resource_cell(std::any::TypeId::of::<EventLog>())
        .expect("EventLog should be registered");
    let g = cell.borrow();
    g.downcast_ref::<EventLog>().expect("type").0.clone()
}

#[test]
fn sequence_runs_phases_in_tree_order() {
    let mut s = Scheduler::default();
    s.add_resource(EventLog::default());

    s.add_update_system(push_c, C::Run);
    s.add_update_system(push_b, B::Run);
    s.add_update_system(push_a, A::Run);

    let sched = Schedule::builder()
        .then::<A>()
        .then::<B>()
        .then::<C>()
        .build();
    s.set_schedule(sched);

    s.organize_systems();
    s.run();

    assert_eq!(drain_log(&s), vec!["A", "B", "C"]);
}

#[test]
fn loop_re_runs_body_until_converged() {
    let mut s = Scheduler::default();
    s.add_resource(EventLog::default());
    s.add_resource(Counter::default());

    s.add_update_system(push_a, A::Run);
    s.add_update_system(body_tick, BodyPhase::Run);
    s.add_update_system(push_c, C::Run);

    let sched = Schedule::builder()
        .then::<A>()
        .loop_until(converged_at_3, 10, OnMax::Panic, |body| {
            body.then::<BodyPhase>()
        })
        .then::<C>()
        .build();
    s.set_schedule(sched);

    s.organize_systems();
    s.run();

    assert_eq!(
        drain_log(&s),
        vec!["A", "body", "body", "body", "C"],
        "loop should run body 3 times before until() flips, then continue to C"
    );
}

#[test]
#[should_panic(expected = "did not converge")]
fn loop_panics_on_max_iters_when_on_max_panic() {
    let mut s = Scheduler::default();
    s.add_resource(EventLog::default());
    s.add_resource(Counter::default());

    s.add_update_system(body_tick, BodyPhase::Run);

    let sched = Schedule::builder()
        .loop_until(never_converges, 3, OnMax::Panic, |body| {
            body.then::<BodyPhase>()
        })
        .build();
    s.set_schedule(sched);

    s.organize_systems();
    s.run(); // expected to panic
}

#[test]
fn loop_continues_on_max_when_accept_unconverged() {
    let mut s = Scheduler::default();
    s.add_resource(EventLog::default());
    s.add_resource(Counter::default());

    s.add_update_system(body_tick, BodyPhase::Run);
    s.add_update_system(push_c, C::Run);

    let sched = Schedule::builder()
        .loop_until(never_converges, 3, OnMax::AcceptUnconverged, |body| {
            body.then::<BodyPhase>()
        })
        .then::<C>()
        .build();
    s.set_schedule(sched);

    s.organize_systems();
    s.run();

    assert_eq!(
        drain_log(&s),
        vec!["body", "body", "body", "C"],
        "loop should hit max, accept, and run C"
    );
}

#[test]
fn nested_sequence_inside_loop_body() {
    let mut s = Scheduler::default();
    s.add_resource(EventLog::default());
    s.add_resource(Counter::default());

    s.add_update_system(push_a, A::Run);
    s.add_update_system(body_tick, BodyPhase::Run);
    s.add_update_system(push_c, C::Run);

    let sched = Schedule::builder()
        .loop_until(never_converges, 2, OnMax::AcceptUnconverged, |body| {
            body.then::<A>().then::<BodyPhase>()
        })
        .then::<C>()
        .build();
    s.set_schedule(sched);

    s.organize_systems();
    s.run();

    assert_eq!(drain_log(&s), vec!["A", "body", "A", "body", "C"]);
}

#[test]
fn no_schedule_falls_back_to_flat_run() {
    let mut s = Scheduler::default();
    s.add_resource(EventLog::default());

    s.add_update_system(push_a, A::Run);
    s.add_update_system(push_b, B::Run);
    s.add_update_system(push_c, C::Run);

    s.organize_systems();
    s.run();

    let log = drain_log(&s);
    assert_eq!(log.len(), 3, "all three systems should have run");
    assert_eq!(log, vec!["A", "B", "C"]);
}

#[test]
fn set_schedule_after_systems_rewrites_namespaces() {
    let mut s = Scheduler::default();
    s.add_resource(EventLog::default());

    s.add_update_system(push_a, A::Run);
    s.add_update_system(push_b, B::Run);

    let sched = Schedule::builder().then::<B>().then::<A>().build();
    s.set_schedule(sched);

    s.organize_systems();
    s.run();

    assert_eq!(drain_log(&s), vec!["B", "A"]);
}

#[derive(Debug, Default)]
struct Mode(pub u32);

#[test]
fn branch_runs_first_matching_arm() {
    let mut s = Scheduler::default();
    s.add_resource(EventLog::default());
    s.add_resource(Mode(1));

    s.add_update_system(push_a, A::Run);
    s.add_update_system(push_b, B::Run);
    s.add_update_system(push_c, C::Run);

    let sched = Schedule::builder()
        .branch(|b| {
            b.arm(|m: Res<Mode>| m.0 == 0, |arm| arm.then::<A>())
                .arm(|m: Res<Mode>| m.0 == 1, |arm| arm.then::<B>())
                .arm(|m: Res<Mode>| m.0 == 2, |arm| arm.then::<C>())
        })
        .build();
    s.set_schedule(sched);

    s.organize_systems();
    s.run();
    assert_eq!(drain_log(&s), vec!["B"]);
}

#[test]
fn branch_with_no_match_is_a_noop() {
    let mut s = Scheduler::default();
    s.add_resource(EventLog::default());
    s.add_resource(Mode(99)); // matches no arm

    s.add_update_system(push_a, A::Run);
    s.add_update_system(push_c, C::Run);

    let sched = Schedule::builder()
        .then::<A>()
        .branch(|b| {
            b.arm(|m: Res<Mode>| m.0 == 0, |arm| arm.then::<B>())
                .arm(|m: Res<Mode>| m.0 == 1, |arm| arm.then::<B>())
        })
        .then::<C>()
        .build();
    s.set_schedule(sched);

    s.organize_systems();
    s.run();
    assert_eq!(drain_log(&s), vec!["A", "C"], "branch is silent no-op");
}

#[test]
fn branch_first_match_wins_when_multiple_could_match() {
    let mut s = Scheduler::default();
    s.add_resource(EventLog::default());

    s.add_update_system(push_a, A::Run);
    s.add_update_system(push_b, B::Run);

    let sched = Schedule::builder()
        .branch(|b| {
            b.arm(|| true, |arm| arm.then::<A>())
                .arm(|| true, |arm| arm.then::<B>())
        })
        .build();
    s.set_schedule(sched);

    s.organize_systems();
    s.run();
    assert_eq!(drain_log(&s), vec!["A"]);
}

#[test]
fn branch_inside_loop_body() {
    let mut s = Scheduler::default();
    s.add_resource(EventLog::default());
    s.add_resource(Counter::default());

    s.add_update_system(body_tick, BodyPhase::Run);
    s.add_update_system(push_a, A::Run);
    s.add_update_system(push_b, B::Run);
    s.add_update_system(push_c, C::Run);

    let sched = Schedule::builder()
        .loop_until(converged_at_3, 10, OnMax::Panic, |body| {
            body.then::<BodyPhase>().branch(|b| {
                b.arm(
                    |c: Res<Counter>| c.0.is_multiple_of(2),
                    |arm| arm.then::<A>(),
                )
                .arm(|| true, |arm| arm.then::<B>())
            })
        })
        .then::<C>()
        .build();
    s.set_schedule(sched);

    s.organize_systems();
    s.run();
    assert_eq!(
        drain_log(&s),
        vec!["body", "B", "body", "A", "body", "B", "C"]
    );
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Tentative(pub u32);

#[derive(Debug, Clone, Copy)]
enum RollbackPhase {
    Restore,
    LogRollback,
}
impl ScheduleSet for RollbackPhase {
    fn to_index(&self) -> u32 {
        match self {
            Self::Restore => 0,
            Self::LogRollback => 1,
        }
    }
    fn name(&self) -> &'static str {
        match self {
            Self::Restore => "Restore",
            Self::LogRollback => "LogRollback",
        }
    }
}

fn mutate_tentative(mut t: ResMut<Tentative>) {
    t.0 += 1;
}
fn save_tentative(t: Res<Tentative>, mut snap: ResMut<Snapshot<Tentative>>) {
    snap.saved = Some(*t);
}
fn log_rollback(mut log: ResMut<EventLog>) {
    log.0.push("rolled-back");
}

#[test]
fn rollback_runs_only_when_loop_hits_max() {
    let mut s = Scheduler::default();
    s.add_resource(EventLog::default());
    s.add_resource(Counter::default());
    s.add_resource(Tentative::default());
    s.add_resource(Snapshot::<Tentative>::default());

    s.add_update_system(save_tentative, A::Run);
    s.add_update_system(body_tick, BodyPhase::Run);
    s.add_update_system(mutate_tentative, BodyPhase::Run);
    s.add_update_system(restore_resource::<Tentative>(), RollbackPhase::Restore);
    s.add_update_system(log_rollback, RollbackPhase::LogRollback);
    s.add_update_system(push_c, C::Run);

    let sched = Schedule::builder()
        .then::<A>()
        .loop_with_rollback(
            never_converges,
            2,
            |body| body.then::<BodyPhase>(),
            |rb| rb.then::<RollbackPhase>(),
        )
        .then::<C>()
        .build();
    s.set_schedule(sched);

    s.organize_systems();
    s.run();

    assert_eq!(
        drain_log(&s),
        vec!["body", "body", "rolled-back", "C"],
        "loop runs body twice, hits max, fires rollback, continues to C"
    );

    // Tentative was incremented twice (=2); rollback restored to 0.
    let cell = s
        .resource_cell(std::any::TypeId::of::<Tentative>())
        .unwrap();
    let t = cell.borrow();
    let t = t.downcast_ref::<Tentative>().unwrap();
    assert_eq!(*t, Tentative(0), "restore brought tentative back to 0");
}

#[test]
fn rollback_does_not_run_when_loop_converges_early() {
    let mut s = Scheduler::default();
    s.add_resource(EventLog::default());
    s.add_resource(Counter::default());

    s.add_update_system(body_tick, BodyPhase::Run);
    s.add_update_system(log_rollback, RollbackPhase::LogRollback);
    s.add_update_system(push_c, C::Run);

    let sched = Schedule::builder()
        .loop_with_rollback(
            converged_at_3,
            10,
            |body| body.then::<BodyPhase>(),
            |rb| rb.then::<RollbackPhase>(),
        )
        .then::<C>()
        .build();
    s.set_schedule(sched);

    s.organize_systems();
    s.run();

    assert_eq!(
        drain_log(&s),
        vec!["body", "body", "body", "C"],
        "rollback should NOT fire when loop converges before max"
    );
}

#[test]
fn nested_loops_express_retry_with_rollback() {
    #[derive(Debug, Clone, Copy)]
    enum OuterPhase {
        TryCount,
    }
    impl ScheduleSet for OuterPhase {
        fn to_index(&self) -> u32 {
            0
        }
        fn name(&self) -> &'static str {
            "TryCount"
        }
    }
    #[derive(Default)]
    struct OuterTries(pub u32);

    fn bump_outer(mut t: ResMut<OuterTries>) {
        t.0 += 1;
    }
    fn outer_done(t: Res<OuterTries>) -> bool {
        t.0 >= 2
    }

    let mut s = Scheduler::default();
    s.add_resource(EventLog::default());
    s.add_resource(Counter::default());
    s.add_resource(OuterTries::default());

    s.add_update_system(body_tick, BodyPhase::Run);
    s.add_update_system(log_rollback, RollbackPhase::LogRollback);
    s.add_update_system(bump_outer, OuterPhase::TryCount);
    s.add_update_system(push_c, C::Run);

    let sched = Schedule::builder()
        .loop_until(outer_done, 5, OnMax::Panic, |outer| {
            outer
                .loop_with_rollback(
                    never_converges,
                    2,
                    |body| body.then::<BodyPhase>(),
                    |rb| rb.then::<RollbackPhase>(),
                )
                .then::<OuterPhase>()
        })
        .then::<C>()
        .build();
    s.set_schedule(sched);

    s.organize_systems();
    s.run();

    assert_eq!(
        drain_log(&s),
        vec![
            "body",
            "body",
            "rolled-back",
            "body",
            "body",
            "rolled-back",
            "C"
        ]
    );
}

#[test]
fn rollback_subtree_phases_get_assigned_namespaces() {
    let mut s = Scheduler::default();
    s.add_resource(EventLog::default());
    s.add_resource(Counter::default());

    s.add_update_system(body_tick, BodyPhase::Run);
    s.add_update_system(log_rollback, RollbackPhase::LogRollback);

    let sched = Schedule::builder()
        .loop_with_rollback(
            never_converges,
            1,
            |body| body.then::<BodyPhase>(),
            |rb| rb.then::<RollbackPhase>(),
        )
        .build();
    s.set_schedule(sched);

    s.organize_systems();
    s.run();
    assert_eq!(drain_log(&s), vec!["body", "rolled-back"]);
}

#[derive(Debug, Clone, Copy, ScheduleSet)]
struct UnitMarker;

#[test]
fn unit_struct_derive_works_as_a_schedule_set() {
    let mut s = Scheduler::default();
    s.add_resource(EventLog::default());

    fn push_marker(mut log: ResMut<EventLog>) {
        log.0.push("marker");
    }
    s.add_update_system(push_marker, UnitMarker);
    s.organize_systems();
    s.run();
    assert_eq!(drain_log(&s), vec!["marker"]);
}

/// Multi-variant enum used to drive per-variant dispatch tests.
#[derive(Debug, Clone, Copy, ScheduleSet)]
enum Stage {
    First,
    Second,
    Third,
}

fn push_first(mut log: ResMut<EventLog>) {
    log.0.push("first");
}
fn push_second(mut log: ResMut<EventLog>) {
    log.0.push("second");
}
fn push_third(mut log: ResMut<EventLog>) {
    log.0.push("third");
}

fn stage_scheduler() -> Scheduler {
    let mut s = Scheduler::default();
    s.add_resource(EventLog::default());
    s.add_update_system(push_first, Stage::First);
    s.add_update_system(push_second, Stage::Second);
    s.add_update_system(push_third, Stage::Third);
    s
}

#[test]
fn then_variant_dispatches_one_variant_only() {
    let mut s = stage_scheduler();
    let sched = Schedule::builder()
        .then_variant(Stage::Third)
        .then_variant(Stage::First)
        .then_variant(Stage::Second)
        .build();
    s.set_schedule(sched);

    s.organize_systems();
    s.run();
    assert_eq!(drain_log(&s), vec!["third", "first", "second"]);
}

#[test]
fn omitted_variants_do_not_run_in_the_first_phase() {
    let mut s = stage_scheduler();
    s.set_schedule(Schedule::builder().then_variant(Stage::Second).build());
    s.organize_systems();
    s.run();
    assert_eq!(drain_log(&s), ["second"]);
}

#[test]
fn omitted_phases_do_not_follow_reused_namespaces_after_replacement() {
    let mut s = Scheduler::default();
    s.add_resource(EventLog::default());
    s.add_update_system(push_a, A::Run);
    s.add_update_system(push_b, B::Run);
    s.set_schedule(Schedule::builder().then::<A>().then::<B>().build());
    s.organize_systems();
    s.run();

    s.set_schedule(Schedule::builder().then::<B>().build());
    s.run();
    assert_eq!(drain_log(&s), ["A", "B", "B"]);
}

#[test]
fn omitted_phases_stay_out_of_each_loop_iteration() {
    let mut s = Scheduler::default();
    s.add_resource(EventLog::default());
    s.add_resource(Counter::default());
    s.add_update_system(push_a, A::Run);
    s.add_update_system(body_tick, BodyPhase::Run);
    s.set_schedule(
        Schedule::builder()
            .loop_until(converged_at_3, 10, OnMax::Panic, |body| {
                body.then::<BodyPhase>()
            })
            .build(),
    );
    s.organize_systems();
    s.run();
    assert_eq!(drain_log(&s), ["body", "body", "body"]);
}

#[test]
fn omitted_and_selected_variants_registered_after_installation() {
    let mut s = Scheduler::default();
    s.add_resource(EventLog::default());
    s.add_update_system(push_third, Stage::Third);
    s.set_schedule(
        Schedule::builder()
            .then_variant(Stage::Third)
            .then_variant(Stage::Second)
            .build(),
    );
    s.add_update_system(push_first, Stage::First);
    s.add_update_system(push_second, Stage::Second);
    s.organize_systems();
    s.run();
    assert_eq!(drain_log(&s), ["third", "second"]);
}

#[test]
fn omitted_variants_stay_out_across_resume() {
    let mut s = stage_scheduler();
    s.set_schedule(
        Schedule::builder()
            .then_variant(Stage::Second)
            .export_seam("after-second")
            .then_variant(Stage::Third)
            .build(),
    );
    s.organize_systems();
    assert_eq!(
        s.resume(),
        ScheduleProgress::Yielded(ScheduleSeam::new("after-second"))
    );
    assert_eq!(drain_log(&s), ["second"]);
    assert_eq!(s.resume(), ScheduleProgress::Complete);
    assert_eq!(drain_log(&s), ["second", "third"]);
    assert_eq!(s.timing_steps(), 1);
}

#[test]
fn then_variant_can_split_around_a_loop() {
    #[derive(Debug, Clone, Copy, ScheduleSet)]
    enum BodyStep {
        S1,
        S2,
    }

    fn push_b1(mut log: ResMut<EventLog>) {
        log.0.push("b1");
    }
    fn push_b2(mut log: ResMut<EventLog>) {
        log.0.push("b2");
    }

    fn converged_after_2_iters(mut count: ResMut<Counter>) -> bool {
        count.0 += 1;
        count.0 >= 2
    }

    let mut s = Scheduler::default();
    s.add_resource(EventLog::default());
    s.add_resource(Counter::default());

    s.add_update_system(push_first, Stage::First);
    s.add_update_system(push_b1, BodyStep::S1);
    s.add_update_system(push_b2, BodyStep::S2);
    s.add_update_system(push_third, Stage::Third);

    let sched = Schedule::builder()
        .then_variant(Stage::First)
        .loop_until(converged_after_2_iters, 5, OnMax::Panic, |body| {
            body.then::<BodyStep>()
        })
        .then_variant(Stage::Third)
        .build();
    s.set_schedule(sched);

    s.organize_systems();
    s.run();
    assert_eq!(
        drain_log(&s),
        vec!["first", "b1", "b2", "b1", "b2", "third"]
    );
}

#[test]
#[should_panic(expected = "phase type appears both as whole-enum")]
fn mixing_whole_enum_and_per_variant_for_same_type_panics() {
    let mut s = Scheduler::default();
    s.add_resource(EventLog::default());
    s.add_update_system(push_first, Stage::First);
    s.add_update_system(push_second, Stage::Second);

    let sched = Schedule::builder()
        .then::<Stage>()
        .then_variant(Stage::Second)
        .build();
    s.set_schedule(sched);
}

#[test]
#[ignore = "requires lake build in proof/; run by Lean CI"]
fn dispatch_matches_lean() {
    let oracle = std::process::Command::new("lake")
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../proof"))
        .args(["env", "lean", "--run", "DispatchCases.lean"])
        .output()
        .expect("run Lean dispatch model");
    assert!(
        oracle.status.success(),
        "{}{}",
        String::from_utf8_lossy(&oracle.stdout),
        String::from_utf8_lossy(&oracle.stderr)
    );
    let cases = String::from_utf8(oracle.stdout).unwrap();
    let mut seen = std::collections::HashSet::new();
    for line in cases.lines() {
        let (plan, events) = line.split_once(':').unwrap();
        assert!(seen.insert(plan), "duplicate plan {plan}");
        let steps: Vec<_> = events.split(';').collect();
        assert_eq!(steps.len(), plan.len());
        for replace in [false, true] {
            for resume in [false, true] {
                let mut s = Scheduler::default();
                s.add_resource(EventLog::default());
                s.add_update_system(push_first, Stage::First);
                s.add_update_system(push_second, Stage::Second);
                s.add_update_system(push_b, Stage::Second);
                s.add_update_system(push_a, A::Run);
                if replace {
                    s.set_schedule(Schedule::builder().then::<A>().then::<Stage>().build());
                    s.organize_systems();
                    s.run();
                    assert_eq!(drain_log(&s), ["A", "first", "second", "B"]);
                }
                let seams = ["one", "two", "three"];
                let mut builder = Schedule::builder();
                for (i, key) in plan.chars().enumerate() {
                    builder = match key {
                        '1' => builder.then_variant(Stage::First),
                        '2' => builder.then_variant(Stage::Second),
                        '3' => builder.then_variant(Stage::Third),
                        'S' => builder.then::<Stage>(),
                        'A' => builder.then::<A>(),
                        _ => panic!("unknown selector {key}"),
                    };
                    if resume {
                        builder = builder.export_seam(seams[i]);
                    }
                }
                s.set_schedule(builder.build());
                s.add_update_system(push_third, Stage::Third);
                s.organize_systems();
                let context = format!("{plan}, replace={replace}, resume={resume}");
                let mut expected = if replace {
                    vec!["A", "first", "second", "B"]
                } else {
                    vec![]
                };
                for (i, step) in steps.iter().enumerate() {
                    expected.extend(step.split_whitespace());
                    if resume {
                        assert_eq!(
                            s.resume(),
                            ScheduleProgress::Yielded(ScheduleSeam::new(seams[i])),
                            "{context}"
                        );
                        assert_eq!(drain_log(&s), expected, "{context}, seam {i}");
                    }
                }
                if resume {
                    assert_eq!(s.resume(), ScheduleProgress::Complete, "{context}");
                } else {
                    s.run();
                }
                assert_eq!(drain_log(&s), expected, "{context}");
                assert_eq!(s.timing_steps(), 1 + usize::from(replace), "{context}");
            }
        }
    }
    // Variant plans and whole-type plans overlap exactly on A, AA and AAA.
    assert_eq!(seen.len(), 4 + 16 + 64 + 2 + 4 + 8 - 3);
}
