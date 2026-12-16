use grass_scheduler::iterative::{picard_iteration, LinearOperator};

const TOL: f64 = 1e-12;

struct OpenChain {
    symmetric: bool,
}

impl LinearOperator for OpenChain {
    fn dimension(&self) -> usize {
        16
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        y.fill(0.0);
        for (s, &mass) in x.iter().enumerate() {
            let mut transition = |t: usize| {
                y[s] += mass;
                y[t] -= mass;
            };
            if s & 1 == 0 {
                transition(s | 1);
            }
            if s & 8 != 0 {
                transition(s ^ 8);
            }
            for shift in 0..3 {
                let pair = (s >> shift) & 3;
                if pair == 0b01 || (self.symmetric && pair == 0b10) {
                    transition(s ^ (3 << shift));
                }
            }
        }
    }
}

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < TOL,
        "got {actual}, expected {expected}"
    );
}

fn stationary(chain: OpenChain) -> [f64; 16] {
    let mut p = [0.0; 16];
    p[0] = 1.0;
    let report = picard_iteration(&chain, &[0.0; 16], &mut p, 1.0 / 8.0, 2048, |_| false)
        .expect("matching four-site dimensions");
    assert_eq!(report.iterations, 2048);
    assert!(!report.converged);
    assert!(report.residual_norm < TOL, "{report:?}");
    assert!(p.iter().all(|&mass| mass >= 0.0), "{p:?}");
    close(p.iter().sum(), 1.0);
    p
}

fn occupied(p: &[f64; 16], mask: usize) -> f64 {
    p.iter()
        .enumerate()
        .filter(|&(s, _)| s & mask == mask)
        .map(|(_, mass)| mass)
        .sum()
}

#[test]
fn asymmetric_stationary_weights_and_currents() {
    let p = stationary(OpenChain { symmetric: false });
    let weights = [1, 4, 3, 6, 2, 5, 3, 4, 1, 3, 2, 3, 1, 2, 1, 1];
    for (mass, weight) in p.into_iter().zip(weights) {
        close(mass, f64::from(weight) / 42.0);
    }

    let current = 1.0 / 3.0;
    close(1.0 - occupied(&p, 1), current);
    for left in [1, 2, 4] {
        close(
            occupied(&p, left) - occupied(&p, left | (left << 1)),
            current,
        );
    }
    close(occupied(&p, 8), current);
}

#[test]
fn symmetric_stationary_means_covariances_and_net_currents() {
    let p = stationary(OpenChain { symmetric: true });
    let bit = |i: i32| 1usize << (i - 1);
    let mean = |i| occupied(&p, bit(i));
    for i in 1..=4 {
        close(mean(i), 1.0 - f64::from(i) / 5.0);
        for j in i + 1..=4 {
            let covariance = occupied(&p, bit(i) | bit(j)) - mean(i) * mean(j);
            close(covariance, -f64::from(i * (5 - j)) / 100.0);
        }
    }

    let current = 1.0 / 5.0;
    close(1.0 - mean(1), current);
    for i in 1..4 {
        close(mean(i) - mean(i + 1), current);
    }
    close(mean(4), current);
}
