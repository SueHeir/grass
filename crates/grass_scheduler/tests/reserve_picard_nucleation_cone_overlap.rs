use grass_scheduler::iterative::{picard_iteration, LinearOperator};

struct IdentityMinusGrowth {
    sites: usize,
    base: u32,
    periodic: bool,
}

impl LinearOperator for IdentityMinusGrowth {
    fn dimension(&self) -> usize {
        1 << self.sites
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        y.copy_from_slice(x);
        let full = self.dimension() - 1;
        for (mask, &count) in x.iter().enumerate() {
            let mut grown = mask | (mask >> 1) | ((mask << 1) & full);
            if self.periodic {
                grown |= (mask >> (self.sites - 1)) | ((mask & 1) << (self.sites - 1));
            }
            for seeds in 0..self.dimension() {
                let weight = (self.base - 1).pow(self.sites as u32 - seeds.count_ones());
                y[grown | seeds] -= count * f64::from(weight);
            }
        }
    }
}

fn histories(op: &IdentityMinusGrowth, steps: usize) -> Vec<f64> {
    let rhs = vec![0.0; op.dimension()];
    let mut x = rhs.clone();
    x[0] = 1.0;
    let report = picard_iteration(op, &rhs, &mut x, 1.0, steps, |_| false).unwrap();
    assert_eq!(report.iterations, steps);
    assert!(!report.converged);
    let total = op.base.pow((op.sites * steps) as u32);
    assert_eq!(x.iter().sum::<f64>(), f64::from(total));
    x
}

#[test]
fn ring_vacancies_match_cyclic_cone_unions() {
    const N: usize = 7;
    let ring = IdentityMinusGrowth {
        sites: N,
        base: 2,
        periodic: true,
    };
    let distance = |a: usize, b: usize| {
        let d = a.abs_diff(b);
        d.min(N - d)
    };
    for t in 1..=3 {
        let x = histories(&ring, t);
        for d in 0..=N / 2 {
            let mut cone = 0;
            for age in 0..t {
                cone += (0..N)
                    .filter(|&i| distance(i, 0).min(distance(i, d)) <= age)
                    .count();
            }
            let expected = 1_u32 << (N * t - cone);
            if t == 3 {
                assert_eq!(expected, [4096, 512, 128, 64][d]);
            }
            for start in 0..N {
                let pair = (1 << start) | (1 << ((start + d) % N));
                let vacant: f64 = x
                    .iter()
                    .enumerate()
                    .filter(|(mask, _)| mask & pair == 0)
                    .map(|(_, count)| count)
                    .sum();
                assert_eq!(vacant, f64::from(expected), "t={t}, start={start}, d={d}");
            }
        }
    }
}

#[test]
fn open_chain_coverage_matches_vacancy_inclusion_exclusion() {
    const N: usize = 5;
    let chain = IdentityMinusGrowth {
        sites: N,
        base: 4,
        periodic: false,
    };
    for t in 1..=3 {
        let x = histories(&chain, t);
        let mut covered = 0_i64;
        for subset in 0_usize..(1 << N) {
            let mut c = 0;
            for age in 0..t {
                for site in 0..N {
                    let targets = site.saturating_sub(age)..=(site + age).min(N - 1);
                    if targets.into_iter().any(|j| subset & (1 << j) != 0) {
                        c += 1;
                    }
                }
            }
            let sign = if subset.count_ones() % 2 == 0 { 1 } else { -1 };
            covered += sign * 3_i64.pow(c) * 4_i64.pow((N * t) as u32 - c);
        }
        assert_eq!(covered, [1, 234_067, 695_164_105][t - 1]);
        assert_eq!(x[(1 << N) - 1], covered as f64, "t={t}");
    }
}
