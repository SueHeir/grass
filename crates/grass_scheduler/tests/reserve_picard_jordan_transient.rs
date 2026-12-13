use grass_scheduler::{picard_iteration, LinearOperator};

struct Jordan;

impl LinearOperator for Jordan {
    fn dimension(&self) -> usize {
        2
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        y[0] = x[0] - 4.0 * x[1];
        y[1] = x[1];
    }
}

const SOLUTION: [f64; 2] = [3.0, -2.0];
const RHS: [f64; 2] = [11.0, -2.0];
const INITIAL: [f64; 2] = [SOLUTION[0], SOLUTION[1] + 1.0];

fn expected_iterate(k: usize) -> [f64; 2] {
    let scale = 2.0_f64.powi(-(k as i32));
    [SOLUTION[0] + 4.0 * k as f64 * scale, SOLUTION[1] + scale]
}

fn assert_close(actual: f64, expected: f64, label: &str) {
    let diff = (actual - expected).abs();
    let tol = 1e-13 * expected.abs().max(1.0);
    assert!(
        diff <= tol,
        "{label}: got {actual}, expected {expected} (diff={diff:e}, tol={tol:e})"
    );
}

#[test]
fn capped_iterates_match_jordan_error() {
    for cap in 0..=12 {
        let mut x = INITIAL;
        let report = picard_iteration(&Jordan, &RHS, &mut x, 0.5, cap, |_| false).unwrap();
        assert!(!report.converged);
        assert_eq!(report.iterations, cap);
        let exp = expected_iterate(cap);
        assert_close(x[0], exp[0], &format!("cap {cap} x[0]"));
        assert_close(x[1], exp[1], &format!("cap {cap} x[1]"));
    }
}

#[test]
fn residual_rebounds_before_first_tolerance_crossing() {
    const TOL: f64 = 0.25;
    let mut x = INITIAL;
    let mut norms = Vec::new();
    let report = picard_iteration(&Jordan, &RHS, &mut x, 0.5, 12, |state| {
        let k = norms.len();
        assert_eq!(state.iteration, k);
        let expected = 2.0_f64.powi(-(k as i32)) * (4.0 * k as f64 - 4.0).hypot(1.0);
        assert_close(state.residual_norm, expected, &format!("step {k}"));
        norms.push(state.residual_norm);
        state.residual_norm <= TOL
    })
    .unwrap();

    assert!(report.converged);
    assert_eq!(report.iterations, 7);
    assert_eq!(norms.len(), 8);
    assert_close(norms[1], 0.5, "norms[1]");
    assert!(norms[2] > norms[1]);
    assert!(norms[..7].iter().all(|&norm| norm > TOL));
    assert!(norms[7] <= TOL);
    assert_eq!(report.initial_residual_norm, norms[0]);
    assert_eq!(report.residual_norm, norms[7]);
    let exp = expected_iterate(7);
    assert_close(x[0], exp[0], "final x[0]");
    assert_close(x[1], exp[1], "final x[1]");
}
