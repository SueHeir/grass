use grass_multi::{OuterIteration, Relaxation};

const DISKS: u32 = 5;

fn expand(current: &[f64], pegs: usize) -> Vec<f64> {
    let mut next = current.to_vec();
    let mut top = vec![DISKS; pegs];
    for (state, &present) in current.iter().enumerate() {
        if present == 0.0 {
            continue;
        }

        // The least significant base-pegs digit locates the smallest disk.
        top.fill(DISKS);
        for disk in 0..DISKS {
            let peg = state / pegs.pow(disk) % pegs;
            top[peg] = top[peg].min(disk);
        }
        for (from, &disk) in top.iter().enumerate() {
            for (to, &other) in top.iter().enumerate() {
                if disk < other {
                    let place = pegs.pow(disk);
                    next[state - from * place + to * place] = 1.0;
                }
            }
        }
    }
    next
}

fn check_frontiers(pegs: usize, counts: &[usize], optimum: usize) {
    let states = pegs.pow(DISKS);
    let mut seed = vec![0.0; states];
    seed[0] = 1.0;
    let mut outer = OuterIteration::new(
        seed.clone(),
        Relaxation::Fixed(1.0),
        0.0,
        counts.len() as u32 + 1,
    );
    assert_eq!(outer.input(), seed);
    assert_eq!(counts[0], 1);
    assert!(!outer.converged());

    for (d, &expected) in counts.iter().enumerate().skip(1) {
        assert_eq!(outer.input()[states - 1], 0.0, "before distance {d}");
        let current = outer.input();
        let next = expand(current, pegs);
        let added = next
            .iter()
            .zip(current)
            .filter(|(new, old)| new != old)
            .count();
        assert_eq!(added, expected, "frontier at distance {d}");
        assert_eq!(outer.observe(&next), next, "observation at distance {d}");
        assert_eq!(outer.input(), next, "membership at distance {d}");
        assert_eq!(
            outer.input()[states - 1],
            if d == optimum { 1.0 } else { 0.0 }
        );
        let residual = outer.residual_norm();
        assert!(
            (residual - (expected as f64).sqrt()).abs() <= 1e-13,
            "distance {d}: residual {residual}"
        );
        assert!(!outer.converged());
        assert!(!outer.done());
    }

    assert_eq!(outer.input(), vec![1.0; states]);
    let unchanged = expand(outer.input(), pegs);
    assert_eq!(unchanged, outer.input());
    assert_eq!(outer.observe(&unchanged), unchanged);
    assert_eq!(outer.input(), unchanged);
    assert_eq!(outer.residual_norm(), 0.0);
    assert!(outer.converged());
    assert!(outer.done());
}

#[test]
fn three_peg_frontiers_follow_popcount() {
    let counts: Vec<usize> = (0u32..=31).map(|d| 1 << d.count_ones()).collect();
    assert_eq!(counts.iter().sum::<usize>(), 243);
    check_frontiers(3, &counts, 31);
}

#[test]
fn four_peg_frontiers_reach_the_frame_stewart_optimum() {
    let counts = [1, 3, 6, 12, 30, 30, 66, 96, 126, 204, 282, 126, 36, 6];
    assert_eq!(counts.iter().sum::<usize>(), 1024);
    check_frontiers(4, &counts, 13);
}
