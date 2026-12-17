use grass_scheduler::iterative::{picard_iteration, LinearOperator};
use std::collections::BTreeMap;

struct IdentityMinusPullback {
    n: usize,
}

impl LinearOperator for IdentityMinusPullback {
    fn dimension(&self) -> usize {
        self.n * self.n
    }

    fn apply(&self, input: &[f64], output: &mut [f64]) {
        let n = self.n;
        for (i, lane) in output.iter_mut().enumerate() {
            let (x, y) = (i % n, i / n);
            let source_x = (2 * x + y) % n;
            let source_y = (x + y) % n;
            *lane = input[i] - input[source_x + n * source_y];
        }
    }
}

fn transport(n: usize, initial: &[f64], cap: usize) -> Vec<f64> {
    let operator = IdentityMinusPullback { n };
    let rhs = vec![0.0; operator.dimension()];
    let mut state = initial.to_vec();
    let report = picard_iteration(&operator, &rhs, &mut state, 1.0, cap, |_| false)
        .expect("cat-map iteration failed");
    assert_eq!(report.iterations, cap);
    assert!(!report.converged, "unexpected convergence at cap {cap}");
    state
}

#[test]
fn distinct_labels_have_exact_minimal_period_histogram() {
    const N: usize = 15;
    let initial: Vec<_> = (0..N * N).map(|i| i as f64).collect();
    let mut returned = [false; N * N];
    let mut histogram = BTreeMap::new();

    for cap in 1..=20 {
        let state = transport(N, &initial, cap);
        for (i, &label) in state.iter().enumerate() {
            if !returned[i] && label == initial[i] {
                returned[i] = true;
                *histogram.entry(cap).or_insert(0) += 1;
            }
        }
        if cap == 20 {
            assert_eq!(state, initial);
        }
    }
    assert_eq!(
        histogram,
        BTreeMap::from([(1, 1), (2, 4), (4, 40), (10, 20), (20, 160)])
    );
}

#[test]
fn line_indicator_matches_each_transported_equation() {
    const N: usize = 11;
    let initial: Vec<_> = (0..N * N)
        .map(|i| f64::from((i % N + 2 * (i / N)) % N == 3))
        .collect();
    let equations = [(4, 3), (0, 7), (7, 7), (10, 3), (1, 2)];

    for (cap, (a, b)) in (1..=5).zip(equations) {
        let state = transport(N, &initial, cap);
        let mut occupied = 0;
        for (i, &lane) in state.iter().enumerate() {
            let (x, y) = (i % N, i / N);
            let expected = f64::from((a * x + b * y) % N == 3);
            assert_eq!(lane, expected, "cap {cap}, site ({x}, {y})");
            if lane == 1.0 {
                occupied += 1;
            }
        }
        assert_eq!(occupied, N, "cap {cap}");
    }
}
