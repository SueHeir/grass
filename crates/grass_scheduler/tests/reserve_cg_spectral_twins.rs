use grass_scheduler::iterative::{conjugate_gradient, LinearOperator};

const TOL: f64 = 1e-12;

struct Diagonal(Vec<f64>);

impl LinearOperator for Diagonal {
    fn dimension(&self) -> usize {
        self.0.len()
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        for ((out, value), lambda) in y.iter_mut().zip(x).zip(&self.0) {
            *out = lambda * value;
        }
    }
}

fn close(actual: f64, expected: f64) {
    assert!(
        actual.is_finite() && (actual - expected).abs() <= TOL,
        "expected {expected}, got {actual}"
    );
}

fn check_solve(
    n: u32,
    parity: u32,
    cap: usize,
    expected_dot: f64,
    expected_rr: f64,
    converged: bool,
) -> Vec<f64> {
    let mut entries = Vec::new();
    let mut count = 1;
    for j in 0..=n {
        if j % 2 == parity {
            entries.extend((0..count).map(|_| f64::from(j + 1)));
        }
        count = count * (n - j) / (j + 1);
    }
    let op = Diagonal(entries);
    assert_eq!(op.dimension(), 1 << (n - 1));
    let rhs = vec![1.0; op.dimension()];
    let mut x = vec![0.0; op.dimension()];
    let initial = f64::from(1_u32 << (n - 1)).sqrt();
    let mut norms = Vec::new();
    let report = conjugate_gradient(&op, &rhs, &mut x, cap, |state| {
        assert_eq!(state.iteration, norms.len());
        close(state.initial_residual_norm, initial);
        assert!(state.residual_norm.is_finite() && state.residual_norm >= 0.0);
        norms.push(state.residual_norm);
        state.residual_norm <= TOL
    })
    .expect("positive diagonal");

    assert_eq!(report.iterations, cap);
    assert_eq!(report.converged, converged);
    assert_eq!(norms.len(), cap + 1);
    close(report.initial_residual_norm, initial);
    close(norms[0], initial);
    let mean = 1.0 + f64::from(n) / 2.0;
    let variance = f64::from(n) / 4.0;
    close(norms[1], initial * variance.sqrt() / mean);
    close(norms[cap], expected_rr.sqrt());
    close(report.residual_norm, expected_rr.sqrt());
    close(report.residual_norm.powi(2), expected_rr);

    let mut rr = 0.0;
    for (&lambda, &value) in op.0.iter().zip(&x) {
        let residual = 1.0 - lambda * value;
        let expected = if cap == 2 {
            // Orthogonality to 1 and lambda fixes the quadratic with P(0) = 1.
            ((lambda - mean).powi(2) - variance) / (mean.powi(2) - variance)
        } else {
            0.0
        };
        close(residual, expected);
        rr += residual * residual;
    }
    close(rr, expected_rr);
    close(rr.sqrt(), report.residual_norm);
    assert_eq!(rr.sqrt() <= TOL, converged);
    close(x.iter().sum(), expected_dot);
    norms
}

#[test]
fn degree_three_twins_match_work_but_only_odd_converges_at_two() {
    check_solve(4, 0, 2, 3.0, 3.0 / 8.0, false);
    check_solve(4, 1, 2, 3.0, 0.0, true);
}

#[test]
fn degree_four_twins_match_norms_through_two_but_split_work_at_three() {
    let even = check_solve(5, 0, 2, 56.0 / 11.0, 40.0 / 121.0, false);
    let odd = check_solve(5, 1, 2, 56.0 / 11.0, 40.0 / 121.0, false);
    for (a, b) in even.into_iter().zip(odd) {
        close(a, b);
    }

    check_solve(5, 0, 3, 16.0 / 3.0, 0.0, true);
    check_solve(5, 1, 3, 31.0 / 6.0, 0.0, true);
}
