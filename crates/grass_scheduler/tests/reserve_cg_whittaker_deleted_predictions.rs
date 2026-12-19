use grass_scheduler::iterative::{conjugate_gradient, LinearOperator};
use std::f64::consts::PI;

const N: usize = 8;
const Y: [f64; N] = [3., -2., 0., 4., 1., -3., 2., 5.];
const TOL: f64 = 1e-11;

struct Whittaker {
    weights: [f64; N],
}

fn second_difference(x: &[f64]) -> [f64; N] {
    std::array::from_fn(|i| x[(i + N - 1) % N] - 2.0 * x[i] + x[(i + 1) % N])
}

impl LinearOperator for Whittaker {
    fn dimension(&self) -> usize {
        N
    }

    fn apply(&self, x: &[f64], out: &mut [f64]) {
        let penalty = second_difference(&second_difference(x));
        for i in 0..N {
            out[i] = self.weights[i] * x[i] + penalty[i];
        }
    }
}

fn fit(omitted: &[usize]) -> [f64; N] {
    let mut weights = [1.0; N];
    for &i in omitted {
        weights[i] = 0.0;
    }
    let rhs: [f64; N] = std::array::from_fn(|i| weights[i] * Y[i]);
    let mut x = [0.0; N];
    let report = conjugate_gradient(&Whittaker { weights }, &rhs, &mut x, 24, |state| {
        state.residual_norm <= 1e-13
    })
    .expect("Whittaker fit failed");
    assert!(
        report.converged && report.iterations <= 24,
        "{omitted:?}: {report:?}"
    );
    assert!(report.initial_residual_norm.is_finite() && report.residual_norm.is_finite());
    assert!(x.iter().all(|v| v.is_finite()));

    let norm = (0..N)
        .map(|i| {
            let penalty = x[(i + N - 2) % N] - 4.0 * x[(i + N - 1) % N] + 6.0 * x[i]
                - 4.0 * x[(i + 1) % N]
                + x[(i + 2) % N];
            let data = if omitted.contains(&i) {
                0.0
            } else {
                Y[i] - x[i]
            };
            data - penalty
        })
        .fold(0.0, f64::hypot);
    assert!(norm <= TOL, "{omitted:?}: true residual norm {norm:e}");
    x
}

fn check(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= TOL,
        "got {actual}, expected {expected}"
    );
}

#[test]
fn single_deletions_match_full_fit_leverage() {
    let full = fit(&[]);
    let leverage = (0..N)
        .map(|k| {
            let angle = PI * k as f64 / N as f64;
            1.0 / (1.0 + 16.0 * angle.sin().powi(4))
        })
        .sum::<f64>()
        / N as f64;
    check(leverage, 33.0 / 85.0);

    for (i, numerator) in [171, 63, 64, 107, 61, 28, 134, 222].into_iter().enumerate() {
        check(full[i], f64::from(numerator) / 85.0);
        let deleted = fit(&[i]);
        check(Y[i] - deleted[i], (Y[i] - full[i]) / (1.0 - leverage));
    }
}

#[test]
fn joint_deletion_across_seam_matches_exact_residuals_and_cubic() {
    let gap = [7, 0, 1];
    let x = fit(&gap);
    // Exact elimination with all three weights zero simultaneously.
    let residuals = [19441.0 / 4543.0, 159.0 / 77.0, -14131.0 / 4543.0];
    let nodes = [5, 6, 10, 11];
    for (offset, i) in gap.into_iter().enumerate() {
        check(Y[i] - x[i], residuals[offset]);
        let t = (7 + offset) as f64;
        let mut interpolated = 0.0;
        for j in nodes {
            let mut basis = 1.0;
            for k in nodes {
                if j != k {
                    basis *= (t - k as f64) / (j as f64 - k as f64);
                }
            }
            interpolated += basis * x[j % N];
        }
        check(x[i], interpolated);
    }
}
