//! System parameters, system conversion, schedule phases, and ordering helpers.

use std::any::{Any, TypeId};
use std::cell::{Ref, RefCell, RefMut};
use std::collections::{HashMap, VecDeque};
use std::marker::PhantomData;
use std::ops::{Deref, DerefMut};

macro_rules! impl_system {
    ($($params:ident),*) => {
        #[allow(non_snake_case, unused)]
        impl<F, $($params: SystemParam),*> System for FunctionSystem<($($params,)*), F>
            where
                for<'a, 'b> &'a mut F:
                    FnMut($($params),*) +
                    FnMut($(<$params as SystemParam>::Item<'b>),*)
        {
            fn run(&mut self, resources: &[RefCell<Box<dyn Any>>]) {
                fn call_inner<$($params),*>(
                    mut f: impl FnMut($($params),*),
                    $($params: $params),*
                ) { f($($params),*) }

                let mut _param_idx = 0usize;
                $(
                    let $params = $params::retrieve(resources, self.indices[_param_idx], &self.locals[_param_idx]);
                    _param_idx += 1;
                )*
                call_inner(&mut self.f, $($params),*)
            }

            fn prepare(&mut self, index: &HashMap<TypeId, usize>, resources: &[RefCell<Box<dyn Any>>]) -> Vec<String> {
                self.indices.clear();
                self.accesses.clear();
                let mut _missing = Vec::new();
                $(
                    let _type_info = <$params as SystemParam>::resource_type_id();
                    let _idx = _type_info
                        .and_then(|(tid, _)| index.get(&tid).copied())
                        .unwrap_or(usize::MAX);
                    if _idx == usize::MAX && !<$params as SystemParam>::is_optional() {
                        if let Some((_, name)) = _type_info {
                            _missing.push(name.to_string());
                        }
                    }
                    if _idx != usize::MAX {
                        _missing.extend(<$params as SystemParam>::validate(resources, _idx));
                    }
                    let _kind = <$params as SystemParam>::access_kind();
                    if _kind != AccessKind::None && _idx != usize::MAX {
                        self.accesses.push((_idx, _kind));
                    }
                    self.indices.push(_idx);
                )*
                _missing
            }

            fn accesses(&self) -> &[(usize, AccessKind)] {
                &self.accesses
            }

            fn name(&self) -> &str { std::any::type_name::<F>() }
        }
    }
}

macro_rules! impl_into_system {
    ($($params:ident),*) => {
        impl<F, $($params: SystemParam),*> IntoSystem<($($params,)*)> for F
            where
                for<'a, 'b> &'a mut F:
                    FnMut($($params),*) +
                    FnMut($(<$params as SystemParam>::Item<'b>),*)
        {
            type System = FunctionSystem<($($params,)*), Self>;
            fn into_system(self) -> Self::System {
                FunctionSystem {
                    f: self,
                    marker: Default::default(),
                    locals: vec![$({ let _ = stringify!($params); RefCell::new(None) }),*],
                    indices: Vec::new(),
                    accesses: Vec::new(),
                }
            }
        }
    }
}

macro_rules! impl_condition {
    ($($params:ident),*) => {
        #[allow(non_snake_case, unused)]
        impl<F, $($params: SystemParam),*> Condition for FunctionCondition<($($params,)*), F>
            where
                for<'a, 'b> &'a mut F:
                    FnMut($($params),*) -> bool +
                    FnMut($(<$params as SystemParam>::Item<'b>),*) -> bool
        {
            fn evaluate(&mut self, resources: &[RefCell<Box<dyn Any>>]) -> bool {
                fn call_inner<$($params),*>(
                    mut f: impl FnMut($($params),*) -> bool,
                    $($params: $params),*
                ) -> bool { f($($params),*) }

                let mut _param_idx = 0usize;
                $(
                    let $params = $params::retrieve(resources, self.indices[_param_idx], &self.locals[_param_idx]);
                    _param_idx += 1;
                )*
                call_inner(&mut self.f, $($params),*)
            }

            fn prepare(&mut self, index: &HashMap<TypeId, usize>, resources: &[RefCell<Box<dyn Any>>]) -> Vec<String> {
                self.indices.clear();
                self.accesses.clear();
                let mut _missing = Vec::new();
                $(
                    let _type_info = <$params as SystemParam>::resource_type_id();
                    let _idx = _type_info
                        .and_then(|(tid, _)| index.get(&tid).copied())
                        .unwrap_or(usize::MAX);
                    if _idx == usize::MAX && !<$params as SystemParam>::is_optional() {
                        if let Some((_, name)) = _type_info {
                            _missing.push(name.to_string());
                        }
                    }
                    if _idx != usize::MAX {
                        _missing.extend(<$params as SystemParam>::validate(resources, _idx));
                    }
                    let _kind = <$params as SystemParam>::access_kind();
                    if _kind != AccessKind::None && _idx != usize::MAX {
                        self.accesses.push((_idx, _kind));
                    }
                    self.indices.push(_idx);
                )*
                _missing
            }

            fn accesses(&self) -> &[(usize, AccessKind)] {
                &self.accesses
            }

            fn name(&self) -> &str {
                std::any::type_name::<F>()
            }
        }
    }
}

macro_rules! impl_into_condition {
    ($($params:ident),*) => {
        impl<F, $($params: SystemParam),*> IntoCondition<($($params,)*)> for F
            where
                for<'a, 'b> &'a mut F:
                    FnMut($($params),*) -> bool +
                    FnMut($(<$params as SystemParam>::Item<'b>),*) -> bool
        {
            type Condition = FunctionCondition<($($params,)*), Self>;
            fn into_condition(self) -> Self::Condition {
                FunctionCondition {
                    f: self,
                    marker: Default::default(),
                    locals: vec![$({ let _ = stringify!($params); RefCell::new(None) }),*],
                    indices: Vec::new(),
                    accesses: Vec::new(),
                }
            }
        }
    }
}

/// Resource access kind reported by a [`SystemParam`] for coherence mediation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccessKind {
    /// No shared resource access (e.g. [`Local`]).
    None,
    /// Shared read access ([`Res`], `Option<Res>`).
    Read,
    /// Exclusive write access ([`ResMut`], `Option<ResMut>`).
    Write,
}

/// Dependency-injected parameter retrieved from scheduler resource storage.
pub trait SystemParam {
    /// Concrete parameter type bound to the borrow lifetime `'new`.
    type Item<'new>;

    /// Extracts this parameter from scheduler storage.
    fn retrieve<'r>(
        resources: &'r [RefCell<Box<dyn Any>>],
        index: usize,
        local: &'r RefCell<Option<Box<dyn Any>>>,
    ) -> Self::Item<'r>;

    /// Returns the [`TypeId`] and type name of the required resource, or `None` for resource-free parameters.
    fn resource_type_id() -> Option<(TypeId, &'static str)> {
        None
    }

    /// Returns `true` if a missing resource is allowed rather than a validation error.
    fn is_optional() -> bool {
        false
    }

    /// Returns how this parameter accesses its resource.
    fn access_kind() -> AccessKind {
        AccessKind::None
    }

    /// Validates parameter-specific invariants after resource indices are resolved.
    fn validate(_resources: &[RefCell<Box<dyn Any>>], _index: usize) -> Vec<String> {
        Vec::new()
    }
}

impl<'res, T: 'static> SystemParam for Res<'res, T> {
    type Item<'new> = Res<'new, T>;
    fn retrieve<'r>(
        resources: &'r [RefCell<Box<dyn Any>>],
        index: usize,
        _local: &'r RefCell<Option<Box<dyn Any>>>,
    ) -> Self::Item<'r> {
        let guard = resources[index].borrow();
        let ptr: *const T = guard
            .downcast_ref::<T>()
            .expect("Res<T>: resource type mismatch during downcast");
        Res { _guard: guard, ptr }
    }
    fn resource_type_id() -> Option<(TypeId, &'static str)> {
        Some((TypeId::of::<T>(), std::any::type_name::<T>()))
    }
    fn access_kind() -> AccessKind {
        AccessKind::Read
    }
}

impl<'res, T: 'static> SystemParam for ResMut<'res, T> {
    type Item<'new> = ResMut<'new, T>;
    fn retrieve<'r>(
        resources: &'r [RefCell<Box<dyn Any>>],
        index: usize,
        _local: &'r RefCell<Option<Box<dyn Any>>>,
    ) -> Self::Item<'r> {
        let mut guard = resources[index].borrow_mut();
        let ptr: *mut T = guard
            .downcast_mut::<T>()
            .expect("ResMut<T>: resource type mismatch during downcast");
        ResMut { _guard: guard, ptr }
    }
    fn resource_type_id() -> Option<(TypeId, &'static str)> {
        Some((TypeId::of::<T>(), std::any::type_name::<T>()))
    }
    fn access_kind() -> AccessKind {
        AccessKind::Write
    }
}

