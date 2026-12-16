use grass_multi::{OuterIteration, Relaxation};

const SEED: [f64; 5] = [3.0, 3.0, 3.0, 2.0, 2.0];

fn lr_step(input: &[f64], mu: f64) -> [f64; 5] {
    let [a, b, c, d, e]: [f64; 5] = input.try_into().unwrap();
    // Both superdiagonal entries are implicitly one, including across a deflation.
    let u1 = a - mu;
    let l21 = d / u1;
    let u2 = b - mu - l21;
    if e == 0.0 {
        return [u1 + l21 + mu, u2 + mu, c, u2 * l21, e];
    }
    let l32 = e / u2;
    let u3 = c - mu - l32;
    [u1 + l21 + mu, u2 + l32 + mu, u3 + mu, u2 * l21, u3 * l32]
}

fn assert_close(actual: f64, expected: f64) {
    let error = (actual - expected).abs();
    assert!(
        error.is_finite() && error <= 1e-12,
        "got {actual}, expected {expected}"
    );
}

#[test]
fn unshifted_lr_preserves_spectral_invariants_and_tracks_moment_ratios() {
    fn moment(k: i32) -> f64 {
        (1.0 + 2.0 * 3.0_f64.powi(k) + 5.0_f64.powi(k)) / 4.0
    }

    let mut outer = OuterIteration::new(SEED.to_vec(), Relaxation::Fixed(1.0), 0.0, 8);
    for k in 1..=8 {
        let next = lr_step(outer.input(), 0.0);
        outer.observe(&next);
        let [a, b, c, d, e]: [f64; 5] = outer.input().try_into().unwrap();
        assert_close(a, moment(k + 1) / moment(k));
        assert_close(a + b + c, 9.0);
        assert_close((a * b - d) + a * c + (b * c - e), 23.0);
        assert_close(a * (b * c - e) - d * c, 15.0);
    }
}

#[test]
fn shifted_lr_deflates_twice_and_stops_only_at_cap() {
    let mut outer = OuterIteration::new(SEED.to_vec(), Relaxation::Fixed(1.0), 0.0, 2);
    assert!(!outer.done());

    let first = lr_step(outer.input(), 1.0);
    outer.observe(&first);
    assert_eq!(outer.input(), &[4.0, 4.0, 1.0, 1.0, 0.0]);
    assert_close(outer.residual_norm(), 11.0_f64.sqrt());
    assert!(!outer.converged());
    assert!(!outer.done());

    let second = lr_step(outer.input(), 3.0);
    outer.observe(&second);
    assert_eq!(outer.input(), &[5.0, 3.0, 1.0, 0.0, 0.0]);
    assert_close(outer.residual_norm(), 3.0_f64.sqrt());
    assert!(!outer.converged());
    assert_eq!(outer.iters(), 2);
    assert!(outer.done());
}
