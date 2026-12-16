use grass_scheduler::{picard_iteration, LinearOperator};

struct IdentityMinusWalk {
    edges: Vec<(usize, usize)>,
}

impl IdentityMinusWalk {
    fn new(edges: impl Iterator<Item = (usize, usize)>) -> Self {
        Self {
            edges: edges.flat_map(|(u, v)| [(u, v), (v, u)]).collect(),
        }
    }
}

impl LinearOperator for IdentityMinusWalk {
    fn dimension(&self) -> usize {
        self.edges.len()
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        for (i, &(u, v)) in self.edges.iter().enumerate() {
            let incoming: f64 = self
                .edges
                .iter()
                .zip(x)
                .filter_map(|(&(w, end), &value)| (end == u && w != v).then_some(value))
                .sum();
            y[i] = x[i] - incoming;
        }
    }
}

fn s(t: i32, k: usize) -> i32 {
    let (mut current, mut next) = (2, t);
    for _ in 0..k {
        (current, next) = (next, t * next - 2 * current);
    }
    current
}

#[test]
fn k4_basis_restarts_match_ihara_bass_trace() {
    let a = IdentityMinusWalk::new((0..4).flat_map(|u| (u + 1..4).map(move |v| (u, v))));
    assert_eq!(a.dimension(), 12);
    for k in 1..=10 {
        let mut trace = 0.0;
        for start in 0..12 {
            let mut x = [0.0; 12];
            x[start] = 1.0;
            let report = picard_iteration(&a, &[0.0; 12], &mut x, 1.0, k, |state| {
                assert!(state.residual_norm.is_finite());
                false
            })
            .unwrap();
            assert_eq!(report.iterations, k);
            assert!(!report.converged);
            assert!(report.initial_residual_norm.is_finite() && report.residual_norm.is_finite());
            assert!(x.iter().all(|v| v.is_finite() && v.fract() == 0.0));
            trace += x[start];
        }
        let parity = if k % 2 == 0 { 1 } else { -1 };
        let expected = s(3, k) + 3 * s(-1, k) + 2 * (1 + parity);
        assert_eq!(trace, f64::from(expected), "cap {k}");
    }
}

fn check_norm(actual: f64, squared: f64) {
    assert!(
        actual.is_finite() && (actual - squared.sqrt()).abs() <= 1e-12,
        "got {actual}, expected sqrt({squared})"
    );
}

#[test]
fn binary_tree_left_branch_reaches_leaves_then_vanishes() {
    let a = IdentityMinusWalk::new((2..=31).map(|child| (child / 2, child)));
    assert_eq!(a.dimension(), 60);
    let mut seed = [0.0; 60];
    let start = a.edges.iter().position(|&edge| edge == (1, 2)).unwrap();
    seed[start] = 1.0;
    let mut x = seed;
    let squared = [3.0, 6.0, 12.0, 8.0, 0.0];
    let mut calls = 0;
    let report = picard_iteration(&a, &[0.0; 60], &mut x, 1.0, 8, |state| {
        assert_eq!(state.iteration, calls);
        check_norm(state.initial_residual_norm, 3.0);
        check_norm(state.residual_norm, squared[calls]);
        calls += 1;
        state.residual_norm == 0.0
    })
    .unwrap();
    assert_eq!(calls, squared.len());
    assert!(report.converged);
    assert_eq!(report.iterations, 4);
    check_norm(report.initial_residual_norm, 3.0);
    assert_eq!(report.residual_norm, 0.0);
    assert_eq!(x, [0.0; 60]);

    let mut leaves = seed;
    let capped = picard_iteration(&a, &[0.0; 60], &mut leaves, 1.0, 3, |_| false).unwrap();
    assert_eq!(capped.iterations, 3);
    assert!(!capped.converged);
    check_norm(capped.initial_residual_norm, 3.0);
    check_norm(capped.residual_norm, 8.0);
    let mut expected = [0.0; 60];
    for leaf in 16..=23 {
        let index = a
            .edges
            .iter()
            .position(|&edge| edge == (leaf / 2, leaf))
            .unwrap();
        expected[index] = 1.0;
    }
    assert_eq!(leaves, expected);
}