/// Shared immutable reference to resource `T` injected into a system.
pub struct Res<'a, T: 'static> {
    _guard: Ref<'a, Box<dyn Any>>,
    ptr: *const T,
}

impl<T: 'static> Deref for Res<'_, T> {
    type Target = T;
    #[inline(always)]
    fn deref(&self) -> &T {
        // SAFETY: ptr was obtained from downcast_ref in retrieve() and is valid
        // for the lifetime 'a, guaranteed by _guard holding the Ref borrow.
        unsafe { &*self.ptr }
    }
}

/// Exclusive mutable reference to resource `T` injected into a system.
pub struct ResMut<'a, T: 'static> {
    _guard: RefMut<'a, Box<dyn Any>>,
    ptr: *mut T,
}

impl<T: 'static> Deref for ResMut<'_, T> {
    type Target = T;
    #[inline(always)]
    fn deref(&self) -> &T {
        // SAFETY: ptr was obtained from downcast_mut in retrieve() and is valid
        // for the lifetime 'a, guaranteed by _guard holding the RefMut borrow.
        unsafe { &*self.ptr }
    }
}
impl<T: 'static> DerefMut for ResMut<'_, T> {
    #[inline(always)]
    fn deref_mut(&mut self) -> &mut T {
        // SAFETY: same as Deref; exclusive access guaranteed by RefMut.
        unsafe { &mut *self.ptr }
    }
}

/// Per-system local state, lazily initialized via `T::default()`.
pub struct Local<'a, T: Default + 'static> {
    value: RefMut<'a, T>,
}

impl<'res, T: Default + 'static> SystemParam for Local<'res, T> {
    type Item<'new> = Local<'new, T>;
    fn retrieve<'r>(
        _resources: &'r [RefCell<Box<dyn Any>>],
        _index: usize,
        local: &'r RefCell<Option<Box<dyn Any>>>,
    ) -> Self::Item<'r> {
        let mut guard = local.borrow_mut();
        if guard.is_none() {
            *guard = Some(Box::new(T::default()));
        }
        let value = RefMut::map(guard, |slot| {
            slot.as_mut()
                .and_then(|b| b.downcast_mut::<T>())
                .expect("Local<T>: type mismatch in per-system local storage")
        });
        Local { value }
    }
}

