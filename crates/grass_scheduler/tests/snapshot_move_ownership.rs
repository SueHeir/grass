use grass_scheduler::prelude::{restore_resource, ScheduleSet, Scheduler, Snapshot};
use std::cell::Cell;
use std::rc::Rc;

#[derive(Debug, Clone, Copy, ScheduleSet)]
enum Phase {
    Restore,
}

struct Tracked {
    value: u32,
    drops: Rc<Cell<u32>>,
}

impl Drop for Tracked {
    fn drop(&mut self) {
        self.drops.set(self.drops.get() + 1);
    }
}

fn fixture(original: &Rc<Cell<u32>>, saved: &Rc<Cell<u32>>) -> Scheduler {
    let mut scheduler = Scheduler::default();
    scheduler.add_resource(Tracked {
        value: 11,
        drops: Rc::clone(original),
    });
    scheduler.add_resource(Snapshot {
        saved: Some(Tracked {
            value: 42,
            drops: Rc::clone(saved),
        }),
    });
    scheduler.add_update_system(restore_resource::<Tracked>(), Phase::Restore);
    scheduler.organize_systems();
    scheduler
}

#[test]
fn restore_moves_saved_resource_and_drops_only_the_original() {
    let original = Rc::new(Cell::new(0));
    let saved = Rc::new(Cell::new(0));
    let mut scheduler = fixture(&original, &saved);
    assert_eq!((original.get(), saved.get()), (0, 0));

    scheduler.run();

    {
        let live = scheduler.get_resource_ref::<Tracked>().unwrap();
        assert_eq!(live.value, 42);
        assert!(Rc::ptr_eq(&live.drops, &saved));
    }
    assert!(scheduler
        .get_resource_ref::<Snapshot<Tracked>>()
        .unwrap()
        .saved
        .is_none());
    assert_eq!((original.get(), saved.get()), (1, 0));

    drop(scheduler);
    assert_eq!((original.get(), saved.get()), (1, 1));
}

#[test]
fn empty_restores_preserve_the_restored_resource_and_later_edits() {
    let original = Rc::new(Cell::new(0));
    let saved = Rc::new(Cell::new(0));
    let mut scheduler = fixture(&original, &saved);
    scheduler.run();

    for value in [73, 0, 19] {
        scheduler.get_resource_mut::<Tracked>().unwrap().value = value;
        scheduler.run();

        let live = scheduler.get_resource_ref::<Tracked>().unwrap();
        assert_eq!(live.value, value);
        assert!(Rc::ptr_eq(&live.drops, &saved));
        assert!(!scheduler
            .get_resource_ref::<Snapshot<Tracked>>()
            .unwrap()
            .has_saved());
        assert_eq!((original.get(), saved.get()), (1, 0));
    }

    drop(scheduler);
    assert_eq!((original.get(), saved.get()), (1, 1));
}
