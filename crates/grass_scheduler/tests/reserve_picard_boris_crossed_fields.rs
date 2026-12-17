use grass_scheduler::{picard_iteration, LinearOperator};

type Vector = [f64; 3];
type State = [f64; 6];

fn add(a: Vector, b: Vector) -> Vector {
    std::array::from_fn(|i| a[i] + b[i])
}

fn scale(a: Vector, factor: f64) -> Vector {
    a.map(|x| x * factor)
}

fn dot(a: Vector, b: Vector) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross([x, y, z]: Vector, [a, b, c]: Vector) -> Vector {
    [y * c - z * b, z * a - x * c, x * b - y * a]
}

fn push(x: &[f64], e: Vector, b: Vector) -> State {
    let r = [x[0], x[1], x[2]];
    let v = [x[3], x[4], x[5]];
    let half_e = scale(e, 0.5);
    let u = add(v, half_e);
    let t = scale(b, 0.5);
    let w = add(u, cross(u, t));
    let s = scale(t, 2.0 / (1.0 + dot(t, t)));
    let next_v = add(add(u, cross(w, s)), half_e);
    let next_r = add(r, scale(add(v, next_v), 0.5));
    [
        next_r[0], next_r[1], next_r[2], next_v[0], next_v[1], next_v[2],
    ]
}

struct BorisOperator {
    e: Vector,
    b: Vector,
    rhs: State,
}

impl LinearOperator for BorisOperator {
    fn dimension(&self) -> usize {
        6
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        let next = push(x, self.e, self.b);
        for i in 0..6 {
            y[i] = x[i] - (next[i] - self.rhs[i]);
        }
    }
}

fn advance(e: Vector, b: Vector, mut state: State, cap: usize) -> State {
    let rhs = push(&[0.0; 6], e, b);
    let op = BorisOperator { e, b, rhs };
    let report = picard_iteration(&op, &rhs, &mut state, 1.0, cap, |_| false).unwrap();
    assert_eq!(report.iterations, cap);
    assert!(!report.converged);
    state
}

#[track_caller]
fn check(cap: usize, actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 1e-10,
        "cap {cap}: got {actual}, expected {expected}"
    );
}

#[test]
fn crossed_fields_follow_drift_and_planar_rotation() {
    let initial = [0.0, 0.0, 0.0, 3.0, -1.0, 0.0];
    for cap in [1, 7, 31, 100] {
        let [x, y, z, vx, vy, vz] = advance([2.0, 1.0, 0.0], [0.0, 0.0, 1.0], initial, cap);
        let n = cap as f64;
        let (sin, cos) = (-2.0 * n * 0.5_f64.atan()).sin_cos();
        let expected_vx = 1.0 + 2.0 * cos - sin;
        let expected_vy = -2.0 + 2.0 * sin + cos;
        check(cap, vx, expected_vx);
        check(cap, vy, expected_vy);
        check(cap, vz, 0.0);
        check(cap, x, n - (expected_vy - initial[4]));
        check(cap, y, -2.0 * n + (expected_vx - initial[3]));
        check(cap, z, 0.0);
    }
}

#[test]
fn aligned_fields_preserve_transverse_speed_and_follow_helical_displacement() {
    let b = [2.0, 2.0, 1.0];
    let axis = scale(b, 1.0 / 3.0);
    let r0 = [1.0, -2.0, 3.0];
    let initial = [r0[0], r0[1], r0[2], 1.0, -1.0, 0.0];
    let perpendicular_squared = |q: Vector| {
        let transverse = add(q, scale(axis, -dot(axis, q)));
        dot(transverse, transverse)
    };
    for cap in [3, 19, 64] {
        let [x, y, z, vx, vy, vz] = advance([1.0, 1.0, 0.5], b, initial, cap);
        let n = cap as f64;
        let r = [x, y, z];
        let v = [vx, vy, vz];
        let displacement = add(r, scale(r0, -1.0));
        check(cap, dot(axis, v), 1.5 * n);
        check(cap, dot(axis, r), dot(axis, r0) + 0.75 * n * n);
        check(cap, perpendicular_squared(v), 2.0);
        check(
            cap,
            perpendicular_squared(displacement),
            8.0 * (n * 1.5_f64.atan()).sin().powi(2) / 9.0,
        );
    }
}
