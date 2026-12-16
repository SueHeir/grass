use grass_multi::{OuterIteration, Relaxation};

fn transport(input: &[f64], mask: u8) -> [f64; 8] {
    let mut output = [0.0; 8];
    for (i, &spin) in input.iter().enumerate() {
        output[(i + 1) % 8] = if mask & (1 << i) != 0 { -spin } else { spin };
    }
    output
}

fn check_state(it: &OuterIteration, t: u32, cap: u32) {
    assert_eq!(it.iters(), t);
    assert!(!it.converged(), "step {t}");
    assert_eq!(it.done(), t == cap, "step {t}");
}

fn check_norm(it: &OuterIteration, expected: f64) {
    let norm = it.residual_norm();
    assert!(
        norm.is_finite() && (norm - expected).abs() <= 1e-12,
        "step {}: raw norm {norm}, expected {expected}",
        it.iters()
    );
}

#[test]
fn three_marks_reverse_then_restore_every_ring() {
    let mut magnetization = [0.0; 9];
    let mut count = 0;
    for mask in (0..=u8::MAX).filter(|m| m.count_ones() == 3) {
        count += 1;
        let mut it = OuterIteration::new(vec![1.0; 8], Relaxation::Fixed(1.0), 0.0, 16);
        check_state(&it, 0, 16);
        magnetization[0] += it.input().iter().sum::<f64>();
        for t in 1..=16 {
            let output = transport(it.input(), mask);
            it.observe(&output);
            check_state(&it, t, 16);
            check_norm(&it, 12.0_f64.sqrt());
            if t <= 8 {
                magnetization[t as usize] += it.input().iter().sum::<f64>();
            }
            if t == 8 {
                assert_eq!(it.input(), &[-1.0; 8], "mask {mask:08b}");
            }
        }
        assert_eq!(it.input(), &[1.0; 8], "mask {mask:08b}");
    }
    assert_eq!(count, 56);
    assert_eq!(
        magnetization,
        [56, 14, -4, -6, 0, 6, 4, -14, -56].map(|m| f64::from(8 * m))
    );
}

fn binomial_impulse(t: u32) -> [f64; 8] {
    let mut lanes = [0.0; 8];
    let mut choose = 1;
    for j in 0..=t {
        let crossings = (0..j).filter(|hop| matches!(hop % 8, 0 | 2 | 5)).count();
        let weight = f64::from(choose) / f64::from(1_u32 << t);
        lanes[(j % 8) as usize] += if crossings % 2 == 0 { weight } else { -weight };
        choose = choose * (t - j) / (j + 1);
    }
    lanes
}

#[test]
fn half_relaxed_impulse_matches_signed_binomial_paths() {
    let mask = (1 << 0) | (1 << 2) | (1 << 5);
    let mut seed = vec![0.0; 8];
    seed[0] = 1.0;
    let mut it = OuterIteration::new(seed, Relaxation::Fixed(0.5), 0.0, 12);
    let mut previous = binomial_impulse(0);
    check_state(&it, 0, 12);
    assert_eq!(it.input(), &previous);
    for t in 1..=12 {
        let output = transport(it.input(), mask);
        it.observe(&output);
        check_state(&it, t, 12);
        let expected = binomial_impulse(t);
        assert_eq!(it.input(), &expected, "step {t}");
        let distance = expected
            .iter()
            .zip(previous)
            .map(|(a, b)| (a - b).powi(2))
            .sum::<f64>()
            .sqrt();
        check_norm(&it, 2.0 * distance);
        previous = expected;
    }
}
