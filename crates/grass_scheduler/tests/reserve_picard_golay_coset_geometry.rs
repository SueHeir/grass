use grass_scheduler::{picard_iteration, LinearOperator};
use std::collections::BTreeMap;

const SYNDROMES: usize = 1 << 11;
const WEIGHTS: usize = 24;

struct ScaledDifference {
    scale: f64,
}

impl LinearOperator for ScaledDifference {
    fn dimension(&self) -> usize {
        SYNDROMES * WEIGHTS
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        y.copy_from_slice(x);
        for (s, row) in x.as_chunks::<WEIGHTS>().0.iter().enumerate() {
            for b in 0..=1 {
                let mut next = (s << 1) | b;
                if next >= SYNDROMES {
                    next ^= 0xAE3;
                }
                for (w, &count) in row.iter().take(WEIGHTS - b).enumerate() {
                    y[next * WEIGHTS + w + b] -= count;
                }
            }
        }
        for value in y {
            *value *= self.scale;
        }
    }
}

fn cosets(bits: usize, scale: f64, relaxation: f64) -> Vec<[u64; WEIGHTS]> {
    let operator = ScaledDifference { scale };
    let rhs = vec![0.0; operator.dimension()];
    let mut counts = vec![0.0; operator.dimension()];
    counts[0] = 1.0;
    let report = picard_iteration(&operator, &rhs, &mut counts, relaxation, bits, |_| false)
        .expect("matching operator and vector dimensions");
    assert_eq!(report.iterations, bits);
    assert!(!report.converged);

    let mut binomial = [0_u64; WEIGHTS];
    binomial[0] = 1;
    for n in 1..=bits {
        for w in (1..=n).rev() {
            binomial[w] += binomial[w - 1];
        }
    }

    let mut marginals = [0_u64; WEIGHTS];
    let mut rows = Vec::with_capacity(SYNDROMES);
    for (s, row) in counts.as_chunks::<WEIGHTS>().0.iter().enumerate() {
        rows.push(std::array::from_fn(|w| {
            let value = row[w];
            assert!(
                value >= 0.0 && value <= (1_u32 << bits) as f64 && value.fract() == 0.0,
                "syndrome {s}, weight {w}: {value}"
            );
            let count = value as u64;
            marginals[w] += count;
            count
        }));
    }
    assert_eq!(marginals, binomial);
    rows
}

#[test]
fn golay_perfect_cosets_and_weight_enumerator() {
    let rows = cosets(23, 1.0, 1.0);
    for (s, row) in rows.iter().enumerate() {
        assert_eq!(row.iter().sum::<u64>(), 4096, "syndrome {s}");
        assert_eq!(row[..=3].iter().sum::<u64>(), 1, "syndrome {s}");
    }

    let mut expected = [0; WEIGHTS];
    for (w, count) in [
        (0, 1),
        (7, 253),
        (8, 506),
        (11, 1288),
        (12, 1288),
        (15, 506),
        (16, 253),
        (23, 1),
    ] {
        expected[w] = count;
    }
    assert_eq!(rows[0], expected);
}

#[test]
fn shortened_golay_minimum_weight_and_multiplicity() {
    let rows = cosets(22, 2.0, 0.5);
    let mut histogram = BTreeMap::new();
    for (s, row) in rows.iter().enumerate() {
        assert_eq!(row.iter().sum::<u64>(), 2048, "syndrome {s}");
        let minimum = row
            .iter()
            .position(|&count| count != 0)
            .expect("nonempty coset");
        *histogram.entry((minimum, row[minimum])).or_insert(0) += 1;
    }
    assert_eq!(
        histogram,
        BTreeMap::from([
            ((0, 1), 1),
            ((1, 1), 22),
            ((2, 1), 231),
            ((3, 1), 1540),
            ((4, 5), 231),
            ((5, 21), 22),
            ((6, 77), 1)
        ])
    );
}
