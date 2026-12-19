use grass_multi::{OuterIteration, Relaxation};

type Edges = [(usize, usize); 4];
const CHAIN: Edges = [(0, 1), (1, 2), (2, 3), (3, 4)];
const DIAMOND: Edges = [(0, 1), (0, 2), (1, 3), (2, 3)];

fn project<const N: usize>(y: [i32; N], edges: Edges) -> [f64; N] {
    const TOL: f64 = 1e-13;
    const CAP: u32 = 512;
    let primal = |lambda: &[f64]| {
        let mut x = y.map(f64::from);
        for ((i, j), &l) in edges.into_iter().zip(lambda) {
            x[i] -= l;
            x[j] += l;
        }
        x
    };
    let mut outer = OuterIteration::new(vec![0.0; edges.len()], Relaxation::Fixed(0.5), TOL, CAP);
    while !outer.done() {
        let lambda = outer.input();
        let x = primal(lambda);
        let raw: [f64; 4] = std::array::from_fn(|k| {
            let (i, j) = edges[k];
            (lambda[k] + 0.5 * (x[i] - x[j])).max(0.0)
        });
        let next = outer.observe(&raw);
        assert!(
            next.iter().all(|&l| l.is_finite() && l >= 0.0),
            "y={y:?}, lambda={next:?}"
        );
    }
    assert!(
        outer.converged() && outer.iters() < CAP,
        "y={y:?}, outer={outer:?}"
    );
    assert!(outer.residual_norm() <= TOL, "y={y:?}, outer={outer:?}");
    primal(outer.input())
}

#[derive(Default)]
struct Coverage {
    cases: usize,
    partial: bool,
    full: bool,
}

impl Coverage {
    fn check<const N: usize>(&mut self, y: [i32; N], edges: Edges, expected: [f64; N]) {
        let x = project(y, edges);
        for i in 0..N {
            assert!(
                (x[i] - expected[i]).abs() <= 1e-11,
                "y={y:?}, i={i}, x={x:?}, expected={expected:?}"
            );
        }
        self.cases += 1;
        if edges
            .iter()
            .any(|&(i, j)| y[i] > y[j] && expected[i] == expected[j])
        {
            if expected.iter().all(|&v| v == expected[0]) {
                self.full = true;
            } else {
                self.partial = true;
            }
        }
    }
}

#[test]
fn chain_permutations_match_interval_means() {
    fn visit(mut y: [i32; 5], start: usize, coverage: &mut Coverage) {
        if start == y.len() {
            let expected = std::array::from_fn(|i| {
                (0..=i)
                    .map(|a| {
                        (i..y.len())
                            .map(|b| {
                                let interval = &y[a..=b];
                                f64::from(interval.iter().sum::<i32>()) / interval.len() as f64
                            })
                            .fold(f64::INFINITY, f64::min)
                    })
                    .fold(f64::NEG_INFINITY, f64::max)
            });
            coverage.check(y, CHAIN, expected);
            return;
        }
        for j in start..y.len() {
            y.swap(start, j);
            visit(y, start + 1, coverage);
            y.swap(start, j);
        }
    }
    let mut coverage = Coverage::default();
    visit([0, 1, 2, 3, 4], 0, &mut coverage);
    assert_eq!(coverage.cases, 120);
    assert!(coverage.partial && coverage.full);
}

fn diamond_oracle(y: [i32; 4]) -> [f64; 4] {
    let mut best = None;
    let mut partitions = 0;
    // Label blocks in order of first appearance.
    for b in 0..=1 {
        for c in 0..=b + 1 {
            for d in 0..=b.max(c) + 1 {
                partitions += 1;
                let blocks = [0, b, c, d];
                let mut sums = [0; 4];
                let mut sizes = [0; 4];
                for (block, value) in blocks.into_iter().zip(y) {
                    sums[block] += 12 * value;
                    sizes[block] += 1;
                }
                let x = blocks.map(|block| sums[block] / sizes[block]);
                if DIAMOND.iter().any(|&(i, j)| x[i] > x[j]) {
                    continue;
                }
                let error: i32 = x.into_iter().zip(y).map(|(v, t)| (v - 12 * t).pow(2)).sum();
                if best.is_none_or(|(min_error, _)| error < min_error) {
                    best = Some((error, x));
                }
            }
        }
    }
    assert_eq!(partitions, 15);
    best.expect("one block is always feasible")
        .1
        .map(|v| f64::from(v) / 12.0)
}

#[test]
fn diamond_ternary_inputs_match_exact_partition_minimum() {
    let mut coverage = Coverage::default();
    for mut code in 0..81 {
        let y = std::array::from_fn(|_| {
            let value = [-2, 0, 3][code % 3];
            code /= 3;
            value
        });
        coverage.check(y, DIAMOND, diamond_oracle(y));
    }
    assert_eq!(coverage.cases, 81);
    assert!(coverage.partial && coverage.full);
}
