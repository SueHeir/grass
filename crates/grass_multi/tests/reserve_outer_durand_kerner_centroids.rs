use grass_multi::{OuterIteration, Relaxation};

fn close(actual: f64, expected: f64) {
    assert!(
        actual.is_finite() && (actual - expected).abs() <= 1e-12,
        "expected {expected}, got {actual}"
    );
}

fn durand_kerner(nodes: &[f64], p: fn(f64) -> f64) -> Vec<f64> {
    for (i, x) in nodes.iter().enumerate() {
        assert!(x.is_finite() && !nodes[..i].contains(x));
    }

    nodes
        .iter()
        .enumerate()
        .map(|(i, &x)| {
            let denominator: f64 = nodes
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != i)
                .map(|(_, y)| x - y)
                .product();
            assert!(denominator.is_finite() && denominator.abs() > 0.0);
            let raw = x - p(x) / denominator;
            assert!(raw.is_finite());
            raw
        })
        .collect()
}

#[test]
fn full_step_preserves_cubic_root_sum_and_converges_on_sixth_observation() {
    let mut outer = OuterIteration::new(vec![-2.5, 0.0, 4.0], Relaxation::Fixed(1.0), 1e-12, 10);
    assert_eq!(outer.iters(), 0);
    assert!(!outer.done() && !outer.converged());

    for k in 1..=6 {
        let raw = durand_kerner(outer.input(), |t| (t + 2.0) * (t - 1.0) * (t - 3.0));
        let next = outer.observe(&raw);
        if k == 1 {
            close(next[0], -124.0 / 65.0);
            close(next[1], 3.0 / 5.0);
            close(next[2], 43.0 / 13.0);
        }
        // Interpolating P(t) - product(t - x_i) fixes the updated sum via its t² coefficient.
        close(next.iter().sum(), 2.0);
        assert_eq!(outer.iters(), k);
        assert!(outer.residual_norm().is_finite() && outer.residual_norm() >= 0.0);
        assert_eq!(outer.residual_norm() <= 1e-12, k == 6);
        assert_eq!(outer.converged(), k == 6);
        assert_eq!(outer.done(), k == 6);
    }

    let [a, b, c]: [f64; 3] = outer.input().try_into().unwrap();
    close(a, -2.0);
    close(b, 1.0);
    close(c, 3.0);
    let coefficients = [1.0, -(a + b + c), a * b + a * c + b * c, -a * b * c];
    for (actual, expected) in coefficients.into_iter().zip([1.0, -2.0, -5.0, 6.0]) {
        close(actual, expected);
    }
}

#[test]
fn half_step_keeps_double_root_centroid_until_cap_without_convergence() {
    let mut outer = OuterIteration::new(vec![1.0, 5.0], Relaxation::Fixed(0.5), 0.0, 12);
    assert_eq!(outer.iters(), 0);
    assert!(!outer.done() && !outer.converged());

    for k in 1..=12 {
        let raw = durand_kerner(outer.input(), |t| (t - 3.0).powi(2));
        let next = outer.observe(&raw);
        // At 3 ± d the raw correction has magnitude d²/(2d), leaving 3d/4 after relaxation.
        let radius = 2.0 * 0.75_f64.powi(k);
        close(next[0], 3.0 - radius);
        close(next[1], 3.0 + radius);
        close((next[0] + next[1]) / 2.0, 3.0);
        close(
            outer.residual_norm(),
            std::f64::consts::SQRT_2 * 0.75_f64.powi(k - 1),
        );
        assert_eq!(outer.iters(), k as u32);
        assert!(!outer.converged());
        assert_eq!(outer.done(), k == 12);
    }
}
