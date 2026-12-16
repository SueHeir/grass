use grass_scheduler::{picard_iteration, LinearOperator};

struct IdentityMinus(fn([f64; 2]) -> [f64; 2]);

impl LinearOperator for IdentityMinus {
    fn dimension(&self) -> usize {
        2
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        let [u, v] = (self.0)([x[0], x[1]]);
        y[0] = x[0] - u;
        y[1] = x[1] - v;
    }
}

fn iterate(op: &IdentityMinus, rhs: [f64; 2], mut x: [f64; 2], cap: usize) -> [i64; 2] {
    let report = picard_iteration(op, &rhs, &mut x, 1.0, cap, |_| false).unwrap();
    assert_eq!(report.iterations, cap);
    assert!(!report.converged);
    x.map(|lane| {
        assert!(lane.is_finite() && lane.fract() == 0.0, "cap={cap}: {lane}");
        assert!(lane.abs() <= f64::from(i32::MAX));
        lane as i64
    })
}

fn fox_closures(m: i64, k: usize) -> i64 {
    let mut count = 0;
    for a in 0..m {
        for b in 0..m {
            for c in 0..m {
                let (mut x, mut y, mut z) = (a, b, c);
                for _ in 0..k {
                    (x, y, z) = (x, z, (2 * z - y).rem_euclid(m));
                    (x, y, z) = ((2 * x - y).rem_euclid(m), x, z);
                }
                if (x, y, z) == (a, b, c) {
                    count += 1;
                }
            }
        }
    }
    count
}

#[test]
fn fixed_pairs_lift_to_fox_closures() {
    // T acts on (b-c, a-b); the invariant a-b+c gives m lifts per fixed pair.
    let op = IdentityMinus(|[x, y]| [2.0 * x + y, x + y]);
    for k in 1..=4 {
        let [a, c] = iterate(&op, [0.0; 2], [1.0, 0.0], k);
        let [b, d] = iterate(&op, [0.0; 2], [0.0, 1.0], k);
        for m in [4, 5, 9] {
            let mut fixed = 0;
            for x in 0..m {
                for y in 0..m {
                    if (a * x + b * y).rem_euclid(m) == x && (c * x + d * y).rem_euclid(m) == y {
                        fixed += 1;
                    }
                }
            }
            let total = m * fixed;
            assert_eq!(total, fox_closures(m, k), "m={m}, k={k}");
            match (m, k) {
                (5, 2) => assert_eq!(total, 25),
                (4, 3) => assert_eq!(total, 64),
                (9, 4) => assert_eq!(total, 81),
                _ => {}
            }
        }
    }
}

#[test]
fn affine_burau_full_twists_follow_geometric_sum() {
    fn u([x, y]: [f64; 2]) -> [f64; 2] {
        [-2.0 * x + y, y]
    }

    fn v([x, y]: [f64; 2]) -> [f64; 2] {
        [x, 2.0 * x - 2.0 * y]
    }

    let op = IdentityMinus(|x| u(v(x)));
    let mut scale = 1_i64;
    for j in 1..=5 {
        let actual = iterate(&op, [2.0, -1.0], [1.0, 0.0], 3 * j);
        // One full twist maps x to 8x + (-8, -3).
        scale *= 8;
        let sum = (scale - 1) / 7;
        assert_eq!(actual, [scale - 8 * sum, -3 * sum], "j={j}");
    }
}
