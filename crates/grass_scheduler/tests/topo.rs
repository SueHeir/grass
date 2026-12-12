//! Phase-local ordering and cycle detection.

use grass_scheduler::prelude::*;
use std::panic::{catch_unwind, AssertUnwindSafe};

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

fn observe(graph: &str, nested: bool) -> String {
    let mut scheduler = Scheduler::default();
    scheduler.add_resource(String::new());
    let mut inner = SystemGroup::new("inner");
    for (i, row) in graph.split(';').enumerate() {
        let (befores, afters) = row.split_once(',').unwrap();
        let run = move |mut log: ResMut<String>| log.push_str(&i.to_string());
        let name = std::any::type_name_of_val(&run);
        let target = |key: char| {
            if key == 'n' {
                name.to_owned()
            } else {
                key.to_string()
            }
        };
        let mut system = run.label(i.to_string());
        for key in befores.chars() {
            system = system.before(target(key));
        }
        for key in afters.chars() {
            system = system.after(target(key));
        }
        if nested {
            inner = inner.add_system(system, Phase);
        } else {
            scheduler.add_update_system(system, Phase);
        }
    }
    if nested {
        scheduler.add_update_system(SystemGroup::new("outer").add_group(inner, Phase), Phase);
    }
    if let Err(payload) = catch_unwind(AssertUnwindSafe(|| scheduler.organize_systems())) {
        let message = payload.downcast_ref::<String>().expect("cycle diagnostic");
        assert!(
            message.starts_with("Cycle detected in system ordering constraints"),
            "{graph}: {message}"
        );
        return "cycle".to_owned();
    }
    scheduler.run();
    let log = scheduler.get_resource_ref::<String>().unwrap();
    log.clone()
}

#[test]
#[ignore = "requires lake build in proof/; run by Lean CI"]
fn topo_matches_lean() {
    let oracle = std::process::Command::new("lake")
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../proof"))
        .args(["env", "lean", "--run", "TopoCases.lean"])
        .output()
        .expect("run Lean topological sort model");
    assert!(
        oracle.status.success(),
        "{}{}",
        String::from_utf8_lossy(&oracle.stdout),
        String::from_utf8_lossy(&oracle.stderr)
    );
    let cases = String::from_utf8(oracle.stdout).unwrap();
    let mut seen = std::collections::HashSet::new();
    let mut cycles = 0;
    for line in cases.lines() {
        let (graph, expected) = line.split_once(':').unwrap();
        assert!(seen.insert(graph), "duplicate graph {graph}");
        cycles += usize::from(expected == "cycle");
        for nested in [false, true] {
            assert_eq!(observe(graph, nested), expected, "{graph}, nested={nested}");
        }
    }
    assert_eq!((seen.len(), cycles), (1065, 1003));
}
