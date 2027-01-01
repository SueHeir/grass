//! Setup systems honour ordering constraints and otherwise keep their registration order.

use grass_scheduler::prelude::*;

#[derive(Debug, Clone, Copy, ScheduleSet)]
enum Phase {
    Early,
    Late,
}

macro_rules! systems {
    ($($name:ident)*) => {
        $(fn $name(mut log: ResMut<String>) {
            log.push_str(concat!(stringify!($name), " "));
        })*
    };
}
systems!(a b c d e);

fn setup_order(register: impl FnOnce(&mut Scheduler)) -> String {
    let mut scheduler = Scheduler::default();
    scheduler.add_resource(String::new());
    register(&mut scheduler);
    scheduler.organize_systems();
    scheduler.setup();
    let order = scheduler.get_resource_ref::<String>().unwrap().clone();
    order.trim_end().to_string()
}

#[test]
fn constraints_are_honoured() {
    let order = setup_order(|s| {
        s.add_setup_system(a.after("last"), Phase::Early);
        s.add_setup_system(b, Phase::Early);
        s.add_setup_system(c.label("last"), Phase::Early);
        s.add_setup_system(d.before(b), Phase::Early);
    });
    assert_eq!(order, "c a d b");
}

#[test]
fn a_satisfied_constraint_moves_nothing() {
    // `b` inserts after the domain is set up, and `c`, without a constraint, relies on `b`.
    let order = setup_order(|s| {
        s.add_setup_system(a.label("domain"), Phase::Early);
        s.add_setup_system(b.after("domain"), Phase::Early);
        s.add_setup_system(c, Phase::Early);
        s.add_setup_system(d.after(b), Phase::Early);
        s.add_setup_system(e, Phase::Early);
    });
    assert_eq!(order, "a b c d e");
}

#[test]
fn a_system_waits_no_longer_than_its_constraint_asks() {
    let order = setup_order(|s| {
        s.add_setup_system(a.label("bins"), Phase::Early);
        s.add_setup_system(b, Phase::Early);
        s.add_setup_system(c.before("bins"), Phase::Early);
        s.add_setup_system(d, Phase::Early);
    });
    assert_eq!(order, "b c a d");
}

#[test]
fn phases_come_before_constraints() {
    let order = setup_order(|s| {
        s.add_setup_system(a.before(c), Phase::Late);
        s.add_setup_system(b, Phase::Late);
        s.add_setup_system(c.after(a), Phase::Early);
    });
    assert_eq!(order, "c a b");
}

#[test]
#[should_panic(expected = "requires label \"absent\"")]
fn a_missing_required_label_is_an_error() {
    setup_order(|s| s.add_setup_system(a.requires("absent"), Phase::Early));
}

#[test]
#[should_panic(expected = "Cycle detected in system ordering constraints")]
fn a_cycle_is_an_error() {
    setup_order(|s| {
        s.add_setup_system(a.before(b), Phase::Early);
        s.add_setup_system(b.before(a), Phase::Early);
    });
}
