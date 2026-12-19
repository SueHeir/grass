use grass_scheduler::{picard_iteration, LinearOperator};

const MAX_N: usize = 10;
const SIZE: usize = MAX_N * (MAX_N + 1) / 2;

fn index(n: usize, k: usize) -> usize {
    n * (n - 1) / 2 + k
}

struct IdentityMinusInsertion;

impl LinearOperator for IdentityMinusInsertion {
    fn dimension(&self) -> usize {
        SIZE
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        y.copy_from_slice(x);
        for n in 1..MAX_N {
            for k in 0..n {
                let count = x[index(n, k)];
                y[index(n + 1, k)] -= (k + 1) as f64 * count;
                y[index(n + 1, k + 1)] -= (n - k) as f64 * count;
            }
        }
    }
}

fn census(n: usize) -> Vec<u64> {
    let mut x = [0.0; SIZE];
    x[index(1, 0)] = 1.0;
    let report = picard_iteration(
        &IdentityMinusInsertion,
        &[0.0; SIZE],
        &mut x,
        1.0,
        n - 1,
        |_| false,
    )
    .expect("Picard iteration failed");
    assert_eq!(report.iterations, n - 1);
    assert!(!report.converged);

    let start = index(n, 0);
    for (i, &value) in x.iter().enumerate() {
        if !(start..start + n).contains(&i) {
            assert_eq!(value, 0.0, "n={n}, index={i}");
        }
    }
    x[start..start + n]
        .iter()
        .map(|&value| {
            assert!((0.0..=3_628_800.0).contains(&value));
            let count = value as u64;
            assert_eq!(value, count as f64);
            count
        })
        .collect()
}

fn next_permutation(p: &mut [usize]) -> bool {
    let Some(i) = p.windows(2).rposition(|pair| pair[0] < pair[1]) else {
        return false;
    };
    let j = p.iter().rposition(|&v| v > p[i]).expect("ascending pair");
    p.swap(i, j);
    p[i + 1..].reverse();
    true
}

#[test]
fn descent_bins_match_lexicographic_permutations() {
    for n in 2..=8 {
        let mut p: Vec<_> = (1..=n).collect();
        let mut histogram = vec![0_u64; n];
        loop {
            let descents = p.windows(2).filter(|pair| pair[0] > pair[1]).count();
            histogram[descents] += 1;
            if !next_permutation(&mut p) {
                break;
            }
        }
        assert_eq!(census(n), histogram, "n={n}");
    }
}

fn binomial(upper: usize, lower: usize) -> u64 {
    if upper < lower {
        return 0;
    }
    (1..=lower).fold(1, |c, i| c * (upper + 1 - i) as u64 / i as u64)
}

#[test]
fn large_layers_satisfy_worpitzky_mass_and_reversal() {
    for n in 9..=10 {
        let row = census(n);
        assert_eq!(
            row.iter().sum::<u64>(),
            (1..=n as u64).product::<u64>(),
            "n={n}"
        );
        assert!(row.iter().eq(row.iter().rev()), "n={n}");
        for m in 1..=12 {
            let sum: u64 = row
                .iter()
                .enumerate()
                .map(|(k, count)| count * binomial(m + k, n))
                .sum();
            assert_eq!(sum, (m as u64).pow(n as u32), "n={n}, m={m}");
        }
    }
}
