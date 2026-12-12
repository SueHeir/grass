use grass_scheduler::iterative::{conjugate_gradient, LinearOperator};

type Vector = [f64; 4];
const DIAG: Vector = [1.0, 3.0, 5.0, 9.0];
const B: Vector = [1.0, 2.0, -1.0, 3.0];
const TOL: f64 = 1e-13;

struct Diagonal;

impl LinearOperator for Diagonal {
    fn dimension(&self) -> usize {
        DIAG.len()
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        for i in 0..DIAG.len() {
            y[i] = DIAG[i] * x[i];
        }
    }
}

fn iterate(cap: usize) -> Vector {
    let mut x = [0.0; 4];
    let report = conjugate_gradient(&Diagonal, &B, &mut x, cap, |_| false).unwrap();
    assert_eq!(report.iterations, cap);
    assert!(!report.converged);
    x
}

fn a_inner(x: &Vector, y: &Vector) -> f64 {
    (0..4).map(|i| x[i] * DIAG[i] * y[i]).sum()
}

fn objective(x: &Vector) -> f64 {
    0.5 * a_inner(x, x) - (0..4).map(|i| B[i] * x[i]).sum::<f64>()
}

#[test]
fn cap_two_matches_galerkin_solution_in_krylov_plane() {
    let ab = std::array::from_fn(|i| DIAG[i] * B[i]);
    let g00 = a_inner(&B, &B);
    let g01 = a_inner(&B, &ab);
    let g11 = a_inner(&ab, &ab);
    let rhs0: f64 = B.iter().map(|v| v * v).sum();
    let rhs1 = g00;
    let det = g00 * g11 - g01 * g01;
    assert!(det > 0.0);
    let c0 = (g11 * rhs0 - g01 * rhs1) / det;
    let c1 = (g00 * rhs1 - g01 * rhs0) / det;

    let x = iterate(2);
    for i in 0..4 {
        let expected = c0 * B[i] + c1 * ab[i];
        assert!(
            (x[i] - expected).abs() <= TOL,
            "x[{i}] = {}, expected {expected}",
            x[i]
        );
    }
}

#[test]
fn first_three_displacements_are_a_orthogonal_and_account_for_energy_drop() {
    let mut previous = [0.0; 4];
    let mut steps = Vec::new();
    for cap in 1..=3 {
        let x = iterate(cap);
        let step = std::array::from_fn(|i| x[i] - previous[i]);
        for (j, earlier) in steps.iter().enumerate() {
            let product = a_inner(earlier, &step);
            assert!(
                product.abs() <= TOL,
                "steps {} and {cap}: A-product {product}",
                j + 1
            );
        }
        let decrease = objective(&previous) - objective(&x);
        let expected = 0.5 * a_inner(&step, &step);
        assert!(decrease > 0.0, "cap {cap}: decrease {decrease}");
        assert!(
            (decrease - expected).abs() <= TOL,
            "cap {cap}: decrease {decrease}, expected {expected}"
        );
        steps.push(step);
        previous = x;
    }
}
