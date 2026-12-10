//! Single-slot resource snapshot and restore helpers.

use crate::{Res, ResMut};

/// Single-slot save buffer for resource `T`.
pub struct Snapshot<T> {
    /// Saved copy of `T`, or `None` when empty.
    pub saved: Option<T>,
}

impl<T> Default for Snapshot<T> {
    fn default() -> Self {
        Self { saved: None }
    }
}

impl<T> Snapshot<T> {
    /// Creates an empty snapshot.
    pub const fn empty() -> Self {
        Self { saved: None }
    }

    /// Returns `true` if a saved value is currently stored.
    pub fn has_saved(&self) -> bool {
        self.saved.is_some()
    }

    /// Drops any saved value.
    pub fn clear(&mut self) {
        self.saved = None;
    }
}

/// Returns a system that clones `T` into `Snapshot<T>`, overwriting any prior save.
pub fn snapshot_resource<T: Clone + 'static>() -> impl FnMut(Res<T>, ResMut<Snapshot<T>>) {
    |src: Res<T>, mut snap: ResMut<Snapshot<T>>| {
        snap.saved = Some((*src).clone());
    }
}

/// Returns a system that restores `T` from `Snapshot<T>` if present (no-op when empty).
pub fn restore_resource<T: 'static>() -> impl FnMut(ResMut<T>, ResMut<Snapshot<T>>) {
    |mut dst: ResMut<T>, mut snap: ResMut<Snapshot<T>>| {
        if let Some(saved) = snap.saved.take() {
            *dst = saved;
        }
    }
}
