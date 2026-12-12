use grass_scheduler::{Local, ResMut, ScheduleSet, Scheduler};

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

#[test]
fn late_registration_enables_writes_without_resetting_the_call_count() {
    fn update(
        total: Option<ResMut<u32>>,
        mut calls: Local<u32>,
        mut seen: ResMut<Vec<Option<u32>>>,
    ) {
        *calls += 1;
        seen.push(total.map(|mut value| {
            let before = *value;
            *value += *calls;
            before
        }));
    }

    let mut scheduler = Scheduler::default();
    scheduler.add_resource(Vec::<Option<u32>>::new());
    scheduler.add_update_system(update, Phase);
    scheduler.organize_systems();
    scheduler.run();
    assert_eq!(
        &**scheduler.get_resource_ref::<Vec<Option<u32>>>().unwrap(),
        &[None]
    );

    scheduler.add_resource(40u32);
    scheduler.organize_systems();
    scheduler.run();
    assert_eq!(*scheduler.get_resource_ref::<u32>().unwrap(), 42);
    scheduler.run();
    assert_eq!(*scheduler.get_resource_ref::<u32>().unwrap(), 45);
    assert_eq!(
        &**scheduler.get_resource_ref::<Vec<Option<u32>>>().unwrap(),
        &[None, Some(40), Some(42)]
    );
}

#[test]
fn late_sink_receives_buffered_readings_once_in_order() {
    fn record(
        mut pending: Local<Vec<i32>>,
        mut reading: ResMut<i32>,
        sink: Option<ResMut<Vec<i32>>>,
    ) {
        pending.push(*reading);
        *reading += 3;
        if let Some(mut sink) = sink {
            sink.append(&mut pending);
        }
    }

    let mut scheduler = Scheduler::default();
    scheduler.add_resource(-5i32);
    scheduler.add_update_system(record, Phase);
    scheduler.organize_systems();
    scheduler.run();
    scheduler.run();
    assert_eq!(*scheduler.get_resource_ref::<i32>().unwrap(), 1);

    scheduler.add_resource(vec![99i32]);
    scheduler.organize_systems();
    scheduler.run();
    assert_eq!(
        &**scheduler.get_resource_ref::<Vec<i32>>().unwrap(),
        &[99, -5, -2, 1]
    );
    scheduler.organize_systems();
    scheduler.run();
    assert_eq!(
        &**scheduler.get_resource_ref::<Vec<i32>>().unwrap(),
        &[99, -5, -2, 1, 4]
    );
}
