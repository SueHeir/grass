//! Integration tests for [`Snapshot`].

use grass_scheduler::prelude::*;
use grass_scheduler::{restore_resource, snapshot_resource, Snapshot};

#[derive(Debug, Clone, Copy, PartialEq)]
struct Temperature(pub f64);

#[derive(Debug, Clone, Copy)]
enum Phase {
    Save,
    Mutate,
    Restore,
}
impl ScheduleSet for Phase {
    fn to_index(&self) -> u32 {
        match self {
            Self::Save => 0,
            Self::Mutate => 1,
            Self::Restore => 2,
        }
    }
    fn name(&self) -> &'static str {
        match self {
            Self::Save => "Save",
            Self::Mutate => "Mutate",
            Self::Restore => "Restore",
        }
    }
}

fn mutate(mut t: ResMut<Temperature>) {
    t.0 = 999.0;
}

#[test]
fn save_then_mutate_then_restore_returns_original() {
    let mut s = Scheduler::default();
    s.add_resource(Temperature(300.0));
    s.add_resource(Snapshot::<Temperature>::default());

    s.add_update_system(snapshot_resource::<Temperature>(), Phase::Save);
    s.add_update_system(mutate, Phase::Mutate);
    s.add_update_system(restore_resource::<Temperature>(), Phase::Restore);

    s.organize_systems();
    s.run();

    let cell = s
        .resource_cell(std::any::TypeId::of::<Temperature>())
        .unwrap();
    let temp = cell.borrow();
    let temp = temp.downcast_ref::<Temperature>().unwrap();
    assert_eq!(
        *temp,
        Temperature(300.0),
        "restore brought back the saved value"
    );

    let snap_cell = s
        .resource_cell(std::any::TypeId::of::<Snapshot<Temperature>>())
        .unwrap();
    let snap = snap_cell.borrow();
    let snap = snap.downcast_ref::<Snapshot<Temperature>>().unwrap();
    assert!(!snap.has_saved(), "restore should consume the saved value");
}

#[test]
fn restore_without_saved_is_a_noop() {
    let mut s = Scheduler::default();
    s.add_resource(Temperature(42.0));
    s.add_resource(Snapshot::<Temperature>::default());

    s.add_update_system(mutate, Phase::Mutate);
    s.add_update_system(restore_resource::<Temperature>(), Phase::Restore);

    s.organize_systems();
    s.run();

    let cell = s
        .resource_cell(std::any::TypeId::of::<Temperature>())
        .unwrap();
    let temp = cell.borrow();
    let temp = temp.downcast_ref::<Temperature>().unwrap();
    assert_eq!(*temp, Temperature(999.0), "no saved value → no restore");
}

#[test]
fn snapshot_default_is_empty_regardless_of_t() {
    struct NoDefault(#[allow(dead_code)] u32);
    let snap: Snapshot<NoDefault> = Snapshot::default();
    assert!(!snap.has_saved());
}

#[test]
fn snapshot_in_loop_for_tentative_step_pattern() {
    use grass_scheduler::{OnMax, Schedule};

    #[derive(Debug, Clone, Copy)]
    enum LoopPhase {
        Save,
        Mutate,
        RestoreAlways,
    }
    impl ScheduleSet for LoopPhase {
        fn to_index(&self) -> u32 {
            match self {
                Self::Save => 0,
                Self::Mutate => 1,
                Self::RestoreAlways => 2,
            }
        }
        fn name(&self) -> &'static str {
            match self {
                Self::Save => "Save",
                Self::Mutate => "Mutate",
                Self::RestoreAlways => "RestoreAlways",
            }
        }
    }

    #[derive(Default)]
    struct Iter(u32);
    fn count(mut i: ResMut<Iter>) {
        i.0 += 1;
    }
    fn converge_at_3(i: Res<Iter>) -> bool {
        i.0 >= 3
    }

    let mut s = Scheduler::default();
    s.add_resource(Temperature(300.0));
    s.add_resource(Snapshot::<Temperature>::default());
    s.add_resource(Iter::default());

    s.add_update_system(snapshot_resource::<Temperature>(), LoopPhase::Save);
    s.add_update_system(mutate, LoopPhase::Mutate);
    s.add_update_system(count, LoopPhase::Mutate);
    s.add_update_system(restore_resource::<Temperature>(), LoopPhase::RestoreAlways);

    let sched = Schedule::builder()
        .loop_until(converge_at_3, 5, OnMax::Panic, |body| {
            body.then::<LoopPhase>()
        })
        .build();
    s.set_schedule(sched);

    s.organize_systems();
    s.run();

    let cell = s
        .resource_cell(std::any::TypeId::of::<Temperature>())
        .unwrap();
    let temp = cell.borrow();
    let temp = temp.downcast_ref::<Temperature>().unwrap();
    assert_eq!(*temp, Temperature(300.0));

    let iter_cell = s.resource_cell(std::any::TypeId::of::<Iter>()).unwrap();
    let iter = iter_cell.borrow();
    let iter = iter.downcast_ref::<Iter>().unwrap();
    assert_eq!(iter.0, 3);
}

