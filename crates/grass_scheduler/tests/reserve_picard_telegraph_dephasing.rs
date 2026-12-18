use grass_scheduler::{picard_iteration, LinearOperator};

struct IdentityMinusTelegraph {
    p: f64,
    z: (f64, f64),
}

impl LinearOperator for IdentityMinusTelegraph {
    fn dimension(&self) -> usize {
        4
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        let p = self.p;
        let q = 1.0 - p;
        let (c, s) = self.z;
        let ar = q * x[0] + p * x[2];
        let ai = q * x[1] + p * x[3];
        let br = p * x[0] + q * x[2];
        let bi = p * x[1] + q * x[3];

        y[0] = x[0] - (c * ar - s * ai);
        y[1] = x[1] - (s * ar + c * ai);
        y[2] = x[2] - (c * br + s * bi);
        y[3] = x[3] - (c * bi - s * br);
    }
}

fn capped_state(operator: &IdentityMinusTelegraph, n: usize) -> [f64; 4] {
    let mut x = [0.5, 0.0, 0.5, 0.0];
    let report = picard_iteration(operator, &[0.0; 4], &mut x, 1.0, n, |_| false).unwrap();
    assert_eq!(report.iterations, n);
    assert!(!report.converged, "n={n}");
    assert!(report.residual_norm.is_finite(), "n={n}");
    x
}

fn check_lanes(n: usize, actual: [f64; 4], expected: [f64; 4], tolerance: f64) {
    for i in 0..4 {
        assert!(
            (actual[i] - expected[i]).abs() <= tolerance,
            "n={n}, lane={i}: got {}, expected {}",
            actual[i],
            expected[i]
        );
    }
}

#[test]
fn conditional_coherences_match_sign_words() {
    let p = 0.25_f64;
    let operator = IdentityMinusTelegraph {
        p,
        z: (3.0 / 5.0, 4.0 / 5.0),
    };
    let theta = 4.0_f64.atan2(3.0);
    for n in 1..=10 {
        let mut expected = [0.0; 4];
        for word in 0..(1_usize << n) {
            let mut switches = 0;
            let mut sum = 0;
            let mut previous = 0;
            for k in 0..n {
                let sign = if word & (1 << k) == 0 { 1 } else { -1 };
                if k > 0 && sign != previous {
                    switches += 1;
                }
                sum += sign;
                previous = sign;
            }
            let weight = 0.5 * p.powi(switches) * (1.0 - p).powi(n as i32 - 1 - switches);
            let (sin, cos) = (theta * f64::from(sum)).sin_cos();
            let lane = if previous == 1 { 0 } else { 2 };
            expected[lane] += weight * cos;
            expected[lane + 1] += weight * sin;
        }
        check_lanes(n, capped_state(&operator, n), expected, 1e-13);
    }
}

#[test]
fn scaled_coherences_match_repeated_root_transition() {
    let operator = IdentityMinusTelegraph {
        p: 3.0 / 8.0,
        z: (4.0 / 5.0, 3.0 / 5.0),
    };
    for n in 1..=25 {
        let scale = 2.0_f64.powi(n as i32);
        let scaled = capped_state(&operator, n).map(|v| scale * v);
        let re = 0.5 + 3.0 * n as f64 / 10.0;
        let im = 3.0 * n as f64 / 5.0;
        check_lanes(n, scaled, [re, im, re, -im], 1e-11);
    }
}
