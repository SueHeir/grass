use grass_multi::{OuterIteration, Relaxation};
use std::collections::{BTreeMap, BTreeSet};

const NEIGHBORS: [[usize; 3]; 4] = [[1, 2, 3], [0, 2, 3], [0, 1, 3], [0, 1, 2]];
type Tree = [usize; 3];

fn encode(rotors: &[usize], chip: usize) -> Vec<f64> {
    let mut state = vec![0.0; 4 + 3 * rotors.len()];
    state[chip] = 1.0;
    for (lanes, &slot) in state[4..].as_chunks_mut::<3>().0.iter_mut().zip(rotors) {
        lanes[slot] = 1.0;
    }
    state
}

fn active(lanes: &[f64]) -> usize {
    let slot = lanes
        .iter()
        .position(|&x| x == 1.0)
        .expect("missing active lane");
    assert!(lanes
        .iter()
        .enumerate()
        .all(|(i, &x)| i == slot || x == 0.0));
    slot
}

fn tick(it: &mut OuterIteration) -> (usize, usize) {
    assert!(!it.done());
    let input = it.input();
    let from = active(&input[..4]);
    let mut rotors: Vec<_> = input[4..]
        .as_chunks::<3>()
        .0
        .iter()
        .map(|lanes| active(lanes))
        .collect();
    rotors[from] = (rotors[from] + 1) % 3;
    let to = NEIGHBORS[from][rotors[from]];
    let next = encode(&rotors, to);
    let raw: Vec<_> = next.iter().zip(input).map(|(y, x)| 2.0 * y - x).collect();
    assert_eq!(it.observe(&raw), next);
    assert_eq!(it.input(), next);
    assert!((it.residual_norm() - 4.0).abs() <= 1e-13);
    assert!(!it.converged());
    (from, to)
}

#[test]
fn euler_tour_first_returns_after_twelve_ticks() {
    let initial = encode(&[0; 4], 0);
    let mut it = OuterIteration::new(initial.clone(), Relaxation::Fixed(0.5), 0.0, 12);
    let mut edges = [[0; 4]; 4];
    for step in 1..=12 {
        let (from, to) = tick(&mut it);
        edges[from][to] += 1;
        assert_eq!(it.iters(), step);
        assert_eq!(it.done(), step == 12);
        if step < 12 {
            assert_ne!(it.input(), initial);
        }
    }
    assert_eq!(it.input(), initial);
    assert_eq!(
        edges,
        [[0, 1, 1, 1], [1, 0, 1, 1], [1, 1, 0, 1], [1, 1, 1, 0]]
    );
}

fn rooted_at_sink(rotors: &Tree) -> bool {
    (0..3).all(|mut v| {
        for _ in 0..3 {
            if v == 3 {
                break;
            }
            v = NEIGHBORS[v][rotors[v]];
        }
        v == 3
    })
}

fn add(tree: Tree, site: usize) -> Tree {
    let mut it = OuterIteration::new(encode(&tree, site), Relaxation::Fixed(0.5), 0.0, 8);
    for _ in 0..8 {
        if tick(&mut it).1 == 3 {
            let rotors = &it.input()[4..];
            return std::array::from_fn(|i| active(&rotors[3 * i..3 * i + 3]));
        }
    }
    panic!("chip from {site} on {tree:?} did not reach the sink in eight ticks");
}

#[test]
fn sink_additions_are_commuting_permutations_with_four_cycles() {
    let trees: BTreeSet<Tree> = (0..27)
        .map(|n| [n % 3, n / 3 % 3, n / 9])
        .filter(rooted_at_sink)
        .collect();
    assert_eq!(trees.len(), 16);

    let maps = [0, 1, 2].map(|site| {
        let map: BTreeMap<_, _> = trees.iter().map(|&t| (t, add(t, site))).collect();
        assert_eq!(map.values().copied().collect::<BTreeSet<_>>(), trees);
        for &start in &trees {
            let mut t = start;
            for _ in 1..4 {
                t = map[&t];
                assert_ne!(t, start);
            }
            assert_eq!(map[&t], start);
        }
        map
    });

    for t in &trees {
        for (i, a) in maps.iter().enumerate() {
            for b in &maps[i + 1..] {
                assert_eq!(a[&b[t]], b[&a[t]]);
            }
        }
    }
}
