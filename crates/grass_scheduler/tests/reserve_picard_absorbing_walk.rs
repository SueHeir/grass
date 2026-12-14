use grass_scheduler::{picard_iteration, LinearOperator};

struct IdentityMinusWalk;

impl LinearOperator for IdentityMinusWalk {
    fn dimension(&self) -> usize {
        3
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        y[0] = x[0] - 0.75 * x[1];
        y[1] = x[1] - 0.25 * x[0] - 0.75 * x[2];
        y[2] = x[2] - 0.25 * x[1];
    }
}

fn center_at(rhs: [f64; 3], cap: usize) -> f64 {
    let mut x = [0.0; 3];
    let report = picard_iteration(&IdentityMinusWalk, &rhs, &mut x, 1.0, cap, |_| false).unwrap();
    assert_eq!(report.iterations, cap);
    assert!(!report.converged);
    assert!(report.initial_residual_norm.is_finite() && report.residual_norm.is_finite());
    assert!(x.iter().all(|v| v.is_finite()));
    x[1]
}

fn assert_close(actual: f64, expected: f64, cap: usize) {
    assert!(
        (actual - expected).abs() <= 1e-13,
        "cap {cap}: got {actual}, expected {expected}"
    );
}

#[test]
fn center_right_exit_probability_is_constant_across_each_cap_pair() {
    // LR and RL return with total probability 3/8; RR exits right with 9/16.
    // Summing over prior returns gives the factor (9/16)/(1 - 3/8) = 9/10.
    for j in 1..=5 {
        let expected = (9.0 / 10.0) * (1.0 - 0.375_f64.powi(j));
        let even = 2 * j as usize;
        for cap in [even, even + 1] {
            assert_close(center_at([0.0, 0.0, 0.75], cap), expected, cap);
        }
    }
}

#[test]
fn center_truncated_mean_grows_by_survival_probability() {
    // Each surviving excursion contributes two steps, giving 2/(1 - 3/8) = 16/5.
    for j in 1..=5 {
        let survival = 0.375_f64.powi(j);
        let cap = 2 * j as usize;
        let mean = center_at([1.0; 3], cap);
        assert_close(mean, (16.0 / 5.0) * (1.0 - survival), cap);
        let next = center_at([1.0; 3], cap + 1);
        assert_close(next - mean, survival, cap + 1);
    }
}
