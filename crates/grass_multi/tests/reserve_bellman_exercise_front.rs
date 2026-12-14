use grass_multi::{OuterIteration, Relaxation};

fn assert_close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 1e-13,
        "expected {expected}, got {actual}"
    );
}

#[test]
fn exercise_front_converges_on_fourth_observation() {
    let mut it = OuterIteration::new(vec![0.0; 3], Relaxation::Fixed(1.0), 1e-12, 8);
    let expected = [
        ([2.0, 3.0, 16.0], 269_f64.sqrt()),
        ([2.0, 8.0, 16.0], 5.0),
        ([4.0, 8.0, 16.0], 2.0),
        ([4.0, 8.0, 16.0], 0.0),
    ];

    for (i, (state, residual)) in expected.into_iter().enumerate() {
        let input = it.input();
        let output = [(input[1] / 2.0).max(2.0), (input[2] / 2.0).max(3.0), 16.0];
        it.observe(&output);

        assert_eq!(it.input().len(), state.len());
        for (&actual, value) in it.input().iter().zip(state) {
            assert_close(actual, value);
        }
        assert_close(it.residual_norm(), residual);
        assert_eq!(it.converged(), i == 3);
        assert_eq!(it.done(), i == 3);
    }
}

#[test]
fn fixed_exercise_floor_reaches_cap_without_convergence() {
    let mut it = OuterIteration::new(vec![1.0, 6.0], Relaxation::Fixed(1.0), 1e-12, 8);

    for k in 1..=8 {
        let input = it.input();
        let continuation = (input[0] + input[1]) / 4.0;
        it.observe(&[continuation.max(1.0), continuation.max(6.0)]);

        let gap = 4_f64.powi(-k);
        assert_close(it.input()[0], 2.0 - gap);
        assert_close(it.input()[1], 6.0);
        assert_close(it.residual_norm(), 3.0 * gap);
        assert!(!it.converged());
        assert_eq!(it.done(), k == 8);
    }
}
