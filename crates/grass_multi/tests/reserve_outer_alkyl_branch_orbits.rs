use grass_multi::{OuterIteration, Relaxation};
use std::collections::BTreeMap;

type Counts = [u32; 11];

fn iteration() -> OuterIteration {
    let mut seed = vec![0.0; 11];
    seed[0] = 1.0;
    OuterIteration::new(seed, Relaxation::Fixed(1.0), 0.0, 12)
}

fn raw(a: &[f64]) -> [f64; 11] {
    let mut out = [0.0; 11];
    out[0] = 1.0;
    for d in 0..10 {
        let mut sum = 0.0;
        for i in 0..=d {
            for j in 0..=d - i {
                sum += a[i] * a[j] * a[d - i - j];
            }
        }
        for j in 0..=d / 2 {
            sum += 3.0 * a[d - 2 * j] * a[j];
        }
        if d % 3 == 0 {
            sum += 2.0 * a[d / 3];
        }
        out[d + 1] = sum / 6.0;
    }
    out
}

#[derive(Clone, Default)]
struct Tree(Vec<Tree>);

impl Tree {
    fn encoding(&self) -> String {
        let mut children: Vec<_> = self.0.iter().map(Tree::encoding).collect();
        children.sort_unstable();
        format!("({})", children.concat())
    }

    fn height(&self) -> u32 {
        1 + self.0.iter().map(Tree::height).max().unwrap_or(0)
    }

    fn extensions(&self) -> Vec<Tree> {
        let mut trees = Vec::new();
        if self.0.len() < 3 {
            let mut tree = self.clone();
            tree.0.push(Tree::default());
            trees.push(tree);
        }
        for (index, child) in self.0.iter().enumerate() {
            for grown in child.extensions() {
                let mut tree = self.clone();
                tree.0[index] = grown;
                trees.push(tree);
            }
        }
        trees
    }
}

#[test]
fn coefficients_count_height_bounded_rooted_trees() {
    let mut heights = vec![vec![0]];
    let mut trees = vec![Tree::default()];
    for size in 1..=10 {
        heights.push(trees.iter().map(Tree::height).collect::<Vec<_>>());
        if size < 10 {
            let mut unique = BTreeMap::new();
            for tree in trees.iter().flat_map(Tree::extensions) {
                unique.insert(tree.encoding(), tree);
            }
            trees = unique.into_values().collect();
        }
    }

    let mut it = iteration();
    for step in 1..=11 {
        assert!(!it.done());
        let expected: Counts =
            std::array::from_fn(|n| heights[n].iter().filter(|&&h| h <= step).count() as u32);
        let output = raw(it.input());
        assert_eq!(it.observe(&output), expected.map(f64::from), "step {step}");
        assert_eq!(it.iters(), step);
        let norm = it.residual_norm();
        assert!(norm.is_finite() && norm >= 0.0);
        assert_eq!(norm == 0.0, step == 11, "step {step}");
        assert_eq!(it.converged(), step == 11);
        assert_eq!(it.done(), step == 11);
    }
    assert_eq!(
        it.input(),
        [1, 1, 1, 2, 4, 8, 17, 39, 89, 211, 507].map(f64::from)
    );
}

fn multisets(types: u32, copies: u32) -> u32 {
    (1..=copies).fold(1, |ways, r| ways * (types + r - 1) / r)
}

fn branch_counts(a: Counts) -> Counts {
    let mut next = [0; 11];
    next[0] = 1;
    for (n, count) in next.iter_mut().enumerate().skip(1) {
        let total = n - 1;
        for i in 0..=total / 3 {
            for j in i..=(total - i) / 2 {
                let k = total - i - j;
                *count += match (i == j, j == k) {
                    (true, true) => multisets(a[i], 3),
                    (true, false) => multisets(a[i], 2) * a[k],
                    (false, true) => a[i] * multisets(a[j], 2),
                    (false, false) => a[i] * a[j] * a[k],
                };
            }
        }
    }
    next
}

#[test]
fn residual_tracks_unordered_branch_multiset_increments() {
    let mut it = iteration();
    let mut counts = [0; 11];
    counts[0] = 1;
    for step in 1..=11 {
        let next = branch_counts(counts);
        let squared: u32 = next
            .iter()
            .zip(counts)
            .map(|(&new, old)| (new - old).pow(2))
            .sum();
        let output = raw(it.input());
        it.observe(&output);
        assert_eq!(it.input(), next.map(f64::from), "step {step}");
        let actual = it.residual_norm().powi(2);
        assert!(
            actual.is_finite() && (actual - f64::from(squared)).abs() <= 1e-10,
            "step {step}: squared residual {actual}, expected {squared}"
        );
        if (3..=5).contains(&step) {
            assert_eq!(next[10], [3, 70, 225][step - 3], "step {step}");
        }
        counts = next;
    }
}
