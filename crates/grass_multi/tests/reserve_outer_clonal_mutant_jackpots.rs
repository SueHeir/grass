use grass_multi::{OuterIteration, Relaxation};

fn distribution(budget: u32) -> Vec<f64> {
    let mut founder = vec![0.0; 18];
    founder[1] = 1.0;
    let mut outer = OuterIteration::new(founder, Relaxation::Fixed(1.0), 0.0, budget);

    for g in 0..=budget {
        assert_eq!(outer.iters(), g);
        assert!(!outer.converged());
        assert_eq!(outer.done(), g == budget);
        let state = outer.input();
        assert_eq!(state[0], f64::from(g));
        let cells = 1_usize << g;
        let mass = &state[1..];
        assert_eq!(mass.iter().sum::<f64>(), 1.0);
        let max_mutants = if g == 0 { 0 } else { cells };
        assert!(mass[..=max_mutants].iter().all(|&p| p > 0.0));
        assert!(mass[max_mutants + 1..].iter().all(|&p| p == 0.0));
        if outer.done() {
            break;
        }

        let mut next = [0.0; 18];
        next[0] = state[0] + 1.0;
        for (k, &p) in mass[..=cells].iter().enumerate() {
            let n = 2 * (cells - k);
            let mut choose = 1_usize;
            for j in 0..=n {
                next[1 + 2 * k + j] += p * choose as f64 / (1_u32 << n) as f64;
                choose = choose * (n - j) / (j + 1);
            }
        }
        outer.observe(&next);
    }
    outer.input()[1..].to_vec()
}

#[test]
fn generation_three_matches_all_edge_assignments() {
    let mut histogram = [0_u32; 9];
    for marks in 0_u32..(1 << 14) {
        let mut mutants = 0;
        // Heap numbering: node 1 is the root; bit i-2 marks the edge into node i.
        for leaf in 8..16 {
            let mut node = leaf;
            while node > 1 {
                if marks & (1 << (node - 2)) != 0 {
                    mutants += 1;
                    break;
                }
                node /= 2;
            }
        }
        histogram[mutants] += 1;
    }
    assert_eq!(histogram, [1, 8, 44, 152, 534, 1272, 2892, 3560, 7921]);
    let mass = distribution(3);
    for (k, count) in histogram.into_iter().enumerate() {
        assert_eq!(mass[k], f64::from(count) / 16384.0, "k={k}");
    }
}

#[test]
fn generation_four_matches_ordered_leaf_pair_covariance() {
    let wild = 1.0 / 16.0;
    let mut covariance_sum = 0.0;
    for a in 0_u8..16 {
        for b in 0_u8..16 {
            let shared = (a ^ b).leading_zeros() - 4;
            let both_wild = 1.0 / f64::from(1_u32 << (8 - shared));
            covariance_sum += both_wild - wild * wild;
        }
    }
    assert_eq!(covariance_sum, 2.0);

    let mass = distribution(4);
    assert_eq!(mass[0], 1.0 / f64::from(1_u32 << 30));
    let mean: f64 = mass.iter().enumerate().map(|(k, p)| k as f64 * p).sum();
    assert_eq!(mean, 15.0);
    let variance: f64 = mass
        .iter()
        .enumerate()
        .map(|(k, p)| (k as f64 - mean) * (k as f64 - mean) * p)
        .sum();
    assert_eq!(variance, covariance_sum);
    assert_ne!(variance, 15.0 / 16.0);
}