impl<T: Default + 'static> Deref for Local<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.value
    }
}
impl<T: Default + 'static> DerefMut for Local<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.value
    }
}

impl<'res, T: 'static> SystemParam for Option<Res<'res, T>> {
    type Item<'new> = Option<Res<'new, T>>;
    fn retrieve<'r>(
        resources: &'r [RefCell<Box<dyn Any>>],
        index: usize,
        _local: &'r RefCell<Option<Box<dyn Any>>>,
    ) -> Self::Item<'r> {
        if index == usize::MAX {
            return None;
        }
        let guard = resources[index].borrow();
        let ptr: *const T = guard
            .downcast_ref::<T>()
            .expect("Option<Res<T>>: resource type mismatch during downcast");
        Some(Res { _guard: guard, ptr })
    }
    fn resource_type_id() -> Option<(TypeId, &'static str)> {
        Some((TypeId::of::<T>(), std::any::type_name::<T>()))
    }
    fn is_optional() -> bool {
        true
    }
    fn access_kind() -> AccessKind {
        AccessKind::Read
    }
}

impl<'res, T: 'static> SystemParam for Option<ResMut<'res, T>> {
    type Item<'new> = Option<ResMut<'new, T>>;
    fn retrieve<'r>(
        resources: &'r [RefCell<Box<dyn Any>>],
        index: usize,
        _local: &'r RefCell<Option<Box<dyn Any>>>,
    ) -> Self::Item<'r> {
        if index == usize::MAX {
            return None;
        }
        let mut guard = resources[index].borrow_mut();
        let ptr: *mut T = guard
            .downcast_mut::<T>()
            .expect("Option<ResMut<T>>: resource type mismatch during downcast");
        Some(ResMut { _guard: guard, ptr })
    }
    fn resource_type_id() -> Option<(TypeId, &'static str)> {
        Some((TypeId::of::<T>(), std::any::type_name::<T>()))
    }
    fn is_optional() -> bool {
        true
    }
    fn access_kind() -> AccessKind {
        AccessKind::Write
    }
}

/// Runnable unit of work receiving resources via dependency injection.
pub trait System {
    /// Executes the system against scheduler resource storage.
    fn run(&mut self, resources: &[RefCell<Box<dyn Any>>]);

    /// Resolves resource indices and validates parameters; returns any error messages.
    fn prepare(
        &mut self,
        _index: &HashMap<TypeId, usize>,
        _resources: &[RefCell<Box<dyn Any>>],
    ) -> Vec<String> {
        Vec::new()
    }

    /// Returns the system's name (typically `std::any::type_name::<F>()`).
    fn name(&self) -> &str {
        "unknown"
    }

    /// Returns `(resource_index, AccessKind)` pairs resolved during [`prepare`](Self::prepare).
    fn accesses(&self) -> &[(usize, AccessKind)] {
        &[]
    }

    /// Returns the attached run condition's name, if any.
    fn condition_name(&self) -> Option<&str> {
        None
    }

    /// Executes the system with host-device coherence hooks when `coh_index` is present.
    fn run_with_coherence(
        &mut self,
        resources: &[RefCell<Box<dyn Any>>],
        coh_index: Option<usize>,
    ) {
        if let Some(ci) = coh_index {
            crate::coherence::ensure_coherent(resources, ci, self.accesses(), self.name());
        }
        self.run(resources);
        if let Some(ci) = coh_index {
            crate::coherence::mark_writes(resources, ci, self.accesses());
        }
    }

    /// Returns introspection info if this system is a [`SystemGroup`].
    fn group_info(&self) -> Option<&SystemGroupInfo> {
        None
    }
}

/// Introspection data for a [`SystemGroup`].
pub struct SystemGroupInfo {
    /// `(system_name, phase_name)` for each inner system, populated during `prepare`.
    pub inner_systems: Vec<(String, String)>,
    /// Cumulative wall-clock time (seconds) per inner system.
    pub inner_timings: Vec<f64>,
    /// Total loop iterations executed across all `run` calls.
    pub total_iterations: usize,
    /// Loop condition name, if looping.
    pub loop_condition_name: Option<String>,
    /// Maximum iterations per `run` call, if looping.
    pub max_iterations: Option<usize>,
}

/// Wrapper adapting a function with [`SystemParam`] arguments into a [`System`].
pub struct FunctionSystem<Input, F> {
    f: F,
    marker: PhantomData<fn() -> Input>,
    locals: Vec<RefCell<Option<Box<dyn Any>>>>,
    indices: Vec<usize>,
    accesses: Vec<(usize, AccessKind)>,
}

/// Converts a function (up to 10 [`SystemParam`] arguments) into a [`System`].
pub trait IntoSystem<Input> {
    /// Concrete [`System`] type produced by conversion.
    type System: System;
    /// Converts `self` into a [`System`].
    fn into_system(self) -> Self::System;
}

impl_system!();
impl_system!(T1);
impl_system!(T1, T2);
impl_system!(T1, T2, T3);
impl_system!(T1, T2, T3, T4);
impl_system!(T1, T2, T3, T4, T5);
impl_system!(T1, T2, T3, T4, T5, T6);
impl_system!(T1, T2, T3, T4, T5, T6, T7);
impl_system!(T1, T2, T3, T4, T5, T6, T7, T8);
impl_system!(T1, T2, T3, T4, T5, T6, T7, T8, T9);
impl_system!(T1, T2, T3, T4, T5, T6, T7, T8, T9, T10);

