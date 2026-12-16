use grass_multi::{OuterIteration, Relaxation};
use std::f64::consts::PI;

fn check_step(it: &OuterIteration, k: u32, cap: u32, input: f64, norm: f64, omega: f64) {
    assert_eq!(it.iters(), k);
    assert!(!it.converged(), "step {k}");
    assert_eq!(it.done(), k == cap, "step {k}");
    for (name, actual, expected) in [
        ("input", it.input()[0], input),
        ("residual norm", it.residual_norm(), norm),
        ("omega", it.omega(), omega),
    ] {
        assert!(
            actual.is_finite() && (actual - expected).abs() <= 1e-12,
            "step {k}: {name} = {actual}, expected {expected}"
        );
    }
}

#[test]
fn double_root_adds_reciprocal_coordinates() {
    let cap = 10;
    let mut it = OuterIteration::new(vec![1.0], Relaxation::Aitken { omega0: 0.5 }, 0.0, cap);
    let (mut fk, mut fk1) = (1.0, 1.0);
    for k in 1..=cap {
        let x = it.input()[0];
        it.observe(&[x - x * x]);

        let fk2 = fk + fk1;
        check_step(&it, k, cap, 1.0 / fk2, 1.0 / (fk1 * fk1), fk * fk1 / fk2);
        (fk, fk1) = (fk1, fk2);
    }
}

#[test]
fn no_real_root_adds_cotangent_angles_modulo_pi() {
    let cot = |j: u32| (f64::from(j) * PI / 11.0).tan().recip();
    let seed = cot(1);
    let omega0 = (seed - cot(4)) / (1.0 + seed * seed);
    let cap = 5;
    let mut it = OuterIteration::new(vec![seed], Relaxation::Aitken { omega0 }, 0.0, cap);
    let (mut previous, mut next) = (1, 4);
    for k in 1..=cap {
        let x = it.input()[0];
        it.observe(&[x - (1.0 + x * x)]);

        let before = cot(previous);
        let after = cot(next);
        let norm = 1.0 + before * before;
        check_step(&it, k, cap, after, norm, (before - after) / norm);
        (previous, next) = (next, (previous + next) % 11);
    }
}
