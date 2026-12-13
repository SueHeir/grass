use grass_multi::{OuterIteration, Relaxation};

fn assert_rel_close(actual: f64, expected: f64) {
    let diff = (actual - expected).abs();
    let tol = 1e-14 * expected.abs();
    assert!(
        diff <= tol,
        "expected {expected:e}, got {actual:e} (diff={diff:e}, tol={tol:e})"
    );
}

fn check_secant(g: fn(f64) -> f64, second_omega: f64, fixed_point: f64, landing_residual: f64) {
    let mut it = OuterIteration::new(vec![0.0], Relaxation::Aitken { omega0: 0.5 }, 0.0, 4);

    assert_eq!(it.observe(&[g(it.input()[0])]), &[0.5]);
    assert_eq!(it.omega(), 0.5);
    assert_rel_close(it.residual_norm(), 1.0);
    assert!(!it.converged());

    assert_eq!(it.observe(&[g(it.input()[0])]), &[fixed_point]);
    assert_eq!(it.omega(), second_omega);
    assert_eq!(it.input(), &[fixed_point]);
    assert_rel_close(it.residual_norm(), landing_residual);
    assert!(!it.converged());

    assert_eq!(it.observe(&[g(it.input()[0])]), &[fixed_point]);
    assert_eq!(it.residual_norm(), 0.0);
    assert_eq!(it.iters(), 3);
    assert!(it.converged());
}

#[test]
fn aitken_keeps_a_negative_secant_factor() {
    check_secant(|x| 2.0 * x + 1.0, -1.0, -1.0, 1.5);
}

#[test]
fn aitken_keeps_a_secant_factor_above_one() {
    check_secant(|x| x / 2.0 + 1.0, 2.0, 2.0, 0.75);
}
