//! Cross-namespace [`Multi`] system parameter, [`SubApps`] registry, and [`MultiAppExt`] registration helpers.

use crate::physics::{AppPhysics, Physics, PhysicsProgress};
use crate::remote::RemoteMirrorPhysics;
use crate::transport::Transport;
use grass_app::App;
use grass_scheduler::{Res, ResMut, SystemParam};
use std::any::{Any, TypeId};
use std::cell::{Ref, RefCell, RefMut};
use std::collections::HashMap;
use std::ops::{Deref, DerefMut};
use std::rc::{Rc, Weak};

pub(crate) type Participant = Rc<RefCell<Box<dyn Physics>>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ParticipantState {
    Registered,
    Prepared,
    Cleaned,
}

/// Shared non-owning participant registry installed on the parent App.
#[derive(Clone)]
pub struct MultiContext {
    participants: HashMap<String, Weak<RefCell<Box<dyn Physics>>>>,
}

impl MultiContext {
    pub(crate) fn resolve(&self, ns: &str) -> Option<Participant> {
        self.participants.get(ns)?.upgrade()
    }

    /// Returns registered participant names (order unspecified).
    pub fn participants(&self) -> impl Iterator<Item = &str> {
        self.participants.keys().map(String::as_str)
    }
}

/// Shared borrow of one participant implementation.
pub struct PhysicsRef<'a>(Ref<'a, Box<dyn Physics>>);

impl Deref for PhysicsRef<'_> {
    type Target = dyn Physics;
    fn deref(&self) -> &Self::Target {
        &**self.0
    }
}

/// Owning collection of named sub-Apps registered on a parent App.
pub struct SubApps {
    physics: Vec<Participant>,
    names: Vec<String>,
    name_to_idx: HashMap<String, usize>,
    states: Vec<ParticipantState>,
}

impl Default for SubApps {
    fn default() -> Self {
        Self::new()
    }
}

impl SubApps {
    /// Creates an empty `SubApps` registry.
    pub fn new() -> Self {
        Self {
            physics: Vec::new(),
            names: Vec::new(),
            name_to_idx: HashMap::new(),
            states: Vec::new(),
        }
    }

    /// Registers a physics participant under its `name()`. Panics on duplicate names.
    pub fn register(&mut self, p: Box<dyn Physics>) {
        let name = p.name().to_string();
        if self.name_to_idx.contains_key(&name) {
            panic!("SubApps: namespace `{name}` already registered");
        }
        let idx = self.physics.len();
        self.name_to_idx.insert(name.clone(), idx);
        self.names.push(name);
        self.physics.push(Rc::new(RefCell::new(p)));
        self.states.push(ParticipantState::Registered);
    }

