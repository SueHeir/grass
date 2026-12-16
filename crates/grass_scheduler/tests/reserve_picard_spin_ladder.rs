use grass_scheduler::iterative::{picard_iteration, LinearOperator};

const D: [f64; 4] = [3.0, 1.0, 1.0, 3.0];

struct IdentityMinusTransfer;

impl LinearOperator for IdentityMinusTransfer {
    fn dimension(&self) -> usize {
        4
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        for (j, out) in y.iter_mut().enumerate() {
            let incoming: f64 = x
                .iter()
                .enumerate()
                .map(|(k, value)| {
                    let matches = 2 - (j ^ k).count_ones();
                    value * f64::from(1_u32 << matches)
                })
                .sum();
            *out = x[j] - D[j] * incoming;
        }
    }
}

fn last_rung(n: usize, mut lanes: [f64; 4]) -> [f64; 4] {
    let report = picard_iteration(
        &IdentityMinusTransfer,
        &[0.0; 4],
        &mut lanes,
        1.0,
        n - 1,
        |_| false,
    )
    .expect("four-lane Picard iteration");
    assert_eq!(report.iterations, n - 1);
    assert!(!report.converged);
    assert!(report.initial_residual_norm.is_finite());
    assert!(report.residual_norm.is_finite());
    assert!(lanes.iter().all(|v| v.is_finite()));
    lanes
}

#[test]
fn four_rung_partition_matches_spin_assignments() {
    const N: usize = 4;
    let mut bins = [0_u32; 4];
    for assignment in 0_usize..(1 << (2 * N)) {
        let bit = |i: usize| (assignment >> i) & 1;
        let mut weight = 1;
        for top in (0..2 * N).step_by(2) {
            if bit(top) == bit(top + 1) {
                weight *= 3;
            }
        }
        for site in 0..2 * (N - 1) {
            if bit(site) == bit(site + 2) {
                weight *= 2;
            }
        }
        bins[assignment >> (2 * (N - 1))] += weight;
    }
    assert_eq!(bins, [19641, 5801, 5801, 19641]);
    let lanes = last_rung(N, D);
    assert_eq!(lanes, bins.map(f64::from));
    assert_eq!(lanes.iter().sum::<f64>(), 50884.0);
}

#[test]
fn six_rung_top_spin_sum_matches_odd_endpoint_subgraphs() {
    const N: usize = 6;
    const RAILS: usize = 2 * (N - 1);
    // Site 2*i is the top of rung i; each selected edge toggles both endpoints.
    let mut expected = 0_u32;
    for rungs in 0_u32..(1 << N) {
        let mut rung_parity = 0;
        for i in 0..N {
            if rungs & (1 << i) != 0 {
                rung_parity ^= 0b11 << (2 * i);
            }
        }
        for rails in 0_u32..(1 << RAILS) {
            let odd = rung_parity ^ rails ^ (rails << 2);
            if odd == 1 | (1 << (2 * (N - 1))) {
                let r = rungs.count_ones();
                let h = rails.count_ones();
                expected += 4 * 2_u32.pow(6 - r) * 3_u32.pow(10 - h);
            }
        }
    }
    assert_eq!(expected, 354780);
    let [a, b, c, d] = last_rung(N, [3.0, -1.0, 1.0, -3.0]);
    assert_eq!(a, -d);
    assert_eq!(b, -c);
    assert_eq!(a - b + c - d, f64::from(expected));
}
