use grass_scheduler::{picard_iteration, LinearOperator};
use std::f64::consts::PI;

struct IdentityMinusTransfer {
    width: usize,
    a: u32,
    b: u32,
}

impl IdentityMinusTransfer {
    fn weight(&self, incoming: usize, outgoing: usize) -> u32 {
        if incoming & outgoing != 0 {
            return 0;
        }
        let occupied = incoming | outgoing;
        let mut weight = self.b.pow(outgoing.count_ones());
        let mut col = 0;
        while col < self.width {
            if occupied & (1 << col) != 0 {
                col += 1;
            } else if col + 1 < self.width && occupied & (1 << (col + 1)) == 0 {
                weight *= self.a;
                col += 2;
            } else {
                return 0;
            }
        }
        weight
    }

    fn diagonal_after(&self, start: usize, height: usize) -> f64 {
        let rhs = vec![0.0; self.dimension()];
        let mut x = rhs.clone();
        x[start] = 1.0;
        let report = picard_iteration(self, &rhs, &mut x, 1.0, height, |state| {
            state.iteration == height
        })
        .expect("fixed row count");
        assert!(report.converged);
        assert_eq!(report.iterations, height);
        assert!(x
            .iter()
            .all(|v| v.is_finite() && *v >= 0.0 && v.fract() == 0.0));
        x[start]
    }
}

impl LinearOperator for IdentityMinusTransfer {
    fn dimension(&self) -> usize {
        1 << self.width
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        y.copy_from_slice(x);
        for (outgoing, value) in y.iter_mut().enumerate() {
            for (incoming, &count) in x.iter().enumerate() {
                *value -= f64::from(self.weight(incoming, outgoing)) * count;
            }
        }
    }
}

#[test]
fn open_rectangles_match_cosine_product() {
    let term = |index: usize, length: usize, weight: u32| {
        (2.0 * f64::from(weight) * (PI * index as f64 / (length + 1) as f64).cos()).powi(2)
    };
    for (width, height, a, b, expected) in [(4, 6, 2, 1, 44_729.0), (6, 8, 1, 2, 4_523_259_481.0)] {
        let operator = IdentityMinusTransfer { width, a, b };
        let actual = operator.diagonal_after(0, height);
        assert_eq!(actual, expected);
        let mut product = 1.0;
        for j in 1..=width / 2 {
            for k in 1..=height / 2 {
                product *= term(j, width, a) + term(k, height, b);
            }
        }
        assert!((product - product.round()).abs() < 0.001, "{product}");
        assert_eq!(actual, product.round());
    }
}

fn match_cylinder(used: &mut [bool; 20], seams: usize, weight: u32, totals: &mut [u32; 5]) {
    let Some(cell) = used.iter().position(|&taken| !taken) else {
        totals[seams] += weight;
        return;
    };
    used[cell] = true;
    // The first free cell can only pair with a higher-numbered neighbor.
    for (neighbor, edge_weight, seam) in [
        ((cell % 4 != 3).then_some(cell + 1), 2, 0),
        ((cell < 16).then_some(cell + 4), 3, 0),
        ((cell < 4).then_some(cell + 16), 3, 1),
    ] {
        if let Some(other) = neighbor {
            if !used[other] {
                used[other] = true;
                match_cylinder(used, seams + seam, weight * edge_weight, totals);
                used[other] = false;
            }
        }
    }
    used[cell] = false;
}

#[test]
fn cylinder_seam_sectors_match_vertex_pairings() {
    let operator = IdentityMinusTransfer {
        width: 4,
        a: 2,
        b: 3,
    };
    let mut sectors = [0.0; 5];
    for start in 0..operator.dimension() {
        sectors[start.count_ones() as usize] += operator.diagonal_after(start, 5);
    }
    assert_eq!(sectors, [876_580.0, 0.0, 820_800.0, 0.0, 180_144.0]);
    let mut totals = [0; 5];
    match_cylinder(&mut [false; 20], 0, 1, &mut totals);
    assert_eq!(sectors, totals.map(f64::from));
}
