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
    dot(a, a).sqrt()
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
            residual_norm: rr_next.sqrt(),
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
