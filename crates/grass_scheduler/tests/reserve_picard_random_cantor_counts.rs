use grass_scheduler::{picard_iteration, LinearOperator};

const STATES: usize = 33;

struct IdentityMinusSubdivision;

impl LinearOperator for IdentityMinusSubdivision {
    fn dimension(&self) -> usize {
        STATES
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        y.fill(0.0);
        // Absorbing counts contribute zero columns to I - T.
        for (w, &mass) in x[..=16].iter().enumerate() {
            y[w] += mass;
            let unit = mass / f64::from(1_u32 << w);
            let mut choose = 1;
            for k in 0..=w {
                y[w + k] -= unit * choose as f64;
                choose = choose * (w - k) / (k + 1);
            }
        }
    }
}

fn distribution(budget: usize) -> [f64; STATES] {
    let mut counts = [0.0; STATES];
    counts[1] = 1.0;
    let report = picard_iteration(
        &IdentityMinusSubdivision,
        &[0.0; STATES],
        &mut counts,
        1.0,
        budget,
        |_| false,
    )
    .expect("matching count dimensions");
    assert_eq!(report.iterations, budget);
    assert!(!report.converged);
    counts
}

#[test]
fn each_generation_has_exact_support_mass_and_moments() {
    for t in 1..=5 {
        let counts = distribution(t);
        let mut mean = 0.0;
        let mut second_moment = 0.0;
        for (w, &p) in counts.iter().enumerate() {
            assert!(p >= 0.0, "generation {t}, count {w}: {p}");
            assert_eq!(
                p > 0.0,
                (1..=(1 << t)).contains(&w),
                "generation {t}, count {w}"
            );
            mean += p * w as f64;
            second_moment += p * (w * w) as f64;
        }
        assert_eq!(counts.iter().sum::<f64>(), 1.0);
        let previous = (1..t).fold(1.0, |power, _| 1.5 * power);
        let m = 1.5 * previous;
        assert_eq!(mean, m);
        assert_eq!(second_moment - mean * mean, 0.5 * previous * (m - 1.0));
    }
}

#[test]
fn fifth_generation_matches_first_split_convolution() {
    let mut f = vec![0.0, 1.0];
    for _ in 0..5 {
        let mut next = vec![0.0; 2 * f.len() - 1];
        for (i, &left) in f.iter().enumerate() {
            next[i] += 0.5 * left;
            for (j, &right) in f.iter().enumerate() {
                next[i + j] += 0.5 * left * right;
            }
        }
        f = next;
    }

    let counts = distribution(5);
    assert_eq!(counts.as_slice(), f.as_slice());
    assert_eq!(counts[1], 1.0 / 32.0);
    assert_eq!(counts[2], 31.0 / 512.0);
    assert_eq!(counts[31], 16.0 / f64::from(1_u32 << 31));
    assert_eq!(counts[32], 1.0 / f64::from(1_u32 << 31));
}
