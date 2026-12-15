use grass_scheduler::{picard_iteration, LinearOperator};

struct IdentityMinusLeslie;

impl LinearOperator for IdentityMinusLeslie {
    fn dimension(&self) -> usize {
        3
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        y[0] = x[0] - (2.0 * x[1] + 4.0 * x[2]);
        y[1] = x[1] - x[0] / 2.0;
        y[2] = x[2] - x[1] / 2.0;
    }
}

fn at_cap(mut ages: [f64; 3], cap: usize) -> [f64; 3] {
    let report = picard_iteration(&IdentityMinusLeslie, &[0.0; 3], &mut ages, 1.0, cap, |_| {
        false
    })
    .unwrap();
    assert_eq!(report.iterations, cap);
    assert!(!report.converged);
    assert!(report.initial_residual_norm.is_finite() && report.residual_norm.is_finite());
    assert!(ages.iter().all(|x| x.is_finite()));
    ages
}

fn renewal_count(n: i32) -> f64 {
    if n < 0 {
        return 0.0;
    }
    let mut count = 0;
    for j in 0..=n / 3 {
        let remaining = n - 3 * j;
        if remaining % 2 == 0 {
            let i = remaining / 2;
            // Choose the i positions of the two-step renewals among i + j events.
            count += (1..=i).fold(1, |ways, k| ways * (j + k) / k);
        }
    }
    f64::from(count)
}

#[test]
fn age_classes_match_ordered_renewal_counts() {
    for cap in 1..=18 {
        let ages = at_cap([1.0, 0.0, 0.0], cap);
        let n = cap as i32;
        let expected = [
            renewal_count(n),
            renewal_count(n - 1) / 2.0,
            renewal_count(n - 2) / 4.0,
        ];
        assert_eq!(ages, expected, "cap {cap}");
    }
}

fn growth_root() -> f64 {
    let (mut lo, mut hi) = (1.0, 2.0);
    for _ in 0..60 {
        let mid = (lo + hi) / 2.0;
        if mid * mid * mid < mid + 1.0 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    (lo + hi) / 2.0
}

fn proportions(ages: [f64; 3]) -> [f64; 3] {
    let total = ages.iter().sum::<f64>();
    assert!(total.is_finite() && total > 0.0);
    ages.map(|x| x / total)
}

fn assert_close(actual: f64, expected: f64, cap: usize) {
    assert!(
        (actual - expected).abs() <= 1e-11,
        "cap {cap}: got {actual}, expected {expected}"
    );
}

#[test]
fn reproductive_value_grows_and_stable_age_proportions_persist() {
    let r = growth_root();
    let value = |[a, b, c]: [f64; 3]| a + 2.0 * r * b + 4.0 * c / r;
    let initial = [2.0, 3.0, 1.0];
    let stable = [1.0, 1.0 / (2.0 * r), 1.0 / (4.0 * r * r)];
    let expected = proportions(stable);
    for cap in 1..=10 {
        assert_close(
            value(at_cap(initial, cap)),
            value(initial) * r.powi(cap as i32),
            cap,
        );
        let actual = proportions(at_cap(stable, cap));
        for (observed, target) in actual.into_iter().zip(expected) {
            assert_close(observed, target, cap);
        }
    }
}
