use grass_scheduler::{conjugate_gradient, LinearOperator};

fn moment(power: usize) -> f64 {
    if power & 1 == 0 {
        2.0 / (power + 1) as f64
    } else {
        0.0
    }
}

struct CubicGram;

impl LinearOperator for CubicGram {
    fn dimension(&self) -> usize {
        4
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        for (i, value) in y.iter_mut().enumerate() {
            *value = x.iter().enumerate().map(|(j, c)| c * moment(i + j)).sum();
        }
    }
}

fn solve(rhs: [f64; 4]) -> [f64; 4] {
    let mut c = [0.0; 4];
    let report = conjugate_gradient(&CubicGram, &rhs, &mut c, 12, |state| {
        state.residual_norm <= 1e-13
    })
    .expect("cubic Gram matrix is positive definite");
    assert!(report.converged, "{report:?}");
    assert!(report.initial_residual_norm.is_finite());
    assert!(report.residual_norm.is_finite() && report.residual_norm <= 1e-13);
    assert!(c.iter().all(|v| v.is_finite()));

    let [a, b, d, e] = c;
    let residual = [
        rhs[0] - 2.0 * (a + d / 3.0),
        rhs[1] - 2.0 * (b / 3.0 + e / 5.0),
        rhs[2] - 2.0 * (a / 3.0 + d / 5.0),
        rhs[3] - 2.0 * (b / 5.0 + e / 7.0),
    ];
    let norm = residual.into_iter().fold(0.0, f64::hypot);
    assert!(norm.is_finite() && norm <= 1e-12, "true residual: {norm:e}");
    c
}

fn integrated_square(coefficients: &[f64]) -> f64 {
    let mut integral = 0.0;
    for (i, a) in coefficients.iter().enumerate() {
        for (j, b) in coefficients.iter().enumerate() {
            integral += a * b * moment(i + j);
        }
    }
    integral
}

fn check(actual: f64, expected: f64) {
    assert!(
        actual.is_finite() && (actual - expected).abs() <= 1e-11,
        "expected {expected}, got {actual}"
    );
}

#[test]
fn quartic_projection_leaves_only_the_fourth_legendre_mode() {
    let c = solve(std::array::from_fn(|i| moment(i + 4)));
    for (actual, expected) in c.into_iter().zip([-3.0 / 35.0, 0.0, 6.0 / 7.0, 0.0]) {
        check(actual, expected);
    }

    let defect = [-c[0], -c[1], -c[2], -c[3], 1.0];
    // The defect is (8/35) P4, with squared norm (8/35)^2 * 2/9.
    check(integrated_square(&defect), 128.0 / 11025.0);
}

#[test]
fn endpoint_evaluation_matches_the_cubic_legendre_kernel() {
    let c = solve([1.0; 4]);
    for x in [-0.875, -0.5, 0.0, 0.25, 0.75] {
        let p0 = 1.0;
        let p1 = x;
        let p2 = (3.0 * x * x - 1.0) / 2.0;
        let p3 = (5.0 * x * x * x - 3.0 * x) / 2.0;
        let kernel = (p0 + 3.0 * p1 + 5.0 * p2 + 7.0 * p3) / 2.0;
        let value = c[0] + x * (c[1] + x * (c[2] + x * c[3]));
        check(value, kernel);
    }
    check(integrated_square(&c), 8.0);
}
