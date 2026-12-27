use grass_multi::{OuterIteration, Relaxation};

fn check_state(iter: &OuterIteration, step: u32, cap: u32) {
    assert_eq!(iter.iters(), step);
    assert!(!iter.converged(), "step {step}");
    assert_eq!(iter.done(), step == cap, "step {step}");
}

#[test]
fn walsh_butterflies_recover_scaled_bent_seed() {
    let seed: [f64; 16] = std::array::from_fn(|i| {
        let bit = |j: usize| (i >> j) & 1;
        let exponent = bit(0) * bit(1) + bit(2) * bit(3);
        if exponent % 2 == 0 {
            1.0
        } else {
            -1.0
        }
    });
    let mut iter = OuterIteration::new(seed.to_vec(), Relaxation::Fixed(1.0), 0.0, 4);
    check_state(&iter, 0, 4);

    for (step, (mask, energy)) in [(1, 48.0_f64), (2, 96.0), (4, 192.0), (8, 384.0)]
        .into_iter()
        .enumerate()
    {
        let x = iter.input();
        let y: [f64; 16] = std::array::from_fn(|i| {
            let sign = if i & mask == 0 { 1.0 } else { -1.0 };
            x[i ^ mask] + sign * x[i]
        });
        iter.observe(&y);
        check_state(&iter, step as u32 + 1, 4);
        let norm = iter.residual_norm();
        assert!(
            (norm - energy.sqrt()).abs() <= 2e-14,
            "mask {mask}: norm {norm}"
        );
    }
    assert_eq!(iter.input(), seed.map(|x| 4.0 * x));
}

#[test]
fn half_relaxed_cube_walk_matches_walsh_spectrum() {
    let mut seed = vec![0.0; 16];
    seed[0] = 1.0;
    let mut iter = OuterIteration::new(seed, Relaxation::Fixed(0.5), 0.0, 8);
    check_state(&iter, 0, 8);

    for t in 1_i32..=8 {
        let x = iter.input();
        let means: [f64; 16] =
            std::array::from_fn(|i| (x[i ^ 1] + x[i ^ 2] + x[i ^ 4] + x[i ^ 8]) / 4.0);
        iter.observe(&means);
        check_state(&iter, t as u32, 8);

        let mut expected = [0.0; 16];
        let mut energy = 0.0;
        for k in 0_usize..16 {
            let weight = f64::from(k.count_ones());
            let lambda = 1.0 - weight / 4.0;
            let amplitude = (0..t).fold(1.0 / 16.0, |power, _| power * lambda);
            for (i, value) in expected.iter_mut().enumerate() {
                let sign = if (i & k).count_ones() % 2 == 0 {
                    1.0
                } else {
                    -1.0
                };
                *value += sign * amplitude;
            }
            let decay = if t == 1 { 1.0 } else { lambda.powi(2 * t - 2) };
            energy += (weight / 2.0).powi(2) * decay / 16.0;
        }
        assert_eq!(iter.input(), expected, "step {t}");
        let actual = iter.residual_norm().powi(2);
        assert!(
            (actual - energy).abs() <= 2e-14,
            "step {t}: squared norm {actual}, expected {energy}"
        );
    }
}