impl_into_system!();
impl_into_system!(T1);
impl_into_system!(T1, T2);
impl_into_system!(T1, T2, T3);
impl_into_system!(T1, T2, T3, T4);
impl_into_system!(T1, T2, T3, T4, T5);
impl_into_system!(T1, T2, T3, T4, T5, T6);
impl_into_system!(T1, T2, T3, T4, T5, T6, T7);
impl_into_system!(T1, T2, T3, T4, T5, T6, T7, T8);
impl_into_system!(T1, T2, T3, T4, T5, T6, T7, T8, T9);
impl_into_system!(T1, T2, T3, T4, T5, T6, T7, T8, T9, T10);

/// Type-level key for a system ordering label; paired with [`SystemKey`].
pub trait SystemLabel: 'static {
    /// Stable key string used in diagnostics and schedule output.
    const NAME: &'static str;
}

/// Zero-sized `Copy` handle for a [`SystemLabel`].
#[derive(Debug, Default)]
pub struct SystemKey<L: SystemLabel>(PhantomData<fn() -> L>);

impl<L: SystemLabel> SystemKey<L> {
    /// Creates a typed system key.
    pub const fn new() -> Self {
        Self(PhantomData)
    }

    /// Returns the label's string name.
    pub const fn name(self) -> &'static str {
        L::NAME
    }
}

impl<L: SystemLabel> Copy for SystemKey<L> {}

impl<L: SystemLabel> Clone for SystemKey<L> {
    fn clone(&self) -> Self {
        *self
    }
}

/// Marker for string-based labels (`&str`, `String`).
pub struct StrLabelMarker;
/// Marker for function-handle-based labels.
pub struct FnLabelMarker<I>(PhantomData<I>);
/// Marker for typed [`SystemKey`] labels.
pub struct TypedLabelMarker<L>(PhantomData<L>);

/// Converts a string, [`SystemKey`], or function handle into a system label string.
pub trait IntoSystemLabel<M> {
    /// Resolves this label source to its string representation.
    fn into_label(self) -> String;
}

impl IntoSystemLabel<StrLabelMarker> for &str {
    fn into_label(self) -> String {
        self.to_string()
    }
}

impl IntoSystemLabel<StrLabelMarker> for String {
    fn into_label(self) -> String {
        self
    }
}

impl<L: SystemLabel> IntoSystemLabel<TypedLabelMarker<L>> for SystemKey<L> {
    fn into_label(self) -> String {
        self.name().to_string()
    }
}

