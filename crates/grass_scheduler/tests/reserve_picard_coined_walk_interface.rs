use grass_scheduler::iterative::{picard_iteration, LinearOperator};
use std::f64::consts::FRAC_1_SQRT_2;

const TOL: f64 = 1e-12;

struct IdentityMinusWalk {
    sites: usize,
    coin: fn(usize, f64, f64) -> (f64, f64),
}

impl LinearOperator for IdentityMinusWalk {
    fn dimension(&self) -> usize {
        2 * self.sites
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        y.copy_from_slice(x);
        for (i, pair) in x.as_chunks::<2>().0.iter().enumerate() {
            let (left, right) = (self.coin)(i, pair[0], pair[1]);
            if i > 0 {
                y[2 * (i - 1)] -= left;
            }
            if i + 1 < self.sites {
                y[2 * (i + 1) + 1] -= right;
            }
        }
    }
}

fn evolve(operator: &IdentityMinusWalk, input: &[f64], cap: usize) -> Vec<f64> {
    let mut x = input.to_vec();
    let rhs = vec![0.0; input.len()];
    let report = picard_iteration(operator, &rhs, &mut x, 1.0, cap, |state| {
        assert!(state.residual_norm.is_finite());
        false
    })
    .expect("matching walk dimensions");
    assert_eq!(report.iterations, cap);
    assert!(!report.converged);
    assert!(report.initial_residual_norm.is_finite());
    assert!(report.residual_norm.is_finite());
    x
}

fn catalan(n: usize) -> usize {
    let central = (1..=n).fold(1, |binom, i| binom * (n + i) / i);
    central / (n + 1)
}

#[test]
fn absorbing_walk_has_catalan_exits_and_conserves_total_probability() {
    let operator = IdentityMinusWalk {
        sites: 25,
        coin: |_, l, r| ((l + r) * FRAC_1_SQRT_2, (l - r) * FRAC_1_SQRT_2),
    };
    let mut input = vec![0.0; operator.dimension()];
    input[1] = 1.0;
    let mut escaped = 0.0;
    for t in 1..=24 {
        let before = evolve(&operator, &input, t - 1);
        let outgoing = (before[0] + before[1]) * FRAC_1_SQRT_2;
        let expected = if t == 1 {
            FRAC_1_SQRT_2
        } else if t % 4 == 3 {
            let k = (t + 1) / 4;
            let sign = if k % 2 == 0 { 1.0 } else { -1.0 };
            sign * catalan(k - 1) as f64 * 2.0_f64.powf(-0.5 * t as f64)
        } else {
            0.0
        };
        assert!(
            (outgoing - expected).abs() <= TOL,
            "step {t}: {outgoing} vs {expected}"
        );
        escaped += outgoing * outgoing;
        let after = evolve(&operator, &input, t);
        let surviving: f64 = after.iter().map(|a| a * a).sum();
        assert!(
            (escaped + surviving - 1.0).abs() <= TOL,
            "step {t}: escaped {escaped}, surviving {surviving}"
        );
    }
}

#[test]
fn interface_modes_are_stationary_and_sign_reversing_after_nine_steps() {
    const RADIUS: i32 = 64;
    const STEPS: usize = 9;
    let operator = IdentityMinusWalk {
        sites: (2 * RADIUS + 1) as usize,
        coin: |i, l, r| {
            let s = if i <= RADIUS as usize { 0.6 } else { -0.6 };
            (0.8 * l - s * r, s * l + 0.8 * r)
        },
    };

    // Zero exterior omits incoming magnitudes 2^-64 and 2^-65 per step.
    // Rotation preserves the norm and truncation cannot increase it.
    let tail_bound = STEPS as f64 * 2.0_f64.powi(-RADIUS).hypot(2.0_f64.powi(-RADIUS - 1));
    assert!(tail_bound < TOL);

    for staggered in [false, true] {
        let mut input = Vec::with_capacity(operator.dimension());
        for j in -RADIUS..=RADIUS {
            let phase = if staggered && j % 2 != 0 { -1.0 } else { 1.0 };
            input.push(phase * 2.0_f64.powi(-j.abs()));
            input.push(phase * 2.0_f64.powi(-(j - 1).abs()));
        }
        let after = evolve(&operator, &input, STEPS);
        for (i, (&actual, &initial)) in after.iter().zip(&input).enumerate() {
            let expected = if staggered { -initial } else { initial };
            assert!(
                (actual - expected).abs() <= TOL,
                "staggered={staggered}, component {i}: {actual} vs {expected}"
            );
        }
    }
}
