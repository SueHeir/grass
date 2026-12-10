//! 1-D harmonic oscillator integrated with velocity-Verlet on `grass_scheduler`.

use grass_scheduler::prelude::*;

struct Body {
    x: f64,
    v: f64,
    k: f64,
    dt: f64,
    a: f64,
}

#[derive(Debug, Clone, Copy, ScheduleSet)]
enum Step {
    KickA,
    Drift,
    KickB,
}

fn kick_a(mut b: ResMut<Body>) {
    let half = 0.5 * b.dt;
    b.v += b.a * half;
}

fn drift(mut b: ResMut<Body>) {
    let dt = b.dt;
    b.x += b.v * dt;
    b.a = -b.k * b.x;
}

fn kick_b(mut b: ResMut<Body>) {
    let half = 0.5 * b.dt;
    b.v += b.a * half;
}

fn main() {
    let mut scheduler = Scheduler::default();

    let k = 1.0;
    let x0 = 1.0;
    scheduler.add_resource(Body {
        x: x0,
        v: 0.0,
        k,
        dt: 0.01,
        a: -k * x0,
    });

    scheduler.add_update_system(kick_a, Step::KickA);
    scheduler.add_update_system(drift, Step::Drift);
    scheduler.add_update_system(kick_b, Step::KickB);
    scheduler.organize_systems();

    let steps = (2.0 * std::f64::consts::PI / 0.01).round() as usize;
    for _ in 0..steps {
        scheduler.run();
    }

    let body = scheduler.get_resource_ref::<Body>().expect("Body resource");
    println!("after {steps} steps: x = {:.4}, v = {:.4}", body.x, body.v);

    assert!(
        (body.x - x0).abs() < 1e-2,
        "x did not return to start: {}",
        body.x
    );
    assert!(body.v.abs() < 1e-2, "v did not return to zero: {}", body.v);

    let energy = 0.5 * body.v * body.v + 0.5 * k * body.x * body.x;
    let energy0 = 0.5 * k * x0 * x0;
    assert!(
        (energy - energy0).abs() < 1e-3,
        "energy drift: {energy} vs {energy0}"
    );

    println!("verlet_minisolver: final state asserts passed");
}
