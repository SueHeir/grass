use grass_scheduler::iterative::{conjugate_gradient, LinearOperator};

struct SplineSystem {
    widths: Vec<f64>,
}

impl LinearOperator for SplineSystem {
    fn dimension(&self) -> usize {
        self.widths.len() - 1
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        for (i, h) in self.widths.windows(2).enumerate() {
            y[i] = 2.0 * (h[0] + h[1]) * x[i];
            if i > 0 {
                y[i] += h[0] * x[i - 1];
            }
            if i + 1 < x.len() {
                y[i] += h[1] * x[i + 1];
            }
        }
    }
}

fn check(actual: f64, expected: f64) {
    assert!(
        actual.is_finite() && (actual - expected).abs() <= 1e-11,
        "expected {expected}, got {actual}"
    );
}

fn curvatures<const N: usize>(knots: &[f64; N], values: &[f64; N]) -> [f64; N] {
    let system = SplineSystem {
        widths: knots.windows(2).map(|x| x[1] - x[0]).collect(),
    };
    let slopes: Vec<_> = values
        .windows(2)
        .zip(&system.widths)
        .map(|(y, h)| (y[1] - y[0]) / h)
        .collect();
    let rhs: Vec<_> = slopes.windows(2).map(|s| 6.0 * (s[1] - s[0])).collect();

    let mut m = [0.0; N];
    let interior = &mut m[1..N - 1];
    let report = conjugate_gradient(&system, &rhs, interior, 12, |s| s.residual_norm <= 1e-13)
        .expect("natural spline CG solve");
    assert!(report.converged, "{report:?}");
    assert!(report.initial_residual_norm.is_finite());
    assert!(report.residual_norm.is_finite() && report.residual_norm <= 1e-13);
    assert!(interior.iter().all(|v| v.is_finite()));

    let mut ax = vec![0.0; system.dimension()];
    system.apply(interior, &mut ax);
    let residual = rhs.iter().zip(ax).map(|(b, a)| b - a).fold(0.0, f64::hypot);
    check(residual, 0.0);
    m
}

fn evaluate(knots: &[f64], values: &[f64], m: &[f64], x: f64) -> f64 {
    let i = knots
        .windows(2)
        .position(|k| k[0] <= x && x <= k[1])
        .expect("point inside spline");
    let h = knots[i + 1] - knots[i];
    let b = (x - knots[i]) / h;
    let a = 1.0 - b;
    a * values[i]
        + b * values[i + 1]
        + h * h / 6.0 * ((a.powi(3) - a) * m[i] + (b.powi(3) - b) * m[i + 1])
}

#[test]
fn nonuniform_spline_matches_exact_curvatures_midpoint_and_energy() {
    let knots = [0.0, 1.0, 3.0, 4.0];
    let values = [0.0, 1.0, 0.0, 2.0];
    let m = curvatures(&knots, &values);
    check(m[1], -21.0 / 8.0);
    check(m[2], 27.0 / 8.0);
    check(evaluate(&knots, &values, &m, 2.0), 5.0 / 16.0);

    let energy = knots
        .windows(2)
        .zip(m.windows(2))
        .map(|(x, c)| (x[1] - x[0]) * (c[0].powi(2) + c[0] * c[1] + c[1].powi(2)) / 3.0)
        .sum();
    check(energy, 99.0 / 8.0);
}

#[test]
fn refined_knots_preserve_prescribed_natural_spline() {
    let f = |x: f64| x.powi(3) - 2.0 * (x - 1.0).max(0.0).powi(3) + (x - 2.0).max(0.0).powi(3);
    let knots = [0.0, 0.25, 1.0, 1.5, 2.0];
    let values = knots.map(f);
    let m = curvatures(&knots, &values);
    for (x, curvature) in knots.into_iter().zip(m) {
        check(curvature, 6.0 * x - 12.0 * (x - 1.0).max(0.0));
    }
    for x in [0.125, 0.5, 0.875, 1.125, 1.375, 1.75] {
        check(evaluate(&knots, &values, &m, x), f(x));
    }
}
