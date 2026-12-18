use grass_scheduler::{picard_iteration, LinearOperator};

type Shelf = [u32; 5];
const WEIGHTS: Shelf = [1, 2, 3, 4, 6];
const STATES: usize = 120;

fn shelves() -> Vec<Shelf> {
    fn enumerate(shelf: Shelf, start: usize, orders: &mut Vec<Shelf>) {
        if start == shelf.len() {
            orders.push(shelf);
            return;
        }
        for i in start..shelf.len() {
            let mut next = shelf;
            next.swap(start, i);
            enumerate(next, start + 1, orders);
        }
    }

    let mut orders = Vec::new();
    enumerate(WEIGHTS, 0, &mut orders);
    orders.sort_unstable();
    orders.dedup();
    assert_eq!(orders.len(), STATES);
    orders
}

struct IdentityMinusRequests {
    destinations: Vec<[usize; 5]>,
    scale: f64,
}

impl IdentityMinusRequests {
    fn new(orders: &[Shelf], scale: f64) -> Self {
        let destinations = orders
            .iter()
            .map(|&order| {
                WEIGHTS.map(|book| {
                    let position = order.iter().position(|&b| b == book).unwrap();
                    let mut next = order;
                    next[..=position].rotate_right(1);
                    orders.binary_search(&next).unwrap()
                })
            })
            .collect();
        Self {
            destinations,
            scale,
        }
    }
}

impl LinearOperator for IdentityMinusRequests {
    fn dimension(&self) -> usize {
        self.destinations.len()
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        y.fill(0.0);
        for (targets, &mass) in self.destinations.iter().zip(x) {
            for (&target, weight) in targets.iter().zip(WEIGHTS) {
                y[target] += f64::from(weight) * mass;
            }
        }
        for (out, &input) in y.iter_mut().zip(x) {
            *out = input - self.scale * *out;
        }
    }
}

#[test]
fn stationary_masses_have_zero_initial_residual() {
    let orders = shelves();
    let factorial: u128 = (1..=16).product();
    let masses: Vec<u128> = orders
        .iter()
        .map(|order| {
            let mut numerator = factorial;
            let mut denominator = 1u128;
            let mut suffix = 0u128;
            for &weight in order.iter().rev() {
                suffix += u128::from(weight);
                numerator *= u128::from(weight);
                denominator *= suffix;
            }
            assert_eq!(numerator % denominator, 0);
            numerator / denominator
        })
        .collect();
    assert_eq!(masses.iter().sum::<u128>(), factorial);

    let op = IdentityMinusRequests::new(&orders, 1.0 / 16.0);
    let initial: Vec<f64> = masses.into_iter().map(|m| m as f64).collect();
    let mut x = initial.clone();
    let report = picard_iteration(&op, &[0.0; STATES], &mut x, 1.0, 8, |s| {
        s.residual_norm == 0.0
    })
    .unwrap();
    assert!(report.converged);
    assert_eq!(report.iterations, 0);
    assert_eq!(report.initial_residual_norm, 0.0);
    assert_eq!(report.residual_norm, 0.0);
    assert_eq!(x, initial);
}

#[test]
fn request_power_traces_match_derangement_sums() {
    const DERANGEMENTS: [u64; 6] = [1, 0, 1, 2, 9, 44];
    let op = IdentityMinusRequests::new(&shelves(), 1.0);
    for k in 1..=8 {
        let mut trace = 0.0;
        for seed in 0..STATES {
            let mut x = [0.0; STATES];
            x[seed] = 1.0;
            let report = picard_iteration(&op, &[0.0; STATES], &mut x, 1.0, k, |_| false).unwrap();
            assert_eq!(report.iterations, k);
            assert!(!report.converged);
            trace += x[seed];
        }

        let expected: u64 = (0usize..1 << WEIGHTS.len())
            .map(|mask| {
                let sum: u64 = WEIGHTS
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| mask & (1 << i) != 0)
                    .map(|(_, &w)| u64::from(w))
                    .sum();
                DERANGEMENTS[WEIGHTS.len() - mask.count_ones() as usize] * sum.pow(k as u32)
            })
            .sum();
        assert_eq!(trace, expected as f64, "k={k}");
    }
}
