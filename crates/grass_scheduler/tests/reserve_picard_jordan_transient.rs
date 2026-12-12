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

#[test]
fn capped_iterates_match_jordan_error() {
    for cap in 0..=12 {
        let mut x = INITIAL;
        let report = picard_iteration(&Jordan, &RHS, &mut x, 0.5, cap, |_| false).unwrap();
        assert!(!report.converged);
        assert_eq!(report.iterations, cap);
        assert_eq!(x, expected_iterate(cap), "cap {cap}");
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
        assert!(
            (state.residual_norm - expected).abs() <= 2.0 * f64::EPSILON * expected,
            "step {k}: got {}, expected {expected}",
            state.residual_norm
        );
        norms.push(state.residual_norm);
        state.residual_norm <= TOL
    })
    .unwrap();

    assert!(report.converged);
    assert_eq!(report.iterations, 7);
    assert_eq!(norms.len(), 8);
    assert_eq!(norms[1], 0.5);
    assert!(norms[2] > norms[1]);
    assert!(norms[..7].iter().all(|&norm| norm > TOL));
    assert!(norms[7] <= TOL);
    assert_eq!(report.initial_residual_norm, norms[0]);
    assert_eq!(report.residual_norm, norms[7]);
    assert_eq!(x, expected_iterate(7));
}
