use grass_scheduler::{conjugate_gradient, LinearOperator};

const TOL: f64 = 1e-12;

struct GroundedNetwork {
    ground: usize,
    edges: Vec<(usize, usize, f64)>,
}

impl LinearOperator for GroundedNetwork {
    fn dimension(&self) -> usize {
        self.ground
    }

    fn apply(&self, u: &[f64], out: &mut [f64]) {
        out.fill(0.0);
        // Ground is the last vertex and always the second endpoint of its edges.
        for &(i, j, c) in &self.edges {
            let voltage_j = if j == self.ground { 0.0 } else { u[j] };
            let current = c * (u[i] - voltage_j);
            out[i] += current;
            if j != self.ground {
                out[j] -= current;
            }
        }
    }
}

fn check(actual: f64, expected: f64) {
    assert!(
        actual.is_finite() && (actual - expected).abs() <= TOL,
        "expected {expected}, got {actual}"
    );
}

fn solve(network: &GroundedNetwork) -> (Vec<f64>, usize) {
    let mut rhs = vec![0.0; network.dimension()];
    rhs[0] = 1.0;
    let mut u = vec![0.0; network.dimension()];
    let report = conjugate_gradient(network, &rhs, &mut u, 10, |state| {
        state.residual_norm <= TOL
    })
    .expect("grounded network solve failed");
    assert!(report.converged, "{report:?}");
    check(report.initial_residual_norm, 1.0);
    check(report.residual_norm, 0.0);
    u.push(0.0);
    (u, report.iterations)
}

#[test]
fn cube_potentials_power_and_ground_outflow() {
    let mut edges = Vec::new();
    for i in 0..8 {
        for bit in 0..3 {
            let j = i ^ (1 << bit);
            if i < j {
                edges.push((i, j, 1.0));
            }
        }
    }
    assert_eq!(edges.len(), 12);
    let cube = GroundedNetwork { ground: 7, edges };
    let (u, steps) = solve(&cube);
    assert_eq!(steps, 3);
    let by_weight = [5.0 / 6.0, 0.5, 1.0 / 3.0, 0.0];
    for (vertex, &voltage) in u.iter().enumerate() {
        check(voltage, by_weight[vertex.count_ones() as usize]);
    }

    let mut power = 0.0;
    let mut ground_outflow = 0.0;
    for &(i, j, _) in &cube.edges {
        let drop = u[i] - u[j];
        power += drop * drop;
        if j == cube.ground {
            ground_outflow -= drop;
        }
    }
    check(power, 5.0 / 6.0);
    check(ground_outflow, -1.0);
}

#[test]
fn wheatstone_resistance_and_pairwise_sensitivity() {
    let cases = [0.0, 1.0, 4.0].map(|g| {
        let bridge = GroundedNetwork {
            ground: 3,
            edges: vec![
                (0, 1, 1.0),
                (1, 3, 2.0),
                (0, 2, 2.0),
                (2, 3, 1.0),
                (1, 2, g),
            ],
        };
        let (u, _) = solve(&bridge);
        let denominator = 4.0 + 3.0 * g;
        let s = (3.0 + 2.0 * g) / denominator;
        check(u[0], s);
        check(u[1], (s - 1.0 / denominator) / 2.0);
        check(u[2], (s + 1.0 / denominator) / 2.0);
        (g, u[0], u[2] - u[1])
    });

    for (i, &(g, s_g, drop_g)) in cases.iter().enumerate() {
        for &(h, s_h, drop_h) in &cases[i + 1..] {
            assert!(s_g > s_h, "resistance did not decrease from g={g} to h={h}");
            check(s_g - s_h, (h - g) * drop_g * drop_h);
        }
    }
}
