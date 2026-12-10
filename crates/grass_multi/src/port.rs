//! Typed parent-side exchange slots ([`Port`]) for decoupled solver coupling.

use crate::multi::Multi;
use grass_scheduler::{Res, ResMut};

/// Last-writer-wins typed exchange slot registered on the parent App.
pub struct Port<T> {
    value: Option<T>,
}

impl<T> Default for Port<T> {
    fn default() -> Self {
        Self { value: None }
    }
}

impl<T> Port<T> {
    /// Creates an empty port.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the most recently published value, if any.
    pub fn get(&self) -> Option<&T> {
        self.value.as_ref()
    }

    /// Publishes a value, replacing any previous one.
    pub fn set(&mut self, v: T) {
        self.value = Some(v);
    }

    /// Returns `true` if a value has been published.
    pub fn is_published(&self) -> bool {
        self.value.is_some()
    }
}

/// Returns a system that extracts `T` from sub-App `ns`'s `Src` resource and publishes it into [`Port<T>`].
///
/// Panics if `ns` is unregistered or lacks `Src`.
pub fn expose_field<Src, T>(
    ns: &'static str,
    extract: impl Fn(&Src) -> T + 'static,
) -> impl FnMut(Multi, ResMut<Port<T>>)
where
    Src: 'static,
    T: 'static,
{
    move |world: Multi, mut port: ResMut<Port<T>>| {
        let src = world.expect_read::<Src>(ns);
        port.set(extract(&src));
    }
}

/// Returns a system that applies the latest [`Port<T>`] value into sub-App `ns`'s `Dst` resource.
///
/// No-op until the port is published; panics on publish if `ns` is unregistered or lacks `Dst`.
pub fn consume_field<Dst, T>(
    ns: &'static str,
    apply: impl Fn(&mut Dst, &T) + 'static,
) -> impl FnMut(Multi, Res<Port<T>>)
where
    Dst: 'static,
    T: 'static,
{
    move |world: Multi, port: Res<Port<T>>| {
        if let Some(v) = port.get() {
            let mut dst = world.expect_write::<Dst>(ns);
            apply(&mut dst, v);
        }
    }
}