    /// Looks up a participant by name.
    pub fn find(&self, ns: &str) -> Option<PhysicsRef<'_>> {
        let idx = self.idx_of(ns)?;
        Some(PhysicsRef(self.physics[idx].borrow()))
    }

    /// Configures a local sub-App before preparation; returns `None` for unknown or non-local namespaces, panics if already prepared.
    pub fn configure_local_app<R>(
        &mut self,
        ns: &str,
        configure: impl FnOnce(&mut App) -> R,
    ) -> Option<R> {
        let idx = self.idx_of(ns)?;
        assert!(
            self.states[idx] == ParticipantState::Registered,
            "SubApps::configure_local_app: `{ns}` was already prepared"
        );
        self.physics[idx]
            .borrow_mut()
            .local_app_mut()
            .map(configure)
    }

    fn idx_of(&self, ns: &str) -> Option<usize> {
        self.name_to_idx.get(ns).copied()
    }

    /// Returns registered sub-App names in registration order.
    pub fn participants(&self) -> impl Iterator<Item = &str> {
        self.names.iter().map(String::as_str)
    }

    pub(crate) fn context(&self) -> MultiContext {
        MultiContext {
            participants: self
                .names
                .iter()
                .cloned()
                .zip(self.physics.iter().map(Rc::downgrade))
                .collect(),
        }
    }

    /// Runs one-time preparation for `ns` (idempotent; panics if unknown or already cleaned up).
    pub fn prepare(&mut self, ns: &str) {
        let idx = self
            .idx_of(ns)
            .unwrap_or_else(|| panic!("SubApps::prepare: unknown namespace `{ns}`"));
        match self.states[idx] {
            ParticipantState::Registered => {
                self.physics[idx].borrow_mut().prepare();
                self.states[idx] = ParticipantState::Prepared;
            }
            ParticipantState::Prepared => {}
            ParticipantState::Cleaned => {
                panic!("SubApps::prepare: `{ns}` was already cleaned up")
            }
        }
    }

    /// Advances `ns` by one step, preparing it first if needed. Panics if unknown.
    pub fn tick(&mut self, ns: &str) {
        self.prepare(ns);
        let idx = self.idx_of(ns).expect("known sub-App after preparation");
        self.physics[idx].borrow_mut().step();
    }

    /// Advances `ns` to its next exported seam or timestep completion, preparing it first if needed.
    pub fn resume(&mut self, ns: &str) -> PhysicsProgress {
        self.prepare(ns);
        let idx = self.idx_of(ns).expect("known sub-App after preparation");
        self.physics[idx].borrow_mut().resume()
    }

    /// Returns `true` if any registered sub-App has signalled `is_done()`.
    pub fn any_done(&self) -> bool {
        self.physics.iter().any(|p| p.borrow().is_done())
    }

    /// Cleans up every prepared sub-App exactly once (skips unprepared and already-cleaned ones).
    pub fn cleanup_all(&mut self) {
        for (participant, state) in self.physics.iter().zip(&mut self.states) {
            if *state == ParticipantState::Prepared {
                participant.borrow_mut().cleanup();
                *state = ParticipantState::Cleaned;
            }
        }
    }
}

/// Cross-namespace resource accessor [`SystemParam`].
pub struct Multi<'w> {
    inner: Res<'w, MultiContext>,
}

impl<'w> Multi<'w> {
    /// Borrows resource `T` from sub-App `ns`, returning `None` if either is missing.
    pub fn read<T: 'static>(&self, ns: &str) -> Option<MultiRef<'_, T>> {
        let participant = self.inner.resolve(ns)?;
        let participant_cell = Rc::as_ptr(&participant);
        // SAFETY: `participant` is stored in the returned `MultiRef` and dropped after `_physics`.
        let physics: Ref<'_, Box<dyn Physics>> = unsafe { (&*participant_cell).borrow() };
        physics.validate_resource_read(TypeId::of::<T>(), std::any::type_name::<T>());
        let cell = physics.resource_cell(TypeId::of::<T>())?;
        let cell = cell as *const RefCell<Box<dyn Any>>;
        // SAFETY: `cell` belongs to `physics`; `_physics` and `_participant` outlive `inner` via drop order.
        let inner = Ref::map(unsafe { (&*cell).borrow() }, |b| {
            b.downcast_ref::<T>().expect(
                "Multi::read: resource type mismatch — registered under a different concrete type",
            )
        });
        Some(MultiRef {
            inner,
            _physics: physics,
            _participant: participant,
        })
    }

    /// Mutably borrows resource `T` from sub-App `ns`, returning `None` if either is missing.
    pub fn write<T: 'static>(&self, ns: &str) -> Option<MultiMut<'_, T>> {
        let participant = self.inner.resolve(ns)?;
        let participant_cell = Rc::as_ptr(&participant);
        // SAFETY: `participant` is stored in the returned `MultiMut` and dropped after `_physics`.
        let physics: Ref<'_, Box<dyn Physics>> = unsafe { (&*participant_cell).borrow() };
        physics.mark_resource_written(TypeId::of::<T>());
        let cell = physics.resource_cell(TypeId::of::<T>())?;
        let cell = cell as *const RefCell<Box<dyn Any>>;
        // SAFETY: `cell` belongs to `physics`; `_physics` and `_participant` outlive `inner` via drop order.
        let inner = RefMut::map(unsafe { (&*cell).borrow_mut() }, |b| {
            b.downcast_mut::<T>()
                .expect("Multi::write: resource type mismatch")
        });
        Some(MultiMut {
            inner,
            _physics: physics,
            _participant: participant,
        })
    }

