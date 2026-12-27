use grass_multi::{OuterIteration, Relaxation};

const EDGES: [(usize, usize, f64); 7] = [
    (0, 1, 0.41),
    (1, 2, -0.52),
    (2, 3, 0.33),
    (3, 4, 0.62),
    (2, 5, -0.48),
    (5, 6, 0.55),
    (5, 7, -0.37),
];

fn start() -> OuterIteration {
    OuterIteration::new(
        vec![0.0; 2 * EDGES.len()],
        Relaxation::Fixed(1.0),
        1e-14,
        32,
    )
}

fn field(h: &[f64; 8], messages: &[f64], site: usize, exclude: Option<usize>) -> f64 {
    let mut total = h[site];
    for (&(a, b, _), pair) in EDGES.iter().zip(messages.as_chunks::<2>().0) {
        if site == b && exclude != Some(a) {
            total += pair[0];
        } else if site == a && exclude != Some(b) {
            total += pair[1];
        }
    }
    total
}

fn sweep(it: &mut OuterIteration, h: &[f64; 8]) -> [f64; 8] {
    let mut next = Vec::with_capacity(2 * EDGES.len());
    for (a, b, coupling) in EDGES {
        for (i, j) in [(a, b), (b, a)] {
            let cavity = field(h, it.input(), i, Some(j));
            next.push((coupling.tanh() * cavity.tanh()).atanh());
        }
    }
    it.observe(&next);
    assert!(it.residual_norm().is_finite());
    assert!(it.input().iter().all(|x| x.is_finite()));
    std::array::from_fn(|i| field(h, it.input(), i, None).tanh())
}

fn check(site: usize, actual: f64, expected: f64) {
    assert!(
        actual.is_finite() && expected.is_finite() && (actual - expected).abs() <= 1e-12,
        "site {site}: got {actual}, expected {expected}"
    );
}

#[test]
fn converged_magnetizations_match_all_spin_states() {
    let h = std::array::from_fn(|i| 0.09 * (i as f64 - 3.25));
    let mut partition = 0.0;
    let mut weighted = [0.0; 8];
    for state in 0..256 {
        let spins: [f64; 8] =
            std::array::from_fn(|i| if state & (1 << i) == 0 { -1.0 } else { 1.0 });
        let bonds: f64 = EDGES.iter().map(|&(a, b, j)| j * spins[a] * spins[b]).sum();
        let fields: f64 = h.iter().zip(spins).map(|(hi, s)| hi * s).sum();
        let weight = (bonds + fields).exp();
        partition += weight;
        for (sum, spin) in weighted.iter_mut().zip(spins) {
            *sum += weight * spin;
        }
    }
    assert!(partition.is_finite() && partition > 0.0);
    let mut it = start();
    for _ in 0..32 {
        let m = sweep(&mut it, &h);
        if it.converged() {
            for (i, actual) in m.into_iter().enumerate() {
                check(i, actual, weighted[i] / partition);
            }
            return;
        }
    }
    panic!("did not converge within 32 observations");
}

#[test]
fn root_field_propagates_one_edge_per_sweep() {
    let mut h = [0.0; 8];
    h[0] = 0.7;
    let paths: [&[usize]; 8] = [
        &[],
        &[0],
        &[0, 1],
        &[0, 1, 2],
        &[0, 1, 2, 3],
        &[0, 1, 4],
        &[0, 1, 4, 5],
        &[0, 1, 4, 6],
    ];
    let mut it = start();
    assert!(!it.converged());
    for k in 1..=5 {
        let m = sweep(&mut it, &h);
        assert_eq!(it.iters() as usize, k);
        assert_eq!(it.converged(), k == 5);
        for (i, path) in paths.iter().enumerate() {
            if path.len() > k {
                assert_eq!(m[i], 0.0, "sweep {k}, site {i}");
            } else {
                let product: f64 = path.iter().map(|&e| EDGES[e].2.tanh()).product();
                check(i, m[i], 0.7_f64.tanh() * product);
            }
        }
    }
    assert_eq!(it.residual_norm(), 0.0);
}
