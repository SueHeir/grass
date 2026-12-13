use grass_scheduler::{picard_iteration, LinearOperator};

struct TwoNodeLaplacian;

impl LinearOperator for TwoNodeLaplacian {
    fn dimension(&self) -> usize {
        2
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        y[0] = x[0] - x[1];
        y[1] = x[1] - x[0];
    }
}

fn assert_rel_close(actual: f64, expected: f64, label: &str) {
    let diff = (actual - expected).abs();
    let tol = 1e-14 * expected.abs();
    assert!(
        diff <= tol,
        "{label}: expected {expected:e}, got {actual:e} (diff={diff:e}, tol={tol:e})"
    );
}

#[test]
fn incompatible_rhs_drifts_in_mean_with_constant_residual() {
    let expected_norm = 8.0_f64.sqrt();
    for cap in 1..=8 {
        let mut x = [4.0, 0.0];
        let mut next_step = 0;
        let report = picard_iteration(&TwoNodeLaplacian, &[3.0, 1.0], &mut x, 0.5, cap, |state| {
            assert_eq!(state.iteration, next_step);
            let expected = if next_step == 0 {
                26.0_f64.sqrt()
            } else {
                expected_norm
            };
            assert_rel_close(state.residual_norm, expected, &format!("step {next_step}"));
            next_step += 1;
            state.residual_norm <= 1.0
        })
        .expect("incompatible Picard iteration");

        assert_eq!(next_step, cap + 1);
        assert_eq!(x[0] - x[1], 1.0, "cap {cap}");
        assert_eq!((x[0] + x[1]) / 2.0, 2.0 + cap as f64, "cap {cap}");
        assert_eq!(report.iterations, cap);
        assert_rel_close(report.residual_norm, expected_norm, &format!("cap {cap}"));
        assert!(!report.converged);
    }
}

#[test]
fn compatible_rhs_preserves_mean_and_converges_in_one_step() {
    for cap in 1..=8 {
        let mut x = [4.0, 0.0];
        let report = picard_iteration(&TwoNodeLaplacian, &[1.0, -1.0], &mut x, 0.5, cap, |state| {
            state.residual_norm <= 1.0
        })
        .expect("compatible Picard iteration");

        assert_eq!(x[0] - x[1], 1.0);
        assert_eq!((x[0] + x[1]) / 2.0, 2.0);
        assert_eq!(report.iterations, 1);
        assert_eq!(report.residual_norm, 0.0);
        assert!(report.converged);
    }
}
