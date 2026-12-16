use grass_multi::{OuterIteration, Relaxation};

const LANES: usize = 80;

fn seed(sites: &[usize]) -> Vec<f64> {
    let mut lanes = vec![0.0; LANES];
    for &site in sites {
        lanes[site] = 1.0;
    }
    lanes
}

fn transport(input: &[f64], capacity: usize) -> Vec<f64> {
    let mut next = input.to_vec();
    let mut load = 0;
    for lane in &mut next {
        match *lane {
            1.0 if load < capacity => {
                load += 1;
                *lane = 0.0;
            }
            0.0 if load > 0 => {
                load -= 1;
                *lane = 1.0;
            }
            0.0 | 1.0 => {}
            value => panic!("nonbinary lane: {value}"),
        }
    }
    assert_eq!(load, 0);
    next
}

fn check_step(
    it: &OuterIteration,
    step: u32,
    cap: u32,
    balls: usize,
    expected_sq: f64,
) -> Vec<usize> {
    assert_eq!(it.iters(), step);
    assert!(!it.converged());
    assert_eq!(it.done(), step == cap);
    let norm = it.residual_norm();
    assert!(norm.is_finite());
    assert!(
        (norm * norm - expected_sq).abs() <= 1e-12,
        "step {step}: residual norm {norm}, expected squared norm {expected_sq}"
    );
    assert_eq!(it.input().len(), LANES);
    let mut sites = Vec::new();
    for (i, &lane) in it.input().iter().enumerate() {
        match lane {
            0.0 => {}
            1.0 => sites.push(i),
            _ => panic!("step {step}: lane {i} is {lane}"),
        }
    }
    assert_eq!(sites.len(), balls);
    sites
}

#[test]
fn collision_shifts_short_and_long_blocks_in_opposite_directions() {
    let mut it = OuterIteration::new(seed(&[1, 2, 3, 4, 12, 13]), Relaxation::Fixed(1.0), 0.0, 10);
    for step in 1..=10 {
        assert!(!it.done());
        let next = transport(it.input(), LANES);
        assert_eq!(it.observe(&next), next);
        let sites = check_step(&it, step, 10, 6, 12.0);
        match step {
            1 => assert_eq!(sites, [5, 6, 7, 8, 14, 15]),
            2 => assert_eq!(sites, [9, 10, 11, 12, 16, 17]),
            3 => assert_eq!(sites, [13, 14, 15, 18, 19, 20]),
            _ => {
                let k = step as usize;
                let short = 12 + 2 * k - 4;
                let long = 1 + 4 * k + 4;
                assert_eq!(
                    sites,
                    [short, short + 1, long, long + 1, long + 2, long + 3]
                );
            }
        }
    }
}

#[test]
fn half_relaxed_capacity_schedules_agree_after_each_pair() {
    let initial = seed(&[0, 1, 2, 3, 7, 8, 11, 15, 16, 17]);
    let mut a = OuterIteration::new(initial.clone(), Relaxation::Fixed(0.5), 0.0, 6);
    let mut b = OuterIteration::new(initial, Relaxation::Fixed(0.5), 0.0, 6);
    for step in 1..=6 {
        let capacities = if step % 2 == 1 { [2, 3] } else { [3, 2] };
        for (it, capacity) in [&mut a, &mut b].into_iter().zip(capacities) {
            assert!(!it.done());
            let next = transport(it.input(), capacity);
            let raw: Vec<_> = next
                .iter()
                .zip(it.input())
                .map(|(y, x)| 2.0 * y - x)
                .collect();
            assert_eq!(it.observe(&raw), next);
            let expected_sq = if capacity == 2 { 56.0 } else { 72.0 };
            let sites = check_step(it, step, 6, 10, expected_sq);
            if step == 6 {
                assert_eq!(sites, [13, 17, 18, 21, 22, 23, 24, 30, 31, 32]);
            }
        }
        if step == 1 {
            assert_ne!(a.input(), b.input());
        } else if step % 2 == 0 {
            assert_eq!(a.input(), b.input());
        }
    }
}
