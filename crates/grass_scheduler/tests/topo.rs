//! Phase-local ordering and cycle detection.

use grass_scheduler::prelude::*;

#[derive(Debug, Clone, Copy, ScheduleSet)]
struct Phase;

fn record(mut log: ResMut<String>) {
    log.push('a');
}

#[test]
#[should_panic(expected = "Cycle detected in system ordering constraints")]
fn singleton_before_own_label() {
    let mut scheduler = Scheduler::default();
    scheduler.add_resource(String::new());
    scheduler.add_update_system(record.label("a").before("a"), Phase);
    scheduler.organize_systems();
}

#[test]
#[should_panic(expected = "Cycle detected in system ordering constraints")]
fn singleton_after_own_name() {
    let mut scheduler = Scheduler::default();
    scheduler.add_resource(String::new());
    scheduler.add_setup_system(record.after(record), Phase);
    scheduler.organize_systems();
}

#[test]
#[should_panic(expected = "Cycle detected in system ordering constraints")]
fn nested_singleton_requires_itself() {
    let mut scheduler = Scheduler::default();
    scheduler.add_resource(String::new());
    let inner = SystemGroup::new("inner").add_system(record.label("a").requires("a"), Phase);
    scheduler.add_update_system(SystemGroup::new("outer").add_group(inner, Phase), Phase);
    scheduler.organize_systems();
}

#[test]
fn singleton_ignores_missing_optional_targets_and_validation_only_self_reference() {
    let mut scheduler = Scheduler::default();
    scheduler.add_resource(String::new());
    scheduler.add_update_system(
        record
            .label("a")
            .requires_label("a")
            .before("absent")
            .after("missing"),
        Phase,
    );
    scheduler.organize_systems();
    scheduler.run();
    assert_eq!(
        scheduler.get_resource_ref::<String>().unwrap().as_str(),
        "a"
    );
}
