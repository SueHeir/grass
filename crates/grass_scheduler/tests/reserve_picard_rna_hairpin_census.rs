use grass_scheduler::{picard_iteration, LinearOperator};

const BINS: usize = 7;
const CLOCK_MAX: usize = 3;
const DEPTH_MAX: usize = 12;

fn index(h: usize, k: usize, d: usize) -> usize {
    (h * BINS + k) * (CLOCK_MAX + 1) + d
}

struct IdentityMinusTransfer {
    gap: usize,
}

impl LinearOperator for IdentityMinusTransfer {
    fn dimension(&self) -> usize {
        (DEPTH_MAX + 1) * BINS * (CLOCK_MAX + 1)
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        y.copy_from_slice(x);
        for h in 0..=DEPTH_MAX {
            for k in 0..BINS {
                for d in 0..=CLOCK_MAX {
                    let count = x[index(h, k, d)];
                    y[index(h, k, (d + 1).min(CLOCK_MAX))] -= count;
                    if h < DEPTH_MAX {
                        y[index(h + 1, k, 0)] -= count;
                    }
                    if h > 0 && d >= self.gap && k + 1 < BINS {
                        y[index(h - 1, k + 1, CLOCK_MAX)] -= count;
                    }
                }
            }
        }
    }
}

fn census(n: usize, gap: usize) -> [f64; BINS] {
    let operator = IdentityMinusTransfer { gap };
    let rhs = vec![0.0; operator.dimension()];
    let mut x = vec![0.0; operator.dimension()];
    x[index(0, 0, CLOCK_MAX)] = 1.0;
    let report = picard_iteration(&operator, &rhs, &mut x, 1.0, n, |_| false).unwrap();
    assert_eq!(report.iterations, n, "gap={gap}");
    assert!(!report.converged, "n={n}, gap={gap}");
    std::array::from_fn(|k| (0..=CLOCK_MAX).map(|d| x[index(0, k, d)]).sum())
}

fn binomial(n: usize, k: usize) -> u32 {
    if k > n {
        return 0;
    }
    (1..=k).fold(1, |value, i| value * (n + 1 - i) as u32 / i as u32)
}

#[test]
fn unrestricted_matches_endpoint_choices_times_catalan() {
    for n in [8, 10, 12] {
        let expected = std::array::from_fn(|k| {
            f64::from(binomial(n, 2 * k) * binomial(2 * k, k) / (k + 1) as u32)
        });
        assert_eq!(census(n, 0), expected, "n={n}");
    }
}

fn leftmost_counts(n: usize) -> [u32; BINS] {
    if n == 0 {
        return [1, 0, 0, 0, 0, 0, 0];
    }
    let mut counts = leftmost_counts(n - 1);
    for j in 4..n {
        let interior = leftmost_counts(j - 1);
        let suffix = leftmost_counts(n - j - 1);
        for (a, inside) in interior.iter().enumerate() {
            for (b, outside) in suffix.iter().take(BINS - 1 - a).enumerate() {
                counts[a + b + 1] += inside * outside;
            }
        }
    }
    counts
}

#[test]
fn three_site_gap_matches_leftmost_decomposition() {
    for n in [8, 10, 12] {
        let actual = census(n, 3);
        assert_eq!(actual, leftmost_counts(n).map(f64::from), "n={n}");
        if n == 12 {
            assert_eq!(actual, [1.0, 36.0, 141.0, 87.0, 9.0, 0.0, 0.0]);
        }
    }
}