macro_rules! impl_into_system_label {
    ($($params:ident),*) => {
        impl<F, $($params: SystemParam),*> IntoSystemLabel<FnLabelMarker<($($params,)*)>> for F
        where
            for<'a, 'b> &'a mut F:
                FnMut($($params),*) +
                FnMut($(<$params as SystemParam>::Item<'b>),*)
        {
            fn into_label(self) -> String {
                std::any::type_name::<F>().to_string()
            }
        }
    }
}

impl_into_system_label!();
impl_into_system_label!(T1);
impl_into_system_label!(T1, T2);
impl_into_system_label!(T1, T2, T3);
impl_into_system_label!(T1, T2, T3, T4);
impl_into_system_label!(T1, T2, T3, T4, T5);
impl_into_system_label!(T1, T2, T3, T4, T5, T6);
impl_into_system_label!(T1, T2, T3, T4, T5, T6, T7);
impl_into_system_label!(T1, T2, T3, T4, T5, T6, T7, T8);
impl_into_system_label!(T1, T2, T3, T4, T5, T6, T7, T8, T9);
impl_into_system_label!(T1, T2, T3, T4, T5, T6, T7, T8, T9, T10);

/// Dependency-injected boolean predicate used to gate system execution.
pub trait Condition {
    /// Evaluates the condition against the current resource state.
    fn evaluate(&mut self, resources: &[RefCell<Box<dyn Any>>]) -> bool;

    /// Resolves resource indices and validates params. Returns any errors.
    fn prepare(
        &mut self,
        _index: &HashMap<TypeId, usize>,
        _resources: &[RefCell<Box<dyn Any>>],
    ) -> Vec<String> {
        Vec::new()
    }

    /// Resource accesses performed by this condition.
    fn accesses(&self) -> &[(usize, AccessKind)] {
        &[]
    }

    /// Evaluates with coherence mediation when `coh_index` is present.
    fn evaluate_with_coherence(
        &mut self,
        resources: &[RefCell<Box<dyn Any>>],
        coh_index: Option<usize>,
    ) -> bool {
        if let Some(ci) = coh_index {
            crate::coherence::ensure_coherent(resources, ci, self.accesses(), self.name());
        }
        let result = self.evaluate(resources);
        if let Some(ci) = coh_index {
            crate::coherence::mark_writes(resources, ci, self.accesses());
        }
        result
    }

    /// Returns the condition's human-readable name.
    fn name(&self) -> &str {
        ""
    }
}

/// Wrapper converting a boolean function into a [`Condition`].
pub struct FunctionCondition<Input, F> {
    f: F,
    marker: PhantomData<fn() -> Input>,
    locals: Vec<RefCell<Option<Box<dyn Any>>>>,
    indices: Vec<usize>,
    accesses: Vec<(usize, AccessKind)>,
}

/// Converts a boolean function (with up to 10 [`SystemParam`] parameters) into a [`Condition`].
pub trait IntoCondition<Input> {
    /// Concrete [`Condition`] type produced by this conversion.
    type Condition: Condition;
    /// Converts `self` into a [`Condition`].
    fn into_condition(self) -> Self::Condition;
}

impl_condition!();
impl_condition!(T1);
impl_condition!(T1, T2);
impl_condition!(T1, T2, T3);
impl_condition!(T1, T2, T3, T4);
impl_condition!(T1, T2, T3, T4, T5);
impl_condition!(T1, T2, T3, T4, T5, T6);
impl_condition!(T1, T2, T3, T4, T5, T6, T7);
impl_condition!(T1, T2, T3, T4, T5, T6, T7, T8);
impl_condition!(T1, T2, T3, T4, T5, T6, T7, T8, T9);
impl_condition!(T1, T2, T3, T4, T5, T6, T7, T8, T9, T10);

impl_into_condition!();
impl_into_condition!(T1);
impl_into_condition!(T1, T2);
impl_into_condition!(T1, T2, T3);
impl_into_condition!(T1, T2, T3, T4);
impl_into_condition!(T1, T2, T3, T4, T5);
impl_into_condition!(T1, T2, T3, T4, T5, T6);
impl_into_condition!(T1, T2, T3, T4, T5, T6, T7);
impl_into_condition!(T1, T2, T3, T4, T5, T6, T7, T8);
impl_into_condition!(T1, T2, T3, T4, T5, T6, T7, T8, T9);
impl_into_condition!(T1, T2, T3, T4, T5, T6, T7, T8, T9, T10);

/// Wraps a system with a run condition.
pub struct ConditionalSystem<S: System, C: Condition> {
    system: S,
    condition: C,
}

impl<S: System + 'static, C: Condition + 'static> IntoSystem<CondMarker>
    for ConditionalSystem<S, C>
{
    type System = Self;
    fn into_system(self) -> Self::System {
        self
    }
}

impl<S: System, C: Condition> System for ConditionalSystem<S, C> {
    fn run(&mut self, resources: &[RefCell<Box<dyn Any>>]) {
        if self.condition.evaluate(resources) {
            self.system.run(resources);
        }
    }
    fn run_with_coherence(
        &mut self,
        resources: &[RefCell<Box<dyn Any>>],
        coh_index: Option<usize>,
    ) {
        if self.condition.evaluate_with_coherence(resources, coh_index) {
            self.system.run_with_coherence(resources, coh_index);
        }
    }
    fn prepare(
        &mut self,
        index: &HashMap<TypeId, usize>,
        resources: &[RefCell<Box<dyn Any>>],
    ) -> Vec<String> {
        let mut missing = self.condition.prepare(index, resources);
        missing.extend(self.system.prepare(index, resources));
        missing
    }
    fn name(&self) -> &str {
        self.system.name()
    }
    fn accesses(&self) -> &[(usize, AccessKind)] {
        self.system.accesses()
    }
    fn condition_name(&self) -> Option<&str> {
        let n = self.condition.name();
        if n.is_empty() {
            None
        } else {
            Some(n)
        }
    }
    fn group_info(&self) -> Option<&SystemGroupInfo> {
        self.system.group_info()
    }
}

/// Wraps a [`System`] with ordering and validation metadata.
pub struct SystemDescriptor<S: System + 'static> {
    /// Underlying system.
    pub system: S,
    /// Optional explicit label addressable by ordering constraints.
    pub label: Option<String>,
    /// Targets that must run after this system.
    pub befores: Vec<String>,
    /// Targets that must run before this system.
    pub afters: Vec<String>,
    /// Labels required to exist in the same phase (validation-only, no ordering).
    pub requires: Vec<String>,
}

impl<S: System + 'static> SystemDescriptor<S> {
    /// Assigns an ordering label to this system.
    pub fn label<M>(mut self, lbl: impl IntoSystemLabel<M>) -> Self {
        self.label = Some(lbl.into_label());
        self
    }

    /// Orders this system to run before `target`.
    pub fn before<M>(mut self, target: impl IntoSystemLabel<M>) -> Self {
        self.befores.push(target.into_label());
        self
    }

    /// Orders this system to run after `target` (no-op if `target` is absent).
    pub fn after<M>(mut self, target: impl IntoSystemLabel<M>) -> Self {
        self.afters.push(target.into_label());
        self
    }

    /// Requires `target` to exist in the same phase (validation-only, no ordering; panics in [`crate::Scheduler::organize_systems`] if missing).
    pub fn requires_label<M>(mut self, target: impl IntoSystemLabel<M>) -> Self {
        self.requires.push(target.into_label());
        self
    }

    /// Requires `target` to exist in the same phase and orders this system after it.
    pub fn requires<M>(mut self, target: impl IntoSystemLabel<M>) -> Self {
        let target = target.into_label();
        self.afters.push(target.clone());
        self.requires.push(target);
        self
    }

    /// Attaches a run condition while preserving label and ordering metadata.
    pub fn run_if<I2, C: Condition + 'static>(
        self,
        cond: impl IntoCondition<I2, Condition = C>,
    ) -> SystemDescriptor<ConditionalSystem<S, C>> {
        SystemDescriptor {
            system: ConditionalSystem {
                system: self.system,
                condition: cond.into_condition(),
            },
            label: self.label,
            befores: self.befores,
            afters: self.afters,
            requires: self.requires,
        }
    }
}

