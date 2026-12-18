use grass_scheduler::iterative::{picard_iteration, LinearOperator};

const LANES: [i128; 5] = [-2, -1, 0, 1, 2];

struct CarryOperator {
    m: [[f64; 5]; 5],
}

impl CarryOperator {
    fn new() -> Self {
        let mut m = [[0.0; 5]; 5];
        for (col, i) in LANES.into_iter().enumerate() {
            for a in -1..=1 {
                for b in -1..=1 {
                    for c in -1..=1 {
                        for d in -1..=1 {
                            let j = (i + a + b + c + d + 1).div_euclid(3);
                            m[(j + 2) as usize][col] += 1.0;
                        }
                    }
                }
            }
        }
        Self { m }
    }

    fn run(&self, rhs: &[f64; 5], x: &mut [f64; 5], cap: usize) -> f64 {
        let report = picard_iteration(self, rhs, x, 1.0, cap, |_| false).unwrap();
        assert_eq!(report.iterations, cap);
        assert!(!report.converged);
        assert!(report.residual_norm.is_finite());
        report.residual_norm
    }
}

impl LinearOperator for CarryOperator {
    fn dimension(&self) -> usize {
        5
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        for (j, row) in self.m.iter().enumerate() {
            y[j] = x[j] - row.iter().zip(x).map(|(m, xi)| m * xi).sum::<f64>();
        }
    }
}

fn word_sum_cdf(z: i128, base: i128) -> i128 {
    [1_i128, -4, 6, -4, 1]
        .into_iter()
        .enumerate()
        .map(|(k, coefficient)| {
            let n = z - k as i128 * base + 4;
            if n < 4 {
                0
            } else {
                coefficient * n * (n - 1) * (n - 2) * (n - 3) / 24
            }
        })
        .sum()
}

#[test]
fn unit_starts_match_four_whole_word_counts() {
    let op = CarryOperator::new();
    for (col, i) in LANES.into_iter().enumerate() {
        for t in 1..=6 {
            let mut x = [0.0; 5];
            x[col] = 1.0;
            op.run(&[0.0; 5], &mut x, t);
            let base = 3_i128.pow(t as u32);
            let h = (base - 1) / 2;
            for (row, j) in LANES.into_iter().enumerate() {
                let count = word_sum_cdf(base * j + 5 * h - i, base)
                    - word_sum_cdf(base * j + 3 * h - i - 1, base);
                assert_eq!(x[row], count as f64, "i={i}, j={j}, t={t}");
            }
            assert_eq!(x.iter().sum::<f64>(), base.pow(4) as f64);
        }
    }
}

fn count_descents(p: &mut [i32; 5], pos: usize, histogram: &mut [u64; 5]) {
    if pos == p.len() {
        let descents = p.windows(2).filter(|pair| pair[0] > pair[1]).count();
        histogram[descents] += 1;
        return;
    }
    for next in pos..p.len() {
        p.swap(pos, next);
        for _ in 0..2 {
            count_descents(p, pos + 1, histogram);
            p[pos] = -p[pos];
        }
        p.swap(pos, next);
    }
}

#[test]
fn signed_descent_rhs_matches_geometric_sum_and_residual() {
    let mut histogram = [0; 5];
    count_descents(&mut [0, 1, 2, 3, 4], 1, &mut histogram);
    assert_eq!(histogram, [1, 76, 230, 76, 1]);
    let v = histogram.map(|n| n as f64);
    let norm = v.iter().map(|n| n * n).sum::<f64>().sqrt();
    let op = CarryOperator::new();
    for t in 1..=5 {
        let mut x = [0.0; 5];
        let residual = op.run(&v, &mut x, t);
        let power = 81_u64.pow(t as u32);
        assert_eq!(x, histogram.map(|n| (n * (power - 1) / 80) as f64), "t={t}");
        let expected = power as f64 * norm;
        assert!(
            (residual - expected).abs() <= 1e-13 * expected,
            "t={t}: {residual} vs {expected}"
        );
    }
}
