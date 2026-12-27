//! Schedule system that drives an [`OuterIteration`] to convergence.

use crate::multi::Multi;
use crate::relax::OuterIteration;
use grass_scheduler::prelude::{ResMut, SchedulerManager, SchedulerState};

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
