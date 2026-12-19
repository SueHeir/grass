use grass_scheduler::iterative::{picard_iteration, LinearOperator};
use std::f64::consts::{FRAC_1_SQRT_2, PI, TAU};

type Spinor = [f64; 4];
type Direction = [f64; 3];

struct IdentityMinusLoop<'a>(&'a [Direction]);

impl LinearOperator for IdentityMinusLoop<'_> {
    fn dimension(&self) -> usize {
        4
    }

    fn apply(&self, input: &[f64], output: &mut [f64]) {
        let mut spinor: Spinor = input.try_into().unwrap();
        for &[x, y, z] in self.0 {
            let [ur, ui, lr, li] = spinor;
            spinor = [
                ((1.0 + z) * ur + x * lr + y * li) / 2.0,
                ((1.0 + z) * ui + x * li - y * lr) / 2.0,
                (x * ur - y * ui + (1.0 - z) * lr) / 2.0,
                (x * ui + y * ur + (1.0 - z) * li) / 2.0,
            ];
        }
        for i in 0..4 {
            output[i] = input[i] - spinor[i];
        }
    }
}

fn evolve(path: &[Direction], mut state: Spinor, circuits: usize) -> Spinor {
    let report = picard_iteration(
        &IdentityMinusLoop(path),
        &[0.0; 4],
        &mut state,
        1.0,
        circuits,
        |s| s.iteration == circuits,
    )
    .unwrap();
    assert!(report.converged);
    assert_eq!(report.iterations, circuits);
    assert!(report.initial_residual_norm.is_finite() && report.residual_norm.is_finite());
    assert!(state.iter().all(|v| v.is_finite()));
    state
}

fn check(actual: f64, expected: f64) {
    assert!(
        actual.is_finite() && (actual - expected).abs() <= 1e-12,
        "got {actual}, expected {expected}"
    );
}

#[test]
fn reversing_triangle_conjugates_upper_amplitude() {
    let z = [0.0, 0.0, 1.0];
    let b = [3.0 / 5.0, 0.0, 4.0 / 5.0];
    let c = [0.0, 4.0 / 5.0, 3.0 / 5.0];
    let start = [1.0, 0.0, 0.0, 0.0];
    // For +z, b.c = b_z c_z and z.(b cross c) = b_x c_y.
    let real = (1.0 + b[2] + b[2] * c[2] + c[2]) / 4.0;
    let imag = -b[0] * c[1] / 4.0;
    let (mut re, mut im) = (1.0, 0.0);
    for k in 1..=3 {
        (re, im) = (re * real - im * imag, re * imag + im * real);
        let forward = evolve(&[b, c, z], start, k);
        let reverse = evolve(&[c, b, z], start, k);
        check(forward[0], re);
        check(forward[1], im);
        check(reverse[0], re);
        check(reverse[1], -im);
    }
}

#[test]
fn equatorial_loop_flips_sign_and_attenuates_norm() {
    let start = [FRAC_1_SQRT_2, 0.0, FRAC_1_SQRT_2, 0.0];
    for n in [4, 8, 16] {
        let path: Vec<_> = (1..=n)
            .map(|j| {
                let angle = TAU * f64::from(j) / f64::from(n);
                [angle.cos(), angle.sin(), 0.0]
            })
            .collect();
        let cosine = (PI / f64::from(n)).cos();
        let once = evolve(&path, start, 1);
        check((once[0] + once[2]) * FRAC_1_SQRT_2, -cosine.powi(n));
        check((once[1] + once[3]) * FRAC_1_SQRT_2, 0.0);
        let twice = evolve(&path, start, 2);
        check(twice.iter().map(|v| v * v).sum(), cosine.powi(4 * n));
    }
}