/// Fluent configuration methods (`.run_if()`, `.label()`, `.before()`, `.after()`, `.requires()`, `.requires_label()`) for systems.
pub trait SystemExt<I>: IntoSystem<I> + Sized
where
    Self::System: 'static,
{
    /// Gates execution on `cond`, wrapping the system in a [`ConditionalSystem`].
    fn run_if<I2, C: Condition + 'static>(
        self,
        cond: impl IntoCondition<I2, Condition = C>,
    ) -> ConditionalSystem<Self::System, C> {
        ConditionalSystem {
            system: self.into_system(),
            condition: cond.into_condition(),
        }
    }

    /// Assigns an ordering label to this system.
    fn label<M>(self, lbl: impl IntoSystemLabel<M>) -> SystemDescriptor<Self::System> {
        SystemDescriptor {
            system: self.into_system(),
            label: Some(lbl.into_label()),
            befores: vec![],
            afters: vec![],
            requires: vec![],
        }
    }

    /// Orders this system to run before `target`.
    fn before<M>(self, target: impl IntoSystemLabel<M>) -> SystemDescriptor<Self::System> {
        SystemDescriptor {
            system: self.into_system(),
            label: None,
            befores: vec![target.into_label()],
            afters: vec![],
            requires: vec![],
        }
    }

    /// Orders this system to run after `target` (no-op if `target` is absent).
    fn after<M>(self, target: impl IntoSystemLabel<M>) -> SystemDescriptor<Self::System> {
        SystemDescriptor {
            system: self.into_system(),
            label: None,
            befores: vec![],
            afters: vec![target.into_label()],
            requires: vec![],
        }
    }

    /// Requires `target` to exist in the same phase (validation-only, no ordering; panics in [`crate::Scheduler::organize_systems`] if missing).
    fn requires_label<M>(self, target: impl IntoSystemLabel<M>) -> SystemDescriptor<Self::System> {
        SystemDescriptor {
            system: self.into_system(),
            label: None,
            befores: vec![],
            afters: vec![],
            requires: vec![target.into_label()],
        }
    }

    /// Requires `target` to exist in the same phase and orders this system after it.
    fn requires<M>(self, target: impl IntoSystemLabel<M>) -> SystemDescriptor<Self::System> {
        let target = target.into_label();
        SystemDescriptor {
            system: self.into_system(),
            label: None,
            befores: vec![],
            afters: vec![target.clone()],
            requires: vec![target],
        }
    }
}

impl<I, F: IntoSystem<I>> SystemExt<I> for F where F::System: 'static {}

/// Composite [`System`] with its own inner phase ordering, optional looping, and nesting.
pub struct SystemGroup {
    name: String,
    inner_systems: Vec<(StoredSystemEntry, StoredPhase)>,
    loop_condition: Option<Box<dyn Condition>>,
    info: SystemGroupInfo,
}

impl SystemGroup {
    /// Creates a new empty system group with the given name.
    pub fn new(name: impl Into<String>) -> Self {
        SystemGroup {
            name: name.into(),
            inner_systems: Vec::new(),
            loop_condition: None,
            info: SystemGroupInfo {
                inner_systems: Vec::new(),
                inner_timings: Vec::new(),
                total_iterations: 0,
                loop_condition_name: None,
                max_iterations: None,
            },
        }
    }

    /// Adds an inner system at the given phase.
    pub fn add_system<M>(
        mut self,
        system: impl IntoScheduledSystem<M>,
        phase: impl ScheduleSet,
    ) -> Self {
        self.inner_systems
            .push((system.into_stored(), StoredPhase::new(phase)));
        self
    }

    /// Adds a nested `SystemGroup` at the given phase.
    pub fn add_group(mut self, group: SystemGroup, phase: impl ScheduleSet) -> Self {
        let name = group.name.clone();
        self.inner_systems.push((
            StoredSystemEntry {
                system: Box::new(group),
                name,
                label: None,
                befores: vec![],
                afters: vec![],
                requires: vec![],
                condition_name: None,
            },
            StoredPhase::new(phase),
        ));
        self
    }

    /// Repeats inner systems while `condition` returns `true` (checked after each iteration), up to `max` iterations.
    pub fn loop_while<I, C: Condition + 'static>(
        mut self,
        condition: impl IntoCondition<I, Condition = C>,
        max: usize,
    ) -> Self {
        let cond = condition.into_condition();
        self.info.loop_condition_name = Some(cond.name().to_string());
        self.info.max_iterations = Some(max);
        self.loop_condition = Some(Box::new(cond));
        self
    }
}

impl System for SystemGroup {
    fn prepare(
        &mut self,
        index: &HashMap<TypeId, usize>,
        resources: &[RefCell<Box<dyn Any>>],
    ) -> Vec<String> {
        self.inner_systems
            .sort_by_key(|(_, phase)| phase.sort_key());

        let all = std::mem::take(&mut self.inner_systems);
        let mut groups: Vec<Vec<(StoredSystemEntry, StoredPhase)>> = Vec::new();
        for entry in all {
            let key = entry.1.sort_key();
            if let Some(last) = groups.last_mut() {
                if last[0].1.sort_key() == key {
                    last.push(entry);
                    continue;
                }
            }
            groups.push(vec![entry]);
        }
        for group in &mut groups {
            topo_sort_group(group, TieBreak::Readiness);
        }
        for group in groups {
            self.inner_systems.extend(group);
        }

        self.info.inner_systems = self
            .inner_systems
            .iter()
            .map(|(entry, phase)| (entry.name.clone(), phase.phase_name().to_string()))
            .collect();
        self.info.inner_timings = vec![0.0; self.inner_systems.len()];

        let mut missing = Vec::new();
        for (entry, _) in &mut self.inner_systems {
            missing.extend(entry.system.prepare(index, resources));
        }

        if let Some(cond) = &mut self.loop_condition {
            missing.extend(cond.prepare(index, resources));
        }

        missing
    }

