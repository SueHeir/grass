use grass_scheduler::iterative::{conjugate_gradient, LinearOperator};
use std::f64::consts::PI;

const TIMES: [f64; 5] = [-2.0, -1.0, 0.0, 1.0, 2.0];

struct QuadraticNormal;

impl LinearOperator for QuadraticNormal {
    fn dimension(&self) -> usize {
        3
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        y.fill(0.0);
        for t in TIMES {
            let projection = x[0] + t * x[1] + t * t * x[2];
            y[0] += projection;
            y[1] += t * projection;
            y[2] += t * t * projection;
        }
    }
}

fn fit(samples: [f64; 5]) -> [f64; 3] {
    let mut rhs = [0.0; 3];
    for (t, y) in TIMES.into_iter().zip(samples) {
        rhs[0] += y;
        rhs[1] += t * y;
        rhs[2] += t * t * y;
    }

    let mut c = [0.0; 3];
    let report = conjugate_gradient(&QuadraticNormal, &rhs, &mut c, 12, |state| {
        state.residual_norm <= 1e-13
    })
    .expect("quadratic normal equations");
    assert!(report.converged && report.iterations <= 12, "{report:?}");
    assert!(
        report.initial_residual_norm.is_finite() && report.residual_norm.is_finite(),
        "{report:?}"
    );
    assert!(report.residual_norm <= 1e-13, "{report:?}");
    assert!(c.iter().all(|x| x.is_finite()));

    let mut residual = [0.0; 3];
    for (t, y) in TIMES.into_iter().zip(samples) {
        let error = y - (c[0] + t * (c[1] + t * c[2]));
        residual[0] += error;
        residual[1] += t * error;
        residual[2] += t * t * error;
    }
    let norm = residual.into_iter().fold(0.0, f64::hypot);
    assert!(norm <= 1e-12, "normal residual {norm:e} for {samples:?}");
    c
}

fn assert_close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 1e-11,
        "expected {expected}, got {actual}"
    );
}

#[test]
fn center_preserves_dc_and_has_negative_nyquist_response() {
    for k in 0..=16 {
        let w = f64::from(k) * PI / 16.0;
        let cosine = fit(TIMES.map(|t| (w * t).cos()))[0];
        let sine = fit(TIMES.map(|t| (w * t).sin()))[0];
        assert_close(cosine, 1.0 - (48.0 / 35.0) * (w / 2.0).sin().powi(4));
        assert_close(sine, 0.0);
        if k == 16 {
            assert!(cosine < 0.0);
        }
    }
}

fn right_slope(samples: [f64; 5]) -> f64 {
    let [_, linear, quadratic] = fit(samples);
    linear + 4.0 * quadratic
}

#[test]
fn right_endpoint_random_walk_variance_and_cubic_bias() {
    let weights = [26.0, -27.0, -40.0, -13.0, 54.0];
    let mut variance = 0.0;
    for (i, &j) in TIMES.iter().enumerate().skip(1) {
        let slope = right_slope(TIMES.map(|t| if t >= j { 1.0 } else { 0.0 }));
        assert_close(slope, weights[i..].iter().sum::<f64>() / 70.0);
        variance += slope * slope;
    }
    assert_close(variance, 5274.0 / 4900.0);

    let bias = right_slope(TIMES.map(|t| t.powi(3))) - 12.0;
    assert_close(bias, -43.0 / 5.0);
}
