use grass_multi::{OuterIteration, Relaxation};

fn offspring(x: &[f64], alpha: f64) -> [f64; 5] {
    let mut gametes = [0.0; 3];
    for (k, &frequency) in x.iter().enumerate() {
        for i in 0..4 {
            let allele = usize::from(i < k);
            gametes[2 * allele] += frequency * alpha / 4.0;
            for j in i + 1..4 {
                gametes[allele + usize::from(j < k)] += frequency * (1.0 - alpha) / 6.0;
            }
        }
    }

    let mut raw = [0.0; 5];
    for (i, &p) in gametes.iter().enumerate() {
        for (j, &q) in gametes.iter().enumerate() {
            raw[i + j] += p * q;
        }
    }
    raw
}

#[track_caller]
fn close(actual: f64, expected: f64) {
    let error = (actual - expected).abs();
    assert!(
        error.is_finite() && error <= 1e-12,
        "expected {expected}, got {actual}"
    );
}

fn check_state(x: &[f64], allele_frequency: f64) {
    assert_eq!(x.len(), 5);
    assert!(x.iter().all(|&p| p.is_finite() && p >= 0.0));
    close(x.iter().sum(), 1.0);
    let dosage: f64 = x.iter().enumerate().map(|(k, p)| k as f64 * p).sum();
    close(dosage / 4.0, allele_frequency);
}

#[test]
fn duplex_first_offspring_and_raw_residual() {
    let mut outer = OuterIteration::new(
        vec![0.0, 0.0, 1.0, 0.0, 0.0],
        Relaxation::Fixed(1.0),
        0.0,
        1,
    );
    let raw = offspring(outer.input(), 0.0);
    let x = outer.observe(&raw);
    check_state(x, 0.5);
    for (&p, count) in x.iter().zip([1.0, 8.0, 18.0, 8.0, 1.0]) {
        close(p, count / 36.0);
    }
    close(outer.residual_norm(), 454.0_f64.sqrt() / 36.0);
}

#[test]
fn simplex_half_relaxation_preserves_gamete_memory_until_cap() {
    for alpha in [0.0_f64, 1.0 / 6.0] {
        let mut outer = OuterIteration::new(
            vec![0.0, 1.0, 0.0, 0.0, 0.0],
            Relaxation::Fixed(0.5),
            0.0,
            12,
        );
        let r = (1.0 - alpha) / 3.0;
        let equilibrium = (1.0 - alpha) / (4.0 * (1.0 - r));
        let initial = (1.0 - alpha) / 2.0;
        assert!(!outer.done());
        for t in 1..=12 {
            let raw = offspring(outer.input(), alpha);
            let x = outer.observe(&raw);
            check_state(x, 0.25);
            let mixed_pairs: f64 = x
                .iter()
                .enumerate()
                .map(|(k, p)| p * (k * (4 - k)) as f64)
                .sum();
            let h = (1.0 - alpha) * mixed_pairs / 6.0;
            close(
                h,
                equilibrium + (initial - equilibrium) * ((1.0 + r) / 2.0).powi(t),
            );
            assert!(!outer.converged(), "alpha={alpha}, t={t}");
            assert_eq!(outer.done(), t == 12, "alpha={alpha}, t={t}");
        }
    }
}
