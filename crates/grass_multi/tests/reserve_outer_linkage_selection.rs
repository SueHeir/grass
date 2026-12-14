use grass_multi::{OuterIteration, Relaxation};

const SEED: [f64; 4] = [0.4, 0.1, 0.2, 0.3]; // AB, Ab, aB, ab
const CAP: u32 = 8;

fn assert_close(actual: f64, expected: f64) {
    assert!(
        actual.is_finite() && (actual - expected).abs() <= 1e-12,
        "got {actual}, expected {expected}"
    );
}

fn check_step(it: &OuterIteration, k: u32) {
    assert_eq!(it.iters(), k);
    assert!(it.input().iter().all(|x| x.is_finite()));
    assert!(it.residual_norm().is_finite());
    assert!(!it.converged());
    assert_eq!(it.done(), k == CAP);
}

#[test]
fn recombination_preserves_marginals_and_decays_linkage() {
    let mut it = OuterIteration::new(SEED.to_vec(), Relaxation::Fixed(1.0), 1e-14, CAP);
    for k in 1..=CAP {
        let x = it.input();
        let shift = 0.25 * (x[0] * x[3] - x[1] * x[2]);
        it.observe(&[x[0] - shift, x[1] + shift, x[2] + shift, x[3] - shift]);
        check_step(&it, k);

        let x = it.input();
        assert_close(x[0] + x[1], 0.5);
        assert_close(x[2] + x[3], 0.5);
        assert_close(x[0] + x[2], 0.6);
        assert_close(x[1] + x[3], 0.4);
        assert_close(x[0] * x[3] - x[1] * x[2], 0.1 * 0.75_f64.powi(k as i32));
        assert_close(it.residual_norm(), 0.05 * 0.75_f64.powi(k as i32 - 1));
    }
}

#[test]
fn viability_selection_changes_marginals_but_preserves_odds() {
    let weights = [1.0_f64, 2.0, 3.0, 6.0];
    let mut it = OuterIteration::new(SEED.to_vec(), Relaxation::Fixed(1.0), 1e-14, CAP);
    for k in 1..=CAP {
        let x = it.input();
        let old_a = x[0] + x[1];
        let old_b = x[0] + x[2];
        let weighted: [f64; 4] = std::array::from_fn(|i| weights[i] * x[i]);
        let total = weighted.iter().sum::<f64>();
        it.observe(&weighted.map(|v| v / total));
        check_step(&it, k);

        let x = it.input();
        let expected: [f64; 4] = std::array::from_fn(|i| SEED[i] * weights[i].powi(k as i32));
        let normalizer = expected.iter().sum::<f64>();
        for i in 0..4 {
            assert_close(x[i], expected[i] / normalizer);
        }
        assert!(x[0] + x[1] < old_a);
        assert!(x[0] + x[2] < old_b);
        assert_close(x[0] * x[3] / (x[1] * x[2]), 6.0);
    }
}
