use grass_scheduler::prelude::*;
use grass_scheduler::ScheduleProgress;

type Rows = Vec<Vec<i32>>;

#[derive(Clone, Copy, Debug, ScheduleSet)]
enum Phase {
    Save,
    Restore,
}

fn fixture(schedule: Schedule) -> Scheduler {
    let mut scheduler = Scheduler::default();
    scheduler.add_resource(vec![vec![1, 2], vec![3]]);
    scheduler.add_resource(Snapshot::<Rows>::empty());
    scheduler.add_update_system(snapshot_resource::<Rows>(), Phase::Save);
    scheduler.add_update_system(restore_resource::<Rows>(), Phase::Restore);
    scheduler.set_schedule(schedule);
    scheduler.organize_systems();
    scheduler
}

fn check(scheduler: &Scheduler, live: Rows, saved: Option<Rows>) {
    assert_eq!(*scheduler.get_resource_ref::<Rows>().unwrap(), live);
    assert_eq!(
        scheduler
            .get_resource_ref::<Snapshot<Rows>>()
            .unwrap()
            .saved,
        saved
    );
}

#[test]
fn second_save_replaces_first_and_survives_nested_mutation() {
    let mut scheduler = fixture(
        Schedule::builder()
            .then_variant(Phase::Save)
            .export_seam("saved_a")
            .then_variant(Phase::Save)
            .export_seam("saved_b")
            .then_variant(Phase::Restore)
            .build(),
    );
    let a = vec![vec![1, 2], vec![3]];
    let b = vec![vec![1, 2, 4], vec![3]];

    assert!(matches!(scheduler.resume(), ScheduleProgress::Yielded(_)));
    scheduler.get_resource_mut::<Rows>().unwrap()[0].push(4);
    check(&scheduler, b.clone(), Some(a));

    assert!(matches!(scheduler.resume(), ScheduleProgress::Yielded(_)));
    scheduler.get_resource_mut::<Rows>().unwrap()[1][0] = 9;
    check(&scheduler, vec![vec![1, 2, 4], vec![9]], Some(b.clone()));

    assert!(matches!(scheduler.resume(), ScheduleProgress::Complete));
    check(&scheduler, b, None);
}

#[test]
fn clear_cancels_restore_and_preserves_subsequent_edits() {
    let mut scheduler = fixture(
        Schedule::builder()
            .then_variant(Phase::Save)
            .export_seam("saved")
            .then_variant(Phase::Restore)
            .build(),
    );
    let original = vec![vec![1, 2], vec![3]];

    assert!(matches!(scheduler.resume(), ScheduleProgress::Yielded(_)));
    check(&scheduler, original.clone(), Some(original.clone()));
    scheduler
        .get_resource_mut::<Snapshot<Rows>>()
        .unwrap()
        .clear();
    check(&scheduler, original, None);

    scheduler.get_resource_mut::<Rows>().unwrap()[1].push(7);
    assert!(matches!(scheduler.resume(), ScheduleProgress::Complete));
    check(&scheduler, vec![vec![1, 2], vec![3, 7]], None);
}
