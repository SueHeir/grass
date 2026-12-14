//! Finite-cap shift identities for a five-point diagonal spectrum.

use grass_scheduler::iterative::{conjugate_gradient, LinearOperator};

type Vector = [f64; 5];
const DIAG: Vector = [1.0, 2.0, 3.0, 4.0, 5.0];
const B: Vector = [1.0; 5];
const SHIFTS: [f64; 3] = [0.0, 1.0, 3.0];
const TOL: f64 = 1e-12;

struct ShiftedDiagonal(f64);

impl LinearOperator for ShiftedDiagonal {
    fn dimension(&self) -> usize {
        DIAG.len()
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        for (i, d) in DIAG.iter().enumerate() {
            y[i] = (d + self.0) * x[i];
        }
    }
}

fn dot(x: &Vector, y: &Vector) -> f64 {
    x.iter().zip(y).map(|(a, b)| a * b).sum()
}

fn solve(k: usize, s: f64) -> (Vector, Vector) {
    let mut x = [0.0; 5];
    let report = conjugate_gradient(&ShiftedDiagonal(s), &B, &mut x, k, |_| false)
        .expect("shifted diagonal is positive definite");
    assert_eq!(report.iterations, k);
    assert!(!report.converged);
    assert!(x.iter().all(|v| v.is_finite()));
    let r = std::array::from_fn(|i| B[i] - (DIAG[i] + s) * x[i]);
    let norm = dot(&r, &r).sqrt();
    assert!(norm.is_finite() && norm > TOL, "k={k}, s={s}: {norm}");
    assert!((report.initial_residual_norm - dot(&B, &B).sqrt()).abs() <= TOL);
    assert!(
        (report.residual_norm - norm).abs() <= TOL,
        "k={k}, s={s}: {report:?}, recomputed={norm}"
    );
    (x, r)
}

fn determinant(k: usize, s: f64) -> f64 {
    let mut sum = 0.0;
    for mask in 0_u32..(1 << DIAG.len()) {
        if mask.count_ones() as usize != k {
            continue;
        }
        let mut term = 1.0;
        for (j, &d) in DIAG.iter().enumerate() {
            if mask & (1 << j) == 0 {
                continue;
            }
            term *= d + s;
            for (i, &a) in DIAG[..j].iter().enumerate() {
                if mask & (1 << i) != 0 {
                    term *= (d - a).powi(2);
                }
            }
        }
        sum += term;
    }
    sum
}

#[test]
fn shifted_residuals_scale_by_gram_determinant_ratio() {
    for k in [2, 3, 4] {
        let (_, r0) = solve(k, 0.0);
        let d0 = determinant(k, 0.0);
        for &s in &SHIFTS[1..] {
            let (_, r) = solve(k, s);
            let ratio = d0 / determinant(k, s);
            for (i, (&actual, base)) in r.iter().zip(r0).enumerate() {
                let expected = base * ratio;
                assert!(
                    (actual - expected).abs() <= TOL,
                    "k={k}, s={s}, i={i}: {actual} vs {expected}"
                );
            }
        }
    }
}

#[test]
fn finite_cap_resolvent_is_strictly_decreasing_and_obeys_shift_identity() {
    for k in [2, 3, 4] {
        let solutions = SHIFTS.map(|s| (s, solve(k, s).0));
        for (i, (s, xs)) in solutions.iter().enumerate() {
            for (t, xt) in &solutions[i + 1..] {
                assert!(dot(&B, xs) > dot(&B, xt), "k={k}, s={s}, t={t}");
                let difference = std::array::from_fn(|j| xs[j] - xt[j]);
                let lhs = dot(&B, &difference);
                let rhs = (t - s) * dot(xs, xt);
                assert!(
                    (lhs - rhs).abs() <= TOL,
                    "k={k}, s={s}, t={t}: {lhs} vs {rhs}"
                );
            }
        }
    }
}
