use grass_scheduler::iterative::{conjugate_gradient, LinearOperator};
use std::array::from_fn;

const N: usize = 4;
const CELLS: usize = N * N;
const COS: [f64; N] = [1.0, 0.0, -1.0, 0.0];
const SIN: [f64; N] = [0.0, 1.0, 0.0, -1.0];
const SIGN: [f64; N] = [1.0, -1.0, 1.0, -1.0];
const RESIDUAL_TOL: f64 = 1e-12;

type Scalar = [f64; CELLS];
type Velocity = [[f64; 2]; CELLS];

fn index(i: usize, j: usize) -> usize {
    i % N + N * (j % N)
}

fn field<T>(sample: impl Fn(usize, usize) -> T) -> [T; CELLS] {
    from_fn(|k| sample(k % N, k / N))
}

enum Stencil {
    Forward,
    Centered,
}

impl Stencil {
    fn gradient(&self, p: &[f64]) -> Velocity {
        field(|i, j| {
            let right = p[index(i + 1, j)];
            let up = p[index(i, j + 1)];
            match self {
                Self::Forward => [right - p[index(i, j)], up - p[index(i, j)]],
                Self::Centered => [
                    0.5 * (right - p[index(i + N - 1, j)]),
                    0.5 * (up - p[index(i, j + N - 1)]),
                ],
            }
        })
    }

    fn transpose(&self, u: &Velocity) -> Scalar {
        field(|i, j| {
            let left = u[index(i + N - 1, j)][0];
            let down = u[index(i, j + N - 1)][1];
            match self {
                Self::Forward => {
                    let [x, y] = u[index(i, j)];
                    (left - x) + (down - y)
                }
                Self::Centered => {
                    0.5 * ((left - u[index(i + 1, j)][0]) + (down - u[index(i, j + 1)][1]))
                }
            }
        })
    }
}

impl LinearOperator for Stencil {
    fn dimension(&self) -> usize {
        CELLS
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        y.copy_from_slice(&self.transpose(&self.gradient(x)));
    }
}

fn close(actual: f64, expected: f64) {
    assert!(
        actual.is_finite() && (actual - expected).abs() <= 1e-11,
        "expected {expected}, got {actual}"
    );
}

fn solve(a: &Stencil, rhs: &Scalar, q: &mut Scalar, steps: usize) {
    let report = conjugate_gradient(a, rhs, q, 8, |state| state.residual_norm <= RESIDUAL_TOL)
        .expect("CG failed on compatible periodic data");
    assert!(report.converged, "{report:?}");
    assert_eq!(report.iterations, steps);
    assert!(report.initial_residual_norm.is_finite());
    assert!(report.residual_norm.is_finite() && report.residual_norm <= RESIDUAL_TOL);
}

fn energy(u: &Velocity) -> f64 {
    u.iter().flatten().map(|x| x * x).sum()
}

#[test]
fn forward_projection_preserves_constant_gauge_and_splits_energy() {
    let a = Stencil::Forward;
    let p = field(|i, j| COS[i] + SIGN[i] * SIGN[j]);
    let v = field(|i, j| [2.0 + SIGN[j], -1.0 + COS[i]]);
    let gp = a.gradient(&p);
    let u: Velocity = from_fn(|k| [gp[k][0] + v[k][0], gp[k][1] + v[k][1]]);
    let mut q = [3.0; CELLS];
    solve(&a, &a.transpose(&u), &mut q, 2);

    let gq = a.gradient(&q);
    for k in 0..CELLS {
        close(q[k], p[k] + 3.0);
        close(u[k][0] - gq[k][0], v[k][0]);
        close(u[k][1] - gq[k][1], v[k][1]);
    }
    close(energy(&u), energy(&gq) + energy(&v));
}

#[test]
fn centered_solve_preserves_each_parity_class_mean() {
    let a = Stencil::Centered;
    let p = field(|i, j| COS[i] + SIN[j]);
    let q0 = field(|i, j| 2.0 + SIGN[i] - 3.0 * SIGN[j] + 4.0 * SIGN[i] * SIGN[j]);
    let mut rhs = [0.0; CELLS];
    a.apply(&p, &mut rhs);
    let mut q = q0;
    solve(&a, &rhs, &mut q, 1);

    for k in 0..CELLS {
        close(q[k], p[k] + q0[k]);
    }
    for i in 0..2 {
        for j in 0..2 {
            let mean = |x: &Scalar| {
                (x[index(i, j)] + x[index(i + 2, j)] + x[index(i, j + 2)] + x[index(i + 2, j + 2)])
                    / 4.0
            };
            close(mean(&q), mean(&q0));
        }
    }
}
