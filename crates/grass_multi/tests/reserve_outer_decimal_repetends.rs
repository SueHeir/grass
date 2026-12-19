use grass_multi::{OuterIteration, Relaxation};
use std::collections::BTreeSet;

struct Expansion {
    remainders: Vec<usize>,
    digits: Vec<usize>,
    tail: usize,
}

fn one_hot(r: usize, d: usize) -> Vec<f64> {
    let mut state = vec![0.0; d];
    state[r] = 1.0;
    state
}

fn remainder(state: &[f64]) -> usize {
    state
        .iter()
        .position(|&x| x.to_bits() == 1.0_f64.to_bits())
        .expect("missing active remainder")
}

fn expand(numerator: usize, d: usize) -> Expansion {
    let seed = one_hot(numerator, d);
    let mut outer = OuterIteration::new(seed.clone(), Relaxation::Fixed(1.0), 0.0, 64);
    assert_eq!(outer.input(), seed);
    let mut r = remainder(outer.input());
    let mut remainders = Vec::new();
    let mut digits = Vec::new();
    loop {
        if let Some(tail) = remainders.iter().position(|&seen| seen == r) {
            return Expansion {
                remainders,
                digits,
                tail,
            };
        }
        assert!(
            !outer.done() && digits.len() < 64,
            "no repeat for {numerator}/{d}"
        );
        remainders.push(r);
        digits.push(10 * r / d);
        let output = one_hot(10 * r % d, d);
        let state = outer.observe(&output);
        assert_eq!(state, output);
        let next = remainder(state);
        assert_eq!(
            outer.converged(),
            r == 0 && next == 0,
            "{numerator}/{d}: {r} -> {next}"
        );
        r = next;
    }
}

fn decimal(digits: &[usize]) -> usize {
    digits.iter().fold(0, |value, digit| 10 * value + digit)
}

#[test]
fn first_repeats_reconstruct_unit_fractions() {
    for (d, tail, period) in [(28, 2, 6), (56, 3, 6), (175, 2, 6), (27, 0, 3), (125, 3, 1)] {
        let expansion = expand(1, d);
        let (prefix, block) = expansion.digits.split_at(expansion.tail);
        assert_eq!((prefix.len(), block.len()), (tail, period), "1/{d}");
        let nines = 10_usize.pow(period as u32) - 1;
        assert_eq!(
            d * (decimal(prefix) * nines + decimal(block)),
            10_usize.pow(tail as u32) * nines,
            "1/{d}"
        );
    }
}

#[test]
fn full_period_rotations_have_complementary_halves() {
    for p in [7, 17] {
        let period = p - 1;
        let mut blocks = BTreeSet::new();
        let mut unit = Vec::new();
        for n in 1..p {
            let Expansion {
                mut remainders,
                digits,
                tail,
            } = expand(n, p);
            assert_eq!((tail, digits.len()), (0, period), "{n}/{p}");
            remainders.sort_unstable();
            assert_eq!(remainders, (1..p).collect::<Vec<_>>(), "{n}/{p}");
            let (left, right) = digits.split_at(period / 2);
            assert_eq!(
                decimal(left) + decimal(right),
                10_usize.pow((period / 2) as u32) - 1,
                "{n}/{p}"
            );
            if n == 1 {
                unit = digits.clone();
            }
            assert!(blocks.insert(digits), "duplicate block for {n}/{p}");
        }
        for _ in 0..period {
            assert!(blocks.remove(&unit), "missing rotation for 1/{p}: {unit:?}");
            unit.rotate_left(1);
        }
    }
}
