use grass_multi::{OuterIteration, Relaxation};

fn check_step(
    it: &mut OuterIteration,
    k: u32,
    raw: [f64; 2],
    expected: [f64; 2],
    omega: f64,
    norm: f64,
) {
    let close = |name: &str, actual: f64, target: f64| {
        assert!(
            actual.is_finite() && (actual - target).abs() <= 1e-12,
            "k={k}: {name} was {actual}, expected {target}"
        );
    };
    let next = it.observe(&raw);
    assert_eq!(next.len(), 2);
    close("x", next[0], expected[0]);
    close("y", next[1], expected[1]);
    close("omega", it.omega(), omega);
    close("residual norm", it.residual_norm(), norm);
    assert_eq!(it.iters(), k);
    assert!(!it.converged(), "k={k}");
    assert_eq!(it.done(), k == 6, "k={k}");
}

#[test]
fn doubled_quarter_turn_selects_one_fifth() {
    let mut it = OuterIteration::new(vec![1.0, 0.0], Relaxation::Aitken { omega0: 1.0 }, 1e-12, 6);
    let points = [
        [0.0, 2.0],
        [-0.8, 1.6],
        [-1.28, 0.96],
        [-1.408, 0.256],
        [-1.2288, -0.3584],
        [-0.83968, -0.77824],
    ];
    let root5 = 5.0_f64.sqrt();
    for (k, expected) in (1..=6).zip(points) {
        let (x, y) = (it.input()[0], it.input()[1]);
        let raw = [-2.0 * y, 2.0 * x];
        let omega = if k == 1 { 1.0 } else { 1.0 / 5.0 };
        let norm = if k == 1 {
            root5
        } else {
            2.0 * root5 * (2.0 / root5).powi(k as i32 - 2)
        };
        check_step(&mut it, k, raw, expected, omega, norm);
    }
}

#[test]
fn perpendicular_residual_change_stalls_without_convergence() {
    let mut it = OuterIteration::new(vec![1.0, 0.0], Relaxation::Aitken { omega0: 1.0 }, 1e-12, 6);
    for k in 1..=6 {
        let (x, y) = (it.input()[0], it.input()[1]);
        let raw = [x - y, y + x];
        let omega = if k == 1 { 1.0 } else { 0.0 };
        let norm = if k == 1 { 1.0 } else { 2.0_f64.sqrt() };
        check_step(&mut it, k, raw, [1.0, 1.0], omega, norm);
    }
}
