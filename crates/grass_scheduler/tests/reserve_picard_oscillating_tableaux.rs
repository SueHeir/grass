use grass_scheduler::{picard_iteration, LinearOperator};

type Shape = Vec<usize>;

fn partitions(height: usize, width: usize, budget: usize) -> Vec<Shape> {
    fn extend(prefix: &mut Shape, height: usize, width: usize, left: usize, out: &mut Vec<Shape>) {
        out.push(prefix.clone());
        if prefix.len() == height {
            return;
        }
        for row in 1..=width.min(left) {
            prefix.push(row);
            extend(prefix, height, row, left - row, out);
            prefix.pop();
        }
    }

    let mut shapes = Vec::new();
    extend(&mut Vec::new(), height, width, budget, &mut shapes);
    shapes
}

struct IdentityMinusWalk {
    neighbors: Vec<Vec<usize>>,
}

impl LinearOperator for IdentityMinusWalk {
    fn dimension(&self) -> usize {
        self.neighbors.len()
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        y.copy_from_slice(x);
        for (&count, destinations) in x.iter().zip(&self.neighbors) {
            for &to in destinations {
                y[to] -= count;
            }
        }
    }
}

fn walk(shapes: &[Shape], cap: usize) -> Vec<f64> {
    let mut neighbors = vec![Vec::new(); shapes.len()];
    // Each removable corner gives both directions of one in-bounds edge.
    for (large, shape) in shapes.iter().enumerate() {
        for (row, &length) in shape.iter().enumerate() {
            if shape.get(row + 1) == Some(&length) {
                continue;
            }
            let mut smaller = shape.clone();
            smaller[row] -= 1;
            if smaller[row] == 0 {
                smaller.pop();
            }
            let small = shapes.binary_search(&smaller).unwrap();
            neighbors[large].push(small);
            neighbors[small].push(large);
        }
    }

    let operator = IdentityMinusWalk { neighbors };
    let rhs = vec![0.0; shapes.len()];
    let mut x = rhs.clone();
    assert!(shapes[0].is_empty());
    x[0] = 1.0;
    let report = picard_iteration(&operator, &rhs, &mut x, 1.0, cap, |_| false).unwrap();
    assert_eq!(report.iterations, cap);
    assert!(!report.converged);
    assert!(report.residual_norm.is_finite());
    x
}

type Chord = (u8, u8);

fn maxima(chords: &[Chord]) -> (usize, usize) {
    let mut crossing = 0;
    let mut nesting = 0;
    for mask in 1u32..(1 << chords.len()) {
        let mut crosses = true;
        let mut nests = true;
        for (i, &(a, b)) in chords.iter().enumerate() {
            if mask & (1 << i) == 0 {
                continue;
            }
            for (j, &(c, d)) in chords.iter().enumerate().skip(i + 1) {
                if mask & (1 << j) != 0 {
                    crosses &= a < c && c < b && b < d;
                    nests &= a < c && c < d && d < b;
                }
            }
        }
        let size = mask.count_ones() as usize;
        if crosses {
            crossing = crossing.max(size);
        }
        if nests {
            nesting = nesting.max(size);
        }
    }
    (crossing, nesting)
}

fn matchings(labels: &[u8], chords: &mut Vec<Chord>, out: &mut Vec<(usize, usize)>) {
    let Some((&first, rest)) = labels.split_first() else {
        out.push(maxima(chords));
        return;
    };
    // Pairing the least unused label keeps left endpoints in increasing order.
    for i in 0..rest.len() {
        let mut remaining = rest.to_vec();
        chords.push((first, remaining.remove(i)));
        matchings(&remaining, chords, out);
        chords.pop();
    }
}

#[test]
fn rectangular_returns_match_crossing_and_nesting_bounds() {
    let mut limits = Vec::new();
    matchings(&(1..=10).collect::<Vec<_>>(), &mut Vec::new(), &mut limits);
    assert_eq!(limits.len(), 945);
    let count = |h, w| {
        limits
            .iter()
            .filter(|&&(cross, nest)| cross <= h && nest <= w)
            .count()
    };
    assert_eq!(count(5, 5), 945);
    assert_eq!(count(1, 5), 42);
    for h in 1..=5 {
        for w in 1..=5 {
            let shapes = partitions(h, w, h * w);
            let expected = u32::try_from(count(h, w)).unwrap();
            assert_eq!(walk(&shapes, 10)[0], f64::from(expected), "{h} by {w}");
        }
    }
}

fn factorial(n: usize) -> usize {
    (1..=n).product()
}

fn hook_product(shape: &[usize]) -> usize {
    let mut product = 1;
    for (row, &width) in shape.iter().enumerate() {
        for column in 0..width {
            let height = shape.iter().filter(|&&length| length > column).count();
            product *= (width - column) + (height - row - 1);
        }
    }
    product
}

#[test]
fn eleven_step_terminal_counts_match_hook_lengths() {
    let shapes = partitions(11, 11, 11);
    assert_eq!(shapes.len(), 195);
    let counts = walk(&shapes, 11);
    for (shape, actual) in shapes.iter().zip(counts) {
        let k = shape.iter().sum::<usize>();
        let expected = if k % 2 == 0 {
            0
        } else {
            let choose = factorial(11) / (factorial(k) * factorial(11 - k));
            let pairings = (1..(11 - k)).step_by(2).product::<usize>();
            let tableaux = factorial(k) / hook_product(shape);
            choose * pairings * tableaux
        };
        assert_eq!(
            actual,
            f64::from(u32::try_from(expected).unwrap()),
            "{shape:?}"
        );
    }
}
