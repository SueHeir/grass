use grass_scheduler::iterative::{conjugate_gradient, LinearOperator};

const TIMES: [i32; 6] = [0, 1, 3, 8, 10, 13];
const N: usize = TIMES.len();
const TOL: f64 = 1e-11;

struct Covariance([[f64; N]; N]);

impl LinearOperator for Covariance {
    fn dimension(&self) -> usize {
        N
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        for (out, row) in y.iter_mut().zip(&self.0) {
            *out = dot(row, x);
        }
    }
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(u, v)| u * v).sum()
}

fn solve(noise: [f64; N], rhs: [f64; N]) -> [f64; N] {
    let mut matrix = TIMES.map(|t| TIMES.map(|s| 2.0_f64.powi(-(t - s).abs())));
    for (i, row) in matrix.iter_mut().enumerate() {
        row[i] += noise[i];
    }

    let mut x = [0.0; N];
    let report = conjugate_gradient(&Covariance(matrix), &rhs, &mut x, 12, |state| {
        state.residual_norm <= 1e-12
    })
    .expect("CG failed on the covariance system");
    assert!(report.converged, "{report:?}");
    assert!(report.initial_residual_norm.is_finite());
    assert!(report.residual_norm.is_finite() && report.residual_norm <= 1e-12);
    assert!(x.iter().all(|v| v.is_finite()));

    let residual = matrix
        .iter()
        .zip(rhs)
        .map(|(row, target)| target - dot(row, &x))
        .fold(0.0, f64::hypot);
    assert!(
        residual.is_finite() && residual <= TOL,
        "true residual norm: {residual:e}"
    );
    x
}

fn assert_close(actual: f64, expected: f64) {
    assert!(
        actual.is_finite() && expected.is_finite() && (actual - expected).abs() <= TOL,
        "actual: {actual:e}, expected: {expected:e}"
    );
}

#[test]
fn conditioning_at_five_depends_only_on_times_three_and_eight() {
    let k = TIMES.map(|t| 2.0_f64.powi(-(t - 5).abs()));
    let w = solve([0.0; N], k);

    let (a, b) = (0.25, 0.125);
    let denominator = 1.0 - a * a * b * b;
    let mut expected = [0.0; N];
    expected[2] = a * (1.0 - b * b) / denominator;
    expected[3] = b * (1.0 - a * a) / denominator;
    for (weight, target) in w.into_iter().zip(expected) {
        assert_close(weight, target);
    }
    assert_close(
        1.0 - dot(&k, &w),
        (1.0 - a * a) * (1.0 - b * b) / denominator,
    );
}

#[test]
fn noisy_covariance_quadratic_form_matches_kalman_innovations() {
    let r = [0.25, 0.5, 1.0, 0.25, 1.0, 0.5];
    let y = [2.0, -1.0, 3.0, 0.5, -2.0, 1.0];
    let x = solve(r, y);

    let (mut mean, mut variance) = (0.0, 1.0);
    let mut sum = 0.0;
    for i in 0..N {
        let innovation = y[i] - mean;
        let s = variance + r[i];
        sum += innovation * innovation / s;
        mean += variance * innovation / s;
        variance = variance * r[i] / s;
        if let Some(next) = TIMES.get(i + 1) {
            let rho = 0.5_f64.powi(next - TIMES[i]);
            mean *= rho;
            variance = rho * rho * variance + 1.0 - rho * rho;
        }
    }
    assert_close(dot(&y, &x), sum);
}
