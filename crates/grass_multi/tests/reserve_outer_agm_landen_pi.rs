use grass_multi::{OuterIteration, Relaxation};
use std::f64::consts::{FRAC_1_SQRT_2, FRAC_PI_2, PI};

const TOL: f64 = 1e-13;

fn integral(a: f64, b: f64) -> f64 {
    let width = FRAC_PI_2 / 256.0;
    (0..256)
        .map(|i| {
            let angle = (f64::from(i) + 0.5) * width;
            width / (a * angle.cos()).hypot(b * angle.sin())
        })
        .sum()
}

fn check_progress(iter: &OuterIteration, observation: u32, first: u32) {
    assert_eq!(iter.iters(), observation);
    assert!(iter.residual_norm().is_finite());
    assert_eq!(iter.residual_norm() <= TOL, observation == first);
    assert_eq!(iter.converged(), observation == first);
    assert_eq!(iter.done(), iter.converged());
}

#[test]
fn half_relaxation_preserves_landen_integral() {
    let seed = integral(1.0, 0.25);
    let mean = PI / (2.0 * seed);
    let mut iter = OuterIteration::new(vec![1.0, 0.25], Relaxation::Fixed(0.5), TOL, 8);

    for observation in 1..=6 {
        let [a, b]: [f64; 2] = iter.input().try_into().unwrap();
        let [x, y]: [f64; 2] = iter
            .observe(&[b, 2.0 * (a * b).sqrt() - b])
            .try_into()
            .unwrap();
        assert!(x.is_finite() && y.is_finite());
        assert!((integral(x, y) - seed).abs() <= TOL);
        let step = (x - a).hypot(y - b);
        assert!((iter.residual_norm() - 2.0 * step).abs() <= TOL);
        check_progress(&iter, observation, 6);
    }
    for &value in iter.input() {
        assert!((value - mean).abs() <= TOL);
    }
}

#[test]
fn brent_salamin_reaches_pi_before_residual_convergence() {
    let mut iter = OuterIteration::new(
        vec![1.0, FRAC_1_SQRT_2, 0.25],
        Relaxation::Fixed(1.0),
        TOL,
        8,
    );

    for n in 0..5 {
        let [a, b, t]: [f64; 3] = iter.input().try_into().unwrap();
        let c = (a + b) / 2.0;
        let [x, y, z]: [f64; 3] = iter
            .observe(&[
                c,
                (a * b).sqrt(),
                t - f64::from(1_u32 << n) * (a - c).powi(2),
            ])
            .try_into()
            .unwrap();
        assert!(x.is_finite() && y.is_finite() && z.is_finite());
        let error = ((x + y).powi(2) / (4.0 * z) - PI).abs();
        match n {
            0 => assert!(1e-3 < error && error < 1.1e-3, "{error:e}"),
            1 => assert!(7e-9 < error && error < 8e-9, "{error:e}"),
            _ => assert!(error <= TOL, "{error:e}"),
        }
        check_progress(&iter, n + 1, 5);
    }
}
