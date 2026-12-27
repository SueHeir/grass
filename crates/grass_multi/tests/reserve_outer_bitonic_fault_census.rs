use grass_multi::{OuterIteration, Relaxation};

const LAYERS: [(usize, usize); 6] = [(2, 1), (4, 2), (4, 1), (8, 4), (8, 2), (8, 1)];

fn start(omega: f64) -> OuterIteration {
    let words: Vec<_> = (0u8..=255)
        .flat_map(|word| (0..8).map(move |i| f64::from((word >> i) & 1)))
        .collect();
    let outer = OuterIteration::new(words.clone(), Relaxation::Fixed(omega), 0.0, 6);
    assert_eq!(outer.input(), words);
    assert_eq!(outer.iters(), 0);
    assert!(!outer.converged());
    assert!(!outer.done());
    outer
}

fn layer(input: &[f64], step: usize, omit: Option<usize>) -> Vec<f64> {
    let (k, j) = LAYERS[step];
    let mut next = input.to_vec();
    for (slot, i) in (0..8).filter(|&i| i < (i ^ j)).enumerate() {
        if omit == Some(4 * step + slot) {
            continue;
        }
        let partner = i ^ j;
        let (words, _) = input.as_chunks::<8>();
        for (src, dst) in words.iter().zip(next.as_chunks_mut::<8>().0) {
            let swap = if i & k == 0 {
                src[i] > src[partner]
            } else {
                src[i] < src[partner]
            };
            if swap {
                dst.swap(i, partner);
            }
        }
    }
    next
}

fn check_step(outer: &OuterIteration, step: usize, expected: &[f64], norm: f64) {
    assert_eq!(outer.input(), expected);
    for (word, block) in outer.input().as_chunks::<8>().0.iter().enumerate() {
        assert!(block.iter().all(|&x| matches!(x, 0.0 | 1.0)));
        let weight = block.iter().filter(|&&x| x > 0.0).count();
        assert_eq!(
            weight,
            word.count_ones() as usize,
            "word {word}, layer {step}"
        );
    }
    let actual = outer.residual_norm();
    assert!(actual.is_finite() && actual > 0.0);
    assert!(
        (actual - norm).abs() <= 1e-12,
        "layer {step}: {actual} vs {norm}"
    );
    assert_eq!(outer.iters(), step as u32 + 1);
    assert!(!outer.converged());
    assert_eq!(outer.done(), step == 5);
}

#[test]
fn full_step_sorts_all_words_with_enumerated_swap_norms() {
    let mut outer = start(1.0);
    for (step, swaps) in [256, 320, 128, 372, 120, 64].into_iter().enumerate() {
        let next = layer(outer.input(), step, None);
        assert_eq!(outer.observe(&next), next);
        check_step(&outer, step, &next, (2.0 * f64::from(swaps)).sqrt());
    }
    for (word, block) in outer.input().as_chunks::<8>().0.iter().enumerate() {
        let zeros = 8 - word.count_ones() as usize;
        let mut sorted = [0.0; 8];
        sorted[zeros..].fill(1.0);
        assert_eq!(*block, sorted, "word {word}");
    }
}

#[test]
fn half_step_single_comparator_fault_census() {
    let counts = [
        16, 16, 16, 16, 8, 80, 80, 8, 16, 16, 16, 16, 1, 25, 121, 225, 10, 50, 50, 10, 4, 28, 28, 4,
    ];
    for (omit, expected) in counts.into_iter().enumerate() {
        let mut outer = start(0.5);
        for step in 0..6 {
            let input = outer.input();
            let next = layer(input, step, Some(omit));
            let raw: Vec<_> = next.iter().zip(input).map(|(f, x)| 2.0 * f - x).collect();
            let changed = next.iter().zip(input).filter(|(f, x)| f != x).count();
            assert_eq!(outer.observe(&raw), next, "omission {omit}, layer {step}");
            check_step(&outer, step, &next, 2.0 * (changed as f64).sqrt());
        }
        let unsorted = outer
            .input()
            .as_chunks::<8>()
            .0
            .iter()
            .filter(|block| block.windows(2).any(|pair| pair[0] > pair[1]))
            .count();
        assert_eq!(unsorted, expected, "omission {omit}");
    }
}
