use grass_scheduler::iterative::{conjugate_gradient, LinearOperator};

const N: usize = 9;
const TOL: f64 = 1e-12;

struct DirichletPath;

impl LinearOperator for DirichletPath {
    fn dimension(&self) -> usize {
        N
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        for i in 0..N {
            y[i] = 2.0 * x[i];
            if i > 0 {
                y[i] -= x[i - 1];
            }
            if i + 1 < N {
                y[i] -= x[i + 1];
            }
        }
    }
}

#[track_caller]
fn check_cap(
    source: usize,
    k: usize,
    expected_x: [f64; N],
    expected_r: [f64; N],
    expected_norm: f64,
    converged: bool,
) {
    let mut b = [0.0; N];
    b[source] = 1.0;
    let mut x = [0.0; N];
    let report = conjugate_gradient(&DirichletPath, &b, &mut x, k, |state| {
        state.residual_norm < TOL
    })
    .expect("CG on the Dirichlet path");

    assert_eq!(report.iterations, k, "cap {k}");
    assert_eq!(report.converged, converged, "cap {k}");
    assert!(
        (report.initial_residual_norm - 1.0).abs() <= TOL,
        "cap {k}: {report:?}"
    );

    let mut padded = [0.0; N + 2];
    padded[1..=N].copy_from_slice(&x);
    let mut sum_sq = 0.0;
    for (i, w) in padded.windows(3).enumerate() {
        let r = b[i] + (w[0] - w[1]) + (w[2] - w[1]);
        assert!(
            x[i].is_finite() && (x[i] - expected_x[i]).abs() <= TOL,
            "cap {k}: x[{i}] = {}, expected {}",
            x[i],
            expected_x[i]
        );
        assert!(
            r.is_finite() && (r - expected_r[i]).abs() <= TOL,
            "cap {k}: r[{i}] = {r}, expected {}",
            expected_r[i]
        );
        sum_sq += r * r;
    }
    let norm = sum_sq.sqrt();
    assert!(
        (norm - expected_norm).abs() <= TOL,
        "cap {k}: norm {norm}, expected {expected_norm}"
    );
    assert!(
        (report.residual_norm - expected_norm).abs() <= TOL,
        "cap {k}: {report:?}, expected norm {expected_norm}"
    );
    assert!(
        (report.residual_norm - norm).abs() <= TOL,
        "cap {k}: {report:?}, recomputed norm {norm}"
    );
}

#[test]
fn endpoint_impulse_advances_one_node_per_step() {
    for k in 1..=N {
        let denominator = (k + 1) as f64;
        let x = std::array::from_fn(|i| k.saturating_sub(i) as f64 / denominator);
        let mut r = [0.0; N];
        let norm = if k < N {
            r[k] = 1.0 / denominator;
            r[k]
        } else {
            0.0
        };
        check_cap(0, k, x, r, norm, k == N);
    }
}

#[test]
fn center_impulse_has_two_fronts_and_a_residual_norm_plateau() {
    for k in 1_usize..=5 {
        let x = std::array::from_fn(|i| k.saturating_sub(i.abs_diff(4)) as f64 / 2.0);
        let mut r = [0.0; N];
        let norm = if k < 5 {
            r[4 - k] = 0.5;
            r[4 + k] = 0.5;
            std::f64::consts::FRAC_1_SQRT_2
        } else {
            0.0
        };
        check_cap(4, k, x, r, norm, k == 5);
    }
}