mod checkpoint {
    use super::*;
    use grass_scheduler::{Schedule, ScheduleBuilder, ScheduleProgress};
    use std::any::TypeId;
    use std::cell::Cell;
    use std::io::Write;
    use std::process::{Command, Stdio};
    use std::rc::Rc;

    #[derive(Clone, Copy, Debug)]
    struct Value(u32);

    #[derive(Clone, Copy, Debug)]
    enum Op {
        Save,
        Step,
        Restore,
        Clear,
    }

    impl ScheduleSet for Op {
        fn to_index(&self) -> u32 {
            *self as u32
        }

        fn name(&self) -> &'static str {
            match self {
                Self::Save => "Save",
                Self::Step => "Step",
                Self::Restore => "Restore",
                Self::Clear => "Clear",
            }
        }
    }

    fn observe(build: impl FnOnce(ScheduleBuilder, Rc<Cell<usize>>) -> ScheduleBuilder) -> String {
        let mut s = Scheduler::default();
        s.add_resource(Value(10));
        s.add_resource(Snapshot::<Value>::empty());
        s.add_update_system(snapshot_resource::<Value>(), Op::Save);
        s.add_update_system(|mut v: ResMut<Value>| v.0 += 1, Op::Step);
        s.add_update_system(restore_resource::<Value>(), Op::Restore);
        s.add_update_system(|mut slot: ResMut<Snapshot<Value>>| slot.clear(), Op::Clear);
        let checks = Rc::new(Cell::new(0));
        s.set_schedule(build(Schedule::builder(), checks.clone()).build());
        s.organize_systems();

        let mut stops = Vec::new();
        for _ in 0..10 {
            let progress = s.resume();
            let name = match &progress {
                ScheduleProgress::Yielded(seam) => seam.id(),
                ScheduleProgress::Complete => "done",
            };
            let live = s.resource_cell(TypeId::of::<Value>()).unwrap().borrow();
            let live = live.downcast_ref::<Value>().unwrap().0;
            let slot = s
                .resource_cell(TypeId::of::<Snapshot<Value>>())
                .unwrap()
                .borrow();
            let saved = slot.downcast_ref::<Snapshot<Value>>().unwrap().saved;
            let saved = saved.map_or_else(|| "-".to_owned(), |v| v.0.to_string());
            stops.push(format!("{name}:{live}:{saved}:{}", checks.get()));
            if matches!(progress, ScheduleProgress::Complete) {
                return stops.join(";");
            }
        }
        panic!("unexpected extra yields: {stops:?}");
    }

    fn operations(ops: &[Op]) -> String {
        observe(|b, _| ops.iter().fold(b, |b, &op| b.then_variant(op)))
    }

    fn trial(limit: usize, target: u32, nested: bool) -> String {
        let inner = |b: ScheduleBuilder, checks: Rc<Cell<usize>>| {
            b.then_variant(Op::Save).loop_with_rollback(
                move |v: Res<Value>| {
                    checks.set(checks.get() + 1);
                    v.0 == target
                },
                limit,
                |body| body.then_variant(Op::Step).export_seam("trial"),
                |rb| {
                    rb.export_seam("undo")
                        .then_variant(Op::Restore)
                        .export_seam("restored")
                },
            )
        };
        observe(|b, checks| {
            if nested {
                b.loop_with_rollback(
                    || false,
                    0,
                    |body| body.then_variant(Op::Step),
                    |rb| inner(rb.export_seam("outer"), checks),
                )
            } else {
                inner(b, checks)
            }
        })
    }

    #[test]
    fn stale_saves_and_automatic_rollback_are_observable() {
        use Op::*;
        assert_eq!(
            operations(&[Save, Step, Save, Step, Restore]),
            "done:11:-:0"
        );
        assert_eq!(
            operations(&[Save, Step, Restore, Step, Restore]),
            "done:11:-:0"
        );
        assert_eq!(operations(&[Save, Step, Clear, Restore]), "done:11:-:0");
        assert_eq!(
            trial(0, 10, false),
            "undo:10:10:0;restored:10:-:0;done:10:-:0"
        );
        assert_eq!(
            trial(2, 12, false),
            "trial:11:10:0;trial:12:10:1;done:12:10:2"
        );
        assert_eq!(
            trial(2, 13, true),
            "outer:10:-:0;trial:11:10:0;trial:12:10:1;undo:12:10:2;restored:10:-:2;done:10:-:2"
        );
    }

    #[test]
    fn exhaustion_without_restore_keeps_the_tentative_value() {
        let stops = observe(|b, checks| {
            b.then_variant(Op::Save).loop_with_rollback(
                move || {
                    checks.set(checks.get() + 1);
                    false
                },
                1,
                |body| body.then_variant(Op::Step),
                |rb| rb.export_seam("no_restore"),
            )
        });
        assert_eq!(stops, "no_restore:11:10:1;done:11:10:1");
    }

    const ORACLE: &str = r#"
