use grass_scheduler::{Res, ResMut, ScheduleSet, Scheduler};
use std::cell::Cell;
use std::rc::Rc;

#[derive(Debug, Clone, Copy)]
struct Update;

impl ScheduleSet for Update {
    fn to_index(&self) -> u32 {
        0
    }

    fn name(&self) -> &'static str {
        "Update"
    }
}

struct Left(i32);
struct Right(i32);

fn with_neighbors<T: 'static>(middle: T) -> Scheduler {
    let mut scheduler = Scheduler::default();
    scheduler.add_resource(Left(3));
    scheduler.add_resource(middle);
    scheduler.add_resource(Right(7));
    scheduler
}

fn assert_neighbors(scheduler: &Scheduler) {
    assert_eq!(scheduler.get_resource_ref::<Left>().unwrap().0, 3);
    assert_eq!(scheduler.get_resource_ref::<Right>().unwrap().0, 7);
}

#[test]
fn prepared_reader_observes_replacement_between_runs() {
    let mut scheduler = with_neighbors(11_i32);
    scheduler.add_resource(Vec::<(i32, i32, i32)>::new());
    scheduler.add_update_system(
        |left: Res<Left>,
         middle: Res<i32>,
         right: Res<Right>,
         mut seen: ResMut<Vec<(i32, i32, i32)>>| {
            seen.push((left.0, *middle, right.0));
        },
        Update,
    );
    scheduler.organize_systems();
    scheduler.run();
    assert_neighbors(&scheduler);

    scheduler.add_resource(-19_i32);
    assert_eq!(*scheduler.get_resource_ref::<i32>().unwrap(), -19);
    scheduler.run();

    let seen = scheduler
        .get_resource_ref::<Vec<(i32, i32, i32)>>()
        .unwrap();
    assert_eq!(seen.as_slice(), &[(3, 11, 7), (3, -19, 7)]);
    assert_neighbors(&scheduler);
}

struct Tracked {
    value: i32,
    drops: Rc<Cell<u32>>,
}

impl Drop for Tracked {
    fn drop(&mut self) {
        self.drops.set(self.drops.get() + 1);
    }
}

#[test]
fn prepared_writer_updates_replacement_and_drops_each_value_once() {
    let old = Rc::new(Cell::new(0));
    let new = Rc::new(Cell::new(0));
    let mut scheduler = with_neighbors(Tracked {
        value: 5,
        drops: old.clone(),
    });
    scheduler.add_update_system(
        |mut middle: ResMut<Tracked>, right: Res<Right>, left: Res<Left>| {
            middle.value = middle.value * left.0 + right.0;
        },
        Update,
    );
    scheduler.organize_systems();
    scheduler.run();
    assert_eq!(scheduler.get_resource_ref::<Tracked>().unwrap().value, 22);
    assert_eq!(old.get(), 0);
    assert_neighbors(&scheduler);

    scheduler.add_resource(Tracked {
        value: 40,
        drops: new.clone(),
    });
    assert_eq!((old.get(), new.get()), (1, 0));
    assert_eq!(scheduler.get_resource_ref::<Tracked>().unwrap().value, 40);
    assert_neighbors(&scheduler);

    scheduler.run();
    assert_eq!(scheduler.get_resource_ref::<Tracked>().unwrap().value, 127);
    assert_eq!((old.get(), new.get()), (1, 0));
    assert_neighbors(&scheduler);

    drop(scheduler);
    assert_eq!((old.get(), new.get()), (1, 1));
}
