use grass_scheduler::{conjugate_gradient, IterationError, LinearOperator};

struct Diagonal([f64; 2]);

impl LinearOperator for Diagonal {
    fn dimension(&self) -> usize {
        self.0.len()
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        y[0] = self.0[0] * x[0];
        y[1] = self.0[1] * x[1];
    }
}

#[test]
fn negative_curvature_preserves_the_first_completed_iterate() {
    let operator = Diagonal([3.0, -1.0]);
    let mut x = [0.0; 2];
    let mut callbacks = Vec::new();

    let result = conjugate_gradient(&operator, &[1.0, 1.0], &mut x, 3, |state| {
        callbacks.push(state.iteration);
        false
    });

    assert_eq!(
        result,
        Err(IterationError::NonPositiveCurvature {
            iteration: 2,
            curvature: -24.0,
        })
    );
    assert_eq!(x, [1.0, 1.0]);
    assert_eq!(callbacks, [0, 1]);
}

#[test]
fn nullspace_rhs_triggers_zero_curvature_before_the_first_update() {
    let operator = Diagonal([1.0, 0.0]);
    let mut x = [0.0; 2];
    let mut callbacks = Vec::new();

    let result = conjugate_gradient(&operator, &[0.0, 1.0], &mut x, 3, |state| {
        callbacks.push(state.iteration);
        false
    });

    assert_eq!(
        result,
        Err(IterationError::NonPositiveCurvature {
            iteration: 1,
            curvature: 0.0,
        })
    );
    assert_eq!(x, [0.0, 0.0]);
    assert_eq!(callbacks, [0]);
}
