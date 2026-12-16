use grass_scheduler::{picard_iteration, LinearOperator};
use std::collections::BTreeMap;

const N: usize = 31;
const SEED: usize = 0b10000 - 1;

struct Differences<const B: usize> {
    powers: [usize; B],
    scale: f64,
}

impl<const B: usize> LinearOperator for Differences<B> {
    fn dimension(&self) -> usize {
        B * N
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        for (block, &power) in self.powers.iter().enumerate() {
            let offset = block * N;
            for word in 1..=N {
                let mut s = word;
                for _ in 0..power {
                    let feedback = (s >> 4) ^ ((s >> 2) & 1);
                    s = ((s << 1) & 0b11111) | feedback;
                }
                y[offset + word - 1] = self.scale * (x[offset + word - 1] - x[offset + s - 1]);
            }
        }
    }
}

fn initial() -> [f64; N] {
    std::array::from_fn(|i| 1.0 - 2.0 * (((i + 1) >> 4) as f64))
}

fn check_lanes(x: &[f64], step: usize) {
    for (i, &value) in x.iter().enumerate() {
        let mut bits = [0; 5 + 3 * N];
        for (j, bit) in bits[..5].iter_mut().enumerate() {
            *bit = ((i + 1) >> (4 - j)) & 1;
        }
        for j in 5..=step {
            bits[j] = bits[j - 5] ^ bits[j - 3];
        }
        assert_eq!(
            value,
            1.0 - 2.0 * bits[step] as f64,
            "lane {i}, step {step}"
        );
    }
}

#[test]
fn cyclic_windows_runs_and_autocorrelation() {
    let op = Differences {
        powers: [1],
        scale: 1.0,
    };
    let start = initial();
    let mut signal = [0.0; N + 1];
    for (step, sample) in signal.iter_mut().enumerate() {
        let mut x = start;
        let report = picard_iteration(&op, &[0.0; N], &mut x, 1.0, step, |_| false).unwrap();
        assert_eq!(report.iterations, step);
        assert!(!report.converged);
        check_lanes(&x, step);
        *sample = x[SEED];
        if step == N {
            assert_eq!(x, start);
        }
    }

    let mut seen = [false; N + 1];
    let mut runs = [0; 5];
    for i in 0..N {
        let window = (0..5).fold(0, |w, j| (w << 1) | usize::from(signal[(i + j) % N] < 0.0));
        assert_ne!(window, 0);
        assert!(!seen[window]);
        seen[window] = true;

        if signal[i] != signal[(i + N - 1) % N] {
            let len = (1..N).find(|&j| signal[(i + j) % N] != signal[i]).unwrap();
            assert!(len <= 5);
            runs[len - 1] += 1;
        }

        let corr: f64 = (0..N).map(|j| signal[j] * signal[(j + i) % N]).sum();
        assert_eq!(corr, if i == 0 { 31.0 } else { -1.0 }, "shift {i}");
    }
    assert_eq!(runs, [8, 4, 2, 1, 1]);
}

#[test]
fn paired_decimation_cross_correlation() {
    let op = Differences {
        powers: [1, 3],
        scale: 2.0,
    };
    let start = initial();
    let mut u = [0.0; N];
    let mut v = [0.0; N];
    for step in 0..=N {
        let mut x = [start, start].concat();
        let report = picard_iteration(&op, &[0.0; 2 * N], &mut x, 0.5, step, |_| false).unwrap();
        assert_eq!(report.iterations, step);
        assert!(!report.converged);
        assert!((report.residual_norm - 512.0_f64.sqrt()).abs() <= 1e-12);
        let (left, right) = x.split_at(N);
        check_lanes(left, step);
        check_lanes(right, 3 * step);
        if step == N {
            assert_eq!(left, start);
            assert_eq!(right, start);
        } else {
            u[step] = left[SEED];
            v[step] = right[SEED];
        }
    }

    let mut histogram = BTreeMap::new();
    for t in 0..N {
        let corr: f64 = (0..N).map(|i| u[i] * v[(i + t) % N]).sum();
        let key = match corr {
            -9.0 => -9,
            -1.0 => -1,
            7.0 => 7,
            _ => panic!("unexpected correlation {corr} at shift {t}"),
        };
        *histogram.entry(key).or_insert(0) += 1;
    }
    assert_eq!(histogram, BTreeMap::from([(-9, 6), (-1, 15), (7, 10)]));
}
