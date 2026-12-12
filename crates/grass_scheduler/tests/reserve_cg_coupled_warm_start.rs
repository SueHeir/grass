use grass_scheduler::iterative::{conjugate_gradient, LinearOperator};

const B: [f64; 2] = [1.0, 2.0];
const X0: [f64; 2] = [1.0, -1.0];
const TOL: f64 = 1e-14;

struct Coupled;

impl LinearOperator for Coupled {
    fn dimension(&self) -> usize {
        2
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        y[0] = 4.0 * x[0] + x[1];
        y[1] = x[0] + 3.0 * x[1];
    }
}

fn residual([u, v]: [f64; 2]) -> [f64; 2] {
    [B[0] - 4.0 * u - v, B[1] - u - 3.0 * v]
}

fn assert_close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= TOL,
        "expected {expected}, got {actual}"
    );
}

#[test]
fn capped_step_minimizes_energy_along_initial_residual() {
    let mut x = X0;
    let report = conjugate_gradient(&Coupled, &B, &mut x, 1, |_| false).unwrap();
    assert_eq!(report.iterations, 1);
    assert!(!report.converged);
    assert_close(report.initial_residual_norm, 20.0_f64.sqrt());

    let r0 = [-2.0, 4.0];
    // Expanding E(x) = xᵀAx/2 - bᵀx gives E(x0 + t r0) = 7/2 - 20t + 24t².
    let t = 20.0 / (2.0 * 24.0);
    assert_close(x[0], X0[0] + t * r0[0]);
    assert_close(x[1], X0[1] + t * r0[1]);

    let [u, v] = residual(x);
    assert_close(u * r0[0] + v * r0[1], 0.0);
    assert_close(report.residual_norm, u.hypot(v));
}

#[test]
fn relative_tolerance_reaches_inverse_solution_in_two_steps() {
    let mut x = X0;
    let report = conjugate_gradient(&Coupled, &B, &mut x, 4, |state| {
        state.relative_residual() <= TOL
    })
    .unwrap();

    assert!(report.converged);
    assert_eq!(report.iterations, 2);
    assert_close(x[0], 1.0 / 11.0);
    assert_close(x[1], 7.0 / 11.0);

    let [u, v] = residual(x);
    assert_close(u.hypot(v), 0.0);
    assert_close(report.residual_norm, 0.0);
}
