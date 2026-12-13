use grass_app::prelude::*;
use grass_multi::{consume_field, expose_field, MultiAppExt, OuterIterStopPlugin, Port, SubApps};
use grass_scheduler::prelude::*;

#[derive(Clone, Copy, Debug, ScheduleSet)]
enum Phase {
    EarlyRead,
    FirstWrite,
    CheckFirst,
    LastWrite,
    Sum,
    SumSquares,
    Stop,
}

struct Destination {
    value: f64,
    calls: usize,
}

fn subapp<T: 'static>(resource: T) -> App {
    let mut app = App::new();
    app.add_resource(resource);
    app
}

fn fixture() -> App {
    let mut parent = App::new();
    parent.add_port::<Vec<f64>>();
    parent.add_subapp(
        "sum",
        subapp(Destination {
            value: -99.0,
            calls: 0,
        }),
    );
    parent.add_subapp("first", subapp(vec![10.0_f64, 20.0]));
    parent.add_update_system(
        expose_field::<Vec<f64>, Vec<f64>>("first", Vec::clone),
        Phase::FirstWrite,
    );
    parent
}

fn run_once(parent: &mut App) {
    parent.add_plugins(OuterIterStopPlugin {
        n_iters: 1,
        phase: Phase::Stop,
    });
    parent.start();
}

#[allow(clippy::ptr_arg)]
fn sum(dst: &mut Destination, values: &Vec<f64>) {
    dst.calls += 1;
    dst.value = values.iter().sum();
}

fn assert_destination(parent: &App, name: &str, expected: f64, calls: usize) {
    let subs = parent.get_resource_ref::<SubApps>().unwrap();
    let app = subs.find(name).unwrap();
    let cell = app
        .resource_cell(std::any::TypeId::of::<Destination>())
        .unwrap()
        .borrow();
    let dst = cell.downcast_ref::<Destination>().unwrap();
    assert_eq!(dst.calls, calls, "{name}");
    assert_eq!(dst.value, expected, "{name}");
}

#[test]
fn consume_before_first_publication_leaves_destination_untouched() {
    let mut parent = fixture();
    parent.add_update_system(consume_field("sum", sum), Phase::EarlyRead);
    run_once(&mut parent);

    assert_destination(&parent, "sum", -99.0, 0);
    let port = parent.get_resource_ref::<Port<Vec<f64>>>().unwrap();
    assert_eq!(port.get().unwrap(), &[10.0, 20.0]);
}

#[test]
fn both_consumers_reduce_only_the_last_publication_and_leave_it_available() {
    let mut parent = fixture();
    parent.add_subapp("last", subapp(vec![2.0_f64, -3.0, 5.0]));
    parent.add_subapp(
        "squares",
        subapp(Destination {
            value: -1.0,
            calls: 0,
        }),
    );
    parent.add_update_system(
        |port: Res<Port<Vec<f64>>>| assert_eq!(port.get().unwrap(), &[10.0, 20.0]),
        Phase::CheckFirst,
    );
    parent.add_update_system(
        expose_field::<Vec<f64>, Vec<f64>>("last", Vec::clone),
        Phase::LastWrite,
    );
    parent.add_update_system(consume_field("sum", sum), Phase::Sum);
    parent.add_update_system(
        consume_field::<Destination, Vec<f64>>("squares", |dst, values| {
            dst.calls += 1;
            dst.value = values.iter().map(|x| x * x).sum();
        }),
        Phase::SumSquares,
    );
    run_once(&mut parent);

    assert_destination(&parent, "sum", 4.0, 1);
    assert_destination(&parent, "squares", 38.0, 1);
    let port = parent.get_resource_ref::<Port<Vec<f64>>>().unwrap();
    assert_eq!(port.get().unwrap(), &[2.0, -3.0, 5.0]);
}
