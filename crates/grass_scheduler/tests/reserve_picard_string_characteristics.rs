use grass_scheduler::iterative::{picard_iteration, LinearOperator};
use std::f64::consts::FRAC_PI_2;

const N: usize = 12;
type State = [f64; 2 * N];

struct IdentityMinusStep {
    r: f64,
}

impl LinearOperator for IdentityMinusStep {
    fn dimension(&self) -> usize {
        2 * N
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        let (u, v) = x.split_at(N);
        for j in 0..N {
            let lap = u[(j + N - 1) % N] - 2.0 * u[j] + u[(j + 1) % N];
            let next = 2.0 * u[j] - v[j] + self.r * self.r * lap;
            y[j] = u[j] - next;
            y[N + j] = v[j] - u[j];
        }
    }
}

fn advance(mut x: State, r: f64, steps: usize) -> State {
    let report = picard_iteration(
        &IdentityMinusStep { r },
        &[0.0; 2 * N],
        &mut x,
        1.0,
        steps + 1,
        |s| s.iteration == steps,
    )
    .expect("matched string dimensions");
    assert!(report.converged, "{report:?}");
    assert_eq!(report.iterations, steps);
    assert!(report.initial_residual_norm.is_finite() && report.initial_residual_norm > 0.0);
    assert!(report.residual_norm.is_finite());
    x
}

fn pair(n: i32, wave: impl Fn(i32, i32) -> f64) -> State {
    std::array::from_fn(|i| wave((i % N) as i32, n - (i / N) as i32))
}

#[test]
fn unit_courant_translates_both_characteristics_exactly() {
    const F: [i32; N] = [3, -2, 0, 1, 5, -3, 2, 0, -1, 4, 1, -4];
    const G: [i32; N] = [-1, 4, 2, -5, 0, 1, 3, -2, 2, 1, -3, 0];
    let site = |k: i32| k.rem_euclid(N as i32) as usize;
    let wave = |j, n| f64::from(F[site(j - n)] + G[site(j + n)]);
    let initial = pair(0, wave);
    for steps in [1, 5, 12, 25] {
        assert_eq!(
            advance(initial, 1.0, steps),
            pair(steps as i32, wave),
            "step {steps}"
        );
    }
}

fn energy(x: &State, r: f64) -> f64 {
    let (u, v) = x.split_at(N);
    (0..N)
        .map(|j| {
            let right = (j + 1) % N;
            (u[j] - v[j]).powi(2) + r * r * (u[right] - u[j]) * (v[right] - v[j])
        })
        .sum()
}

#[test]
fn half_courant_standing_mode_follows_dispersion_and_conserves_energy() {
    let r: f64 = 0.5;
    let theta = (1.0 - r * r).acos();
    let wave = |j: i32, n: i32| (FRAC_PI_2 * f64::from(j)).cos() * (theta * f64::from(n)).cos();
    let initial = pair(0, wave);
    let e0 = energy(&initial, r);
    for steps in [2, 7, 19] {
        let actual = advance(initial, r, steps);
        let expected = pair(steps as i32, wave);
        for i in 0..2 * N {
            assert!(
                (actual[i] - expected[i]).abs() <= 1e-12,
                "step {steps}, index {i}: {} vs {}",
                actual[i],
                expected[i]
            );
        }
        let drift = energy(&actual, r) - e0;
        assert!(drift.abs() <= 1e-11, "step {steps}, energy drift {drift}");
    }
}
