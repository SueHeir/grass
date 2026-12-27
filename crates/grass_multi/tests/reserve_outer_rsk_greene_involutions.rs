use grass_multi::{OuterIteration, Relaxation};

fn permutations(n: usize, mut visit: impl FnMut(&[usize])) {
    fn generate(p: &mut [usize], start: usize, visit: &mut impl FnMut(&[usize])) {
        if start == p.len() {
            visit(p);
            return;
        }
        for i in start..p.len() {
            p.swap(start, i);
            generate(p, start + 1, visit);
            p.swap(start, i);
        }
    }
    generate(&mut (1..=n).collect::<Vec<_>>(), 0, &mut visit);
}

fn insert(input: &[f64], n: usize, letter: usize) -> Vec<f64> {
    let mut lanes = input.to_vec();
    let mut carry = letter as f64;
    for row in lanes.chunks_exact_mut(n) {
        if let Some(cell) = row.iter_mut().find(|&&mut x| x == 0.0 || x > carry) {
            std::mem::swap(cell, &mut carry);
            if carry == 0.0 {
                return lanes;
            }
        }
    }
    panic!("no vacant cell for {letter}");
}

fn check_tableau(lanes: &[f64], n: usize, prefix: &[usize]) -> Vec<usize> {
    assert_eq!(lanes.len(), n * n);
    let mut shape = Vec::with_capacity(n);
    let mut contents = Vec::new();
    for (r, row) in lanes.chunks_exact(n).enumerate() {
        let width = row.iter().take_while(|&&x| x != 0.0).count();
        assert!(row[width..].iter().all(|&x| x == 0.0));
        assert!(r == 0 || width <= shape[r - 1]);
        shape.push(width);
        for (c, &x) in row[..width].iter().enumerate() {
            assert!(x >= 1.0 && x <= n as f64 && x.fract() == 0.0);
            assert!(c == 0 || row[c - 1] < x);
            assert!(r == 0 || lanes[(r - 1) * n + c] < x);
            contents.push(x as usize);
        }
    }
    contents.sort_unstable();
    let mut expected = prefix.to_vec();
    expected.sort_unstable();
    assert_eq!(contents, expected);
    shape
}

fn run(p: &[usize], relaxation: Relaxation, mut check: impl FnMut(&[usize], &[f64], &[usize])) {
    let n = p.len();
    let mut outer = OuterIteration::new(vec![0.0; n * n], relaxation, 0.0, n as u32);
    assert_eq!(outer.iters(), 0);
    assert!(!outer.done());
    assert!(!outer.converged());
    for (i, &letter) in p.iter().enumerate() {
        let prefix = &p[..=i];
        let input = outer.input();
        let next = insert(input, n, letter);
        let raw = if relaxation == Relaxation::Fixed(0.5) {
            next.iter().zip(input).map(|(f, x)| 2.0 * f - x).collect()
        } else {
            next.clone()
        };
        let returned = outer.observe(&raw);
        assert_eq!(returned, next, "prefix {prefix:?}");
        let shape = check_tableau(returned, n, prefix);
        check(prefix, returned, &shape);
        assert_eq!(outer.input(), next);
        assert_eq!(outer.iters(), (i + 1) as u32);
        let residual = outer.residual_norm();
        assert!(residual.is_finite() && residual > 0.0);
        assert!(!outer.converged());
        assert_eq!(outer.done(), i + 1 == n);
    }
}

fn increasing_maxima(prefix: &[usize]) -> (usize, usize) {
    let mut masks = Vec::new();
    for mask in 0usize..(1 << prefix.len()) {
        let mut last = 0;
        let mut increasing = true;
        for (i, &letter) in prefix.iter().enumerate() {
            if mask & (1 << i) != 0 {
                if letter <= last {
                    increasing = false;
                    break;
                }
                last = letter;
            }
        }
        if increasing {
            masks.push(mask);
        }
    }
    let mut one = 0;
    let mut two = 0;
    for &a in &masks {
        one = one.max(a.count_ones() as usize);
        for &b in &masks {
            if a & b == 0 {
                two = two.max((a | b).count_ones() as usize);
            }
        }
    }
    (one, two)
}

#[test]
fn greene_maxima_at_every_prefix_of_six() {
    let mut count = 0;
    permutations(6, |p| {
        run(p, Relaxation::Fixed(1.0), |prefix, _, shape| {
            assert_eq!(
                (shape[0], shape[0] + shape[1]),
                increasing_maxima(prefix),
                "prefix {prefix:?}"
            );
        });
        count += 1;
    });
    assert_eq!(count, 720);
}

#[test]
fn odd_columns_match_fixed_points_of_eight_letter_involutions() {
    let mut histogram = [0; 5];
    permutations(8, |p| {
        if !(1..=8).all(|i| p[p[i - 1] - 1] == i) {
            return;
        }
        let fixed = (1..=8).filter(|&i| p[i - 1] == i).count();
        run(p, Relaxation::Fixed(0.5), |prefix, lanes, _| {
            if prefix.len() == 8 {
                let (rows, _) = lanes.as_chunks::<8>();
                let odd = (0..8)
                    .filter(|&c| rows.iter().filter(|row| row[c] != 0.0).count() % 2 == 1)
                    .count();
                assert_eq!(odd, fixed, "involution {p:?}");
                histogram[odd / 2] += 1;
            }
        });
    });
    // Choose k fixed points, then pair the remaining 8 - k letters.
    assert_eq!(histogram, [105, 420, 210, 28, 1]);
}
