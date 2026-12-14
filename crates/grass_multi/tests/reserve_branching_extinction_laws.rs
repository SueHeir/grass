use grass_multi::{OuterIteration, Relaxation};

fn advance(iteration: &mut OuterIteration, m: f64) -> f64 {
    let q = iteration.input()[0];
    iteration.observe(&[1.0 / (1.0 + m * (1.0 - q))])[0]
}

fn assert_close(actual: f64, expected: f64, n: i32) {
    assert!(
        (actual - expected).abs() <= 2e-13,
        "generation {n}: expected {expected}, got {actual}"
    );
}

#[test]
fn critical_extinction_and_raw_residual_first_meet_tolerance_at_ten() {
    let mut critical = OuterIteration::new(vec![0.0], Relaxation::Fixed(1.0), 0.01, 20);
    for n in 1..=10 {
        let q = advance(&mut critical, 1.0);
        let k = f64::from(n);
        assert_close(q, k / (k + 1.0), n);
        assert_close(critical.residual_norm(), 1.0 / (k * (k + 1.0)), n);
        assert_eq!(critical.converged(), n == 10, "generation {n}");
    }
}

#[test]
fn supercritical_survival_and_extinction_conditioned_duality() {
    let mut supercritical = OuterIteration::new(vec![0.0], Relaxation::Fixed(1.0), 0.0, 20);
    let mut conditioned = OuterIteration::new(vec![0.0], Relaxation::Fixed(1.0), 0.0, 20);
    for n in 1..=20 {
        let q = advance(&mut supercritical, 2.0);
        let dual_q = advance(&mut conditioned, 0.5);
        assert_close(1.0 - q, 1.0 / (2.0 - 2.0_f64.powi(-n)), n);
        assert_close(2.0 * q, dual_q, n);
    }
}
