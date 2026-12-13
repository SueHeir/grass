//! Picard and Aitken Δ² outer-iteration relaxation and convergence control.

use crate::multi::Multi;
use grass_scheduler::prelude::{ResMut, SchedulerManager, SchedulerState};

/// Under-relaxation scheme for outer fixed-point iterations.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Relaxation {
    /// Constant relaxation factor `ω` (`1.0` is unrelaxed Picard).
    Fixed(f64),
    /// Aitken Δ² dynamic relaxation (Irons–Tuck / Küttler–Wall).
    Aitken {
        /// Initial relaxation factor for the first iteration.
        omega0: f64,
    },
}

/// Scheduler-free state for relaxed fixed-point outer iterations on `ℝⁿ`.
#[derive(Debug, Clone)]
pub struct OuterIteration {
    x: Vec<f64>,
    relax: Relaxation,
    tol: f64,
    max_iters: u32,
    iters: u32,
    omega: f64,
    prev_res: Option<Vec<f64>>,
    res_norm: f64,
    converged: bool,
}

impl OuterIteration {
    /// Creates an outer iteration seeded with `x0`, L2 residual tolerance `tol`, and `max_iters`.
    pub fn new(x0: Vec<f64>, relax: Relaxation, tol: f64, max_iters: u32) -> Self {
        let omega = match relax {
            Relaxation::Fixed(w) => w,
            Relaxation::Aitken { omega0 } => omega0,
        };
        Self {
            x: x0,
            relax,
            tol,
            max_iters,
            iters: 0,
            omega,
            prev_res: None,
            res_norm: f64::INFINITY,
            converged: false,
        }
    }

    /// Returns the current interface iterate `xₖ`.
    pub fn input(&self) -> &[f64] {
        &self.x
    }

    /// Observes raw fixed-point output `x̃ₖ`, updates relaxation/convergence, and returns `xₖ₊₁`.
    ///
    /// Panics if `x_tilde.len() != self.dim()`.
    pub fn observe(&mut self, x_tilde: &[f64]) -> &[f64] {
        assert_eq!(
            x_tilde.len(),
            self.x.len(),
            "observed output dimension {} != interface dimension {}",
            x_tilde.len(),
            self.x.len()
        );

        let res: Vec<f64> = x_tilde.iter().zip(&self.x).map(|(t, x)| t - x).collect();
        self.res_norm = l2(&res);
        self.converged = self.res_norm <= self.tol;

        match self.relax {
            Relaxation::Fixed(w) => self.omega = w,
            Relaxation::Aitken { .. } => {
                if let Some(prev) = &self.prev_res {
                    let dr: Vec<f64> = res.iter().zip(prev).map(|(r, p)| r - p).collect();
                    let denom = dot(&dr, &dr);
                    if denom > f64::MIN_POSITIVE {
                        let next = -self.omega * dot(prev, &dr) / denom;
                        if next.is_finite() {
                            self.omega = next;
                        }
                    }
                }
            }
        }

        if self.relax == Relaxation::Fixed(1.0) {
            // Reconstructing the raw output as x + (x_tilde - x) can lose small values.
            self.x.copy_from_slice(x_tilde);
        } else {
            for (x, r) in self.x.iter_mut().zip(&res) {
                *x += self.omega * r;
            }
        }

        self.prev_res = Some(res);
        self.iters += 1;
        &self.x
    }

    /// Returns `true` if the last residual met `tol`.
    pub fn converged(&self) -> bool {
        self.converged
    }

    /// Returns `true` if converged or `max_iters` was reached.
    pub fn done(&self) -> bool {
        self.converged || self.iters >= self.max_iters
    }

    /// Returns the number of completed outer iterations.
    pub fn iters(&self) -> u32 {
        self.iters
    }

    /// Returns the L2 norm of the latest residual (`+∞` before the first [`observe`](Self::observe)).
    pub fn residual_norm(&self) -> f64 {
        self.res_norm
    }

    /// Returns the relaxation factor applied on the latest step.
    pub fn omega(&self) -> f64 {
        self.omega
    }

