use grass_scheduler::iterative::{conjugate_gradient, LinearOperator};

const V: [f64; 4] = [1.0, -1.0, 1.0, -1.0];
const TOL: f64 = 1e-14;

struct RankOneShift {
    scale: f64,
}

impl LinearOperator for RankOneShift {
    fn dimension(&self) -> usize {
        V.len()
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        let vx: f64 = V.iter().zip(x).map(|(v, xi)| v * xi).sum();
        for i in 0..V.len() {
            y[i] = self.scale * (2.0 * x[i] + V[i] * vx);
        }
    }
}

#[test]
fn orthogonal_rhs_solves_in_one_step() {
    let b = [1.0, 2.0, 3.0, 2.0];
    let mut x = [0.0; 4];
    let report = conjugate_gradient(&RankOneShift { scale: 1.0 }, &b, &mut x, 1, |state| {
        state.relative_residual() <= TOL
    })
    .unwrap();

    assert!(report.converged);
    assert_eq!(report.iterations, 1);
    assert_eq!(x, b.map(|bi| bi / 2.0));
}

#[test]
fn mixed_rhs_solves_in_two_steps_with_scale_invariant_first_relative_residual() {
    let b = [2.0, 0.0, 0.0, 0.0];
    let parallel = V.map(|vi| vi / 2.0);
    let solve = |scale: f64| {
        let rhs = b.map(|bi| scale * bi);
        let mut x = [0.0; 4];
        let mut first = None;
        let report = conjugate_gradient(&RankOneShift { scale }, &rhs, &mut x, 2, |state| {
            if state.iteration == 1 {
                first = Some(state.relative_residual());
            }
            state.relative_residual() <= TOL
        })
        .unwrap();

        assert!(report.converged);
        assert_eq!(report.iterations, 2);
        for i in 0..4 {
            let perpendicular = b[i] - parallel[i];
            let expected = parallel[i] / 6.0 + perpendicular / 2.0;
            assert!(
                (x[i] - expected).abs() <= TOL,
                "scale={scale}, x[{i}]={}, expected {expected}",
                x[i]
            );
        }
        first.expect("missing first iteration")
    };

    let base = solve(1.0);
    let scaled = solve(5.0);
    assert!((base - 1.0 / 3.0_f64.sqrt()).abs() <= TOL);
    assert!((scaled - base).abs() <= TOL, "base={base}, scaled={scaled}");
}