import GrassProof.StatefulSchedule
open GrassProof GrassProof.Schedule GrassProof.StatefulSchedule
open GrassProof.StatefulSchedule.Checkpoint

def observe (p : Program Op Unit) (target : Nat) : IO Unit := do
  let node : Node (Snapshot Nat) Op Unit := lower p
  let mut state : Snapshot Nat × Bool := (⟨10, none⟩, false)
  let mut cursor := ExecutionState.notStarted
  let mut checks := 0
  let mut stops := []
  for _ in [0:maxYields node + 1] do
    let result := advanceNode (semantics (effects target)) node cursor state
    let (name, next, s, events) ← match result with
      | .yielded id c t tr => pure (id, c, t, tr)
      | .complete t tr => pure ("done", cursor, t, tr)
      | _ => throw (IO.userError "unexpected outcome")
    checks := checks + (events.filter (·.isRight)).length
    let saved := (s.1.saved.map toString).getD "-"
    stops := stops ++ [s!"{name}:{s.1.live}:{saved}:{checks}"]
    if name == "done" then
      IO.println (String.intercalate ";" stops)
      return
    cursor := next
    state := s
  throw (IO.userError "yield bound exceeded")

#eval show IO Unit from do
  let cases : List (List Op) := [[.restore], [.save, .step, .save],
    [.save, .step, .save, .step, .restore], [.save, .step, .restore, .step, .restore],
    [.save, .step, .clear, .restore]]
  for ops in cases do
    observe (ops.foldr (fun op rest => .seq (.phase op) rest) .skip) 0
  for limit in [0:4] do
    for target in [10:15] do
      observe (plan limit) target
      observe (.repeatUntil (.phase .step) () 0 (.seq (.seam "outer") (plan limit))) target
"#;

    #[test]
    #[ignore = "requires a built Lean project"]
    fn snapshots_match_lean_at_every_yield() {
        use Op::*;
        let mut lean = Command::new("lake")
            .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../proof"))
            .args(["env", "lean", "--stdin"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        lean.stdin
            .take()
            .unwrap()
            .write_all(ORACLE.as_bytes())
            .unwrap();
        let output = lean.wait_with_output().unwrap();
        let expected = String::from_utf8(output.stdout).unwrap();
        assert!(
            output.status.success(),
            "{expected}{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let mut rows = expected.lines();
        for ops in [
            &[Restore][..],
            &[Save, Step, Save],
            &[Save, Step, Save, Step, Restore],
            &[Save, Step, Restore, Step, Restore],
            &[Save, Step, Clear, Restore],
        ] {
            assert_eq!(operations(ops), rows.next().unwrap(), "{ops:?}");
        }
        for limit in 0..4 {
            for target in 10..15 {
                for nested in [false, true] {
                    assert_eq!(
                        trial(limit, target, nested),
                        rows.next().unwrap(),
                        "limit={limit}, target={target}, nested={nested}"
                    );
                }
            }
        }
        assert_eq!(rows.next(), None);
    }
}
