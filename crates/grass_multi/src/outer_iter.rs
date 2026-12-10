//! Fixed-iteration outer-loop termination plugin and resources.

use grass_app::prelude::*;
use grass_scheduler::prelude::*;

/// Outer-iteration counter incremented by [`check_done_outer_iter`].
#[derive(Debug, Default)]
pub struct OuterIter(pub u32);

/// Target outer-iteration count for [`check_done_outer_iter`].
#[derive(Debug, Clone, Copy)]
pub struct NIters(pub u32);

/// Increments [`OuterIter`] and sets [`SchedulerState::End`] once [`NIters`] is reached.
pub fn check_done_outer_iter(
    mut iter: ResMut<OuterIter>,
    n: Res<NIters>,
    mut sm: ResMut<SchedulerManager>,
) {
    iter.0 += 1;
    if iter.0 >= n.0 {
        sm.state = SchedulerState::End;
    }
}

/// Registers [`OuterIter`], [`NIters`], and [`check_done_outer_iter`] in `phase`.
pub struct OuterIterStopPlugin<P: ScheduleSet + Copy + Send + Sync + 'static> {
    /// Number of outer iterations to run before requesting a stop.
    pub n_iters: u32,
    /// Schedule set the stop-check system is registered under.
    pub phase: P,
}

impl<P: ScheduleSet + Copy + Send + Sync + 'static> Plugin for OuterIterStopPlugin<P> {
    fn build(&self, app: &mut App) {
        app.add_resource(OuterIter::default());
        app.add_resource(NIters(self.n_iters));
        app.add_update_system(check_done_outer_iter, self.phase);
    }
}
