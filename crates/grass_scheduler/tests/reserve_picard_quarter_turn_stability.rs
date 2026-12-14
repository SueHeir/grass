use grass_scheduler::{picard_iteration, LinearOperator};

struct QuarterTurnSystem;

impl LinearOperator for QuarterTurnSystem {
    fn dimension(&self) -> usize {
        2
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        y[0] = x[0] + x[1];
        y[1] = -x[0] + x[1];
    }
}

const RHS: [f64; 2] = [1.0, -3.0];
const INITIAL: [f64; 2] = [3.0, 1.0];
const SOLUTION: [f64; 2] = [2.0, -1.0];

#[test]
fn unit_relaxation_repeats_exact_quarter_turn_errors() {
    let cycle = [[-2.0, 1.0], [-1.0, -2.0], [2.0, -1.0], [1.0, 2.0]];
    for cap in 1..=8 {
        let mut x = INITIAL;
        let report =
            picard_iteration(&QuarterTurnSystem, &RHS, &mut x, 1.0, cap, |_| false).unwrap();
        assert_eq!(report.iterations, cap);
        assert!(!report.converged);
        let error = [x[0] - SOLUTION[0], x[1] - SOLUTION[1]];
        assert_eq!(error, cycle[(cap - 1) % cycle.len()], "cap={cap}");
    }
}

#[test]
fn relaxed_residuals_follow_geometric_law_until_threshold_or_budget() {
    for (w, steps, converged) in [(0.5_f64, 5, true), (1.5, 8, false)] {
        let factor = (1.0 - w).powi(2) + w.powi(2);
        let mut x = INITIAL;
        let mut callbacks = 0;
        let report = picard_iteration(&QuarterTurnSystem, &RHS, &mut x, w, 8, |state| {
            let k = callbacks;
            assert_eq!(state.iteration, k, "w={w}");
            let expected = 10.0 * factor.powi(k as i32);
            let actual = state.residual_norm.powi(2);
            assert!(
                (actual - expected).abs() <= 64.0 * f64::EPSILON * expected,
                "w={w}, k={k}: squared residual {actual}, expected {expected}"
            );
            callbacks += 1;
            let accepted = state.relative_residual() < 0.2;
            assert_eq!(accepted, converged && k == steps, "w={w}, k={k}");
            accepted
        })
        .unwrap();

        assert_eq!(callbacks, steps + 1, "w={w}");
        assert_eq!(report.iterations, steps, "w={w}");
        assert_eq!(report.converged, converged, "w={w}");
    }
}
