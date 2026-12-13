//! Matrix-free iterative solvers with caller-owned convergence predicates.

/// Matrix-free linear operator computing `y = A x`.
pub trait LinearOperator {
    /// Number of scalar unknowns in the operator domain and range.
    fn dimension(&self) -> usize;

    /// Computes `y = A x`.
    ///
    /// # Panics
    ///
    /// May panic if `x.len()` or `y.len()` differs from [`dimension`](Self::dimension).
    fn apply(&self, x: &[f64], y: &mut [f64]);
}

/// Iteration state passed to convergence predicates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConvergenceState {
    /// Completed iteration count (`0` for the initial residual).
    pub iteration: usize,
    /// Euclidean norm of the current residual.
    pub residual_norm: f64,
    /// Euclidean norm of the initial residual.
    pub initial_residual_norm: f64,
}

impl ConvergenceState {
    /// Returns `residual_norm / initial_residual_norm`, or `0.0` when the initial norm is zero.
    pub fn relative_residual(&self) -> f64 {
        if self.initial_residual_norm == 0.0 {
            0.0
        } else {
            self.residual_norm / self.initial_residual_norm
        }
    }
}

/// Outcome summary of an iterative solve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IterationReport {
    /// Number of completed iterations.
    pub iterations: usize,
    /// Final residual norm.
    pub residual_norm: f64,
    /// Initial residual norm.
    pub initial_residual_norm: f64,
    /// Whether the convergence predicate accepted the final state.
    pub converged: bool,
}

impl IterationReport {
    fn from_state(state: ConvergenceState, converged: bool) -> Self {
        Self {
            iterations: state.iteration,
            residual_norm: state.residual_norm,
            initial_residual_norm: state.initial_residual_norm,
            converged,
        }
    }
}

/// Errors returned by iterative solvers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum IterationError {
    /// Vector length did not match the operator dimension.
    DimensionMismatch {
        /// Operator dimension.
        operator: usize,
        /// Offending slice length.
        vector: usize,
    },
    /// Conjugate gradient encountered non-positive curvature `p^T A p`.
    NonPositiveCurvature {
        /// Iteration where the curvature was measured.
        iteration: usize,
        /// Measured `p^T A p`.
        curvature: f64,
    },
}

fn ensure_len(operator: usize, vector: usize) -> Result<(), IterationError> {
    if operator == vector {
        Ok(())
    } else {
        Err(IterationError::DimensionMismatch { operator, vector })
    }
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(ai, bi)| ai * bi).sum()
}

fn norm(a: &[f64]) -> f64 {
    a.iter().copied().fold(0.0, f64::hypot)
}

/// Solves `A x = rhs` for a symmetric positive definite `operator` via conjugate gradient.
pub fn conjugate_gradient<A, C>(
    operator: &A,
    rhs: &[f64],
    x: &mut [f64],
    max_iterations: usize,
    mut converged: C,
) -> Result<IterationReport, IterationError>
where
    A: LinearOperator,
    C: FnMut(&ConvergenceState) -> bool,
{
    let n = operator.dimension();
    ensure_len(n, rhs.len())?;
    ensure_len(n, x.len())?;

    let mut ax = vec![0.0; n];
    let mut residual = vec![0.0; n];
    let mut direction = vec![0.0; n];
    let mut ap = vec![0.0; n];

    operator.apply(x, &mut ax);
    for i in 0..n {
        residual[i] = rhs[i] - ax[i];
        direction[i] = residual[i];
    }

    let initial_residual_norm = norm(&residual);
    let mut state = ConvergenceState {
        iteration: 0,
        residual_norm: initial_residual_norm,
        initial_residual_norm,
    };
    if converged(&state) {
        return Ok(IterationReport::from_state(state, true));
    }

    let mut rr = dot(&residual, &residual);
    for iteration in 1..=max_iterations {
        operator.apply(&direction, &mut ap);
        let curvature = dot(&direction, &ap);
        if curvature <= 0.0 || curvature.is_nan() {
            return Err(IterationError::NonPositiveCurvature {
                iteration,
                curvature,
            });
        }

        let alpha = rr / curvature;
        for i in 0..n {
            x[i] += alpha * direction[i];
            residual[i] -= alpha * ap[i];
        }

        let rr_next = dot(&residual, &residual);
        state = ConvergenceState {
            iteration,
            residual_norm: norm(&residual),
            initial_residual_norm,
        };
        if converged(&state) {
            return Ok(IterationReport::from_state(state, true));
        }

        let beta = rr_next / rr;
        for i in 0..n {
            direction[i] = residual[i] + beta * direction[i];
        }
        rr = rr_next;
    }

    Ok(IterationReport::from_state(state, false))
}

