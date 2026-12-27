use grass_scheduler::iterative::{picard_iteration, LinearOperator};
use std::array::from_fn;

struct IdentityMinusTransfer<const N: usize>([[f64; N]; N]);

impl<const N: usize> LinearOperator for IdentityMinusTransfer<N> {
    fn dimension(&self) -> usize {
        N * N
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        for (row, out) in x.as_chunks::<N>().0.iter().zip(y.as_chunks_mut::<N>().0) {
            for j in 0..N {
                let product = (0..N).map(|k| row[k] * self.0[k][j]).sum::<f64>();
                out[j] = row[j] - product;
            }
        }
    }
}

fn fourth_power<const N: usize>(
    weight: impl Fn(usize, usize) -> u32,
    residual_squared: f64,
) -> Vec<u32> {
    let operator = IdentityMinusTransfer::<N>(from_fn(|i| from_fn(|j| f64::from(weight(i, j)))));
    let rhs = vec![0.0; N * N];
    let mut x = rhs.clone();
    for i in 0..N {
        x[i * N + i] = 1.0;
    }
    let report = picard_iteration(&operator, &rhs, &mut x, 1.0, 4, |_| false).unwrap();
    assert_eq!(report.iterations, 4);
    assert!(!report.converged);
    assert!(report.residual_norm.is_finite());
    assert!(
        (report.residual_norm - residual_squared.sqrt()).abs() <= 1e-9,
        "{report:?}"
    );

    x.into_iter()
        .map(|value| {
            let count = value as u32;
            assert_eq!(value.to_bits(), f64::from(count).to_bits());
            count
        })
        .collect()
}

#[test]
fn triangular_tube_ordinary_and_color_shifted_seams() {
    let states = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];
    let x = fourth_power::<6>(
        |i, j| u32::from(states[i].iter().zip(states[j]).all(|(&a, b)| a != b)),
        528.0,
    );
    let mut trace = 0;
    let mut twisted = 0;
    for (i, state) in states.iter().enumerate() {
        let shifted = state.map(|c| (c + 1) % 3);
        let j = states.iter().position(|s| *s == shifted).unwrap();
        trace += x[6 * i + i];
        twisted += x[6 * i + j];
    }

    let mut counts = [0_u32; 2];
    for code in 0..6_usize.pow(4) {
        let columns = [code % 6, code / 6 % 6, code / 36 % 6, code / 216].map(|i| states[i]);
        if columns
            .windows(2)
            .any(|pair| (0..3).any(|r| pair[0][r] == pair[1][r]))
        {
            continue;
        }
        for (shift, count) in counts.iter_mut().enumerate() {
            if (0..3).all(|r| columns[3][r] != (columns[0][r] + shift) % 3) {
                *count += 1;
            }
        }
    }
    assert_eq!(counts, [36, 30]);
    assert_eq!([trace, twisted], counts);
}

#[test]
fn periodic_ladder_trace_matches_fortuin_kasteleyn_clusters() {
    let x = fourth_power::<9>(
        |i, j| {
            let a = (i / 3, i % 3);
            let b = (j / 3, j % 3);
            let matches = u32::from(a.0 == b.0) + u32::from(a.1 == b.1) + u32::from(b.0 == b.1);
            1 << matches
        },
        21_707_091_229_548.0,
    );
    let trace: u32 = (0..9).map(|i| x[9 * i + i]).sum();

    let edges = [
        (0, 1),
        (1, 2),
        (2, 3),
        (3, 0),
        (4, 5),
        (5, 6),
        (6, 7),
        (7, 4),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ];
    let mut total = 0;
    for mask in 0..(1 << edges.len()) {
        let mut labels = [0, 1, 2, 3, 4, 5, 6, 7];
        let mut components = 8;
        for (bit, &(u, v)) in edges.iter().enumerate() {
            let (a, b) = (labels[u], labels[v]);
            if mask & (1 << bit) != 0 && a != b {
                for label in &mut labels {
                    if *label == b {
                        *label = a;
                    }
                }
                components -= 1;
            }
        }
        total += 3_u32.pow(components);
    }
    assert_eq!(total, 219_042);
    assert_eq!(trace, total);
}
