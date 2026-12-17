use grass_scheduler::{picard_iteration, LinearOperator};

const CAP: usize = 10;
type Lane = [usize; 3];

struct IdentityMinusDraw {
    lanes: Vec<Lane>,
    weights: fn(Lane) -> Lane,
}

impl LinearOperator for IdentityMinusDraw {
    fn dimension(&self) -> usize {
        self.lanes.len()
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        y.copy_from_slice(x);
        for (&lane, &count) in self.lanes.iter().zip(x) {
            if lane.iter().sum::<usize>() == CAP {
                continue;
            }
            for (color, weight) in (self.weights)(lane).into_iter().enumerate() {
                if weight != 0 {
                    let mut next = lane;
                    next[color] += 1;
                    let index = self.lanes.binary_search(&next).unwrap();
                    y[index] -= count * weight as f64;
                }
            }
        }
    }
}

fn check_draws(weights: fn(Lane) -> Lane, expected: impl Fn(Lane) -> u64, total: u64) {
    let mut lanes = Vec::new();
    for r in 0..=CAP {
        for b in 0..=CAP - r {
            for c in 0..=CAP - r - b {
                lanes.push([r, b, c]);
            }
        }
    }
    let operator = IdentityMinusDraw { lanes, weights };
    let rhs = vec![0.0; operator.dimension()];
    let mut x = rhs.clone();
    x[0] = 1.0;
    let report = picard_iteration(&operator, &rhs, &mut x, 1.0, CAP, |_| false).unwrap();
    assert_eq!(report.iterations, CAP);
    assert!(!report.converged);
    assert!(report.residual_norm.is_finite());

    for (&lane, &actual) in operator.lanes.iter().zip(&x) {
        let target = if lane.iter().sum::<usize>() == CAP {
            expected(lane)
        } else {
            0
        };
        assert_eq!(actual, target as f64, "lane {lane:?}");
    }
    assert_eq!(x.iter().sum::<f64>(), total as f64);
}

fn factorial(n: usize) -> u64 {
    (1..=n as u64).product()
}

#[test]
fn reinforced_urn_matches_rising_factorial_counts() {
    let rising = |start: u64, draws: usize| (start..start + draws as u64).product::<u64>();
    check_draws(
        |[r, b, c]| [2 + r, 3 + b, 4 + c],
        |[r, b, c]| {
            let orders = factorial(CAP) / (factorial(r) * factorial(b) * factorial(c));
            orders * rising(2, r) * rising(3, b) * rising(4, c)
        },
        158_789_030_400,
    );
}

fn choose(n: usize, k: usize) -> u64 {
    factorial(n) / (factorial(k) * factorial(n - k))
}

#[test]
fn without_replacement_matches_ballot_survival_counts() {
    let falling = |n: usize, draws: usize| factorial(n) / factorial(n - draws);
    check_draws(
        |[r, b, c]| {
            if r < b {
                return [0; 3];
            }
            [
                6usize.saturating_sub(r),
                if r == b { 0 } else { 5usize.saturating_sub(b) },
                4usize.saturating_sub(c),
            ]
        },
        |[r, b, c]| {
            if r < b || r > 6 || b > 5 || c > 4 {
                return 0;
            }
            let reflected = if b == 0 { 0 } else { choose(r + b, b - 1) };
            let orders = choose(CAP, c) * (choose(r + b, b) - reflected);
            orders * falling(6, r) * falling(5, b) * falling(4, c)
        },
        3_490_905_600,
    );
}
