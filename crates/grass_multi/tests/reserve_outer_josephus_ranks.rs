use grass_multi::{OuterIteration, Relaxation};

fn ranked_order(n: usize, k: usize, mut check: impl FnMut(usize, &[f64])) -> Vec<usize> {
    let mut outer = OuterIteration::new(vec![0.0; n], Relaxation::Fixed(1.0), 0.0, n as u32 + 2);
    let mut order = Vec::with_capacity(n);
    for t in 1..=n {
        let ranks = outer.input();
        let start = if t == 1 {
            0
        } else {
            ranks
                .iter()
                .position(|&rank| rank == (t - 1) as f64)
                .unwrap()
                + 1
        };
        let label = (start..start + n)
            .map(|i| i % n)
            .filter(|&i| ranks[i] == 0.0)
            .nth((k - 1) % (n - t + 1))
            .unwrap();
        let mut next = ranks.to_vec();
        next[label] = t as f64;
        assert_eq!(outer.observe(&next), next);
        assert_eq!(outer.input(), next);
        check(t, outer.input());
        assert_eq!(outer.residual_norm(), t as f64);
        assert!(!outer.converged());
        assert!(!outer.done());
        order.push(label);
    }

    let final_ranks = outer.input().to_vec();
    assert_eq!(outer.observe(&final_ranks), final_ranks);
    assert_eq!(outer.residual_norm(), 0.0);
    assert_eq!(outer.iters(), n as u32 + 1);
    assert!(outer.converged());
    assert!(outer.done());
    order
}

#[test]
fn every_second_survivor_matches_closed_form() {
    for n in 2_usize..=32 {
        let order = ranked_order(n, 2, |_, _| {});
        let power = 1 << n.ilog2();
        assert_eq!(order[n - 1], 2 * (n - power), "n={n}");
        if n == 13 {
            assert_eq!(order, [1, 3, 5, 7, 9, 11, 0, 4, 8, 12, 6, 2, 10]);
        }
    }
}

#[test]
fn every_seventh_rank_matches_recursive_order() {
    fn oracle(m: usize) -> Vec<usize> {
        if m == 1 {
            return vec![0];
        }
        let mut order = vec![6 % m];
        order.extend(oracle(m - 1).into_iter().map(|j| (j + 7) % m));
        order
    }

    let expected_order = oracle(19);
    let mut expected = [0.0; 19];
    let order = ranked_order(19, 7, |t, ranks| {
        expected[expected_order[t - 1]] = t as f64;
        assert_eq!(ranks, expected, "rank {t}");
    });
    assert_eq!(order[18], 15);
}