    /// Borrows resource `T` from sub-App `ns`, panicking if either is missing.
    pub fn expect_read<T: 'static>(&self, ns: &str) -> MultiRef<'_, T> {
        self.read::<T>(ns).unwrap_or_else(|| {
            panic!(
                "Multi::expect_read: namespace `{}` has no resource of type `{}`",
                ns,
                std::any::type_name::<T>()
            )
        })
    }

    /// Mutably borrows resource `T` from sub-App `ns`, panicking if either is missing.
    pub fn expect_write<T: 'static>(&self, ns: &str) -> MultiMut<'_, T> {
        self.write::<T>(ns).unwrap_or_else(|| {
            panic!(
                "Multi::expect_write: namespace `{}` has no resource of type `{}`",
                ns,
                std::any::type_name::<T>()
            )
        })
    }

    /// Returns registered sub-App names (order unspecified).
    pub fn participants(&self) -> impl Iterator<Item = &str> {
        self.inner.participants()
    }
}

impl<'w> SystemParam for Multi<'w> {
    type Item<'new> = Multi<'new>;
    fn retrieve<'r>(
        resources: &'r [RefCell<Box<dyn Any>>],
        index: usize,
        local: &'r RefCell<Option<Box<dyn Any>>>,
    ) -> Self::Item<'r> {
        let inner = <Res<'r, MultiContext> as SystemParam>::retrieve(resources, index, local);
        Multi { inner }
    }
    fn resource_type_id() -> Option<(TypeId, &'static str)> {
        Some((TypeId::of::<MultiContext>(), "grass_multi::MultiContext"))
    }
}

/// Read-only handle to resource `T` in a named sub-App.
// Drop order invariant: `inner` borrows from `_physics`, which borrows from `_participant`.
pub struct MultiRef<'w, T: 'static> {
    inner: Ref<'w, T>,
    _physics: Ref<'w, Box<dyn Physics>>,
    _participant: Participant,
}

impl<T: 'static> Deref for MultiRef<'_, T> {
    type Target = T;
    #[inline(always)]
    fn deref(&self) -> &T {
        &self.inner
    }
}

/// Mutable handle to resource `T` in a named sub-App.
// Drop order invariant: `inner` borrows from `_physics`, which borrows from `_participant`.
pub struct MultiMut<'w, T: 'static> {
    inner: RefMut<'w, T>,
    _physics: Ref<'w, Box<dyn Physics>>,
    _participant: Participant,
}

impl<T: 'static> Deref for MultiMut<'_, T> {
    type Target = T;
    #[inline(always)]
    fn deref(&self) -> &T {
        &self.inner
    }
}

impl<T: 'static> DerefMut for MultiMut<'_, T> {
    #[inline(always)]
    fn deref_mut(&mut self) -> &mut T {
        &mut self.inner
    }
}

/// Compile-time marker for a sub-App namespace string.
pub trait Namespace: 'static {
    /// Runtime namespace string represented by this marker.
    const NAME: &'static str;
}

/// Declares a zero-sized [`Namespace`] marker type.
#[macro_export]
macro_rules! namespace {
    ($vis:vis $name:ident = $ns:literal) => {
        $vis struct $name;
        impl $crate::Namespace for $name {
            const NAME: &'static str = $ns;
        }
    };
}

