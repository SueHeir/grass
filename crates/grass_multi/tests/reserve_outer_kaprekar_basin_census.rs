use grass_multi::{OuterIteration, Relaxation};

fn kaprekar<const WIDTH: usize>(x: f64) -> f64 {
    let mut n = x as u32;
    assert_eq!(x, f64::from(n));
    let mut digits = [0; WIDTH];
    for digit in &mut digits {
        *digit = n % 10;
        n /= 10;
    }
    assert_eq!(n, 0);
    digits.sort_unstable();
    let append = |value: u32, digit: &u32| value * 10 + digit;
    let ascending = digits.iter().fold(0, append);
    let descending = digits.iter().rev().fold(0, append);
    f64::from(descending - ascending)
}

#[test]
fn four_digit_first_hits_and_convergence() {
    let initial = (0..10_000).map(f64::from).collect();
    let mut outer = OuterIteration::new(initial, Relaxation::Fixed(1.0), 0.0, 9);
    let mut reached = vec![false; 10_000];
    let mut histogram = [0; 8];

    for (step, hits) in histogram.iter_mut().enumerate() {
        assert!(!outer.done());
        assert!(!outer.converged());
        for (lane, &x) in outer.input().iter().enumerate() {
            if lane % 1111 == 0 {
                if step > 0 {
                    assert_eq!(x, 0.0, "lane {lane}, step {step}");
                }
            } else if x == 6174.0 && !reached[lane] {
                reached[lane] = true;
                *hits += 1;
            }
        }
        let raw: Vec<_> = outer.input().iter().copied().map(kaprekar::<4>).collect();
        outer.observe(&raw);
        assert_eq!(outer.iters() as usize, step + 1);
    }

    assert_eq!(histogram, [1, 383, 576, 2400, 1272, 1518, 1656, 2184]);
    let mut zeros = 0;
    for (lane, &x) in outer.input().iter().enumerate() {
        if lane % 1111 == 0 {
            assert_eq!(x, 0.0);
            zeros += 1;
        } else {
            assert_eq!(x, 6174.0, "lane {lane}");
        }
    }
    assert_eq!(zeros, 10);
    assert!(outer.done());
    assert!(outer.converged());
    assert_eq!(outer.residual_norm(), 0.0);
}

#[test]
fn five_digit_basins_and_directed_cycle_edges_at_half_relaxation() {
    const CYCLES: [&[f64]; 4] = [
        &[0.0],
        &[53955.0, 59994.0],
        &[61974.0, 82962.0, 75933.0, 63954.0],
        &[62964.0, 71973.0, 83952.0, 74943.0],
    ];
    let initial = (0..100_000).map(f64::from).collect();
    let mut outer = OuterIteration::new(initial, Relaxation::Fixed(0.5), 0.0, 10);
    let advance = |outer: &mut OuterIteration, step| {
        assert!(!outer.done());
        let raw: Vec<_> = outer
            .input()
            .iter()
            .map(|&x| 2.0 * kaprekar::<5>(x) - x)
            .collect();
        outer.observe(&raw);
        assert_eq!(outer.iters(), step);
        assert!(outer.residual_norm().is_finite() && outer.residual_norm() > 0.0);
        assert!(!outer.converged());
        assert_eq!(outer.done(), step == 10);
    };

    for step in 1..=6 {
        advance(&mut outer, step);
    }
    let sixth = outer.input().to_vec();
    let mut counts = [0; 4];
    let mut phases = Vec::with_capacity(sixth.len());
    for (lane, x) in sixth.iter().enumerate() {
        let (basin, phase) = CYCLES
            .iter()
            .enumerate()
            .find_map(|(i, cycle)| cycle.iter().position(|value| value == x).map(|p| (i, p)))
            .unwrap_or_else(|| panic!("lane {lane} outside cycles at step 6: {x}"));
        counts[basin] += 1;
        phases.push((CYCLES[basin], phase));
    }
    assert_eq!(counts, [10, 3190, 48480, 48320]);

    for offset in 1..=4 {
        advance(&mut outer, 6 + offset);
        for (lane, &(cycle, phase)) in phases.iter().enumerate() {
            let expected = cycle[(phase + offset as usize) % cycle.len()];
            assert_eq!(
                outer.input()[lane],
                expected,
                "lane {lane}, step {}",
                6 + offset
            );
        }
    }
    assert_eq!(outer.input(), sixth);
}
