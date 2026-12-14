use grass_scheduler::{picard_iteration, LinearOperator};

enum Shear {
    K,
    D,
}

impl LinearOperator for Shear {
    fn dimension(&self) -> usize {
        2
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        let [q, p] = [x[0], x[1]];
        let image = match self {
            Self::K => [0.0, q],
            Self::D => [-p, 0.0],
        };
        y.copy_from_slice(&image);
    }
}

fn step(x: &mut [f64; 2], h: f64) {
    use Shear::{D, K};
    for (operator, relaxation) in [(K, h / 2.0), (D, h), (K, h / 2.0)] {
        let report = picard_iteration(&operator, &[0.0; 2], x, relaxation, 1, |_| false).unwrap();
        assert_eq!(report.iterations, 1);
        assert!(!report.converged);
        assert!(report.initial_residual_norm.is_finite() && report.residual_norm.is_finite());
        assert!(x.iter().all(|v| v.is_finite()));
    }
}

fn assert_close(actual: f64, expected: f64) {
    assert!(
        actual.is_finite() && (actual - expected).abs() <= 1e-12,
        "expected {expected}, got {actual}"
    );
}

#[test]
fn fixed_steps_preserve_quadratic_invariant_and_reverse_in_time() {
    for h in [1.0, 7.0 / 4.0] {
        let weight = 1.0 - h * h / 4.0;
        let mut x = [1.0, 1.0];
        for _ in 0..2 {
            for _ in 0..12 {
                step(&mut x, h);
                let [q, p] = x;
                assert_close(p * p + weight * q * q, 1.0 + weight);
            }
            x[1] = -x[1];
        }
        assert_close(x[0], 1.0);
        assert_close(x[1], 1.0);
    }
}

#[test]
fn alternating_steps_preserve_area_but_grow_in_absolute_trace() {
    const PAIR_TRACE: f64 = -577.0 / 256.0;
    let (mut previous, mut expected) = (2.0, PAIR_TRACE);
    let mut previous_abs = 2.0;
    let mut columns = [[1.0, 0.0], [0.0, 1.0]];
    for k in 1..=6 {
        for x in &mut columns {
            step(x, 1.0);
            step(x, 7.0 / 4.0);
        }
        let [[a, c], [b, d]] = columns;
        assert_close(a * d - b * c, 1.0);
        let trace = a + d;
        assert_close(trace, expected);
        assert!(trace.abs() > previous_abs, "pair {k}: trace {trace}");
        previous_abs = trace.abs();
        (previous, expected) = (expected, PAIR_TRACE * expected - previous);
    }
}
