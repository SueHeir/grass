use grass_multi::{OuterIteration, Relaxation};

fn product(a: &[f64], b: &[f64]) -> Vec<f64> {
    let mut out = vec![0.0; b.len()];
    for (i, &x) in a.iter().enumerate() {
        for (slot, &y) in out[i..].iter_mut().zip(b) {
            *slot += x * y;
        }
    }
    out
}

fn binomial(n: u32, r: u32) -> u32 {
    if r > n {
        return 0;
    }
    (1..=r).fold(1, |v, i| v * (n + 1 - i) / i)
}

fn check_step(it: &OuterIteration, k: u32, last: u32) {
    assert_eq!(it.iters(), k);
    assert_eq!(it.converged(), k == last, "step {k}");
    assert_eq!(it.done(), k == last, "step {k}");
    let norm = it.residual_norm();
    if k == last {
        assert_eq!(norm, 0.0);
    } else {
        assert!(norm.is_finite() && norm > 0.0, "step {k}: {norm}");
    }
    for (j, &x) in it.input().iter().enumerate() {
        assert!(
            x.is_finite() && x.fract() == 0.0,
            "step {k}, degree {j}: {x}"
        );
    }
}

#[test]
fn picard_advances_the_catalan_front_one_degree() {
    let mut seed = vec![0.0; 13];
    seed[0] = 1.0;
    let mut it = OuterIteration::new(seed, Relaxation::Fixed(1.0), 0.0, 16);

    for k in 1..=13 {
        let prev = it.input().to_vec();
        let mut raw = product(&prev, &prev);
        raw.rotate_right(1);
        raw[0] = 1.0;
        it.observe(&raw);
        check_step(&it, k, 13);

        let changed = it.input().iter().zip(&prev).position(|(x, y)| x != y);
        assert_eq!(changed, (k < 13).then_some(k as usize), "step {k}");
        for j in 0..=k.min(12) {
            let catalan = binomial(2 * j, j) / (j + 1);
            assert_eq!(
                it.input()[j as usize],
                f64::from(catalan),
                "step {k}, degree {j}"
            );
        }
    }
    assert_eq!(it.input()[12], 208_012.0);
}

#[test]
fn half_relaxation_doubles_the_fibonacci_front() {
    let a = [1.0, -1.0, -1.0];
    let mut seed = vec![0.0; 16];
    seed[0] = 1.0;
    let mut it = OuterIteration::new(seed, Relaxation::Fixed(0.5), 0.0, 16);

    for k in 1..=5 {
        let b = it.input();
        let mut factor = product(&a, b);
        for x in &mut factor {
            *x = -*x;
        }
        factor[0] += 2.0;
        let mut raw = product(b, &factor);
        for (x, &old) in raw.iter_mut().zip(b) {
            *x = 2.0 * *x - old;
        }
        it.observe(&raw);
        check_step(&it, k, 5);

        let b = it.input();
        let power = 1_u32 << k;
        let (mut fib, mut next) = (1_u32, 1_u32);
        for j in 0..16_u32 {
            let i = j as usize;
            let mut defect = if j == 0 { 1.0 } else { 0.0 } - b[i];
            if i >= 1 {
                defect += b[i - 1];
            }
            if i >= 2 {
                defect += b[i - 2];
            }
            let expected = j.checked_sub(power).map_or(0, |r| binomial(power, r));
            assert_eq!(defect, f64::from(expected), "step {k}, degree {j}");
            if j < power {
                assert_eq!(b[i], f64::from(fib), "step {k}, degree {j}");
            }
            (fib, next) = (next, fib + next);
        }
    }
    assert_eq!(it.input()[15], 987.0);
}
