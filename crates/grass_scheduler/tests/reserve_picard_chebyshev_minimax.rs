use grass_scheduler::{picard_iteration, LinearOperator};
use std::f64::consts::PI;

struct Diagonal<const N: usize>([f64; N]);

impl<const N: usize> LinearOperator for Diagonal<N> {
    fn dimension(&self) -> usize {
        N
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        for i in 0..N {
            y[i] = self.0[i] * x[i];
        }
    }
}

fn roots() -> [f64; 4] {
    std::array::from_fn(|j| 5.0 - 4.0 * ((2 * j + 1) as f64 * PI / 8.0).cos())
}

#[track_caller]
fn assert_close(actual: f64, expected: f64) {
    assert!(
        actual.is_finite() && (actual - expected).abs() <= 1e-12,
        "got {actual}, expected {expected}"
    );
}

fn stages<const N: usize>(a: &Diagonal<N>, denominators: [f64; 4]) -> [[f64; N]; 4] {
    let mut x = [0.0; N];
    let mut previous_norm = (N as f64).sqrt();
    denominators.map(|r| {
        let report = picard_iteration(a, &[1.0; N], &mut x, 1.0 / r, 1, |_| false).unwrap();
        assert_eq!(report.iterations, 1);
        assert!(!report.converged);
        assert_close(report.initial_residual_norm, previous_norm);
        let residual = std::array::from_fn(|i| 1.0 - a.0[i] * x[i]);
        previous_norm = residual.iter().map(|v| v * v).sum::<f64>().sqrt();
        assert_close(report.residual_norm, previous_norm);
        residual
    })
}

#[test]
fn chebyshev_residual_equioscillates_below_fixed_step_maximum() {
    let a = Diagonal::<5>(std::array::from_fn(|i| {
        5.0 - 4.0 * (i as f64 * PI / 4.0).cos()
    }));
    let chebyshev = stages(&a, roots())[3];
    let fixed = stages(&a, [5.0; 4])[3];
    for (i, value) in chebyshev.iter().enumerate() {
        let sign = if i % 2 == 0 { 1.0 } else { -1.0 };
        assert_close(*value, sign * 32.0 / 257.0);
    }
    let maximum = |values: [f64; 5]| values.map(f64::abs).into_iter().fold(0.0, f64::max);
    assert_close(maximum(fixed), (4.0_f64 / 5.0).powi(4));
    assert!(maximum(chebyshev) < maximum(fixed));
}

#[test]
fn reversing_roots_changes_scalar_transient_but_not_final_residual() {
    let a = Diagonal([9.0]);
    let ascending = roots();
    let mut descending = ascending;
    descending.reverse();
    let up = stages(&a, ascending);
    let down = stages(&a, descending);
    assert_close(up[1][0], 9.404699744292314);
    assert_close(down[1][0], 0.013239510251521815);
    assert_close(up[3][0], 32.0 / 257.0);
    assert_close(down[3][0], 32.0 / 257.0);
}
