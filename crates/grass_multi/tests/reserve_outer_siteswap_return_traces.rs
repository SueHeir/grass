use grass_multi::{OuterIteration, Relaxation};

struct Transfer {
    masks: Vec<u32>,
    edges: Vec<Vec<usize>>,
}

impl Transfer {
    fn new(h: u32, b: u32) -> Self {
        let masks: Vec<_> = (0..1u32 << h).filter(|m| m.count_ones() == b).collect();
        let index = |mask| masks.binary_search(&mask).unwrap();
        let edges = masks
            .iter()
            .map(|&mask| {
                let shifted = mask >> 1;
                if mask & 1 == 0 {
                    return vec![index(shifted)];
                }
                (0..h)
                    .map(|j| 1 << j)
                    .filter(|bit| shifted & bit == 0)
                    .map(|bit| index(shifted | bit))
                    .collect()
            })
            .collect();
        Self { masks, edges }
    }

    fn scaled_steps(&self, seed: usize, n: u32) -> Vec<Vec<u64>> {
        let mut lanes = vec![0.0; self.masks.len()];
        lanes[seed] = 1.0;
        let mut outer = OuterIteration::new(lanes.clone(), Relaxation::Fixed(0.5), 0.0, n);
        assert!(!outer.done());
        let mut steps = Vec::new();
        for k in 1..=n {
            let mut raw = vec![0.0; lanes.len()];
            for (&mass, targets) in lanes.iter().zip(&self.edges) {
                for &target in targets {
                    raw[target] += mass;
                }
            }
            lanes.copy_from_slice(outer.observe(&raw));
            assert_eq!(outer.done(), k == n, "seed={seed}, k={k}");
            steps.push(
                lanes
                    .iter()
                    .map(|&x| {
                        let scaled = x * f64::from(1u32 << k);
                        assert!(scaled.is_finite() && scaled >= 0.0 && scaled < u64::MAX as f64);
                        assert_eq!(scaled.fract(), 0.0, "seed={seed}, k={k}, x={x}");
                        scaled as u64
                    })
                    .collect(),
            );
        }
        steps
    }
}

fn choose(n: u32, k: u32) -> u64 {
    (1..=k).fold(1, |c, i| c * u64::from(n + 1 - i) / u64::from(i))
}

#[test]
fn lazy_return_trace_matches_labeled_siteswaps() {
    for b in 1..=3 {
        for n in 2..=4 {
            let h = b * n;
            let transfer = Transfer::new(h, b);
            let trace: u64 = (0..transfer.masks.len())
                .map(|seed| transfer.scaled_steps(seed, n).last().unwrap()[seed])
                .sum();
            let expected = choose(h, b)
                + (1..=n)
                    .map(|k| {
                        let labeled = u64::from(b + 1).pow(k) - u64::from(b).pow(k);
                        choose(n, k) * labeled
                    })
                    .sum::<u64>();
            assert_eq!(trace, expected, "b={b}, n={n}");
        }
    }
}

#[test]
fn seven_bit_reverse_complement_transposes_walk_counts() {
    let two = Transfer::new(7, 2);
    let five = Transfer::new(7, 5);
    let propagate = |transfer: &Transfer| {
        (0..transfer.masks.len())
            .map(|seed| transfer.scaled_steps(seed, 6))
            .collect::<Vec<_>>()
    };
    let forward = propagate(&two);
    let backward = propagate(&five);
    let dual: Vec<_> = two
        .masks
        .iter()
        .map(|&mask| {
            let reversed_complement = (!mask).reverse_bits() >> (u32::BITS - 7);
            five.masks.binary_search(&reversed_complement).unwrap()
        })
        .collect();
    for k in 1..=6 {
        let mut asymmetric = false;
        for (s, &ds) in dual.iter().enumerate() {
            for (t, &dt) in dual.iter().enumerate() {
                let count = forward[s][k - 1][t];
                assert_eq!(count, backward[dt][k - 1][ds], "k={k}, s={s}, t={t}");
                asymmetric |= s != t && count != forward[t][k - 1][s];
            }
        }
        assert!(asymmetric, "no asymmetric pair at k={k}");
    }
}
