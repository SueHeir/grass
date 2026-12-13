use grass_multi::{OuterIteration, Relaxation};

fn assert_rel_close(actual: f64, expected: f64) {
    let diff = (actual - expected).abs();
    let tol = 1e-14 * expected.abs();
    assert!(
        diff <= tol,
        "expected {expected:e}, got {actual:e} (diff={diff:e}, tol={tol:e})"
    );
}

#[test]
fn raw_l2_equal_to_tolerance_converges_before_the_cap() {
    let tol = if cfg!(miri) { 5.0 * (1.0 + 1e-12) } else { 5.0 };
    let mut it = OuterIteration::new(vec![1.0, -2.0], Relaxation::Fixed(0.5), tol, 3);

    assert_eq!(it.observe(&[4.0, 2.0]), &[2.5, 0.0]);
    assert_eq!(it.input(), &[2.5, 0.0]);
    assert_rel_close(it.residual_norm(), 5.0);
    assert_eq!(it.iters(), 1);
    assert!(it.converged());
    assert!(it.done());
}

#[test]
fn relaxed_update_below_tolerance_does_not_imply_convergence() {
    let mut it = OuterIteration::new(vec![1.0, -2.0], Relaxation::Fixed(0.5), 4.5, 3);

    assert_eq!(it.observe(&[4.0, 2.0]), &[2.5, 0.0]);
    assert_eq!(it.input(), &[2.5, 0.0]);
    assert_rel_close(it.residual_norm(), 5.0);
    assert_eq!(it.iters(), 1);
    assert!(!it.converged());
    assert!(!it.done());
}

#[test]
fn iteration_cap_stops_without_convergence() {
    let mut it = OuterIteration::new(vec![0.0], Relaxation::Fixed(0.5), 0.5, 3);

    for (step, input, residual, done) in [
        (1, 4.0, 8.0, false),
        (2, 6.0, 4.0, false),
        (3, 7.0, 2.0, true),
    ] {
        assert_eq!(it.observe(&[8.0]), &[input]);
        assert_eq!(it.input(), &[input]);
        assert_rel_close(it.residual_norm(), residual);
        assert_eq!(it.iters(), step);
        assert!(!it.converged());
        assert_eq!(it.done(), done);
    }
}
