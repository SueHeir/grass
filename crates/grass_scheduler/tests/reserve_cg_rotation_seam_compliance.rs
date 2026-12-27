use grass_scheduler::iterative::{conjugate_gradient, LinearOperator};

struct SeamLoop<const D: usize> {
    edges: usize,
    rotation: [[f64; D]; D],
}

struct Network<'a, const D: usize>(&'a [SeamLoop<D>]);

impl<const D: usize> LinearOperator for Network<'_, D> {
    fn dimension(&self) -> usize {
        D * (1 + self.0.iter().map(|l| l.edges - 1).sum::<usize>())
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        y.fill(0.0);
        let mut next = D;
        for ring in self.0 {
            let mut prev = 0;
            for _ in 1..ring.edges {
                for k in 0..D {
                    let d = x[prev + k] - x[next + k];
                    y[prev + k] += d;
                    y[next + k] -= d;
                }
                prev = next;
                next += D;
            }
            for (i, row) in ring.rotation.iter().enumerate() {
                let endpoint = row.iter().zip(&x[..D]).map(|(r, u)| r * u).sum::<f64>();
                let d = x[prev + i] - endpoint;
                y[prev + i] += d;
                for (root, r) in y[..D].iter_mut().zip(row) {
                    *root -= r * d;
                }
            }
        }
    }
}

fn check(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 1e-10,
        "got {actual}, expected {expected}"
    );
}

fn solve<const D: usize>(op: Network<'_, D>, load: [f64; D]) -> Vec<f64> {
    let mut rhs = vec![0.0; op.dimension()];
    rhs[..D].copy_from_slice(&load);
    let mut x = vec![0.0; op.dimension()];
    let report = conjugate_gradient(&op, &rhs, &mut x, 96, |s| s.residual_norm <= 1e-12)
        .expect("positive stiffness for the complete network");
    assert!(report.converged && report.iterations <= 96, "{report:?}");
    assert!(report.initial_residual_norm.is_finite());
    assert!(report.residual_norm.is_finite() && report.residual_norm <= 1e-12);
    assert!(x.iter().all(|v| v.is_finite()));

    let mut ax = vec![0.0; op.dimension()];
    op.apply(&x, &mut ax);
    let residual = ax.iter().zip(rhs).map(|(a, b)| a - b).fold(0.0, f64::hypot);
    check(residual, 0.0);
    x
}

#[test]
fn planar_seam_interpolates_every_node() {
    let c = 3.0 / 5.0;
    let s = 4.0 / 5.0;
    let ring = SeamLoop {
        edges: 7,
        rotation: [[c, -s], [s, c]],
    };
    let b = [2.0, -1.0];
    let x = solve(Network(&[ring]), b);
    let rb = [2.0, 1.0];
    for (j, node) in x.as_chunks::<2>().0.iter().enumerate() {
        let j = j as f64;
        for k in 0..2 {
            check(node[k], ((7.0 - j) * b[k] + j * rb[k]) / (2.0 - 2.0 * c));
        }
    }
}

fn squared_edges(root: &[f64], private: &[f64], endpoint: [f64; 3]) -> f64 {
    let mut prev = root;
    let mut total = 0.0;
    for node in private
        .as_chunks::<3>()
        .0
        .iter()
        .chain(std::iter::once(&endpoint))
    {
        for (a, b) in prev.iter().zip(node) {
            total += (a - b) * (a - b);
        }
        prev = node;
    }
    total
}

#[test]
fn nonparallel_half_turns_fix_root_and_split_edge_energy() {
    let rings = [
        SeamLoop {
            edges: 4,
            rotation: [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, -1.0]],
        },
        SeamLoop {
            edges: 5,
            rotation: [
                [-7.0 / 25.0, 24.0 / 25.0, 0.0],
                [24.0 / 25.0, 7.0 / 25.0, 0.0],
                [0.0, 0.0, -1.0],
            ],
        },
    ];
    let x = solve(Network(&rings), [0.0, 1.0, 1.0]);
    let (root, private) = x.split_at(3);
    // Eliminating interiors gives sum 4(I-aa^T)/n, with no common axial null mode.
    check(root[0], 3.0 / 4.0);
    check(root[1], 1.0);
    check(root[2], 5.0 / 9.0);

    let (first, second) = private.split_at(3 * 3);
    let [u, v, w] = [root[0], root[1], root[2]];
    check(squared_edges(root, first, [u, -v, -w]), 1.0 + 25.0 / 81.0);
    let projection = (3.0 * u + 4.0 * v) / 5.0;
    let endpoint = [
        2.0 * projection * 3.0 / 5.0 - u,
        2.0 * projection * 4.0 / 5.0 - v,
        -w,
    ];
    check(squared_edges(root, second, endpoint), 20.0 / 81.0);
}