/// Returns a system that advances the named sub-App `n` times per invocation.
pub fn tick_subapp(name: &str, n: usize) -> impl FnMut(ResMut<SubApps>) {
    let name = name.to_string();
    move |mut subs: ResMut<SubApps>| {
        for _ in 0..n {
            subs.tick(&name);
        }
    }
}

/// Typed counterpart of [`tick_subapp`] keyed by a [`Namespace`] marker.
pub fn tick_n_times<NS: Namespace>(n: usize) -> impl FnMut(ResMut<SubApps>) {
    move |mut subs: ResMut<SubApps>| {
        for _ in 0..n {
            subs.tick(NS::NAME);
        }
    }
}

/// Returns a system that advances child `NS` to seam `expected`, panicking on mismatch or completion.
pub fn advance_to_seam<NS: Namespace>(expected: &'static str) -> impl FnMut(ResMut<SubApps>) {
    move |mut subs: ResMut<SubApps>| match subs.resume(NS::NAME) {
        PhysicsProgress::Yielded(seam) if seam.id() == expected => {}
        PhysicsProgress::Yielded(seam) => panic!(
            "advance_to_seam<{}>: expected seam `{expected}`, got `{}`",
            NS::NAME,
            seam.id()
        ),
        PhysicsProgress::Complete => panic!(
            "advance_to_seam<{}>: expected seam `{expected}`, but the child timestep completed",
            NS::NAME
        ),
    }
}

/// Returns a system that runs child `NS` to timestep completion, panicking if it yields at a seam.
pub fn complete_subapp_step<NS: Namespace>() -> impl FnMut(ResMut<SubApps>) {
    move |mut subs: ResMut<SubApps>| match subs.resume(NS::NAME) {
        PhysicsProgress::Complete => {}
        PhysicsProgress::Yielded(seam) => panic!(
            "complete_subapp_step<{}>: expected timestep completion, got seam `{}`",
            NS::NAME,
            seam.id()
        ),
    }
}

/// Extension trait on [`App`] for registering sub-Apps, ports, and remote mirrors.
pub trait MultiAppExt {
    /// Registers `app` as a local sub-App under `name`.
    fn add_subapp(&mut self, name: &str, app: App) -> &mut Self;

    /// Configures a registered local sub-App before preparation. Panics if unknown, non-local, or already prepared.
    fn configure_subapp(&mut self, name: &str, configure: impl FnOnce(&mut App)) -> &mut Self;

    /// Registers `app` as a local sub-App under `NS::NAME`.
    fn add_subapp_typed<NS: Namespace>(&mut self, app: App) -> &mut Self {
        self.add_subapp(NS::NAME, app)
    }

    /// Registers an empty [`Port<T>`](crate::Port) resource on the parent App.
    fn add_port<T: 'static>(&mut self) -> &mut Self;

    /// Registers a remote mirror sub-App backed by `transport`; the returned builder commits on drop.
    ///
    /// Populate `send_each_iter` slots on the mirror before ticking the peer to avoid shipping stale data.
    fn add_remote_subapp<Tr: Transport + 'static>(
        &mut self,
        name: &str,
        transport: Tr,
    ) -> RemoteSubAppBuilder<'_>;
}

impl MultiAppExt for App {
    fn add_subapp(&mut self, name: &str, app: App) -> &mut Self {
        let physics: Box<dyn Physics> = Box::new(AppPhysics::new(name.to_string(), app));
        register_physics(self, physics);
        self
    }

    fn configure_subapp(&mut self, name: &str, configure: impl FnOnce(&mut App)) -> &mut Self {
        {
            let cell = self
                .get_mut_resource(TypeId::of::<SubApps>())
                .unwrap_or_else(|| panic!("configure_subapp: no sub-Apps registered"));
            let mut resource = cell.borrow_mut();
            let subapps = resource
                .downcast_mut::<SubApps>()
                .expect("SubApps resource type mismatch");
            subapps
                .configure_local_app(name, configure)
                .unwrap_or_else(|| panic!("configure_subapp: `{name}` is not a local sub-App"));
        }
        self
    }

