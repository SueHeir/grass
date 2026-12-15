use grass_scheduler::{IntoSystem, Res, ResMut, ScheduleSet, Scheduler, System};
use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;

#[derive(Debug, Clone, Copy)]
struct Phase;

impl ScheduleSet for Phase {
    fn to_index(&self) -> u32 {
        0
    }
    fn name(&self) -> &'static str {
        "Phase"
    }
}

fn observations() -> Vec<(String, String)> {
    let mut rows = Vec::new();
    macro_rules! case {
        ($trace:literal, $expected:literal, ($($arg:ident: $ty:ty),+) $body:block) => {{
            let mut scheduler = Scheduler::default();
            scheduler.add_resource(1u32);
            scheduler.add_resource(2u64);
            let entered = Rc::new(Cell::new(false));
            let flag = entered.clone();
            scheduler.add_update_system(move |$($arg: $ty),+| {
                flag.set(true);
                $body
            }, Phase);
            scheduler.organize_systems();
            let result = catch_unwind(AssertUnwindSafe(|| scheduler.run()));
            if let Err(payload) = &result {
                let msg = payload.downcast_ref::<String>().map(String::as_str)
                    .or_else(|| payload.downcast_ref::<&str>().copied()).unwrap_or("");
                if entered.get() {
                    assert_eq!(msg, "body panic");
                } else {
                    assert!(msg.contains("already borrowed") || msg.contains("already mutably borrowed"), "{msg}");
                }
            }
            assert_eq!(result.is_ok(), $expected == "ok");
            assert_eq!(entered.get(), $expected != "conflict");
            let mut bits = String::from(if entered.get() { "1" } else { "0" });
            for id in [TypeId::of::<u32>(), TypeId::of::<u64>()] {
                let cell = scheduler.resource_cell(id).unwrap();
                bits.push(if cell.try_borrow_mut().is_ok() { '1' } else { '0' });
            }
            assert!(bits.ends_with("11"), "leaked guard: {}", $trace);
            rows.push((format!("(false, {})", $trace), bits));
        }};
    }
    case!(
        "[.write 0, .write 0]",
        "conflict",
        (_a: ResMut<u32>, _b: ResMut<u32>) {}
    );
    case!("[.read 0, .write 0]", "conflict", (_a: Res<u32>, _b: Option<ResMut<u32>>) {});
    case!("[.write 1, .write 0, .read 0]", "conflict", (_x: ResMut<u64>, _a: Option<ResMut<u32>>, _b: Option<Res<u32>>) {});
    case!(
        "[.read 0, .read 0]",
        "ok",
        (a: Res<u32>, b: Option<Res<u32>>) {
            assert_eq!(*a, *b.unwrap());
        }
    );
    case!(
        "[.missing, .missing, .write 0, .write 1]",
        "ok",
        (a: Option<Res<u8>>, b: Option<ResMut<u8>>, x: ResMut<u32>, y: ResMut<u64>) {
            assert!(a.is_none() && b.is_none());
            assert_eq!((*x, *y), (1, 2));
        }
    );
    case!(
        "[.write 0, .read 1]",
        "panic",
        (x: ResMut<u32>, y: Option<Res<u64>>) {
            assert_eq!((*x, *y.unwrap()), (1, 2));
            panic!("body panic");
        }
    );

    let cells: [RefCell<Box<dyn Any>>; 2] =
        [RefCell::new(Box::new(1u32)), RefCell::new(Box::new(2u64))];
    let index = HashMap::from([(TypeId::of::<u32>(), 0), (TypeId::of::<u64>(), 1)]);
    let entered = Cell::new(false);
    let mut system = (|_: ResMut<u64>, _: Option<ResMut<u32>>| {
        entered.set(true);
    })
    .into_system();
    assert!(system.prepare(&index, &cells).is_empty());
    let ambient = cells[0].borrow();
    assert!(catch_unwind(AssertUnwindSafe(|| system.run(&cells))).is_err());
    assert!(!entered.get());
    let bits = format!(
        "{}{}{}",
        u8::from(entered.get()),
        u8::from(cells[0].try_borrow_mut().is_ok()),
        u8::from(cells[1].try_borrow_mut().is_ok())
    );
    assert_eq!(bits, "001");
    drop(ambient);
    assert!(cells[0].try_borrow_mut().is_ok());
    rows.push(("(true, [.write 1, .write 0])".into(), bits));
    system.run(&cells);
    assert!(entered.get());
    rows
}

#[test]
fn guard_lifetimes() {
    observations();
}

#[test]
fn same_phase_is_sequential() {
    fn increment(mut x: ResMut<u32>) {
        *x += 1;
    }
    fn double(mut x: ResMut<u32>) {
        *x *= 2;
    }
    let mut scheduler = Scheduler::default();
    scheduler.add_resource(1u32);
    scheduler.add_update_system(increment, Phase);
    scheduler.add_update_system(double, Phase);
    scheduler.organize_systems();
    scheduler.run();
    let value = scheduler
        .resource_cell(TypeId::of::<u32>())
        .unwrap()
        .borrow();
    assert_eq!(value.downcast_ref::<u32>(), Some(&4));
}
