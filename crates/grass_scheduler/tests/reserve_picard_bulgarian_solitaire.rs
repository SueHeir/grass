use grass_scheduler::{picard_iteration, LinearOperator};

fn partitions(n: usize) -> Vec<Vec<usize>> {
    fn extend(left: usize, limit: usize, piles: &mut Vec<usize>, states: &mut Vec<Vec<usize>>) {
        if left == 0 {
            states.push(piles.clone());
            return;
        }
        for pile in 1..=limit.min(left) {
            piles.push(pile);
            extend(left - pile, pile, piles, states);
            piles.pop();
        }
    }

    let mut states = Vec::new();
    extend(n, n, &mut Vec::new(), &mut states);
    states
}

struct IdentityMinusTransfer {
    destinations: Vec<usize>,
}

impl IdentityMinusTransfer {
    fn new(states: &[Vec<usize>]) -> Self {
        let destinations = states
            .iter()
            .map(|piles| {
                let mut next = vec![piles.len()];
                for &pile in piles {
                    if pile > 1 {
                        next.push(pile - 1);
                    }
                }
                next.sort_unstable_by(|a, b| b.cmp(a));
                states.binary_search(&next).unwrap()
            })
            .collect();
        Self { destinations }
    }
}

impl LinearOperator for IdentityMinusTransfer {
    fn dimension(&self) -> usize {
        self.destinations.len()
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        y.copy_from_slice(x);
        for (&destination, &mass) in self.destinations.iter().zip(x) {
            y[destination] -= mass;
        }
    }
}

fn check_norm(norm: f64, expected_squared: f64) {
    assert!(norm.is_finite());
    assert!(
        (norm * norm - expected_squared).abs() <= 1e-12,
        "norm {norm}, expected square {expected_squared}"
    );
}

#[test]
fn ten_reaches_the_staircase_at_step_twelve() {
    let states = partitions(10);
    assert_eq!(states.len(), 42);
    let operator = IdentityMinusTransfer::new(&states);
    let mut mass = [1.0; 42];
    let expected = [30, 28, 44, 46, 24, 28, 26, 26, 18, 18, 18, 18, 0];
    let mut observed = 0;
    let report = picard_iteration(&operator, &[0.0; 42], &mut mass, 1.0, 16, |s| {
        assert_eq!(s.iteration, observed);
        check_norm(s.residual_norm, f64::from(expected[observed]));
        observed += 1;
        s.residual_norm == 0.0
    })
    .unwrap();

    assert_eq!(observed, expected.len());
    assert!(report.converged);
    assert_eq!(report.iterations, 12);
    assert_eq!(report.residual_norm, 0.0);
    let mut target = [0.0; 42];
    target[states.binary_search(&vec![4, 3, 2, 1]).unwrap()] = 42.0;
    assert_eq!(mass, target);
}

#[test]
fn twelve_returns_to_step_eight_after_five_steps() {
    let states = partitions(12);
    assert_eq!(states.len(), 77);
    let operator = IdentityMinusTransfer::new(&states);
    let mut at_eight = [0.0; 77];
    for cap in 8..=13 {
        let mut mass = [1.0; 77];
        let report = picard_iteration(&operator, &[0.0; 77], &mut mass, 1.0, cap, |s| {
            assert!(s.residual_norm.is_finite());
            s.residual_norm == 0.0
        })
        .unwrap();
        assert!(!report.converged);
        assert_eq!(report.iterations, cap);
        check_norm(report.residual_norm, 84.0);
        assert_eq!(mass.iter().filter(|&&m| m != 0.0).count(), 10);
        assert_eq!(mass.iter().sum::<f64>(), 77.0);
        assert!(mass.iter().all(|&m| m >= 0.0 && m.fract() == 0.0));

        if cap == 8 {
            let occupied: Vec<_> = states
                .iter()
                .zip(mass)
                .filter(|(_, m)| *m != 0.0)
                .map(|(piles, m)| (piles.as_slice(), m))
                .collect();
            let expected: &[(&[usize], f64)] = &[
                (&[4, 3, 2, 2, 1], 8.0),
                (&[4, 3, 3, 1, 1], 5.0),
                (&[4, 3, 3, 2], 12.0),
                (&[4, 4, 2, 1, 1], 8.0),
                (&[4, 4, 2, 2], 5.0),
                (&[4, 4, 3, 1], 13.0),
                (&[5, 3, 2, 1, 1], 6.0),
                (&[5, 3, 2, 2], 6.0),
                (&[5, 3, 3, 1], 8.0),
                (&[5, 4, 2, 1], 6.0),
            ];
            assert_eq!(occupied, expected);
            at_eight = mass;
        } else if cap == 13 {
            assert_eq!(mass, at_eight);
        } else {
            assert_ne!(mass, at_eight, "early return at cap {cap}");
        }
    }
}
