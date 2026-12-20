use grass_multi::{OuterIteration, Relaxation};

fn relays() -> impl Iterator<Item = (i32, i32)> {
    (1..=5).flat_map(|i| (i + 2..=7).map(move |j| (i, j)))
}

fn fresh() -> OuterIteration {
    OuterIteration::new(vec![0.0; 16], Relaxation::Fixed(1.0), 0.0, 14)
}

fn output(it: &OuterIteration) -> i32 {
    relays()
        .zip(&it.input()[1..])
        .map(|((i, j), &bit)| match bit {
            0.0 => 0,
            1.0 => 10 * i + j,
            _ => panic!("nonbinary relay ({i},{j}): {bit}"),
        })
        .sum()
}

fn step(it: &mut OuterIteration, field: i32) {
    let old = it.input();
    let h = f64::from(field);
    let delta = h - old[0];
    if delta == 0.0 {
        return;
    }

    let mut next = old.to_vec();
    next[0] = h;
    let mut switched = 0;
    for ((i, j), bit) in relays().zip(&mut next[1..]) {
        let before = *bit;
        if field >= j {
            *bit = 1.0;
        } else if field <= i {
            *bit = 0.0;
        }
        switched += i32::from(before.to_bits() != bit.to_bits());
    }

    let expected = (delta * delta + f64::from(switched)).sqrt();
    let count = it.iters();
    it.observe(&next);
    assert_eq!(it.iters(), count + 1);
    assert_eq!(it.input(), next);
    let residual = it.residual_norm();
    assert!(
        (residual - expected).abs() <= 1e-12,
        "H={field}: residual {residual}, expected {expected}"
    );
}

fn reversal(a: i32, b: i32) -> i32 {
    let mut it = fresh();
    for h in (0..=a).chain((b..=a).rev()) {
        step(&mut it, h);
    }
    assert_eq!(i64::from(it.iters()), i64::from(2 * a - b));
    output(&it)
}

#[test]
fn reversal_differences_recover_each_relay_weight() {
    for (i, j) in relays() {
        let weight =
            reversal(j, i + 1) - reversal(j - 1, i + 1) - reversal(j, i) + reversal(j - 1, i);
        assert_eq!(weight, 10 * i + j, "relay ({i},{j})");
    }
}

#[test]
fn full_loop_pre_step_area_equals_weighted_threshold_widths() {
    let expected: i32 = relays().map(|(i, j)| (10 * i + j) * (j - i)).sum();
    assert_eq!(expected, 1345);

    let mut it = fresh();
    let mut area = 0.0;
    for h in (1..=7).chain((0..7).rev()) {
        area += f64::from(output(&it)) * (it.input()[0] - f64::from(h));
        step(&mut it, h);
        if h == 7 {
            assert_eq!(it.iters(), 7);
            assert_eq!(output(&it), 435);
        }
    }
    assert_eq!(it.iters(), 14);
    assert_eq!(it.input(), &[0.0; 16]);
    assert_eq!(area.to_bits(), f64::from(expected).to_bits());
}
