use grass_scheduler::{picard_iteration, IterationReport, LinearOperator};

struct IdentityMinusEhrenfest;

impl LinearOperator for IdentityMinusEhrenfest {
    fn dimension(&self) -> usize {
        9
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        y.copy_from_slice(x);
        for (j, &mass) in x.iter().enumerate() {
            if j < 8 {
                y[j + 1] -= mass * (8 - j) as f64 / 8.0;
            }
            if j > 0 {
                y[j - 1] -= mass * j as f64 / 8.0;
            }
        }
    }
}

fn at_cap(mut law: [f64; 9], cap: usize) -> ([f64; 9], IterationReport) {
    let report = picard_iteration(
        &IdentityMinusEhrenfest,
        &[0.0; 9],
        &mut law,
        1.0,
        cap,
        |_| false,
    )
    .unwrap();
    assert_eq!(report.iterations, cap);
    assert!(!report.converged);
    assert!(report.initial_residual_norm.is_finite() && report.residual_norm.is_finite());
    assert!(law.iter().all(|p| p.is_finite()));
    (law, report)
}

fn assert_close(actual: f64, expected: f64, cap: usize) {
    assert!(
        (actual - expected).abs() <= 1e-12,
        "cap {cap}: got {actual}, expected {expected}"
    );
}

#[test]
fn from_zero_tracks_mean_centered_second_moment_and_parity() {
    let mut initial = [0.0; 9];
    initial[0] = 1.0;
    for cap in 1..=12 {
        let (law, _) = at_cap(initial, cap);
        let mut mean = 0.0;
        let mut centered_second = 0.0;
        for (j, &p) in law.iter().enumerate() {
            mean += p * j as f64;
            centered_second += p * (j as f64 - 4.0).powi(2);
            if j % 2 != cap % 2 {
                assert_close(p, 0.0, cap);
            }
        }
        assert_close(law.iter().sum(), 1.0, cap);
        assert_close(mean, 4.0 * (1.0 - 0.75_f64.powi(cap as i32)), cap);
        assert_close(centered_second, 2.0 + 14.0 * 0.5_f64.powi(cap as i32), cap);
    }
}

#[test]
fn conditioned_binomial_laws_alternate_with_constant_nonzero_residual() {
    let even = [1., 0., 28., 0., 70., 0., 28., 0., 1.].map(|w| w / 128.0);
    let odd = [0., 8., 0., 56., 0., 56., 0., 8., 0.].map(|w| w / 128.0);
    let distance = even
        .iter()
        .zip(odd)
        .map(|(&e, o): (&f64, f64)| (e - o).powi(2))
        .sum::<f64>()
        .sqrt();

    for cap in 1..=12 {
        let (law, report) = at_cap(even, cap);
        let expected = if cap % 2 == 0 { even } else { odd };
        for (actual, target) in law.into_iter().zip(expected) {
            assert_close(actual, target, cap);
        }
        assert!(report.residual_norm > 0.0);
        assert_close(report.initial_residual_norm, distance, cap);
        assert_close(report.residual_norm, distance, cap);
    }
}