    fn run(&mut self, resources: &[RefCell<Box<dyn Any>>]) {
        self.run_with_coherence(resources, None);
    }

    fn run_with_coherence(
        &mut self,
        resources: &[RefCell<Box<dyn Any>>],
        coh_index: Option<usize>,
    ) {
        let max = self.info.max_iterations.unwrap_or(1);
        let mut iterations = 0;

        while iterations < max {
            for (idx, (entry, _)) in self.inner_systems.iter_mut().enumerate() {
                let t0 = std::time::Instant::now();
                entry.system.run_with_coherence(resources, coh_index);
                self.info.inner_timings[idx] += t0.elapsed().as_secs_f64();
            }
            iterations += 1;

            if let Some(cond) = &mut self.loop_condition {
                if !cond.evaluate_with_coherence(resources, coh_index) {
                    break;
                }
            } else {
                break;
            }
        }

        self.info.total_iterations += iterations;
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn group_info(&self) -> Option<&SystemGroupInfo> {
        Some(&self.info)
    }
}

impl IntoSystem<()> for SystemGroup {
    type System = SystemGroup;
    fn into_system(self) -> Self::System {
        self
    }
}

/// Disambiguation marker for plain-function [`IntoScheduledSystem`] impls.
pub struct FnMarker<I>(PhantomData<I>);
/// Disambiguation marker for [`ConditionalSystem`] [`IntoSystem`] impls.
pub struct CondMarker;
/// Disambiguation marker for [`SystemDescriptor`] [`IntoScheduledSystem`] impls.
pub struct DescMarker;

/// Converts a system or [`SystemDescriptor`] into a [`StoredSystemEntry`].
pub trait IntoScheduledSystem<M> {
    /// Boxes the system together with its ordering metadata.
    fn into_stored(self) -> StoredSystemEntry;
}

impl<I, F: IntoSystem<I>> IntoScheduledSystem<FnMarker<I>> for F
where
    F::System: 'static,
{
    fn into_stored(self) -> StoredSystemEntry {
        let sys = self.into_system();
        let name = sys.name().to_string();
        let condition_name = sys.condition_name().map(|s| s.to_string());
        StoredSystemEntry {
            system: Box::new(sys),
            name,
            label: None,
            befores: vec![],
            afters: vec![],
            requires: vec![],
            condition_name,
        }
    }
}

impl<S: System + 'static> IntoScheduledSystem<DescMarker> for SystemDescriptor<S> {
    fn into_stored(self) -> StoredSystemEntry {
        let name = self.system.name().to_string();
        let condition_name = self.system.condition_name().map(|s| s.to_string());
        StoredSystemEntry {
            system: Box::new(self.system),
            name,
            label: self.label,
            befores: self.befores,
            afters: self.afters,
            requires: self.requires,
            condition_name,
        }
    }
}

/// Boxed system together with its ordering and diagnostic metadata.
pub struct StoredSystemEntry {
    /// Type-erased system.
    pub system: Box<dyn System>,
    /// System name from `std::any::type_name`.
    pub name: String,
    /// Optional explicit ordering label.
    pub label: Option<String>,
    /// Targets that must run after this system.
    pub befores: Vec<String>,
    /// Targets that must run before this system.
    pub afters: Vec<String>,
    /// Labels required to exist in the same phase (validation-only).
    pub requires: Vec<String>,
    /// Attached run condition name, if any.
    pub condition_name: Option<String>,
}

/// Ordering phase for systems registered with [`crate::Scheduler`]; derive via `#[derive(ScheduleSet)]`.
pub trait ScheduleSet: Copy + Clone + std::fmt::Debug + 'static {
    /// Returns the numeric ordering index for this phase.
    fn to_index(&self) -> u32;
    /// Returns the phase name used in diagnostics and DOT output.
    fn name(&self) -> &'static str;
}

/// Type-erased [`ScheduleSet`] phase carrying its originating `TypeId`, namespace, index, and name.
#[derive(Clone, Copy, Debug)]
pub struct StoredPhase {
    pub(crate) schedule_type_id: TypeId,
    pub(crate) namespace: u32,
    pub(crate) index: u32,
    name: &'static str,
}

impl StoredPhase {
    /// Captures the index, name, and type identity from a [`ScheduleSet`] value.
    pub fn new<P: ScheduleSet>(phase: P) -> Self {
        // Preserve original identity if `phase` is already a `StoredPhase`.
        if TypeId::of::<P>() == TypeId::of::<Self>() {
            return *(&phase as &dyn Any)
                .downcast_ref::<Self>()
                .expect("StoredPhase type identity check must downcast");
        }

        Self {
            schedule_type_id: TypeId::of::<P>(),
            namespace: 0,
            index: phase.to_index(),
            name: phase.name(),
        }
    }

    /// Returns the `(namespace, index)` sort key.
    pub fn sort_key(&self) -> (u32, u32) {
        (self.namespace, self.index)
    }

