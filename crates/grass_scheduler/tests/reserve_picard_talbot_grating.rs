use grass_scheduler::{picard_iteration, LinearOperator};
use std::f64::consts::TAU;

const LANES: usize = 24;
const TOL: f64 = 1e-12;

struct IdentityMinusTalbot;

impl LinearOperator for IdentityMinusTalbot {
    fn dimension(&self) -> usize {
        LANES
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        y.copy_from_slice(x);
        for (j, out) in y.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            for (l, sample) in x.as_chunks::<2>().0.iter().enumerate() {
                let offset = j as i32 - l as i32;
                let (mut re, mut im) = (0.0, 0.0);
                for k in 0..12 {
                    let phase = (k * offset - k * k).rem_euclid(12);
                    let (sin, cos) = (TAU * f64::from(phase) / 12.0).sin_cos();
                    re += cos;
                    im += sin;
                }
                out[0] -= (re * sample[0] - im * sample[1]) / 12.0;
                out[1] -= (im * sample[0] + re * sample[1]) / 12.0;
            }
        }
    }
}

fn intensity(x: &[f64; LANES]) -> f64 {
    x.iter().map(|v| v * v).sum()
}

fn check(mut x: [f64; LANES], steps: usize, expected: [f64; LANES]) {
    let initial = intensity(&x);
    let report = picard_iteration(
        &IdentityMinusTalbot,
        &[0.0; LANES],
        &mut x,
        1.0,
        steps,
        |state| {
            assert!(state.residual_norm.is_finite());
            false
        },
    )
    .unwrap();
    assert_eq!(report.iterations, steps);
    assert!(!report.converged);
    assert!(report.initial_residual_norm.is_finite() && report.residual_norm.is_finite());

    for (lane, (&actual, &want)) in x.iter().zip(&expected).enumerate() {
        assert!(
            actual.is_finite() && (actual - want).abs() <= TOL,
            "lane {lane}: expected {want}, got {actual}"
        );
    }
    let drift = (intensity(&x) - initial).abs();
    assert!(drift <= TOL, "intensity drift: {drift}");
}

#[test]
fn two_steps_split_impulse_into_three_images() {
    let mut x = [0.0; LANES];
    x[0] = 1.0;

    // In z^(kj-2k²), pairing k with k+6 kills odd j. Within the six
    // residues, k+3 cancels k unless j = 2 mod 4, leaving k=0,1,2 with weight 1/3.
    let mut expected = [0.0; LANES];
    let h = 1.0 / 3.0_f64.sqrt();
    for j in [2, 10] {
        expected[2 * j] = 0.5;
        expected[2 * j + 1] = -h / 2.0;
    }
    expected[2 * 6 + 1] = h;
    check(x, 2, expected);
}

#[test]
fn three_steps_cancel_site_one_and_reinforce_site_seven() {
    let mut x = [0.0; LANES];
    x[2] = 1.0;
    x[2 * 7 + 1] = 1.0;

    // z^(-3k²) is 1 for even k and -i for odd k. S6 has multiplier (-1)^k,
    // so T³ = (I + S6)/2 - i(I - S6)/2.
    let mut expected = [0.0; LANES];
    expected[2 * 7] = 1.0;
    expected[2 * 7 + 1] = 1.0;
    check(x, 3, expected);
}
