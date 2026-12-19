use grass_multi::{OuterIteration, Relaxation};

fn pose(state: &[f64]) -> (i32, i32, i32, i32) {
    (
        state[0] as i32,
        state[1] as i32,
        state[2] as i32,
        state[3] as i32,
    )
}

fn step(it: &mut OuterIteration, cell: usize, t: u32, cap: u32) {
    assert!(!it.done());
    let state = it.input();
    let (x, y, dx, dy) = pose(state);
    let index = 4 + cell / 16;
    let mask = 1_u16 << (cell % 16);
    let word = state[index] as u16;
    let (dx, dy) = if word & mask == 0 {
        (dy, -dx)
    } else {
        (-dy, dx)
    };
    let mut proposal = state.to_vec();
    proposal[..4].copy_from_slice(&[(x + dx).into(), (y + dy).into(), dx.into(), dy.into()]);
    proposal[index] = f64::from(word ^ mask);

    assert_eq!(it.observe(&proposal), proposal.as_slice());
    assert_eq!(it.input(), proposal.as_slice());
    let expected = (3.0 + f64::from(mask).powi(2)).sqrt();
    let actual = it.residual_norm();
    assert!(
        (actual - expected).abs() <= 1e-13 * expected,
        "step {t}: residual {actual}, expected {expected}"
    );
    assert_eq!(it.iters(), t);
    assert!(!it.converged());
    assert_eq!(it.done(), t == cap);
}

#[test]
fn open_rectangle_scattering_is_bijective() {
    const CAP: u32 = 28;
    let mut entries = Vec::new();
    for x in 0..4 {
        entries.extend([(x, 0, 0, 1), (x, 2, 0, -1)]);
    }
    for y in 0..3 {
        entries.extend([(0, y, 1, 0), (3, y, -1, 0)]);
    }

    let mut seen = vec![false; 57_344];
    let (mut sum, mut squares, mut longest) = (0, 0, 0);
    for board in 0..4096 {
        for &(x, y, dx, dy) in &entries {
            let initial = vec![x.into(), y.into(), dx.into(), dy.into(), f64::from(board)];
            let mut it = OuterIteration::new(initial, Relaxation::Fixed(1.0), 0.0, CAP);
            for t in 1..=CAP {
                let (x, y, _, _) = pose(it.input());
                step(&mut it, (4 * y + x) as usize, t, CAP);
                let (x, y, dx, dy) = pose(it.input());
                if (0..4).contains(&x) && (0..3).contains(&y) {
                    assert!(t < CAP, "no exit by cap");
                    continue;
                }
                let reversed = (x - dx, y - dy, -dx, -dy);
                let edge = entries
                    .iter()
                    .position(|&entry| entry == reversed)
                    .expect("invalid exit edge");
                let final_board = it.input()[4] as usize;
                assert!(final_board < 4096);
                let slot = &mut seen[edge * 4096 + final_board];
                assert!(!*slot, "duplicate exit {edge}, board {final_board}");
                *slot = true;
                sum += t;
                squares += t * t;
                longest += u32::from(t == CAP);
                break;
            }
        }
    }
    assert!(seen.into_iter().all(|hit| hit));
    assert_eq!((sum, squares, longest), (196_608, 1_320_296, 4));
}

fn square_cell(state: &[f64]) -> usize {
    let (x, y, _, _) = pose(state);
    assert!(
        (-64..64).contains(&x) && (-64..64).contains(&y),
        "outside square: ({x},{y})"
    );
    ((y + 64) * 128 + x + 64) as usize
}

#[test]
fn white_square_trajectory_through_step_12040() {
    const CAP: u32 = 12_040;
    let mut initial = vec![0.0; 4 + 128 * 128 / 16];
    initial[3] = 1.0;
    let mut it = OuterIteration::new(initial, Relaxation::Fixed(1.0), 0.0, CAP);
    let mut cell = square_cell(it.input());
    let mut samples = Vec::new();
    for t in 1..=CAP {
        step(&mut it, cell, t, CAP);
        let state = it.input();
        cell = square_cell(state);
        if t >= 11_000 {
            let black: u32 = state[4..]
                .iter()
                .map(|&word| (word as u16).count_ones())
                .sum();
            let underfoot = (state[4 + cell / 16] as u16 >> (cell % 16)) & 1;
            samples.push((pose(state), underfoot, black));
        }
    }
    let (start, _, count) = samples[0];
    assert_eq!((start, count), ((-34, -14, 0, -1), 834));
    for t in 11_000..=11_936 {
        let ((x, y, dx, dy), color, black) = samples[t - 11_000];
        assert_eq!(
            samples[t - 11_000 + 104],
            ((x - 2, y - 2, dx, dy), color, black + 12),
            "t={t}"
        );
    }
    let (end, _, count) = *samples.last().unwrap();
    assert_eq!((end, count), ((-54, -34, 0, -1), 954));
}
