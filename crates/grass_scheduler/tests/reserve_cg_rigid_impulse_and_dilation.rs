use grass_scheduler::iterative::{conjugate_gradient, LinearOperator};
use std::array::from_fn;

type Vec3 = [f64; 3];

const POINTS: [(Vec3, f64); 4] = [
    ([1.0, 0.0, 0.0], 1.0),
    ([0.0, 2.0, 0.0], 2.0),
    ([0.0, 0.0, 1.0], 3.0),
    ([-1.0, 0.0, -1.0], 4.0),
];

fn cross([a, b, c]: Vec3, [x, y, z]: Vec3) -> Vec3 {
    [b * z - c * y, c * x - a * z, a * y - b * x]
}

fn dot(a: Vec3, b: Vec3) -> f64 {
    a.into_iter().zip(b).map(|(x, y)| x * y).sum()
}

fn subtract(a: Vec3, b: Vec3) -> Vec3 {
    from_fn(|i| a[i] - b[i])
}

fn velocity(x: &[f64], arm: Vec3) -> Vec3 {
    let rotation = cross([x[3], x[4], x[5]], arm);
    from_fn(|i| x[i] + rotation[i])
}

fn add_force(total: &mut [f64], arm: Vec3, force: Vec3) {
    let torque = cross(arm, force);
    for i in 0..3 {
        total[i] += force[i];
        total[i + 3] += torque[i];
    }
}

struct RigidMass {
    origin: Vec3,
}

impl LinearOperator for RigidMass {
    fn dimension(&self) -> usize {
        6
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        y.fill(0.0);
        for (point, mass) in POINTS {
            let arm = subtract(point, self.origin);
            add_force(y, arm, velocity(x, arm).map(|v| mass * v));
        }
    }
}

fn solve(origin: Vec3, rhs: [f64; 6]) -> [f64; 6] {
    let mut x = [0.0; 6];
    let report = conjugate_gradient(&RigidMass { origin }, &rhs, &mut x, 15, |state| {
        state.residual_norm <= 1e-11
    })
    .expect("rigid mass solve failed");
    assert!(report.converged, "origin {origin:?}: {report:?}");
    x
}

#[track_caller]
fn check(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 1e-10,
        "expected {expected}, got {actual}"
    );
}

#[test]
fn impulse_preserves_point_velocities_across_origins() {
    let impulse = [2.0, -1.0, 3.0];
    let [base, shifted] = [[0.0; 3], [1.0, -1.0, 1.0]].map(|origin| {
        let mut rhs = [0.0; 6];
        add_force(&mut rhs, subtract(POINTS[1].0, origin), impulse);
        let x = solve(origin, rhs);
        for (actual, numerator) in x[3..].iter().zip([6853.0, -889.0, -5201.0]) {
            check(*actual, numerator / 22746.0);
        }
        let velocities = POINTS.map(|(p, _)| velocity(&x, subtract(p, origin)));
        check(dot(impulse, velocities[1]), 280833.0 / 75820.0);
        velocities
    });
    for (a, b) in base.into_iter().zip(shifted) {
        for i in 0..3 {
            check(b[i], a[i]);
        }
    }
}

#[test]
fn rigid_projection_rejects_centroid_relative_dilation() {
    let mut rhs = [0.0; 6];
    let measured = POINTS.map(|(p, mass)| {
        let rotation = cross([2.0, 1.0, -1.0], p);
        let u: Vec3 = from_fn(|i| [1.0, -2.0, 3.0][i] + rotation[i] + p[i]);
        add_force(&mut rhs, p, u.map(|v| mass * v));
        u
    });
    let x = solve([0.0; 3], rhs);
    for (actual, expected) in x.into_iter().zip([0.7, -1.6, 2.9, 2.0, 1.0, -1.0]) {
        check(actual, expected);
    }

    let centroid = [-0.3, 0.4, -0.1];
    let mut squared_error = 0.0;
    for ((p, mass), u) in POINTS.into_iter().zip(measured) {
        let rejected = subtract(u, velocity(&x, p));
        for i in 0..3 {
            check(rejected[i], p[i] - centroid[i]);
        }
        squared_error += mass * dot(rejected, rejected);
    }
    check(squared_error, 87.0 / 5.0);
}
