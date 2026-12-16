use grass_scheduler::iterative::{conjugate_gradient, LinearOperator};

type Vector = [f64; 4];
const Q: [Vector; 4] = [
    [0.5, 0.5, 0.5, 0.5],
    [0.5, -0.5, 0.5, -0.5],
    [0.5, 0.5, -0.5, -0.5],
    [0.5, -0.5, -0.5, 0.5],
];
const R: Vector = [1.0, 2.0, 0.5, 1.0];
const TOL: f64 = 1e-12;

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(u, v)| u * v).sum()
}

fn close(actual: f64, expected: f64) {
    assert!(
        actual.is_finite() && (actual - expected).abs() <= TOL,
        "got {actual}, expected {expected}"
    );
}

struct Profile {
    r: Vector,
    e: Vector,
}

impl LinearOperator for Profile {
    fn dimension(&self) -> usize {
        4
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        y.fill(0.0);
        // Sum D[i] times the outer product of column i of QL with itself.
        for (i, mut column) in Q.into_iter().enumerate() {
            if i < 3 {
                for (v, next) in column.iter_mut().zip(Q[i + 1]) {
                    *v -= self.r[i + 1] / self.r[i] * next;
                }
            }
            let d = self.r[i].powi(2) / self.e[i];
            let scale = d * dot(&column, x);
            for (v, c) in y.iter_mut().zip(column) {
                *v += scale * c;
            }
        }
    }
}

impl Profile {
    fn coordinate(&self, i: usize, k: usize) -> f64 {
        if i < k {
            self.e[i..k].iter().sum::<f64>() / self.r[i]
        } else {
            0.0
        }
    }

    fn checked_run(&self, k: usize) -> (Vector, Vec<f64>) {
        let mut x = [0.0; 4];
        let mut norms = Vec::new();
        let report = conjugate_gradient(self, &Q[0], &mut x, k, |state| {
            assert_eq!(state.iteration, norms.len());
            close(state.initial_residual_norm, self.r[0]);
            norms.push(state.residual_norm);
            state.residual_norm <= TOL
        })
        .expect("positive definite profile");

        assert_eq!(report.iterations, k);
        assert_eq!(report.converged, k == 4);
        assert_eq!(norms.len(), k + 1);
        let history = [self.r[0], self.r[1], self.r[2], self.r[3], 0.0];
        for (&norm, expected) in norms.iter().zip(history) {
            close(norm, expected);
        }
        close(report.initial_residual_norm, history[0]);
        close(report.residual_norm, history[k]);

        let mut ax = [0.0; 4];
        self.apply(&x, &mut ax);
        for i in 0..4 {
            close(dot(&Q[i], &x), self.coordinate(i, k));
            let residual = if k < 4 { self.r[k] * Q[k][i] } else { 0.0 };
            close(Q[0][i] - ax[i], residual);
        }
        (x, norms)
    }

    fn squared_energy_error(&self, x: Vector) -> f64 {
        let full = Q.map(|row| (0..4).map(|i| row[i] * self.coordinate(i, 4)).sum::<f64>());
        let error: Vector = std::array::from_fn(|i| full[i] - x[i]);
        let mut applied = [0.0; 4];
        self.apply(&error, &mut applied);
        dot(&error, &applied)
    }
}

#[test]
fn opposite_residual_surges_preserve_rhs_projection() {
    let early = Profile { r: R, e: [1.0; 4] };
    let late = Profile {
        r: [1.0, 0.5, 2.0, 1.0],
        e: [1.0; 4],
    };
    for k in 1..=4 {
        let (x, _) = early.checked_run(k);
        let (y, _) = late.checked_run(k);
        close(dot(&Q[0], &x), k as f64);
        close(dot(&Q[0], &y), k as f64);
        close(dot(&Q[0], &x), dot(&Q[0], &y));
    }
}

#[test]
fn matching_residual_histories_allow_different_energy_errors() {
    let uniform = Profile { r: R, e: [1.0; 4] };
    let heavy_tail = Profile {
        r: R,
        e: [1.0, 1.0, 1.0, 8.0],
    };
    for k in 1..=4 {
        let (x, norms) = uniform.checked_run(k);
        let (y, others) = heavy_tail.checked_run(k);
        for (a, b) in norms.into_iter().zip(others) {
            close(a, b);
        }
        if k <= 3 {
            for (a, b) in x.into_iter().zip(y) {
                close(a, b);
            }
        }
        if k == 3 {
            close(uniform.squared_energy_error(x), 1.0);
            close(heavy_tail.squared_energy_error(y), 8.0);
        }
    }
}
