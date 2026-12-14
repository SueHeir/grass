use grass_multi::{OuterIteration, Relaxation};
use std::f64::consts::SQRT_2;

const TOL: f64 = 1e-12;
const CAP: u32 = 6;

fn assert_close(actual: f64, expected: f64) {
    assert!(
        actual.is_finite() && (actual - expected).abs() <= TOL,
        "expected {expected}, got {actual}"
    );
}

fn check_status(iter: &OuterIteration, k: u32) {
    assert_eq!(iter.iters(), k);
    assert!(!iter.converged());
    assert_eq!(iter.done(), k == CAP);
}

#[test]
fn normalized_positive_kernel_contracts_by_one_ninth() {
    let mut iter = OuterIteration::new(vec![0.75, 0.25], Relaxation::Fixed(1.0), TOL, CAP);
    let d = |k| 0.25 / f64::from(9_u32.pow(k));
    check_status(&iter, 0);

    for k in 1..=CAP {
        let v = iter.input();
        let u = [1.0 / (2.0 * v[0] + v[1]), 1.0 / (v[0] + 2.0 * v[1])];
        let w = [1.0 / (2.0 * u[0] + u[1]), 1.0 / (u[0] + 2.0 * u[1])];
        let sum = w[0] + w[1];
        iter.observe(&[w[0] / sum, w[1] / sum]);

        assert_close(iter.input()[0], 0.5 + d(k));
        assert_close(iter.input()[1], 0.5 - d(k));
        assert_close(iter.residual_norm(), SQRT_2 * (d(k - 1) - d(k)));
        check_status(&iter, k);
    }
}

#[test]
fn hall_deficient_kernel_keeps_log_residual_above_bound() {
    let mut iter = OuterIteration::new(vec![0.0, 0.0], Relaxation::Fixed(1.0), TOL, CAP);
    let ratio = |k| f64::from(2 * 4_u32.pow(k) - 1);
    check_status(&iter, 0);

    for k in 1..=CAP {
        let x = iter.input();
        let v = [1.0, x[0].exp(), x[1].exp()];
        let u = [1.0 / v[0], 1.0 / v[0], 1.0 / (v[0] + v[1] + v[2])];
        let w = [1.0 / (u[0] + u[1] + u[2]), 1.0 / u[2], 1.0 / u[2]];
        let next = iter.observe(&[(w[1] / w[0]).ln(), (w[2] / w[0]).ln()]);

        assert_close(next[0], ratio(k).ln());
        assert_close(next[1], ratio(k).ln());
        assert_close(
            iter.residual_norm(),
            SQRT_2 * (ratio(k) / ratio(k - 1)).ln(),
        );
        assert!(iter.residual_norm() > SQRT_2 * 4.0_f64.ln());
        check_status(&iter, k);
    }
}
