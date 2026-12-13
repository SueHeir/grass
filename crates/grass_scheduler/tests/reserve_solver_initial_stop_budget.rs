use grass_scheduler::iterative::{
    conjugate_gradient, picard_iteration, ConvergenceState, IterationReport, LinearOperator,
};
use std::cell::Cell;

#[derive(Default)]
struct CountingDiagonal {
    calls: Cell<usize>,
}

impl LinearOperator for CountingDiagonal {
    fn dimension(&self) -> usize {
        2
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        self.calls.set(self.calls.get() + 1);
        y[0] = 2.0 * x[0];
        y[1] = 4.0 * x[1];
    }
}

#[derive(Debug)]
enum Solver {
    Cg,
    Picard,
}

fn assert_rel_close(actual: f64, expected: f64, label: &str) {
    let diff = (actual - expected).abs();
    let tol = 1e-14 * expected.abs();
    assert!(
        diff <= tol,
        "{label}: expected {expected:e}, got {actual:e} (diff={diff:e}, tol={tol:e})"
    );
}

fn check_initial_stop(
    rhs: [f64; 2],
    budget: usize,
    predicate: fn(&ConvergenceState) -> bool,
    norm: f64,
    relative: f64,
    converged: bool,
) {
    for solver in [Solver::Cg, Solver::Picard] {
        let operator = CountingDiagonal::default();
        let initial = [2.0, -3.0];
        let mut x = initial;
        let mut callbacks = 0;
        let check = |state: &ConvergenceState| {
            callbacks += 1;
            assert_eq!(state.iteration, 0, "{solver:?}");
            assert_rel_close(state.initial_residual_norm, norm, &format!("{solver:?}"));
            assert_rel_close(state.residual_norm, norm, &format!("{solver:?}"));
            assert_eq!(state.relative_residual(), relative, "{solver:?}");
            predicate(state)
        };
        let report = match solver {
            Solver::Cg => conjugate_gradient(&operator, &rhs, &mut x, budget, check),
            Solver::Picard => picard_iteration(&operator, &rhs, &mut x, 0.25, budget, check),
        }
        .unwrap_or_else(|err| panic!("{solver:?}: {err:?}"));

        assert_eq!(operator.calls.get(), 1, "{solver:?}");
        assert_eq!(callbacks, 1, "{solver:?}");
        assert_eq!(x, initial, "{solver:?}");
        assert_eq!(report.iterations, 0, "{solver:?}");
        assert_rel_close(report.residual_norm, norm, &format!("{solver:?}"));
        assert_rel_close(report.initial_residual_norm, norm, &format!("{solver:?}"));
        assert_eq!(report.converged, converged, "{solver:?}");
        let _ = IterationReport {
            iterations: report.iterations,
            residual_norm: report.residual_norm,
            initial_residual_norm: report.initial_residual_norm,
            converged: report.converged,
        };
    }
}

#[test]
fn exact_warm_start_stops_before_the_first_iteration() {
    check_initial_stop(
        [4.0, -12.0],
        3,
        |state| state.relative_residual() == 0.0,
        0.0,
        0.0,
        true,
    );
}

#[test]
fn zero_budget_preserves_rejected_warm_start() {
    check_initial_stop([1.0, -8.0], 0, |_| false, 5.0, 1.0, false);
}
