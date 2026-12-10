//! Cross-namespace [`Snapshot<T>`] save/restore system constructors.

use crate::multi::Multi;
use grass_scheduler::Snapshot;

/// Returns a system that clones `T` into `Snapshot<T>` on sub-App `ns`.
pub fn snapshot_subapp_resource<T: Clone + 'static>(ns: &'static str) -> impl FnMut(Multi) {
    move |world: Multi| {
        let cloned = (*world.expect_read::<T>(ns)).clone();
        world.expect_write::<Snapshot<T>>(ns).saved = Some(cloned);
    }
}

/// Returns a system that restores `T` from `Snapshot<T>` on sub-App `ns` (no-op if empty).
pub fn restore_subapp_resource<T: 'static>(ns: &'static str) -> impl FnMut(Multi) {
    move |world: Multi| {
        let saved = world.expect_write::<Snapshot<T>>(ns).saved.take();
        if let Some(s) = saved {
            *world.expect_write::<T>(ns) = s;
        }
    }
}
