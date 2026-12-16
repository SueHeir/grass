use grass_multi::{OuterIteration, Relaxation};

#[test]
fn damped_cyclic_workloads_match_backward_sums() {
    let d = [4, -2, 3, -8, 2, 1, -4];
    let mut outer = OuterIteration::new(vec![0.0; 7], Relaxation::Fixed(0.5), 0.0, 9);
    let mut previous = [0; 7];

    for step in 1..=9 {
        let x = outer.input();
        let raw: [f64; 7] =
            std::array::from_fn(|i| 2.0 * (x[(i + 6) % 7] + f64::from(d[i])).max(0.0) - x[i]);
        let expected: [i32; 7] = std::array::from_fn(|i| {
            let mut sum = 0;
            let mut best = 0;
            for offset in 0..step.min(7) {
                sum += d[(i + 7 - offset) % 7];
                best = best.max(sum);
            }
            best
        });
        assert_eq!(outer.observe(&raw), expected.map(f64::from), "step {step}");
        let squared_update: i32 = expected
            .iter()
            .zip(previous)
            .map(|(a, b)| (a - b).pow(2))
            .sum();
        let residual = 2.0 * f64::from(squared_update).sqrt();
        assert!(
            (outer.residual_norm() - residual).abs() <= 1e-12,
            "step {step}: expected {residual}, got {}",
            outer.residual_norm()
        );
        let unchanged = expected == previous;
        assert_eq!(outer.converged(), unchanged, "step {step}");
        if unchanged {
            return;
        }
        previous = expected;
    }
    panic!("no unchanged workload within the iteration cap");
}

#[test]
fn permutation_workloads_match_spitzer_prefix_totals_and_final_suffixes() {
    fn enumerate(values: &mut [i32; 5], start: usize, lanes: &mut Vec<[i32; 5]>) {
        if start == values.len() {
            lanes.push(*values);
            return;
        }
        for i in start..values.len() {
            values.swap(start, i);
            enumerate(values, start + 1, lanes);
            values.swap(start, i);
        }
    }

    let increments = [-5, -2, 1, 3, 4];
    let mut lanes = Vec::new();
    let mut values = increments;
    enumerate(&mut values, 0, &mut lanes);
    assert_eq!(lanes.len(), 120);
    let mut outer = OuterIteration::new(vec![0.0; lanes.len()], Relaxation::Fixed(1.0), 0.0, 5);

    let factorial = [1, 1, 2, 6, 24];
    let mut expected_total = 0;
    for n in 1..=5 {
        let raw: Vec<_> = outer
            .input()
            .iter()
            .zip(&lanes)
            .map(|(x, lane)| (x + f64::from(lane[n - 1])).max(0.0))
            .collect();
        let workloads = outer.observe(&raw);
        let mut positive_sums = 0;
        for mask in 1u32..32 {
            if mask.count_ones() as usize == n {
                let sum: i32 = increments
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| mask & (1 << i) != 0)
                    .map(|(_, value)| value)
                    .sum();
                positive_sums += sum.max(0);
            }
        }
        expected_total += factorial[n - 1] * factorial[5 - n] * positive_sums;
        assert_eq!(
            workloads.iter().sum::<f64>(),
            f64::from(expected_total),
            "prefix {n}"
        );
    }

    for (i, lane) in lanes.iter().enumerate() {
        let best = (0..=5)
            .map(|start| lane[start..].iter().sum::<i32>())
            .max()
            .unwrap();
        assert_eq!(outer.input()[i], f64::from(best), "lane {lane:?}");
    }
}
