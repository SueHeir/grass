use grass_scheduler::{picard_iteration, LinearOperator};

type Deck = [usize; 4];
const IDENTITY: Deck = [0, 1, 2, 3];

struct IdentityMinusShuffle {
    decks: Vec<Deck>,
}

impl IdentityMinusShuffle {
    fn new() -> Self {
        fn enumerate(deck: Deck, start: usize, decks: &mut Vec<Deck>) {
            if start == deck.len() {
                decks.push(deck);
                return;
            }
            for i in start..deck.len() {
                let mut next = deck;
                next.swap(start, i);
                enumerate(next, start + 1, decks);
            }
        }

        let mut decks = Vec::new();
        enumerate(IDENTITY, 0, &mut decks);
        decks.sort_unstable();
        decks.dedup();
        assert_eq!(decks.len(), 24);
        Self { decks }
    }

    fn index(&self, deck: Deck) -> usize {
        self.decks.binary_search(&deck).unwrap()
    }

    fn run(&self, mut x: [f64; 24], cap: usize) -> [f64; 24] {
        let report = picard_iteration(self, &[0.0; 24], &mut x, 1.0, cap, |_| false).unwrap();
        assert_eq!(report.iterations, cap);
        assert!(!report.converged);
        assert!(report.initial_residual_norm.is_finite() && report.residual_norm.is_finite());
        assert!(x.iter().all(|p| p.is_finite()));
        x
    }
}

impl LinearOperator for IdentityMinusShuffle {
    fn dimension(&self) -> usize {
        self.decks.len()
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        y.copy_from_slice(x);
        for (&deck, &mass) in self.decks.iter().zip(x) {
            for labels in 0..16 {
                let mut shuffled = deck;
                shuffled.sort_by_key(|&card| (labels >> card) & 1);
                y[self.index(shuffled)] -= mass / 16.0;
            }
        }
    }
}

#[test]
fn identity_probabilities_follow_the_descent_formula() {
    let op = IdentityMinusShuffle::new();
    let mut initial = [0.0; 24];
    initial[op.index(IDENTITY)] = 1.0;

    for k in 1..=4 {
        let probabilities = op.run(initial, k);
        let a = 1_usize << k;
        for (deck, &p) in op.decks.iter().zip(&probabilities) {
            let descents = deck.windows(2).filter(|pair| pair[0] > pair[1]).count();
            let n = a + 3 - descents;
            let ways = if n < 4 {
                0
            } else {
                n * (n - 1) * (n - 2) * (n - 3) / 24
            };
            let expected = ways as f64 / a.pow(4) as f64;
            assert!(
                (p - expected).abs() <= 1e-12,
                "k={k}, {deck:?}: {p} vs {expected}"
            );
        }
        let total: f64 = probabilities.iter().sum();
        assert!((total - 1.0).abs() <= 1e-12, "k={k}: mass {total}");
    }
}

#[test]
fn complementary_mixture_preserves_mean_inversions_and_quarters_signed_parity() {
    let op = IdentityMinusShuffle::new();
    let mut initial = [0.0; 24];
    initial[op.index(IDENTITY)] = 0.5;
    initial[op.index([3, 2, 1, 0])] = 0.5;

    for k in 1..=4 {
        let probabilities = op.run(initial, k);
        let mut mean = 0.0;
        let mut parity = 0.0;
        for (deck, p) in op.decks.iter().zip(probabilities) {
            let mut inversions = 0;
            for (i, card) in deck.iter().enumerate() {
                inversions += deck[..i].iter().filter(|earlier| *earlier > card).count();
            }
            mean += p * inversions as f64;
            parity += if inversions % 2 == 0 { p } else { -p };
        }
        // Complementing card values exchanges inversions and non-inversions among six pairs.
        assert!((mean - 3.0).abs() <= 1e-12, "k={k}: mean {mean}");

        // Pair input positions (0,1) and (2,3). Swapping labels in the first unequal
        // pair transposes just those cards in the output, cancelling opposite signs.
        // The four remaining labelings preserve or exchange whole pairs (even).
        // Both starting decks are even, so each step multiplies the sign mean by 4/16.
        let expected = 4.0_f64.powi(-(k as i32));
        assert!(
            (parity - expected).abs() <= 1e-12,
            "k={k}: parity {parity} vs {expected}"
        );
    }
}