    /// Returns the phase name.
    pub fn phase_name(&self) -> &'static str {
        self.name
    }
}

impl ScheduleSet for StoredPhase {
    fn to_index(&self) -> u32 {
        self.index
    }
    fn name(&self) -> &'static str {
        self.name
    }
}

/// Assigns sequential namespaces (`0, 1, 2, ...`) to the listed [`ScheduleSet`] types on a scheduler.
#[macro_export]
macro_rules! chain_namespaces {
    ($scheduler:expr, $($phase:ty),+ $(,)?) => {{
        let mut _ns: u32 = 0;
        $(
            $scheduler.set_schedule_namespace::<$phase>(_ns);
            _ns += 1;
        )+
    }};
}

/// Which system of a phase runs next among those whose constraints are met.
#[derive(Clone, Copy)]
pub(crate) enum TieBreak {
    /// The one registered first, so a constraint moves a system only as far as it must.
    Registration,
    /// The one whose constraints were met first. Constrained systems run after all free ones.
    Readiness,
}

pub(crate) fn topo_sort_group(
    group: &mut Vec<(StoredSystemEntry, StoredPhase)>,
    tie_break: TieBreak,
) {
    if group
        .iter()
        .all(|(entry, _)| entry.befores.is_empty() && entry.afters.is_empty())
    {
        return;
    }

    let n = group.len();

    let mut label_to_idx: HashMap<String, usize> = HashMap::new();
    for (i, (entry, _)) in group.iter().enumerate() {
        label_to_idx.insert(entry.name.clone(), i);
        if let Some(lbl) = &entry.label {
            label_to_idx.insert(lbl.clone(), i);
        }
    }

    let mut adj: Vec<Vec<usize>> = vec![vec![]; n];
    let mut in_degree: Vec<usize> = vec![0; n];

    for (i, (entry, _)) in group.iter().enumerate() {
        for b in &entry.befores {
            if let Some(&j) = label_to_idx.get(b) {
                adj[i].push(j);
                in_degree[j] += 1;
            }
        }
        for a in &entry.afters {
            if let Some(&j) = label_to_idx.get(a) {
                adj[j].push(i);
                in_degree[i] += 1;
            }
        }
    }

    let mut ready: VecDeque<usize> = (0..n).filter(|&i| in_degree[i] == 0).collect();
    let mut order = Vec::with_capacity(n);

    while let Some(node) = ready.pop_front() {
        order.push(node);
        for &nbr in &adj[node] {
            in_degree[nbr] -= 1;
            if in_degree[nbr] == 0 {
                let at = match tie_break {
                    // `ready` stays sorted by registration.
                    TieBreak::Registration => ready.partition_point(|&other| other < nbr),
                    TieBreak::Readiness => ready.len(),
                };
                ready.insert(at, nbr);
            }
        }
    }

    if order.len() != n {
        panic!("{}", format_cycle_diagnostic(group, &in_degree));
    }

    let mut temp: Vec<Option<(StoredSystemEntry, StoredPhase)>> =
        group.drain(..).map(Some).collect();
    for idx in order {
        group.push(
            temp[idx]
                .take()
                .expect("topo_sort_group: duplicate index in topological order"),
        );
    }
}

fn format_cycle_diagnostic(
    group: &[(StoredSystemEntry, StoredPhase)],
    in_degree: &[usize],
) -> String {
    let phase = group
        .first()
        .map(|(_, phase)| phase.phase_name())
        .unwrap_or("<unknown>");

    let mut lines = vec![format!(
        "Cycle detected in system ordering constraints within ScheduleSet phase \"{phase}\""
    )];

    for (idx, (entry, _)) in group.iter().enumerate() {
        if in_degree.get(idx).copied().unwrap_or_default() == 0 {
            continue;
        }

        let label = entry.label.as_deref().unwrap_or("<none>");
        let before = if entry.befores.is_empty() {
            "<none>".to_string()
        } else {
            entry.befores.join(", ")
        };
        let after = if entry.afters.is_empty() {
            "<none>".to_string()
        } else {
            entry.afters.join(", ")
        };

        lines.push(format!(
            "  System \"{}\" (label: \"{}\", phase: \"{}\") before [{}] after [{}]",
            entry.name, label, phase, before, after
        ));
    }

    lines.join("\n")
}

#[cfg(test)]
mod fleet_regression {
    use super::*;

    #[derive(Clone, Copy, Debug)]
    struct Phase;

    impl ScheduleSet for Phase {
        fn to_index(&self) -> u32 {
            0
        }

        fn name(&self) -> &'static str {
            "step"
        }
    }

    fn run_group(max: usize) -> (usize, usize, usize) {
        let calls = std::rc::Rc::new(std::cell::Cell::new(0));
        let checks = std::rc::Rc::new(std::cell::Cell::new(0));
        let body = calls.clone();
        let condition = checks.clone();
        let mut group = SystemGroup::new("bounded")
            .add_system(move || body.set(body.get() + 1), Phase)
            .loop_while(
                move || {
                    condition.set(condition.get() + 1);
                    true
                },
                max,
            );
        assert!(group.prepare(&HashMap::new(), &[]).is_empty());
        group.run(&[]);
        (calls.get(), checks.get(), group.info.total_iterations)
    }

    #[test]
    fn zero_cap_skips_body_and_condition() {
        assert_eq!(run_group(0), (0, 0, 0));
    }

    #[test]
    fn one_cap_runs_body_and_checks_condition_once() {
        assert_eq!(run_group(1), (1, 1, 1));
    }
}
