use grass_scheduler::{Schedule, ScheduleBuilder, ScheduleProgress, ScheduleSet, Scheduler};
use std::{cell::RefCell, collections::HashSet, process::Command, rc::Rc};

#[derive(Debug, Clone, Copy)]
enum Phase {
    A,
    B,
    C,
    R,
}

impl ScheduleSet for Phase {
    fn to_index(&self) -> u32 {
        *self as u32
    }
    fn name(&self) -> &'static str {
        match self {
            Self::A => "A",
            Self::B => "B",
            Self::C => "C",
            Self::R => "R",
        }
    }
}

type Log = Rc<RefCell<String>>;

fn condition(log: &Log, key: char, mask: usize) -> impl FnMut() -> bool {
    let log = log.clone();
    let mut calls = 0;
    move || {
        let result = mask & (1 << (calls % 2)) != 0;
        calls += 1;
        let mut log = log.borrow_mut();
        log.push(key);
        log.push(if result { '1' } else { '0' });
        result
    }
}

fn scheduler(id: usize, seams: bool, log: &Log) -> Scheduler {
    let mut s = Scheduler::default();
    for phase in [Phase::A, Phase::B, Phase::C, Phase::R] {
        let events = log.clone();
        s.add_update_system(move || events.borrow_mut().push_str(phase.name()), phase);
    }
    let stop = |b: ScheduleBuilder, name| if seams { b.export_seam(name) } else { b };
    let plan = Schedule::builder().loop_with_rollback(
        condition(log, 'u', id / 16 % 4),
        id / 64,
        |body| {
            let branch = body.branch(|b| {
                b.arm(condition(log, 'x', id % 4), |arm| {
                    stop(arm, "left").then_variant(Phase::A)
                })
                .arm(condition(log, 'y', id / 4 % 4), |arm| {
                    stop(arm, "right").then_variant(Phase::B)
                })
            });
            stop(branch.then_variant(Phase::C), "body")
        },
        |rb| stop(stop(rb, "undo").then_variant(Phase::R), "restored"),
    );
    s.set_schedule(plan.build());
    s.organize_systems();
    s
}

#[test]
#[ignore = "requires a built Lean project"]
fn stateful_conditions_match_lean() {
    let oracle = Command::new("lake")
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../proof"))
        .args(["env", "lean", "--run", "StatefulCases.lean"])
        .output()
        .unwrap();
    assert!(
        oracle.status.success(),
        "{}{}",
        String::from_utf8_lossy(&oracle.stdout),
        String::from_utf8_lossy(&oracle.stderr)
    );
    let mut seen = HashSet::new();
    for row in String::from_utf8(oracle.stdout).unwrap().lines() {
        let (key, steps) = row.split_once('|').unwrap();
        let id: usize = key.parse().unwrap();
        assert!(id < 256 && seen.insert(id));
        assert_eq!(steps.split('|').count(), 2);
        for seams in [false, true] {
            let log = Log::default();
            let mut s = scheduler(id, seams, &log);
            for (step, trace) in steps.split('|').enumerate() {
                let ctx = format!("case {id}, step {step}, seams {seams}");
                if seams {
                    for stop in trace.split(';') {
                        let (name, events) = stop.split_once('=').unwrap();
                        let actual = match s.resume() {
                            ScheduleProgress::Yielded(seam) => seam.id(),
                            ScheduleProgress::Complete => "done",
                        };
                        assert_eq!(actual, name, "{ctx}");
                        assert_eq!(*log.borrow(), events, "{ctx} at {name}");
                        assert_eq!(
                            s.timing_steps(),
                            step + usize::from(name == "done"),
                            "{ctx}"
                        );
                        if id == 129 && step == 0 && name == "left" {
                            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(
                                || s.run()
                            ))
                            .is_err());
                            assert!(s.has_schedule(), "lost selected branch: {ctx}");
                        }
                    }
                } else {
                    s.run();
                    let (_, events) = trace.rsplit_once("done=").unwrap();
                    assert_eq!(*log.borrow(), events, "{ctx}");
                }
                assert_eq!(s.timing_steps(), step + 1, "{ctx}");
            }
        }
    }
    assert_eq!(seen.len(), 256);
}
