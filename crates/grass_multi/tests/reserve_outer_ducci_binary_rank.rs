use grass_multi::{OuterIteration, Relaxation};

fn unpack(words: &[usize], n: usize) -> Vec<f64> {
    words
        .iter()
        .flat_map(|&word| (0..n).map(move |i| ((word >> i) & 1) as f64))
        .collect()
}

fn differences(input: &[f64], n: usize) -> Vec<f64> {
    input
        .chunks_exact(n)
        .flat_map(|block| (0..n).map(move |i| (block[i] - block[(i + 1) % n]).abs()))
        .collect()
}

fn check_step(
    it: &mut OuterIteration,
    raw: &[f64],
    words: &mut [usize],
    n: usize,
    k: u32,
    norm: f64,
) {
    // On binary words the Ducci map is XOR with a one-bit cyclic rotation.
    for word in words.iter_mut() {
        let rotated = (*word >> 1) | ((*word & 1) << (n - 1));
        *word ^= rotated;
    }
    let expected = unpack(words, n);
    assert_eq!(it.observe(raw), expected, "returned state at step {k}");
    assert_eq!(it.input(), expected, "stored state at step {k}");
    assert_eq!(it.iters(), k);
    let actual = it.residual_norm();
    assert!(
        (actual - norm).abs() <= 1e-12,
        "step {k}: expected {norm}, got {actual}"
    );
}

#[test]
fn eight_bits_collapse_before_convergence() {
    let mut words: Vec<usize> = (0..256).collect();
    let mut it = OuterIteration::new(unpack(&words, 8), Relaxation::Fixed(1.0), 0.0, 10);
    for k in 1..=8 {
        let raw = differences(it.input(), 8);
        check_step(&mut it, &raw, &mut words, 8, k, 32.0);
        let distinct = words.iter().collect::<std::collections::BTreeSet<_>>();
        assert_eq!(distinct.len(), 1 << (8 - k));
        assert!(!it.converged());
        assert!(!it.done());
    }
    assert!(it.input().iter().all(|&x| x == 0.0));
    let raw = differences(it.input(), 8);
    check_step(&mut it, &raw, &mut words, 8, 9, 0.0);
    assert!(it.converged());
    assert!(it.done());
}

#[test]
fn seven_bits_cycle_until_cap_under_half_relaxation() {
    let mut words: Vec<usize> = (0..128).collect();
    let mut it = OuterIteration::new(unpack(&words, 7), Relaxation::Fixed(0.5), 0.0, 8);
    let mut first = Vec::new();
    for k in 1..=8 {
        let raw: Vec<_> = differences(it.input(), 7)
            .into_iter()
            .zip(it.input())
            .map(|(d, x)| 2.0 * d - x)
            .collect();
        check_step(&mut it, &raw, &mut words, 7, k, 2.0 * 448_f64.sqrt());
        let mut counts = [0usize; 128];
        for &word in &words {
            counts[word] += 1;
        }
        assert_eq!(counts.iter().filter(|&&count| count > 0).count(), 64);
        for (word, count) in counts.into_iter().enumerate() {
            assert_eq!(count, if word.count_ones() % 2 == 0 { 2 } else { 0 });
        }
        if k == 1 {
            first = words.clone();
        } else if k == 8 {
            assert_eq!(words, first);
        } else {
            for (&start, &current) in first.iter().zip(&words) {
                if start != 0 {
                    assert_ne!(current, start, "block {start} returned at step {k}");
                }
            }
        }
        assert!(!it.converged());
        assert_eq!(it.done(), k == 8);
    }
}
