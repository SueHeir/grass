use grass_multi::{OuterIteration, Relaxation};

fn observe_balance(it: &mut OuterIteration, d: f64) -> f64 {
    let x = it.input()[0];
    let output = d * x.exp();
    let residual = output - x;
    assert!(output.is_finite() && residual.is_finite());
    it.observe(&[output]);
    assert!(it.input()[0].is_finite() && it.omega().is_finite());
    assert!(it.residual_norm().is_finite());
    residual
}

#[test]
fn aitken_reaches_both_subcritical_semenov_branches() {
    let d = 0.25;
    let tol = 1e-11;
    let cap = 16;
    for (seed, mut lo, mut hi, increasing) in [(0.0, 0.0_f64, 1.0, true), (3.0, 1.0, 4.0, false)] {
        for _ in 0..50 {
            let mid = (lo + hi) * 0.5;
            if (mid * (-mid).exp() < d) == increasing {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let root = (lo + hi) * 0.5;
        let mut it = OuterIteration::new(vec![seed], Relaxation::Aitken { omega0: 1.0 }, tol, cap);
        for step in 1..=cap {
            let raw = observe_balance(&mut it, d);
            if !increasing && step == 2 {
                assert!(it.omega() < 0.0);
            }
            if it.done() {
                assert!(raw.abs() <= tol && it.residual_norm() <= tol);
                break;
            }
        }
        assert!(it.done() && it.converged());
        assert!(
            (it.input()[0] - root).abs() <= 1e-10,
            "seed {seed}: expected {root}, got {}",
            it.input()[0]
        );
    }
}

#[test]
fn picard_accepts_critical_balance_but_caps_supercritical_growth() {
    let tol = 1e-12;
    let cap = 12;
    let start = || OuterIteration::new(vec![1.0], Relaxation::Fixed(1.0), tol, cap);
    let mut critical = start();
    let raw = observe_balance(&mut critical, (-1.0_f64).exp());
    assert_eq!(critical.iters(), 1);
    assert!(critical.done() && critical.converged());
    assert!(raw.abs() <= tol && critical.residual_norm() <= tol);
    assert!((critical.input()[0] - 1.0).abs() <= tol);

    let mut supercritical = start();
    let d = 3.0_f64 / 8.0;
    let minimum = 1.0 + d.ln();
    assert!(minimum > 0.0);
    assert!(!supercritical.done());
    for step in 1..=cap {
        let x = supercritical.input()[0];
        let raw = observe_balance(&mut supercritical, d);
        assert!(raw >= minimum - 1e-14, "step {step}: residual {raw}");
        assert!(supercritical.residual_norm() >= minimum - 1e-14);
        assert!(supercritical.input()[0] > x);
        assert!(!supercritical.converged());
        assert_eq!(supercritical.iters(), step);
        assert_eq!(supercritical.done(), step == cap);
    }
    assert!((supercritical.input()[0] - 1.502076884899923).abs() <= 1e-12);
}
