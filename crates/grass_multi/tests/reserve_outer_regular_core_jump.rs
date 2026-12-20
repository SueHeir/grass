use grass_multi::{OuterIteration, Relaxation};

#[test]
fn half_relaxed_three_core_jumps_between_dilutions() {
    const CAP: u32 = 512;
    for (p, expected) in [(0.88_f64, [0.0, 0.0]), (0.9, [5.0 / 6.0, 25.0 / 32.0])] {
        // Nonzero edge fixed points solve 2q² - 3q + 1/p = 0.
        let discriminant = 9.0 - 8.0 / p;
        let q_star = if discriminant < 0.0 {
            0.0
        } else {
            (3.0 + discriminant.sqrt()) / 4.0
        };
        let exactly_three = 4.0 * q_star.powi(3) * (1.0 - q_star);
        let all_four = q_star.powi(4);
        let s_star = p * (exactly_three + all_four);
        assert!((q_star - expected[0]).abs() < 1e-12);
        assert!((s_star - expected[1]).abs() < 1e-12);

        let mut it = OuterIteration::new(vec![p, p], Relaxation::Fixed(0.5), 1e-13, CAP);
        for _ in 0..CAP {
            if it.done() {
                break;
            }
            let (q, s) = (it.input()[0], it.input()[1]);
            let next = it.observe(&[p * q * q * (3.0 - 2.0 * q), p * q * q * q * (4.0 - 3.0 * q)]);
            assert!(next[0].is_finite() && (0.0..=q).contains(&next[0]));
            assert!(next[1].is_finite() && (0.0..=s).contains(&next[1]));
            let displacement = (next[0] - q).hypot(next[1] - s);
            let raw = it.residual_norm();
            assert!(raw.is_finite() && (raw - 2.0 * displacement).abs() < 1e-14);
        }
        assert!(
            it.done() && it.converged() && it.iters() < CAP,
            "p={p}: {it:?}"
        );
        assert!(it.residual_norm() <= 1e-13);
        assert!((it.input()[0] - expected[0]).abs() < 1e-12);
        assert!((it.input()[1] - expected[1]).abs() < 1e-12);
    }
}

#[test]
fn double_root_edge_support_reaches_cap_without_converging() {
    const CAP: u32 = 4096;
    let p = 8.0 / 9.0;
    let root = 3.0 / 4.0;
    let mut it = OuterIteration::new(vec![p], Relaxation::Fixed(1.0), 1e-13, CAP);
    for step in 1..=CAP {
        assert!(!it.done());
        let q = it.input()[0];
        let next = it.observe(&[p * q * q * (3.0 - 2.0 * q)])[0];
        assert!(
            next.is_finite() && root < next && next < q,
            "step={step}: {next}"
        );
        let expected = (16.0 / 9.0) * q * (q - root).powi(2);
        let raw = it.residual_norm();
        assert!(
            raw.is_finite() && (raw - expected).abs() < 1e-15,
            "step={step}: {raw} vs {expected}"
        );
        assert_eq!(it.iters(), step);
        assert!(!it.converged());
        assert_eq!(it.done(), step == CAP);
    }
    let n = f64::from(CAP);
    let gap = n * (it.input()[0] - root);
    let residual = n * n * it.residual_norm();
    assert!(0.746 < gap && gap < 0.747, "scaled gap={gap}");
    assert!(
        0.743 < residual && residual < 0.745,
        "scaled residual={residual}"
    );
}
