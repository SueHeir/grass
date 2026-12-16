use grass_multi::{OuterIteration, Relaxation};

const CAP: u32 = 10;
type Lanes = [i32; 4];

fn start(seed: Lanes, omega: f64) -> OuterIteration {
    let it = OuterIteration::new(
        seed.map(f64::from).to_vec(),
        Relaxation::Fixed(omega),
        0.0,
        CAP,
    );
    assert_eq!(it.input(), seed.map(f64::from));
    assert_eq!(it.iters(), 0);
    assert!(!it.converged());
    assert!(!it.done());
    it
}

fn advance(it: &mut OuterIteration, current: Lanes, target: Lanes, scale: i32, step: u32) -> Lanes {
    let delta: Lanes = std::array::from_fn(|i| target[i] - current[i]);
    let raw: [f64; 4] = std::array::from_fn(|i| f64::from(current[i] + scale * delta[i]));
    let returned = it.observe(&raw);
    assert_eq!(returned, target.map(f64::from));
    let next = std::array::from_fn(|i| returned[i] as i32);
    assert_eq!(it.input(), target.map(f64::from));

    let squared = delta.into_iter().map(|d| d * d).sum::<i32>();
    let expected = f64::from(scale) * f64::from(squared).sqrt();
    let norm = it.residual_norm();
    assert!(norm.is_finite());
    assert!(
        (norm - expected).abs() <= 1e-12,
        "step {step}: {norm} vs {expected}"
    );
    assert_eq!(it.iters(), step);
    assert!(!it.converged());
    assert_eq!(it.done(), step == CAP);
    next
}

#[test]
fn sqrt13_convergents_certify_minimal_pell_solutions() {
    let mut lanes = [1, 0, 0, 1];
    let mut it = start(lanes, 1.0);
    let digits = [3, 1, 1, 1, 1, 6, 1, 1, 1, 1];
    let signs: [i32; 10] = [-4, 3, -3, 4, -1, 4, -3, 3, -4, 1];
    for step in 1..=CAP {
        let i = (step - 1) as usize;
        let a = digits[i];
        let [p, q, prev_p, prev_q] = lanes;
        let target = [a * p + prev_p, a * q + prev_q, p, q];
        lanes = advance(&mut it, lanes, target, 1, step);
        let [p, q, prev_p, prev_q] = lanes;
        assert_eq!(p * prev_q - q * prev_p, if step % 2 == 1 { -1 } else { 1 });
        let sign = signs[i];
        assert_eq!(p * p - 13 * q * q, sign);
        if sign.abs() == 1 {
            assert_eq!((p, q), if sign == -1 { (18, 5) } else { (649, 180) });
            for d in 1..q {
                let candidate = 13 * d * d + sign;
                assert_ne!(
                    candidate.isqrt().pow(2),
                    candidate,
                    "denominator {d}, sign {sign}"
                );
            }
        }
    }
}

#[test]
fn sqrt2_mediants_certify_first_intervening_denominator() {
    let mut lanes = [1, 1, 2, 1];
    let mut it = start(lanes, 0.5);
    for step in 1..=CAP {
        let [a, b, c, d] = lanes;
        let (m, n) = (a + c, b + d);
        let target = if m * m < 2 * n * n {
            [m, n, c, d]
        } else {
            [a, b, m, n]
        };
        lanes = advance(&mut it, lanes, target, 2, step);
        let [a, b, c, d] = lanes;
        assert!(a * a < 2 * b * b);
        assert!(c * c > 2 * d * d);
        assert_eq!((a * d - b * c).abs(), 1);
    }
    assert_eq!(lanes, [140, 99, 99, 70]);
    let [a, b, c, d] = lanes;
    for q in 1..=168 {
        let first_above_lower = a * q / b + 1;
        assert!(first_above_lower * d >= c * q, "denominator {q}");
    }
    assert!(a * 169 < 239 * b && 239 * d < c * 169);
}