    /// Returns the interface vector dimension.
    pub fn dim(&self) -> usize {
        self.x.len()
    }
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

fn l2(v: &[f64]) -> f64 {
    v.iter().copied().fold(0.0, f64::hypot)
}

/// Returns a system that advances [`OuterIteration`] using `read_output`/`write_input` and ends the scheduler when done.
pub fn converge_outer_iter<R, W>(
    read_output: R,
    write_input: W,
) -> impl FnMut(Multi, ResMut<OuterIteration>, ResMut<SchedulerManager>)
where
    R: Fn(&Multi) -> Vec<f64> + 'static,
    W: Fn(&Multi, &[f64]) + 'static,
{
    move |world: Multi, mut it: ResMut<OuterIteration>, mut sm: ResMut<SchedulerManager>| {
        let x_tilde = read_output(&world);
        let next = it.observe(&x_tilde).to_vec();
        write_input(&world, &next);
        if it.done() {
            sm.state = SchedulerState::End;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: f64 = -3.0;
    const B: f64 = 1.0;
    fn g(x: f64) -> f64 {
        A * x + B
    }
    fn x_star() -> f64 {
        B / (1.0 - A)
    }

    fn run_scalar(relax: Relaxation, x0: f64, max_iters: u32) -> OuterIteration {
        let mut it = OuterIteration::new(vec![x0], relax, 1e-12, max_iters);
        while !it.done() {
            let out = g(it.input()[0]);
            it.observe(&[out]);
        }
        it
    }

    #[test]
    fn plain_picard_diverges_on_strong_coupling() {
        let it = run_scalar(Relaxation::Fixed(1.0), 0.0, 40);
        assert!(!it.converged(), "plain Picard should not converge on a=−3");
        assert_eq!(it.iters(), 40, "should run to the iteration cap");
        assert!(
            it.residual_norm() > 1e3,
            "residual should diverge, got {}",
            it.residual_norm()
        );
    }

    #[test]
    fn fixed_relaxation_converges_to_fixed_point() {
        let it = run_scalar(Relaxation::Fixed(0.25), 0.0, 50);
        assert!(it.converged(), "relaxed Picard should converge");
        assert!(
            (it.input()[0] - x_star()).abs() < 1e-10,
            "converged to {} != x* {}",
            it.input()[0],
            x_star()
        );
        assert!(it.iters() <= 2, "optimal ω should converge immediately");
    }

    #[test]
    fn aitken_discovers_the_optimal_factor_and_converges() {
        let it = run_scalar(Relaxation::Aitken { omega0: 0.5 }, 0.0, 50);
        assert!(it.converged(), "Aitken should converge on a=−3");
        assert!(
            (it.input()[0] - x_star()).abs() < 1e-10,
            "Aitken converged to {} != x* {}",
            it.input()[0],
            x_star()
        );
        assert!(
            (it.omega() - 0.25).abs() < 1e-9,
            "Aitken ω should approach optimal 0.25, got {}",
            it.omega()
        );
        assert!(
            it.iters() <= 4,
            "Aitken should converge fast, took {}",
            it.iters()
        );
    }

    fn g_vec(x: &[f64]) -> Vec<f64> {
        vec![-2.0 * x[0] - x[1] + 1.0, -x[0] - 2.0 * x[1] + 2.0]
    }
    fn x_star_vec() -> [f64; 2] {
        [(3.0 - 2.0) / 8.0, (-1.0 + 6.0) / 8.0]
    }

    fn run_vec(relax: Relaxation, max_iters: u32) -> OuterIteration {
        let mut it = OuterIteration::new(vec![0.0, 0.0], relax, 1e-12, max_iters);
        while !it.done() {
            let out = g_vec(it.input());
            it.observe(&out);
        }
        it
    }

    #[test]
    fn vector_plain_picard_diverges() {
        let it = run_vec(Relaxation::Fixed(1.0), 40);
        assert!(!it.converged());
        assert!(it.residual_norm() > 1e3, "should diverge");
    }

    #[test]
    fn vector_aitken_converges_to_analytic_fixed_point() {
        let it = run_vec(Relaxation::Aitken { omega0: 0.5 }, 100);
        assert!(
            it.converged(),
            "Aitken should converge on the 2×2 coupled map"
        );
        let xs = x_star_vec();
        assert!(
            (it.input()[0] - xs[0]).abs() < 1e-9 && (it.input()[1] - xs[1]).abs() < 1e-9,
            "Aitken converged to {:?} != x* {:?}",
            it.input(),
            xs
        );
    }

    #[test]
    fn aitken_beats_fixed_relaxation_in_iteration_count() {
        let fixed = run_vec(Relaxation::Fixed(0.3), 500);
        let aitken = run_vec(Relaxation::Aitken { omega0: 0.3 }, 500);
        assert!(fixed.converged() && aitken.converged());
        assert!(
            aitken.iters() <= fixed.iters(),
            "Aitken ({}) should not need more iters than fixed ({})",
            aitken.iters(),
            fixed.iters()
        );
    }
}

#[cfg(test)]
mod fleet_regression {
    use super::{OuterIteration, Relaxation};

    fn assert_rel_close(actual: f64, expected: f64) {
        let diff = (actual - expected).abs();
        let tol = 1e-14 * expected.abs();
        assert!(
            diff <= tol,
            "expected {expected:e}, got {actual:e} (diff={diff:e}, tol={tol:e})"
        );
    }

    #[test]
    fn picard_returns_raw_output_with_preupdate_residual() {
        let mut it = OuterIteration::new(vec![1.0], Relaxation::Fixed(1.0), 0.0, 2);
        assert_eq!(it.observe(&[1e-17]), &[1e-17]);
        assert_rel_close(it.residual_norm(), 1.0);
        assert!(!it.converged());
    }

    #[test]
    fn damping_changes_the_step_not_the_residual() {
        let mut it = OuterIteration::new(vec![1.0], Relaxation::Fixed(0.5), 0.0, 2);
        assert_eq!(it.observe(&[1e-17]), &[0.5]);
        assert_rel_close(it.residual_norm(), 1.0);
    }

    #[test]
    fn tiny_residual_does_not_signal_convergence() {
        let mut it = OuterIteration::new(vec![0.0], Relaxation::Fixed(1.0), 0.0, 2);
        it.observe(&[1e-200]);
        assert_rel_close(it.residual_norm(), 1e-200);
        assert!(!it.converged());
    }

    #[test]
    fn large_residual_norm_stays_finite() {
        let mut it = OuterIteration::new(vec![0.0], Relaxation::Fixed(1.0), 0.0, 2);
        it.observe(&[1e200]);
        assert_rel_close(it.residual_norm(), 1e200);
    }
}
