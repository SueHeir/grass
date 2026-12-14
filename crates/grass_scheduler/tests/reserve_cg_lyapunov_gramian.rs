use grass_scheduler::iterative::{conjugate_gradient, LinearOperator};
use std::f64::consts::FRAC_1_SQRT_2;

struct Lyapunov;

impl LinearOperator for Lyapunov {
    fn dimension(&self) -> usize {
        4
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        const H: [[f64; 2]; 2] = [[2.0, -1.0], [-1.0, 2.0]];
        for i in 0..2 {
            for j in 0..2 {
                y[2 * i + j] = (0..2)
                    .map(|k| H[i][k] * x[2 * k + j] + x[2 * i + k] * H[k][j])
                    .sum();
            }
        }
    }
}

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 1e-12,
        "actual={actual}, expected={expected}"
    );
}

fn solve(rhs: [f64; 4]) -> [f64; 4] {
    let mut x = [0.0; 4];
    let report = conjugate_gradient(&Lyapunov, &rhs, &mut x, 8, |state| {
        state.residual_norm <= 1e-13
    })
    .expect("Lyapunov solve failed");
    assert!(report.converged && report.iterations <= 8, "{report:?}");
    assert!(report.initial_residual_norm.is_finite());
    assert!(report.residual_norm.is_finite() && report.residual_norm <= 1e-13);
    assert!(x.iter().all(|v| v.is_finite()));

    let mut ax = [0.0; 4];
    Lyapunov.apply(&x, &mut ax);
    let residual = ax
        .iter()
        .zip(rhs)
        .map(|(a, b)| (a - b).powi(2))
        .sum::<f64>()
        .sqrt();
    close(residual, 0.0);
    x
}

#[test]
fn controllability_gramian_matches_integrated_decay_modes() {
    let x = solve([1.0, 0.0, 0.0, 0.0]);

    // exp(-Ht)e1 has components (exp(-t) ± exp(-3t))/2.
    let integral = |rate: f64| 1.0 / rate;
    let slow = integral(2.0);
    let cross = integral(4.0);
    let fast = integral(6.0);
    let off = (slow - fast) / 4.0;
    let gramian = [
        (slow + 2.0 * cross + fast) / 4.0,
        off,
        off,
        (slow - 2.0 * cross + fast) / 4.0,
    ];
    let exact = [7.0 / 24.0, 1.0 / 12.0, 1.0 / 12.0, 1.0 / 24.0];
    for i in 0..4 {
        close(gramian[i], exact[i]);
        close(x[i], gramian[i]);
    }
    close(x[0] * x[3] - x[1] * x[2], 1.0 / 192.0);
}

#[test]
fn nonsymmetric_forcing_separates_symmetric_modes_and_skew() {
    let rhs = [0.0, 2.0, -1.0, 0.0];
    let x = solve(rhs);
    let q = FRAC_1_SQRT_2;
    let modes = [([q, q], 1.0), ([q, -q], 3.0)];
    let mut symmetric = [0.0; 4];
    for (u, rate_u) in modes {
        for (v, rate_v) in modes {
            let modal_rhs =
                u[0] * (rhs[0] * v[0] + rhs[1] * v[1]) + u[1] * (rhs[2] * v[0] + rhs[3] * v[1]);
            let modal_x = modal_rhs / (rate_u + rate_v);
            for i in 0..2 {
                for j in 0..2 {
                    symmetric[2 * i + j] += modal_x * (u[i] * v[j] + v[i] * u[j]) / 2.0;
                }
            }
        }
    }
    for i in 0..2 {
        for j in 0..2 {
            let ij = 2 * i + j;
            let ji = 2 * j + i;
            close((x[ij] + x[ji]) / 2.0, symmetric[ij]);
            let skew_rhs = (rhs[ij] - rhs[ji]) / 2.0;
            close((x[ij] - x[ji]) / 2.0, skew_rhs / 4.0);
        }
    }
}
