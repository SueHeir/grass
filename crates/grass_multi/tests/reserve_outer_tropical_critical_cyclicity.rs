use grass_multi::{OuterIteration, Relaxation};
use std::cmp::Ordering;

const CAP: usize = 48;
type Edge = (usize, usize, i32);
type Lanes = [i32; 5];
type Mean = (i32, i32);

fn trace(edges: &[Edge], relaxation: Relaxation, raw: fn(f64, f64) -> f64) -> Vec<Lanes> {
    let mut outer = OuterIteration::new(vec![0.0; 5], relaxation, 0.0, CAP as u32);
    let mut x = vec![[0; 5]];
    for k in 0..=CAP {
        assert_eq!(outer.iters(), k as u32);
        assert!(!outer.converged(), "k={k}");
        assert_eq!(outer.done(), k == CAP, "k={k}");
        let input = outer.input();
        assert_eq!(input, x[k].map(f64::from), "k={k}");
        if k == CAP {
            break;
        }

        let mut f = [f64::INFINITY; 5];
        for &(i, j, w) in edges {
            f[j] = f[j].min(input[i] + f64::from(w));
        }
        let output: [f64; 5] = std::array::from_fn(|j| raw(f[j], input[j]));
        let next = outer.observe(&output);
        assert_eq!(next, f, "step {}", k + 1);
        let lanes: Lanes = std::array::from_fn(|j| next[j] as i32);
        assert_eq!(next, lanes.map(f64::from), "noninteger step {}", k + 1);
        x.push(lanes);
    }
    x
}

fn compare(&(a, b): &Mean, &(c, d): &Mean) -> Ordering {
    (a * d).cmp(&(c * b))
}

fn cycle_means(edges: &[Edge], path: &mut Vec<usize>, cost: i32, means: &mut Vec<Mean>) {
    let current = *path.last().unwrap();
    for &(i, j, w) in edges {
        if i != current {
            continue;
        }
        if j == path[0] {
            means.push((cost + w, path.len() as i32));
        } else if !path.contains(&j) {
            path.push(j);
            cycle_means(edges, path, cost + w, means);
            path.pop();
        }
    }
}

#[test]
fn karp_mean_matches_simple_cycles_and_three_step_drift() {
    let edges = [
        (0, 1, -4),
        (1, 2, 1),
        (2, 0, 1),
        (2, 3, 3),
        (3, 4, -1),
        (4, 0, 3),
        (4, 4, 2),
    ];
    let x = trace(&edges, Relaxation::Fixed(1.0), |f, _| f);
    let karp = (0..5)
        .map(|v| {
            (0..5)
                .map(|k| (x[5][v] - x[k][v], (5 - k) as i32))
                .max_by(compare)
                .unwrap()
        })
        .min_by(compare)
        .unwrap();

    let mut means = Vec::new();
    for start in 0..5 {
        cycle_means(&edges, &mut vec![start], 0, &mut means);
    }
    let minimum = means.into_iter().min_by(compare).unwrap();
    assert_eq!(compare(&minimum, &(-2, 3)), Ordering::Equal);
    assert_eq!(compare(&karp, &minimum), Ordering::Equal);

    for k in 18..=45 {
        assert_eq!(x[k + 3], x[k].map(|cost| cost - 2), "k={k}");
    }
    for p in 1..3 {
        let drift = x[18 + p][0] - x[18][0];
        assert!(
            (18..=45).any(|k| x[k + p] != x[k].map(|cost| cost + drift)),
            "uniform drift at period {p}"
        );
    }
}

#[test]
fn half_relaxation_preserves_ring_costs_and_joint_period_six() {
    let edges = [
        (0, 1, -4),
        (1, 0, 2),
        (2, 3, -3),
        (3, 4, -2),
        (4, 2, 2),
        (1, 2, 30),
        (4, 0, 30),
    ];
    let x = trace(&edges, Relaxation::Fixed(0.5), |f, input| 2.0 * f - input);
    let predecessor = [(1, 2), (0, -4), (4, 2), (2, -3), (3, -2)];
    for (k, row) in x.iter().enumerate().skip(1) {
        for (v, &actual) in row.iter().enumerate() {
            let mut cursor = v;
            let mut cost = 0;
            for _ in 0..k {
                let (previous, w) = predecessor[cursor];
                cost += w;
                cursor = previous;
            }
            assert_eq!(actual, cost, "k={k}, v={v}");
        }
    }

    let centered: Vec<_> = x
        .iter()
        .enumerate()
        .map(|(k, row)| row.map(|cost| cost + k as i32))
        .collect();
    for (vertices, period) in [
        (0..1, 2),
        (1..2, 2),
        (2..3, 3),
        (3..4, 3),
        (4..5, 3),
        (0..5, 6),
    ] {
        for p in 1..=period {
            let repeats = (0..=CAP - p)
                .all(|k| centered[k][vertices.clone()] == centered[k + p][vertices.clone()]);
            assert_eq!(repeats, p == period, "vertices={vertices:?}, p={p}");
        }
    }
}
