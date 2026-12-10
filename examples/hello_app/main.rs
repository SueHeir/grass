//! Minimal `grass_app` lifecycle example.

use grass_app::prelude::*;
use grass_scheduler::prelude::*;

#[derive(Debug, Clone, Copy, ScheduleSet)]
enum Step {
    Tick,
    CheckDone,
}

struct Counter {
    steps: u32,
}

fn tick(mut counter: ResMut<Counter>) {
    counter.steps += 1;
}

fn check_done(counter: Res<Counter>, mut sm: ResMut<SchedulerManager>) {
    if counter.steps >= 5 {
        sm.state = SchedulerState::End;
    }
}

struct CounterPlugin;

impl Plugin for CounterPlugin {
    fn build(&self, app: &mut App) {
        app.add_resource(Counter { steps: 0 })
            .add_update_system(tick, Step::Tick)
            .add_update_system(check_done, Step::CheckDone);
    }
}

fn main() {
    let mut app = App::new();
    app.add_plugins(CounterPlugin);
    app.start();

    let counter = app.get_resource_ref::<Counter>().expect("Counter resource");
    println!("hello_app: ran {} steps", counter.steps);
    assert_eq!(
        counter.steps, 5,
        "expected the done-condition to stop at 5 steps"
    );
}
