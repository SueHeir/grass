use grass_multi::{OuterIteration, Relaxation};

const H: [u8; 3] = [11, 6, 7];

fn indicators(mask: u8) -> [f64; 4] {
    std::array::from_fn(|i| f64::from((mask >> i) & 1))
}

fn trajectory(initial: u8, rows: &[u8]) -> Vec<u8> {
    let start = indicators(initial);
    let mut outer = OuterIteration::new(start.to_vec(), Relaxation::Fixed(1.0), 0.0, 6);
    assert_eq!(outer.input(), start);
    assert_eq!(outer.iters(), 0);
    assert!(!outer.done());
    assert!(!outer.converged());

    let mut path = vec![initial];
    let mut current = initial;
    for step in 1..=6 {
        let mut raw = current;
        for &row in rows {
            let erased = current & row;
            if erased.is_power_of_two() {
                raw &= !erased;
            }
        }

        let expected = indicators(raw);
        let observed = outer.observe(&expected);
        assert_eq!(observed, expected);
        let next = observed
            .iter()
            .enumerate()
            .fold(0u8, |mask, (i, &x)| mask | (u8::from(x == 1.0) << i));
        path.push(next);

        let norm = outer.residual_norm();
        let cleared = (current ^ raw).count_ones();
        assert!(
            norm.is_finite() && (norm - f64::from(cleared).sqrt()).abs() <= 1e-14,
            "path {path:?}: norm {norm}, cleared {cleared}"
        );
        assert_eq!(outer.iters(), step);
        assert_eq!(outer.converged(), raw == current);
        assert_eq!(outer.done(), raw == current);
        if raw == current {
            return path;
        }
        current = next;
    }
    panic!("no unchanged step: {path:?}");
}

#[test]
fn terminal_erasures_are_the_union_of_contained_stopping_sets() {
    for initial in 0u8..16 {
        let union = (0u8..16)
            .filter(|&s| s & initial == s && H.iter().all(|&row| (s & row).count_ones() != 1))
            .fold(0, |union, s| union | s);
        let path = trajectory(initial, &H);
        assert_eq!(path.last(), Some(&union), "path {path:?}");
    }
}

fn codewords(rows: &[u8]) -> Vec<u8> {
    (0u8..16)
        .filter(|&word| rows.iter().all(|&row| (word & row).count_ones() % 2 == 0))
        .collect()
}

#[test]
fn redundant_check_unstalls_unique_completion_but_not_ambiguous_erasure() {
    let words = codewords(&H);
    assert_eq!(words, [0, 14]);
    let completions = |erased: u8| words.iter().filter(|&&word| word & !erased == 0).count();
    assert_eq!(completions(7), 1);
    assert_eq!(completions(14), 2);
    assert_eq!(trajectory(7, &H), [7, 7]);
    assert_eq!(trajectory(14, &H), [14, 14]);

    let redundant = H[1] ^ H[2];
    assert_eq!(redundant, 1);
    let augmented = [H[0], H[1], H[2], redundant];
    assert_eq!(codewords(&augmented), words);
    assert_eq!(trajectory(7, &augmented), [7, 6, 4, 0, 0]);
    assert_eq!(trajectory(14, &augmented), [14, 14]);
}