    fn add_port<T: 'static>(&mut self) -> &mut Self {
        self.add_resource(crate::port::Port::<T>::default());
        self
    }

    fn add_remote_subapp<Tr: Transport + 'static>(
        &mut self,
        name: &str,
        transport: Tr,
    ) -> RemoteSubAppBuilder<'_> {
        let physics = RemoteMirrorPhysics::new(name.to_string(), Box::new(transport));
        RemoteSubAppBuilder {
            app: self,
            physics: Some(physics),
        }
    }
}

fn register_physics(app: &mut App, physics: Box<dyn Physics>) {
    if app.get_mut_resource(TypeId::of::<SubApps>()).is_some() {
        let cell = app
            .get_mut_resource(TypeId::of::<SubApps>())
            .expect("SubApps existence checked just above");
        let mut g = cell.borrow_mut();
        let subs = g
            .downcast_mut::<SubApps>()
            .expect("SubApps: resource type mismatch");
        subs.register(physics);
    } else {
        let mut subs = SubApps::new();
        subs.register(physics);
        app.add_resource(subs);
    }
    let context = {
        let cell = app
            .get_mut_resource(TypeId::of::<SubApps>())
            .expect("SubApps was just registered");
        let resource = cell.borrow();
        resource
            .downcast_ref::<SubApps>()
            .expect("SubApps resource type mismatch")
            .context()
    };
    app.add_resource(context);
}

/// Builder returned by [`MultiAppExt::add_remote_subapp`]; registers the mirror into [`SubApps`] on drop.
pub struct RemoteSubAppBuilder<'a> {
    app: &'a mut App,
    physics: Option<RemoteMirrorPhysics>,
}

impl<'a> RemoteSubAppBuilder<'a> {
    fn with_physics<F: FnOnce(&mut RemoteMirrorPhysics)>(&mut self, f: F) {
        if let Some(p) = self.physics.as_mut() {
            f(p);
        } else {
            panic!(
                "RemoteSubAppBuilder: already finished — chain methods after .finish() are bugs"
            );
        }
    }

    /// Registers `T` to be sent once during `Physics::prepare`.
    pub fn send_at_setup<T: Default + crate::wire::Wire + 'static>(mut self) -> Self {
        self.with_physics(|p| p.add_send_at_setup::<T>());
        self
    }

    /// Registers `T` to be received once during `Physics::prepare`.
    pub fn recv_at_setup<T: Default + crate::wire::Wire + 'static>(mut self) -> Self {
        self.with_physics(|p| p.add_recv_at_setup::<T>());
        self
    }

    /// Registers `T` to be sent each iteration during `Physics::step`.
    pub fn send_each_iter<T: Default + crate::wire::Wire + 'static>(mut self) -> Self {
        self.with_physics(|p| p.add_send_each_iter::<T>());
        self
    }

    /// Registers `T` to be received each iteration during `Physics::step`.
    pub fn recv_each_iter<T: Default + crate::wire::Wire + 'static>(mut self) -> Self {
        self.with_physics(|p| p.add_recv_each_iter::<T>());
        self
    }

    /// Registers `T` on the mirror without a wire pump.
    pub fn with_resource<T: Default + 'static>(mut self) -> Self {
        self.with_physics(|p| p.add_local_resource::<T>());
        self
    }

    /// Commits the mirror to [`SubApps`] immediately instead of waiting for drop.
    pub fn finish(mut self) {
        if let Some(physics) = self.physics.take() {
            register_physics(self.app, Box::new(physics));
        }
    }
}

impl Drop for RemoteSubAppBuilder<'_> {
    fn drop(&mut self) {
        if let Some(physics) = self.physics.take() {
            register_physics(self.app, Box::new(physics));
        }
    }
}
