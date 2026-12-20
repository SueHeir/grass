use grass_scheduler::{picard_iteration, LinearOperator};
use std::collections::{BTreeMap, BTreeSet};

const STEPS: usize = 8;

struct IdentityMinusTransfer {
    size: usize,
    edges: Vec<(usize, usize, f64)>,
}

impl LinearOperator for IdentityMinusTransfer {
    fn dimension(&self) -> usize {
        self.size
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        y.copy_from_slice(x);
        for &(from, to, weight) in &self.edges {
            y[to] -= weight * x[from];
        }
    }
}

fn terminals(ceiling: Option<i32>, wall: f64) -> Vec<(f64, u32, u32)> {
    let origin = (0, 0);
    let mut layer = BTreeMap::from([((BTreeSet::from([origin]), origin), 0)]);
    let mut op = IdentityMinusTransfer {
        size: 1,
        edges: Vec::new(),
    };
    for _ in 0..STEPS {
        let mut next = BTreeMap::new();
        for ((visited, (x, y)), from) in layer {
            for site in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
                if site.1 < 0
                    || ceiling.is_some_and(|limit| site.1 > limit)
                    || visited.contains(&site)
                {
                    continue;
                }
                let mut path = visited.clone();
                path.insert(site);
                let to = *next.entry((path, site)).or_insert_with(|| {
                    op.size += 1;
                    op.size - 1
                });
                op.edges
                    .push((from, to, if site.1 == 0 { wall } else { 1.0 }));
            }
        }
        layer = next;
    }

    let rhs = vec![0.0; op.size];
    let mut mass = rhs.clone();
    mass[0] = 1.0;
    let report = picard_iteration(&op, &rhs, &mut mass, 1.0, STEPS, |_| false).unwrap();
    assert_eq!(report.iterations, STEPS);
    assert!(!report.converged);
    layer
        .into_iter()
        .map(|((visited, (_, h)), id)| {
            let m = visited
                .iter()
                .filter(|&&site| site != origin && site.1 == 0)
                .count();
            (mass[id], m as u32, h as u32)
        })
        .collect()
}

fn enumerate(mut accept: impl FnMut(u32, u32, u32)) {
    'words: for mut word in 0..4_u32.pow(STEPS as u32) {
        let mut history = [(0_i32, 0_i32); STEPS + 1];
        let (mut contacts, mut peak) = (0, 0);
        for i in 1..=STEPS {
            let (mut x, mut y) = history[i - 1];
            match word % 4 {
                0 => x += 1,
                1 => y += 1,
                2 => x -= 1,
                _ => y -= 1,
            }
            word /= 4;
            if y < 0 || history[..i].contains(&(x, y)) {
                continue 'words;
            }
            history[i] = (x, y);
            contacts += u32::from(y == 0);
            peak = peak.max(y);
        }
        accept(contacts, history[STEPS].1 as u32, peak as u32);
    }
}

#[test]
fn confinement_counts_by_ceiling() {
    let expected = [2, 160, 688, 1346, 1912, 2228, 2328, 2344, 2345];
    let mut counts = [0; STEPS + 1];
    enumerate(|_, _, peak| {
        for count in &mut counts[peak as usize..] {
            *count += 1;
        }
    });
    assert_eq!(counts, expected);
    for (limit, count) in counts.into_iter().enumerate() {
        let total: f64 = terminals(Some(limit as i32), 1.0).iter().map(|t| t.0).sum();
        assert_eq!(total, f64::from(count), "ceiling {limit}");
    }
}

#[test]
fn pulling_reduces_contacts_and_increases_height() {
    let states = terminals(None, 3.0);
    let moments = |q: u32, expected: [u32; 4]| {
        let mut oracle = [0; 4];
        enumerate(|m, h, _| {
            let w = 3_u32.pow(m) * q.pow(h);
            oracle[0] += w;
            oracle[1] += w * m;
            oracle[2] += w * h;
            oracle[3] += w * m * h;
        });
        assert_eq!(oracle, expected, "q={q}");
        let mut sums = [0.0; 4];
        for &(mass, m, h) in &states {
            let weight = mass * f64::from(q.pow(h));
            for (sum, factor) in sums.iter_mut().zip([1, m, h, m * h]) {
                *sum += weight * f64::from(factor);
            }
        }
        assert_eq!(sums, oracle.map(f64::from), "q={q}");
        let [z, m, h, mh] = sums;
        assert!(mh * z < m * h, "q={q}");
        (z, m, h)
    };
    let (z1, m1, h1) = moments(1, [58565, 312654, 54158, 192606]);
    let (z4, m4, h4) = moments(4, [2746304, 4063620, 13485608, 14862192]);
    assert!(m4 * z1 < m1 * z4);
    assert!(h4 * z1 > h1 * z4);
}
