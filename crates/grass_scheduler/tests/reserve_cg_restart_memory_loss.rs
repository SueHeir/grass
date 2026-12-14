use grass_scheduler::iterative::{
    conjugate_gradient, IterationError, IterationReport, LinearOperator,
};

struct Diagonal;

impl LinearOperator for Diagonal {
    fn dimension(&self) -> usize {
        2
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        y[0] = x[0];
        y[1] = 7.0 * x[1];
    }
}

fn solve(x: &mut [f64; 2], cap: usize) -> Result<IterationReport, IterationError> {
    let report = conjugate_gradient(&Diagonal, &[1.0, 1.0], x, cap, |state| {
        state.relative_residual() <= 1e-12
    })?;
    assert!(x.iter().all(|v| v.is_finite()));
    assert!(report.initial_residual_norm.is_finite() && report.initial_residual_norm > 0.0);
    assert!(report.residual_norm.is_finite() && report.residual_norm >= 0.0);
    assert_eq!(report.iterations, cap);
    Ok(report)
}

fn residual(x: [f64; 2]) -> [f64; 2] {
    [1.0 - x[0], 1.0 - 7.0 * x[1]]
}

fn assert_close(actual: f64, expected: f64) {
    assert!(
        actual.is_finite() && (actual - expected).abs() <= 1e-13,
        "expected {expected}, got {actual}"
    );
}

#[test]
fn one_step_restarts_contract_and_flip_the_second_residual_component() -> Result<(), IterationError>
{
    let mut x = [0.0; 2];
    for k in 1..=8 {
        let report = solve(&mut x, 1)?;
        assert!(!report.converged);
        let [r0, r1] = residual(x);
        assert_close(r0, 0.75_f64.powi(k));
        assert_close(r1, (-0.75_f64).powi(k));
        assert_close(report.residual_norm / report.initial_residual_norm, 0.75);
    }
    Ok(())
}

#[test]
fn only_uninterrupted_cg_converges_in_two_steps() -> Result<(), IterationError> {
    let mut uninterrupted = [0.0; 2];
    let report = solve(&mut uninterrupted, 2)?;
    assert!(report.converged);
    assert_close(uninterrupted[0], 1.0);
    assert_close(uninterrupted[1], 1.0 / 7.0);

    let mut restarted = [0.0; 2];
    for _ in 0..2 {
        let report = solve(&mut restarted, 1)?;
        assert!(!report.converged);
    }
    let [r0, r1] = residual(restarted);
    assert_close(r0 * r0 + r1 * r1, 81.0 / 128.0);
    Ok(())
}
