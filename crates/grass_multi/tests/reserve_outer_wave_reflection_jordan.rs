use grass_multi::{OuterIteration, Relaxation};

fn check_step(it: &OuterIteration, t: u32, cap: u32, norm_squared: f64) {
    assert_eq!(it.iters(), t);
    assert!(!it.converged(), "t={t}");
    assert_eq!(it.done(), t == cap, "t={t}");
    let expected = norm_squared.sqrt();
    let actual = it.residual_norm();
    assert!(
        (actual - expected).abs() <= 1e-12,
        "t={t}: raw norm {actual}, expected {expected}"
    );
}

#[test]
fn fixed_unit_tracks_reflections_at_zero_endpoints() {
    fn f(k: i32) -> f64 {
        match k.rem_euclid(14) {
            1 => 3.0,
            4 => -2.0,
            11 => 1.0,
            _ => 0.0,
        }
    }

    const CAP: u32 = 14;
    let seed = vec![
        3.0, 0.0, -1.0, -2.0, 0.0, 0.0, 0.0, 0.0, -2.0, -1.0, 0.0, 0.0,
    ];
    let mut it = OuterIteration::new(seed, Relaxation::Fixed(1.0), 0.0, CAP);
    let squares = [33.0, 44.0, 45.0, 46.0, 27.0, 23.0, 30.0];

    for t in 1..=CAP {
        let (u, prev) = it.input().split_at(6);
        let mut padded = [0.0; 8];
        padded[1..7].copy_from_slice(u);
        let mut y = [0.0; 12];
        for j in 0..6 {
            y[j] = padded[j] + padded[j + 2] - prev[j];
        }
        y[6..].copy_from_slice(u);
        let state = it.observe(&y);
        for (half, time) in [(0, t as i32), (6, t as i32 - 1)] {
            for i in 1..=6 {
                assert_eq!(
                    state[half + i as usize - 1],
                    f(i - time) - f(-i - time),
                    "i={i}, time={time}"
                );
            }
        }
        check_step(&it, t, CAP, squares[(t as usize - 1) % squares.len()]);
    }
}

#[test]
fn fixed_half_tracks_periodic_repeated_root() {
    fn mode(time: i32) -> [f64; 8] {
        std::array::from_fn(|i| {
            let sign = if (i as i32 + time) % 2 == 0 {
                1.0
            } else {
                -1.0
            };
            sign * f64::from(1 + time)
        })
    }

    const CAP: u32 = 9;
    let mut seed = [0.0; 16];
    seed[..8].copy_from_slice(&[1.0, -1.0, 1.0, -1.0, 1.0, -1.0, 1.0, -1.0]);
    let mut it = OuterIteration::new(seed.to_vec(), Relaxation::Fixed(0.5), 0.0, CAP);
    assert_eq!(it.input()[..8], mode(0));
    assert_eq!(it.input()[8..], mode(-1));

    for t in 1..=CAP {
        let input = it.input();
        let (u, prev) = input.split_at(8);
        let mut y = [0.0; 16];
        for i in 0..8 {
            y[i] = u[(i + 7) % 8] + u[(i + 1) % 8] - prev[i];
        }
        y[8..].copy_from_slice(u);
        let raw: [f64; 16] = std::array::from_fn(|i| 2.0 * y[i] - input[i]);
        let state = it.observe(&raw);
        assert_eq!(state[..8], mode(t as i32), "current at t={t}");
        assert_eq!(state[8..], mode(t as i32 - 1), "previous at t={t}");
        check_step(
            &it,
            t,
            CAP,
            f64::from(32 * ((2 * t + 1).pow(2) + (2 * t - 1).pow(2))),
        );
    }
}
