use grass_scheduler::{picard_iteration, LinearOperator};

const DEGREE: usize = 32;
const LANES: usize = DEGREE + 1;

struct Product([f64; LANES]);

impl LinearOperator for Product {
    fn dimension(&self) -> usize {
        LANES
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        for (n, value) in y.iter_mut().enumerate() {
            *value = (0..=n).map(|k| self.0[k] * x[n - k]).sum();
        }
    }
}

fn check_product(parts: impl IntoIterator<Item = usize>, counts: [i32; LANES]) {
    let mut coefficients = [0.0; LANES];
    coefficients[0] = 1.0;
    for m in parts {
        for n in (m..=DEGREE).rev() {
            coefficients[n] -= coefficients[n - m];
        }
    }

    let operator = Product(coefficients);
    let mut rhs = [0.0; LANES];
    rhs[0] = 1.0;
    let run = |cap| {
        let mut x = [0.0; LANES];
        let report = picard_iteration(&operator, &rhs, &mut x, 1.0, cap, |s| {
            s.residual_norm == 0.0
        })
        .unwrap();
        assert_eq!(report.iterations, cap);
        (report, x)
    };

    let (short, partial) = run(32);
    assert!(!short.converged);
    assert_eq!(short.residual_norm, 1.0);
    assert_eq!(partial[DEGREE], f64::from(counts[DEGREE] - 1));

    let (full, solution) = run(33);
    assert!(full.converged);
    assert_eq!(full.residual_norm, 0.0);
    assert_eq!(solution, counts.map(f64::from));
}

#[test]
fn unrestricted_product_matches_euler_pentagonal_recurrence() {
    let mut p = [0; LANES];
    p[0] = 1;
    for n in 1..=DEGREE {
        for k in 1.. {
            let lower = k * (3 * k - 1) / 2;
            if lower > n {
                break;
            }
            let upper = k * (3 * k + 1) / 2;
            let sign = if k % 2 == 1 { 1 } else { -1 };
            p[n] += sign * p[n - lower];
            if upper <= n {
                p[n] += sign * p[n - upper];
            }
        }
    }
    check_product(1..=DEGREE, p);
}

#[test]
fn rogers_ramanujan_product_matches_gap_two_partitions() {
    fn enumerate(sum: usize, minimum: usize, counts: &mut [i32; LANES]) {
        counts[sum] += 1;
        for part in minimum..=DEGREE - sum {
            enumerate(sum + part, part + 2, counts);
        }
    }

    let mut counts = [0; LANES];
    enumerate(0, 1, &mut counts);
    check_product((1..=DEGREE).filter(|m| matches!(m % 5, 1 | 4)), counts);
}
