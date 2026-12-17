use grass_multi::{OuterIteration, Relaxation};

const TOL: f64 = 1e-12;
type Point = [f64; 3];

fn close(actual: f64, expected: f64) {
    let error = (actual - expected).abs();
    assert!(
        error.is_finite() && error <= TOL,
        "{actual} != {expected}, error {error}"
    );
}

fn check_point(actual: &[f64], expected: Point) {
    assert_eq!(actual.len(), 3);
    for (&value, target) in actual.iter().zip(expected) {
        close(value, target);
    }
}

fn dot(a: Point, x: Point) -> f64 {
    a.into_iter().zip(x).map(|(u, v)| u * v).sum()
}

fn shadow(x: &[f64]) -> Point {
    std::array::from_fn(|i| x[i].signum() * (x[i].abs() - 1.0).max(0.0))
}

fn update(it: &mut OuterIteration, a: Point, b: f64) -> Point {
    let x = it.input();
    let p = shadow(x);
    let y = std::array::from_fn(|i| 2.0 * p[i] - x[i]);
    let gap = b - dot(a, y);
    let norm_sq = dot(a, a);
    let raw: Point = std::array::from_fn(|i| y[i] + 2.0 * a[i] * gap / norm_sq);
    it.observe(&raw);
    shadow(it.input())
}

fn check_optimum(a: Point, b: f64, p: Point, bound: f64) {
    close(dot(a, p), b);
    close(p.into_iter().map(f64::abs).sum(), bound);
}

#[test]
fn transient_third_lane_leaves_a_unique_minimizer() {
    let a = [1.0, -3.0, 2.0];
    let b = 6.0;
    let mut it = OuterIteration::new(vec![0.0; 3], Relaxation::Fixed(0.5), TOL, 100);
    for k in 1..=58 {
        let p = update(&mut it, a, b);
        if k == 2 {
            assert!(p[2].is_finite() && p[2] > 0.0);
        }
        assert_eq!(it.converged(), k == 58, "update {k}");
    }
    assert_eq!(it.iters(), 58);
    check_point(it.input(), [1.0 / 3.0, -3.0, 2.0 / 3.0]);
    let p = shadow(it.input());
    check_point(&p, [0.0, -2.0, 0.0]);

    let witness = a.map(|v| v / 3.0);
    assert!(witness[0].abs() < 1.0 && witness[2].abs() < 1.0);
    close(witness[1], -1.0);
    close(b / 3.0, 2.0);
    check_optimum(a, b, p, b / 3.0);
}

#[test]
fn tied_lanes_preserve_their_difference_on_a_nonunique_face() {
    let a = [2.0, 2.0, -1.0];
    let b = 8.0;
    let mut it = OuterIteration::new(vec![2.0, 1.5, 0.0], Relaxation::Fixed(0.5), TOL, 100);
    for k in 1..=28 {
        let p = update(&mut it, a, b);
        close(it.input()[0] - it.input()[1], 0.5);
        close(p[0] - p[1], 0.5);
        close(it.residual_norm(), 12.0_f64.sqrt() * 3.0_f64.powi(1 - k));
        assert_eq!(it.converged(), k == 28, "update {k}");
    }
    assert_eq!(it.iters(), 28);
    let p = shadow(it.input());
    check_point(&p, [2.25, 1.75, 0.0]);

    assert!(a.iter().all(|v| (v / 2.0).abs() <= 1.0));
    close(b / 2.0, 4.0);
    check_optimum(a, b, p, b / 2.0);
    check_optimum(a, b, [4.0, 0.0, 0.0], b / 2.0);
}
