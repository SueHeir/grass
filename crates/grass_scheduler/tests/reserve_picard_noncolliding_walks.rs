use grass_scheduler::iterative::{picard_iteration, LinearOperator};

const START: [i32; 3] = [0, 2, 4];

struct Walks {
    states: Vec<[i32; 3]>,
}

impl Walks {
    fn new(wall: bool) -> Self {
        let mut states = Vec::new();
        let lower = if wall { 0 } else { -9 };
        for a in lower..=13 {
            for b in (a + 2..=13).step_by(2) {
                for c in (b + 2..=13).step_by(2) {
                    states.push([a, b, c]);
                }
            }
        }
        Self { states }
    }
}

impl LinearOperator for Walks {
    fn dimension(&self) -> usize {
        self.states.len()
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        y.copy_from_slice(x);
        for (&[a, b, c], &mass) in self.states.iter().zip(x) {
            for da in [-1, 1] {
                for db in [-1, 1] {
                    for dc in [-1, 1] {
                        if let Ok(lane) = self.states.binary_search(&[a + da, b + db, c + dc]) {
                            y[lane] -= mass;
                        }
                    }
                }
            }
        }
    }
}

fn single(steps: i32, displacement: i32) -> i64 {
    let twice_up = steps + displacement;
    if twice_up % 2 != 0 || !(0..=2 * steps).contains(&twice_up) {
        return 0;
    }
    (1..=twice_up / 2).fold(1, |count, k| {
        count * i64::from(steps - k + 1) / i64::from(k)
    })
}

fn determinant(steps: i32, end: [i32; 3], wall: bool) -> i64 {
    let [[a, b, c], [d, e, f], [g, h, i]] = START.map(|start| {
        end.map(|dest| {
            let direct = single(steps, dest - start);
            if wall {
                direct - single(steps, dest + start + 2)
            } else {
                direct
            }
        })
    });
    a * e * i + b * f * g + c * d * h - c * e * g - b * d * i - a * f * h
}

fn check(wall: bool, returns: f64, survivors: f64, squared_norm: i64) {
    let walks = Walks::new(wall);
    let origin = walks.states.binary_search(&START).unwrap();
    let rhs = vec![0.0; walks.dimension()];
    let mut x = rhs.clone();
    x[origin] = 1.0;
    let report = picard_iteration(&walks, &rhs, &mut x, 1.0, 8, |_| false).unwrap();
    assert_eq!(report.iterations, 8);
    assert!(!report.converged);
    assert_eq!(x[origin], returns);
    assert_eq!(x.iter().sum::<f64>(), survivors);

    // The residual is layer nine minus layer eight, with disjoint parity supports.
    let mut sum_squares = 0;
    for (&end, &actual) in walks.states.iter().zip(&x) {
        let eight = determinant(8, end, wall);
        let nine = determinant(9, end, wall);
        assert_eq!(actual, eight as f64, "endpoint {end:?}");
        sum_squares += eight * eight + nine * nine;
    }
    assert_eq!(sum_squares, squared_norm);
    let expected = (squared_norm as f64).sqrt();
    assert!(report.residual_norm.is_finite());
    assert!(
        (report.residual_norm - expected).abs() <= 1e-8,
        "expected {expected}, got {}",
        report.residual_norm
    );
}

#[test]
fn free_noncolliding_walks() {
    check(false, 24_696.0, 1_244_672.0, 1_405_401_337_912);
}

#[test]
fn noncolliding_walks_with_absorbing_wall() {
    check(true, 330.0, 24_696.0, 959_387_520);
}
