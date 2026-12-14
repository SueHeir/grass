use grass_multi::{OuterIteration, Relaxation};

type Matrix = [f64; 4];
const TOL: f64 = 1e-12;

fn inverse([a, b, c, d]: Matrix) -> Matrix {
    let det = a * d - b * c;
    assert!(det.is_finite() && det != 0.0);
    [d / det, -b / det, -c / det, a / det]
}

fn f(t: f64, k: u32) -> f64 {
    let z = (t - 1.0) / (t + 1.0);
    let power = z.powi(1 << k);
    (1.0 + power) / (1.0 - power)
}

fn check_matrix(actual: Matrix, expected: Matrix) {
    for (x, y) in actual.into_iter().zip(expected) {
        assert!(
            x.is_finite() && (x - y).abs() <= TOL,
            "got {actual:?}, expected {expected:?}"
        );
    }
}

fn trajectory(
    seed: Matrix,
    raw: impl Fn(Matrix) -> Matrix,
    expected: impl Fn(u32) -> Matrix,
    first: u32,
) -> Matrix {
    let mut it = OuterIteration::new(seed.to_vec(), Relaxation::Fixed(0.5), TOL, 10);
    let mut x: Matrix = it.input().try_into().unwrap();
    check_matrix(x, expected(0));
    assert!(!it.converged() && !it.done());

    for k in 1..=first {
        let output = raw(x);
        assert!(output.iter().all(|v| v.is_finite()));
        let next = expected(k);
        let step = next
            .into_iter()
            .zip(expected(k - 1))
            .map(|(a, b)| (a - b).powi(2))
            .sum::<f64>()
            .sqrt();

        it.observe(&output);
        x = it.input().try_into().unwrap();
        check_matrix(x, next);
        let residual = it.residual_norm();
        assert!(
            residual.is_finite() && (residual - 2.0 * step).abs() <= TOL,
            "step {k}: residual {residual}, expected {}",
            2.0 * step
        );
        assert_eq!(it.iters(), k);
        assert_eq!(residual <= TOL, k == first);
        assert_eq!(it.converged(), k == first);
        assert_eq!(it.done(), k == first);
    }
    x
}

#[test]
fn inverse_transpose_converges_to_orthogonal_polar_factor() {
    let x = trajectory(
        [1.2, -0.4, 1.6, 0.3],
        |x| {
            let [a, b, c, d] = inverse(x);
            [a, c, b, d]
        },
        |k| {
            let (a, b) = (f(2.0, k), f(0.5, k));
            [0.6 * a, -0.8 * b, 0.8 * a, 0.6 * b]
        },
        6,
    );
    check_matrix(x, [0.6, -0.8, 0.8, 0.6]);
    let [a, b, c, d] = x;
    let dot = a * b + c * d;
    check_matrix(
        [a * a + c * c, dot, dot, b * b + d * d],
        [1.0, 0.0, 0.0, 1.0],
    );
}

#[test]
fn inverse_converges_to_nonorthogonal_sign_involution() {
    let x = trajectory(
        [2.0, 5.0, 0.0, -3.0],
        inverse,
        |k| {
            let (a, b) = (f(2.0, k), -f(3.0, k));
            [a, a - b, 0.0, b]
        },
        7,
    );
    check_matrix(x, [1.0, 2.0, 0.0, -1.0]);
    let [a, b, c, d] = x;
    check_matrix(
        [a * a + b * c, a * b + b * d, c * a + d * c, c * b + d * d],
        [1.0, 0.0, 0.0, 1.0],
    );
    assert!((a * b + c * d).abs() > TOL);
}
