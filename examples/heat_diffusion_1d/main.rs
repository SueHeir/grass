//! Explicit FTCS 1-D heat-diffusion solver on `grass_scheduler`.

use grass_scheduler::prelude::*;

struct Field {
    cur: Vec<f64>,
    next: Vec<f64>,
    r: f64,
    t_left: f64,
    t_right: f64,
}

impl Field {
    fn new(cur: Vec<f64>, r: f64, t_left: f64, t_right: f64) -> Self {
        let next = cur.clone();
        Field {
            cur,
            next,
            r,
            t_left,
            t_right,
        }
    }

    fn n(&self) -> usize {
        self.cur.len()
    }
}

#[derive(Debug, Clone, Copy, ScheduleSet)]
enum Step {
    Stencil,
    Commit,
}

fn stencil(mut f: ResMut<Field>) {
    let n = f.n();
    let r = f.r;
    for i in 1..n - 1 {
        f.next[i] = f.cur[i] + r * (f.cur[i + 1] - 2.0 * f.cur[i] + f.cur[i - 1]);
    }
    f.next[0] = f.t_left;
    f.next[n - 1] = f.t_right;
}

fn commit(mut f: ResMut<Field>) {
    let field = &mut *f;
    std::mem::swap(&mut field.cur, &mut field.next);
}

fn build(field: Field) -> Scheduler {
    let mut scheduler = Scheduler::default();
    scheduler.add_resource(field);
    scheduler.add_update_system(stencil, Step::Stencil);
    scheduler.add_update_system(commit, Step::Commit);
    scheduler.organize_systems();
    scheduler
}

fn advance(field: Field, steps: usize) -> Vec<f64> {
    let mut scheduler = build(field);
    for _ in 0..steps {
        scheduler.run();
    }
    let result = scheduler
        .get_resource_ref::<Field>()
        .expect("Field resource")
        .cur
        .clone();
    result
}

fn check_steady_state() -> f64 {
    let n = 41usize;
    let l = 1.0f64;
    let dx = l / (n - 1) as f64;
    let t_left = 100.0;
    let t_right = 20.0;
    let r = 0.25;

    let mut cur = vec![0.0; n];
    cur[0] = t_left;
    cur[n - 1] = t_right;

    // Fundamental FTCS amplification factor: g = 1 - 2r(1 - cos(pi*dx/L)).
    let g = 1.0 - 2.0 * r * (1.0 - (std::f64::consts::PI * dx / l).cos());
    let steps = ((1e-9f64).ln() / g.ln()).ceil() as usize;

    let field = Field::new(cur, r, t_left, t_right);
    let out = advance(field, steps);

    let mut max_err = 0.0f64;
    for (i, &t) in out.iter().enumerate() {
        let x = i as f64 * dx;
        let exact = t_left + (t_right - t_left) * x / l;
        max_err = max_err.max((t - exact).abs());
    }
    println!("[steady] n={n}, steps={steps}: max|T − linear| = {max_err:.3e}");
    max_err
}

fn check_mode_decay() -> (f64, f64) {
    let n = 201usize;
    let l = 1.0f64;
    let dx = l / (n - 1) as f64;
    let r = 0.25;
    let alpha = 1.0f64;
    let dt = r * dx * dx / alpha;

    let k = std::f64::consts::PI / l;
    let cur: Vec<f64> = (0..n).map(|i| (k * i as f64 * dx).sin()).collect();

    let steps = 32000usize;
    let t_end = steps as f64 * dt;

    let field = Field::new(cur, r, 0.0, 0.0);
    let out = advance(field, steps);

    let mid = n / 2;
    let numerical = out[mid];
    let analytical = (-alpha * k * k * t_end).exp();
    println!(
        "[mode]   n={n}, steps={steps}, t={t_end:.4}: numerical={numerical:.6}, \
         analytical={analytical:.6}, rel_err={:.3e}",
        (numerical - analytical).abs() / analytical
    );
    (numerical, analytical)
}

fn main() {
    let max_err = check_steady_state();
    assert!(
        max_err < 1e-6,
        "steady state did not match linear profile: max err {max_err:.3e}"
    );

    let (numerical, analytical) = check_mode_decay();
    let rel_err = (numerical - analytical).abs() / analytical;
    assert!(
        rel_err < 5e-3,
        "mode decay departed from analytical rate: rel err {rel_err:.3e}"
    );

    println!("heat_diffusion_1d: all analytical checks passed");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steady_state_is_linear() {
        assert!(check_steady_state() < 1e-6);
    }

    #[test]
    fn fourier_mode_decays_at_analytical_rate() {
        let (numerical, analytical) = check_mode_decay();
        assert!((numerical - analytical).abs() / analytical < 5e-3);
    }

    #[test]
    fn zero_diffusion_is_frozen() {
        let cur = vec![0.0, 7.0, 7.0, 7.0, 0.0];
        let out = advance(Field::new(cur, 0.0, 0.0, 0.0), 50);
        assert_eq!(out, vec![0.0, 7.0, 7.0, 7.0, 0.0]);
    }
}
