use grass_multi::{OuterIteration, Relaxation};

fn pack(slots: &[f64]) -> usize {
    slots
        .iter()
        .enumerate()
        .fold(0, |bits, (i, &slot)| match slot {
            0.0 => bits,
            1.0 => bits | (1 << i),
            _ => panic!("nonbinary slot {i}: {slot}"),
        })
}

fn collide(slots: &mut [f64]) -> usize {
    let mut count = 0;
    for site in slots.as_chunks_mut::<4>().0 {
        if matches!(pack(site), 5 | 10) {
            site.rotate_left(1);
            count += 1;
        }
    }
    count
}

fn stream(slots: &[f64], width: usize, height: usize, backward: bool) -> Vec<f64> {
    let mut next = vec![0.0; slots.len()];
    for (i, site) in slots.as_chunks::<4>().0.iter().enumerate() {
        let (x, y) = (i % width, i / width);
        let destinations = [
            y * width + (x + 1) % width,
            ((y + 1) % height) * width + x,
            y * width + (x + width - 1) % width,
            ((y + height - 1) % height) * width + x,
        ];
        for (d, &slot) in site.iter().enumerate() {
            let direction = if backward { (d + 2) % 4 } else { d };
            next[4 * destinations[direction] + d] = slot;
        }
    }
    next
}

fn hamming(a: &[f64], b: &[f64]) -> usize {
    assert_eq!(a.len(), b.len());
    a.iter().zip(b).filter(|(x, y)| x != y).count()
}

fn step(it: &mut OuterIteration, width: usize, height: usize, inverse: bool) -> usize {
    assert!(!it.done());
    let (proposal, collisions) = if inverse {
        let mut previous = stream(it.input(), width, height, true);
        let count = collide(&mut previous);
        (previous, count)
    } else {
        let mut scattered = it.input().to_vec();
        let count = collide(&mut scattered);
        (stream(&scattered, width, height, false), count)
    };
    let distance = hamming(it.input(), &proposal);
    assert_eq!(it.observe(&proposal), proposal);
    assert_eq!(it.input(), proposal);
    let expected = (distance as f64).sqrt();
    let actual = it.residual_norm();
    assert!(
        (actual - expected).abs() <= 1e-13 * expected,
        "{actual} vs {expected}"
    );
    assert_eq!(it.converged(), distance == 0);
    collisions
}

#[test]
fn disjoint_forward_orbits_cover_two_by_two_torus() {
    let mut seen = vec![false; 1 << 16];
    let mut cycles = [0; 13];
    for seed in 0..seen.len() {
        if seen[seed] {
            continue;
        }
        let slots = (0..16).map(|i| ((seed >> i) & 1) as f64).collect();
        let mut it = OuterIteration::new(slots, Relaxation::Fixed(1.0), 0.0, 12);
        seen[seed] = true;
        for length in 1..=12 {
            step(&mut it, 2, 2, false);
            assert_eq!(it.iters(), length);
            let state = pack(it.input());
            let returned = state == seed;
            assert_eq!(it.converged(), returned && length == 1);
            assert_eq!(it.done(), it.converged() || length == 12);
            if returned {
                cycles[length as usize] += 1;
                break;
            }
            assert!(!seen[state], "orbit {seed} revisited {state} at {length}");
            seen[state] = true;
        }
        assert_eq!(pack(it.input()), seed);
    }
    assert!(seen.into_iter().all(|visited| visited));
    assert_eq!(
        cycles,
        [0, 164, 13366, 16, 4092, 0, 3000, 0, 0, 0, 0, 0, 352]
    );
}

fn invariants(slots: &[f64]) -> (i32, i32, i32) {
    let mut counts = [0; 4];
    for (i, &slot) in slots.iter().enumerate() {
        assert!(matches!(slot, 0.0 | 1.0));
        counts[i % 4] += slot as i32;
    }
    let [east, north, west, south] = counts;
    (counts.iter().sum(), east - west, north - south)
}

#[test]
fn seven_by_five_round_trip_exhausts_budget_without_converging() {
    let mut seed = Vec::new();
    for y in 0..5 {
        for x in 0..7 {
            for d in 0..4 {
                let occupied = (11 * x + 7 * y + 5 * d + 3 * x * y) % 17 < 6;
                seed.push(f64::from(occupied));
            }
        }
    }
    let conserved = invariants(&seed);
    assert_eq!(conserved.0, 48);
    let mut it = OuterIteration::new(seed.clone(), Relaxation::Fixed(1.0), 0.0, 74);
    let mut collisions = 0;
    for n in 1..=74 {
        let count = step(&mut it, 7, 5, n > 37);
        assert_eq!(it.iters(), n);
        assert_eq!(invariants(it.input()), conserved);
        assert!(!it.converged());
        assert_eq!(it.done(), n == 74);
        if n <= 37 {
            collisions += count;
        }
        if n == 37 {
            assert_eq!(collisions, 106);
            assert_eq!(hamming(it.input(), &seed), 52);
        }
    }
    assert_eq!(it.input(), seed);
}
