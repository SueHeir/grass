use grass_scheduler::{picard_iteration, LinearOperator};

const WEIGHTS: [u32; 4] = [1, 2, 3, 4];

struct IdentityMinusDraw {
    quota: usize,
}

impl LinearOperator for IdentityMinusDraw {
    fn dimension(&self) -> usize {
        (self.quota + 1).pow(4)
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        y.copy_from_slice(x);
        let base = self.quota + 1;
        for (state, &mass) in x.iter().enumerate() {
            let mut stride = 1;
            for weight in WEIGHTS {
                let count = (state / stride) % base;
                let next = if count == self.quota {
                    state
                } else {
                    state + stride
                };
                y[next] -= f64::from(weight) * mass;
                stride *= base;
            }
        }
    }
}

fn inventory(quota: usize, n: u32) -> Vec<f64> {
    let operator = IdentityMinusDraw { quota };
    let rhs = vec![0.0; operator.dimension()];
    let mut mass = rhs.clone();
    mass[0] = 1.0;
    let steps = n as usize;
    let report = picard_iteration(&operator, &rhs, &mut mass, 1.0, steps, |state| {
        state.iteration == steps
    })
    .expect("weighted draw iteration");
    assert!(report.converged);
    assert_eq!(report.iterations, steps);
    assert_eq!(
        mass.iter().sum::<f64>(),
        10_u64.pow(n) as f64,
        "quota={quota}, n={n}"
    );
    mass
}

fn completion_flux(last: usize, n: u32) -> i64 {
    let mut flux = 0;
    for subset in 0_u32..16 {
        if subset & (1 << last) != 0 {
            continue;
        }
        let mut sum = 0_i64;
        for (i, weight) in WEIGHTS.into_iter().enumerate() {
            if subset & (1 << i) != 0 {
                sum += i64::from(weight);
            }
        }
        let sign = (-1_i64).pow(3 - subset.count_ones());
        flux += sign * i64::from(WEIGHTS[last]) * sum.pow(n - 1);
    }
    flux
}

#[test]
fn last_new_category_flux_matches_inclusion_exclusion() {
    let mut mass = inventory(1, 0);
    let full = mass.len() - 1;
    for n in 1..=10 {
        let mut completed = 10.0 * mass[full];
        for (i, weight) in WEIGHTS.into_iter().enumerate() {
            let flux = f64::from(weight) * mass[full ^ (1 << i)];
            assert_eq!(flux, completion_flux(i, n) as f64, "n={n}, last={i}");
            completed += flux;
        }
        mass = inventory(1, n);
        assert_eq!(mass[full], completed, "n={n}");
    }
    assert_eq!(mass[full], 5_459_004_000.0);
}

fn factorial(n: u32) -> u64 {
    (1..=u64::from(n)).product()
}

fn multinomial_mass(n: u32) -> u64 {
    let mut total = 0;
    for a in 2..=n - 6 {
        for b in 2..=n - a - 4 {
            for c in 2..=n - a - b - 2 {
                let counts = [a, b, c, n - a - b - c];
                let arrangements = factorial(n) / counts.map(factorial).iter().product::<u64>();
                let weight = WEIGHTS
                    .into_iter()
                    .zip(counts)
                    .map(|(w, count)| u64::from(w).pow(count))
                    .product::<u64>();
                total += arrangements * weight;
            }
        }
    }
    total
}

#[test]
fn two_of_each_matches_weighted_multinomial_sum() {
    for n in 7..=12 {
        let mass = inventory(2, n);
        assert_eq!(mass[mass.len() - 1], multinomial_mass(n) as f64, "n={n}");
    }
}
