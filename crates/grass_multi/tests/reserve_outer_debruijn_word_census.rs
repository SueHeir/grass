use grass_multi::{OuterIteration, Relaxation};

#[test]
fn half_relaxed_binary_shift_matches_binomial_mixture() {
    let mut seed = vec![0.0; 32];
    seed[21] = 1.0;
    let mut outer = OuterIteration::new(seed, Relaxation::Fixed(0.5), 0.0, 10);
    assert!(!outer.done());

    for t in 1..=10 {
        let mut raw = [0.0; 32];
        for (j, &mass) in outer.input().iter().enumerate() {
            for b in 0..=1 {
                raw[(2 * j + b) % 32] += mass * 0.5;
            }
        }

        let mut expected = [0.0_f64; 32];
        let mut choose = 1_u32;
        for k in 0..=t {
            let width = 1_usize << k.min(5);
            let prefix = 21 % (32 / width);
            let weight = f64::from(choose) / f64::from(1_u32 << t);
            for mass in &mut expected[prefix * width..(prefix + 1) * width] {
                *mass += weight / width as f64;
            }
            choose = choose * (t - k) / (k + 1);
        }

        let actual = outer.observe(&raw);
        assert_eq!(actual.len(), expected.len());
        for (word, mass) in expected.iter().enumerate() {
            assert_eq!(
                actual[word].to_bits(),
                mass.to_bits(),
                "step {t}, word {word}"
            );
        }
        assert_eq!(outer.iters(), t);
        assert!(!outer.converged());
        assert_eq!(outer.done(), t == 10);
    }
}

#[test]
fn unrelaxed_cyclic_window_masks_count_de_bruijn_cycles() {
    for n in [3_u32, 4] {
        let len = 1_u32 << n;
        let candidates = 1_usize << (len - n);
        let mut outer =
            OuterIteration::new(vec![0.0; candidates], Relaxation::Fixed(1.0), 0.0, len);
        assert!(!outer.done());

        for start in 0..len {
            let raw: Vec<_> = outer
                .input()
                .iter()
                .enumerate()
                .map(|(suffix, &seen)| {
                    // The suffix occupies the low bits, leaving the first n bits zero.
                    let window = (0..n).fold(0, |word, offset| {
                        let shift = len - 1 - (start + offset) % len;
                        (word << 1) | ((suffix >> shift) & 1)
                    });
                    f64::from((seen as u32) | (1_u32 << window))
                })
                .collect();
            assert_eq!(outer.observe(&raw), raw.as_slice());
            assert_eq!(outer.iters(), start + 1);
            assert!(!outer.converged());
            assert_eq!(outer.done(), start + 1 == len);
        }

        let full = f64::from((1_u32 << len) - 1);
        let count = outer
            .input()
            .iter()
            .filter(|mask| mask.to_bits() == full.to_bits())
            .count();
        let expected = 1_usize << ((1_u32 << (n - 1)) - n);
        assert_eq!(count, expected, "n={n}");
    }
}