/// Solves `A x = rhs` via relaxed Picard/Richardson iteration `x <- x + relaxation * (rhs - A x)`.
pub fn picard_iteration<A, C>(
    operator: &A,
    rhs: &[f64],
    x: &mut [f64],
    relaxation: f64,
    max_iterations: usize,
    mut converged: C,
) -> Result<IterationReport, IterationError>
where
    A: LinearOperator,
    C: FnMut(&ConvergenceState) -> bool,
{
    let n = operator.dimension();
    ensure_len(n, rhs.len())?;
    ensure_len(n, x.len())?;

    let mut ax = vec![0.0; n];
    let mut residual = vec![0.0; n];

    operator.apply(x, &mut ax);
    for i in 0..n {
        residual[i] = rhs[i] - ax[i];
    }
    let initial_residual_norm = norm(&residual);
    let mut state = ConvergenceState {
        iteration: 0,
        residual_norm: initial_residual_norm,
        initial_residual_norm,
    };
    if converged(&state) {
        return Ok(IterationReport::from_state(state, true));
    }

    for iteration in 1..=max_iterations {
        for i in 0..n {
            x[i] += relaxation * residual[i];
        }

        operator.apply(x, &mut ax);
        for i in 0..n {
            residual[i] = rhs[i] - ax[i];
        }
        state = ConvergenceState {
            iteration,
            residual_norm: norm(&residual),
            initial_residual_norm,
        };
        if converged(&state) {
            return Ok(IterationReport::from_state(state, true));
        }
    }

    Ok(IterationReport::from_state(state, false))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Diagonal {
        values: Vec<f64>,
    }

    impl LinearOperator for Diagonal {
        fn dimension(&self) -> usize {
            self.values.len()
        }

        fn apply(&self, x: &[f64], y: &mut [f64]) {
            for ((yi, ai), xi) in y.iter_mut().zip(&self.values).zip(x) {
                *yi = ai * xi;
            }
        }
    }

    #[test]
    fn cg_solves_spd_diagonal_system() {
        let operator = Diagonal {
            values: vec![2.0, 4.0, 8.0],
        };
        let rhs = vec![2.0, 8.0, 24.0];
        let mut x = vec![0.0; 3];
        let report = conjugate_gradient(&operator, &rhs, &mut x, 10, |s| {
            s.relative_residual() < 1.0e-12
        })
        .expect("cg solve");

        assert!(report.converged);
        assert!(report.iterations <= 3);
        assert!((x[0] - 1.0).abs() < 1.0e-12);
        assert!((x[1] - 2.0).abs() < 1.0e-12);
        assert!((x[2] - 3.0).abs() < 1.0e-12);
    }

    #[test]
    fn picard_uses_user_predicate() {
        let operator = Diagonal { values: vec![2.0] };
        let rhs = vec![4.0];
        let mut x = vec![0.0];
        let report = picard_iteration(&operator, &rhs, &mut x, 0.25, 100, |s| {
            s.residual_norm < 1.0e-10
        })
        .expect("picard solve");

        assert!(report.converged);
        assert!((x[0] - 2.0).abs() < 1.0e-10);
    }

    #[test]
    fn dimension_mismatch_is_reported() {
        let operator = Diagonal {
            values: vec![1.0, 1.0],
        };
        let mut x = vec![0.0];
        let err = conjugate_gradient(&operator, &[1.0, 1.0], &mut x, 1, |_| false)
            .expect_err("dimension mismatch");
        assert_eq!(
            err,
            IterationError::DimensionMismatch {
                operator: 2,
                vector: 1
            }
        );
    }
}

#[cfg(test)]
mod fleet_regression {
    use super::*;

    struct Diagonal([f64; 2]);

    impl LinearOperator for Diagonal {
        fn dimension(&self) -> usize {
            2
        }

        fn apply(&self, x: &[f64], y: &mut [f64]) {
            y[0] = self.0[0] * x[0];
            y[1] = self.0[1] * x[1];
        }
    }

    #[test]
    fn identity_residuals_across_scales() {
        check_identity(0.0);
        check_identity(1.0);
        check_identity(1e-200);
    }

    #[test]
    fn large_identity_residual() {
        check_identity(1e200);
    }

    fn assert_rel_close(actual: f64, expected: f64) {
        let diff = (actual - expected).abs();
        let tol = 1e-14 * expected.abs();
        assert!(
            diff <= tol,
            "expected {expected:e}, got {actual:e} (diff={diff:e}, tol={tol:e})"
        );
    }

    fn check_identity(scale: f64) {
        let identity = Diagonal([1.0, 1.0]);
        let rhs = [3.0 * scale, -4.0 * scale];
        let expected = 5.0 * scale;
        let mut observed = Vec::new();
        // Stop CG before its unscaled recurrence at extreme magnitudes.
        let cg = conjugate_gradient(&identity, &rhs, &mut [0.0; 2], 1, |s| {
            observed.push((s.residual_norm, s.relative_residual()));
            true
        })
        .unwrap();
        let picard_tol = if cfg!(miri) { 0.5 + 1e-12 } else { 0.5 };
        let picard = picard_iteration(&identity, &rhs, &mut [0.0; 2], 0.5, 1, |s| {
            observed.push((s.residual_norm, s.relative_residual()));
            s.relative_residual() <= picard_tol
        })
        .unwrap();
        let relative = if scale == 0.0 { 0.0 } else { 1.0 };
        assert_rel_close(observed[0].0, observed[1].0);
        assert_eq!(observed[0].1, observed[1].1);
        assert_eq!(
            observed[0].1, relative,
            "expected norm {expected:e}, got {observed:?}"
        );
        assert_rel_close(cg.initial_residual_norm, picard.initial_residual_norm);
        assert_eq!(cg.residual_norm, observed[0].0);
        assert!(cg.converged && picard.converged);
        assert_eq!(picard.residual_norm, observed.last().unwrap().0);
        if scale == 0.0 {
            assert_eq!(observed, [(0.0, 0.0); 2]);
        } else {
            assert_rel_close(cg.residual_norm, expected);
            assert_rel_close(observed[2].0, cg.residual_norm * 0.5);
            assert_rel_close(observed[2].1, 0.5);
        }
    }

    #[test]
    fn cg_reports_tiny_remaining_component() {
        let operator = Diagonal([1.0, 2.0]);
        let report = conjugate_gradient(&operator, &[1.0, 1e-200], &mut [0.0; 2], 1, |s| {
            s.residual_norm == 0.0
        })
        .unwrap();
        assert_rel_close(report.residual_norm, 1e-200);
        assert!(!report.converged);
    }
}
