//! [`Plugin`], [`PluginGroup`], and state/stage management plugins.

use downcast_rs::{impl_downcast, Downcast};
use grass_scheduler::{
    apply_state_transitions, check_stage_advance, CurrentState, NextState, ScheduleSet, StageName,
    StoredPhase,
};
use std::{borrow::Cow, marker::PhantomData};

use crate::{App, AppError};
use core::any::Any;
use std::any::TypeId;
use std::collections::HashSet;

/// Typed identifier for a capability that a plugin provides or requires.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CapabilityId(Cow<'static, str>);

impl CapabilityId {
    /// Creates a capability identifier from a static string.
    pub const fn new(name: &'static str) -> Self {
        Self(Cow::Borrowed(name))
    }

    /// Returns the capability name.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub(crate) fn legacy(name: &str) -> Self {
        Self(Cow::Owned(name.to_owned()))
    }
}

impl std::fmt::Display for CapabilityId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Declarative description of one parsed plugin configuration section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigDescription {
    /// TOML top-level key, without brackets.
    pub section: String,
    /// Emits `[[section]]` when `true`, `[section]` otherwise.
    pub array_table: bool,
    /// Comment lines emitted above the generated section.
    pub narrative: String,
    /// Fields in declaration order.
    pub fields: Vec<ConfigFieldDescription>,
}

/// Declarative metadata for one configuration field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigFieldDescription {
    /// Serde/TOML field name.
    pub name: String,
    /// Human-readable TOML type.
    pub ty: String,
    /// TOML expression for the parsed default, if optional.
    pub default: Option<String>,
    /// Concrete TOML expression for starter configs (separate from `default` for required keys).
    pub example: Option<String>,
    /// Whether the user must supply this field.
    pub required: bool,
    /// Allowed symbolic values for enum fields.
    pub choices: Vec<String>,
    /// Field description comment.
    pub description: String,
    /// Rust definition location.
    pub source: String,
}

impl ConfigDescription {
    /// Renders a TOML example with field-reference comments.
    pub fn render_toml(&self) -> String {
        let mut out = String::new();
        for line in self.narrative.lines() {
            out.push_str("# ");
            out.push_str(line);
            out.push('\n');
        }
        if self.array_table {
            out.push_str("[[");
        } else {
            out.push('[');
        }
        out.push_str(&self.section);
        out.push_str(if self.array_table { "]]\n" } else { "]\n" });
        for field in &self.fields {
            out.push_str("# ");
            out.push_str(&field.description);
            out.push_str(" Type: ");
            out.push_str(&field.ty);
            out.push_str(". ");
            if field.required {
                out.push_str("Required; example value comes from Rust Default.");
            } else {
                out.push_str("Optional; default: ");
                out.push_str(field.default.as_deref().unwrap_or("not set (None)"));
                out.push('.');
            }
            if !field.choices.is_empty() {
                out.push_str(" Choices: ");
                out.push_str(&field.choices.join(", "));
                out.push('.');
            }
            out.push_str(" Source: ");
            out.push_str(&field.source);
            out.push('\n');
            if let Some(example) = &field.example {
                out.push_str(&field.name);
                out.push_str(" = ");
                out.push_str(example);
                out.push('\n');
            }
        }
        out
    }
}

/// Builds a `Vec<TypeId>` from a list of types.
#[macro_export]
macro_rules! type_ids {
    ($($t:ty),* $(,)?) => {
        vec![$(std::any::TypeId::of::<$t>()),*]
    };
}

/// Builds a `Vec<&'static str>` of type names matching [`type_ids!`].
#[macro_export]
macro_rules! dependency_names {
    ($($t:ty),* $(,)?) => {
        vec![$(std::any::type_name::<$t>()),*]
    };
}

/// Modular unit that registers resources and systems with an [`App`].
pub trait Plugin: Downcast + Any + Send + Sync {
    /// Registers this plugin's resources, systems, and sub-plugins with `app`.
    fn build(&self, app: &mut App);

    /// Fallible variant of [`build`](Self::build); defaults to calling `build` and returning `Ok(())`.
    fn try_build(&self, app: &mut App) -> Result<(), AppError> {
        self.build(app);
        Ok(())
    }

    /// Plugin name used in duplicate detection and diagnostics (defaults to `type_name::<Self>()`).
    fn name(&self) -> &str {
        core::any::type_name::<Self>()
    }

    /// Returns `true` if this plugin may only be registered once (default `true`).
    fn is_unique(&self) -> bool {
        true
    }

    /// Legacy TOML config snippet for `--generate-config`; prefer [`config_description`](Self::config_description).
    fn default_config(&self) -> Option<&str> {
        None
    }

    /// Typed configuration description for `--generate-config` and field docs.
    fn config_description(&self) -> Option<ConfigDescription> {
        None
    }

    /// [`TypeId`]s of plugins that must be registered before this one.
    fn dependencies(&self) -> Vec<TypeId> {
        Vec::new()
    }

    /// Human-readable names aligned with [`dependencies`](Self::dependencies) for diagnostics.
    fn dependency_names(&self) -> Vec<&'static str> {
        Vec::new()
    }

    /// Legacy string capability tags provided by this plugin; prefer [`provides_capabilities`](Self::provides_capabilities).
    fn provides(&self) -> Vec<&str> {
        Vec::new()
    }

    /// Legacy string capability tags required by this plugin; prefer [`requires_capabilities`](Self::requires_capabilities).
    fn requires(&self) -> Vec<&str> {
        Vec::new()
    }

    /// Typed capabilities provided by this plugin.
    fn provides_capabilities(&self) -> Vec<CapabilityId> {
        Vec::new()
    }

    /// Typed capabilities required by this plugin.
    fn requires_capabilities(&self) -> Vec<CapabilityId> {
        Vec::new()
    }

    /// Declarative schedule labels installed or reserved by this plugin.
    fn schedule_labels(&self) -> Vec<&'static str> {
        Vec::new()
    }

    /// Declarative public extension contracts offered by this plugin.
    fn extension_points(&self) -> Vec<&'static str> {
        Vec::new()
    }

    /// Declarative exchange-port or wire payload contracts offered by this plugin.
    fn exchange_contracts(&self) -> Vec<&'static str> {
        Vec::new()
    }
}

impl_downcast!(Plugin);

impl<T: Fn(&mut App) + Send + Sync + 'static> Plugin for T {
    fn build(&self, app: &mut App) {
        self(app);
    }
}

/// Collection of plugins registered as a single unit.
pub trait PluginGroup: Sized {
    /// Constructs a [`PluginGroupBuilder`] containing the group's plugins.
    fn build(self) -> PluginGroupBuilder;
}

/// Ordered builder for a [`PluginGroup`].
pub struct PluginGroupBuilder {
    plugins: Vec<Box<dyn Plugin>>,
    disabled: HashSet<TypeId>,
}

impl PluginGroupBuilder {
    /// Creates an empty builder for plugin group `G`.
    pub fn start<G: PluginGroup>() -> Self {
        Self {
            plugins: Vec::new(),
            disabled: HashSet::new(),
        }
    }

    /// Appends a plugin to the group, skipping types previously marked with [`disable`](Self::disable).
    #[allow(clippy::should_implement_trait)]
    pub fn add<P: Plugin>(mut self, plugin: P) -> Self {
        if self.disabled.contains(&TypeId::of::<P>()) {
            return self;
        }
        self.plugins.push(Box::new(plugin));
        self
    }

    /// Marks plugin type `P` as disabled so subsequent [`add`](Self::add) calls for `P` are skipped.
    pub fn disable<P: Plugin>(mut self) -> Self {
        self.disabled.insert(TypeId::of::<P>());
        self
    }

    pub(crate) fn try_finish(self, app: &mut App) -> Result<(), crate::app::AppError> {
        for plugin in self.plugins {
            app.add_boxed_plugin(plugin)?;
        }
        Ok(())
    }

    pub(crate) fn finish(self, app: &mut App) {
        self.try_finish(app)
            .unwrap_or_else(|err| err.panic_with_context());
    }
}

/// Registers [`CurrentState<S>`], [`NextState<S>`], and [`apply_state_transitions`] at the given phase.
pub struct StatesPlugin<S: Clone + PartialEq + Default + Send + Sync + 'static> {
    /// Initial state value at simulation start.
    pub initial: S,
    phase: StoredPhase,
}

impl<S: Clone + PartialEq + Default + Send + Sync + 'static> StatesPlugin<S> {
    /// Creates a [`StatesPlugin`] with the given initial state and transition phase.
    pub fn new(initial: S, phase: impl ScheduleSet) -> Self {
        Self {
            initial,
            phase: StoredPhase::new(phase),
        }
    }
}

impl<S: Clone + PartialEq + Default + Send + Sync + 'static> Plugin for StatesPlugin<S> {
    fn build(&self, app: &mut App) {
        app.add_resource(CurrentState(self.initial.clone()));
        app.add_resource(NextState::<S>(None));
        app.add_update_system(apply_state_transitions::<S>, self.phase);
    }
}

/// Watches [`CurrentState<S>`] and requests scheduler stage advance via [`check_stage_advance`].
pub struct StageAdvancePlugin<S: StageName + Clone + PartialEq + Default + Send + Sync + 'static> {
    _marker: PhantomData<S>,
    phase: StoredPhase,
}

impl<S: StageName + Clone + PartialEq + Default + Send + Sync + 'static> StageAdvancePlugin<S> {
    /// Creates a [`StageAdvancePlugin`] for state type `S` at the given schedule phase.
    pub fn new(phase: impl ScheduleSet) -> Self {
        Self {
            _marker: PhantomData,
            phase: StoredPhase::new(phase),
        }
    }
}

impl<S: StageName + Clone + PartialEq + Default + Send + Sync + 'static> Plugin
    for StageAdvancePlugin<S>
{
    fn build(&self, app: &mut App) {
        app.add_resource(StageNames(S::stage_names()));
        app.set_stage_names(S::stage_names());
        app.add_update_system(check_stage_advance::<S>, self.phase);
    }
}

/// Resource storing stage name strings for validation and DOT export.
pub struct StageNames(pub &'static [&'static str]);

/// Sealed trait for types accepted by [`App::add_plugins`] (`Plugin`, `PluginGroup`, or tuples thereof).
pub trait Plugins<Marker>: sealed::Plugins<Marker> {}
impl<Marker, T> Plugins<Marker> for T where T: sealed::Plugins<Marker> {}

pub(crate) mod sealed {
    use crate::app::AppError;
    use crate::{App, Plugin, PluginGroup};

    pub trait Plugins<Marker> {
        fn try_add_to_app(self, app: &mut App) -> Result<(), AppError>;

        #[track_caller]
        fn add_to_app(self, app: &mut App);
    }

    pub struct PluginMarker;
    pub struct PluginGroupMarker;
    pub struct PluginTupleMarker<M>(std::marker::PhantomData<M>);

    impl<P: Plugin> Plugins<PluginMarker> for P {
        fn try_add_to_app(self, app: &mut App) -> Result<(), AppError> {
            app.add_boxed_plugin(Box::new(self)).map(|_| ())
        }

        #[track_caller]
        fn add_to_app(self, app: &mut App) {
            self.try_add_to_app(app)
                .unwrap_or_else(|err| err.panic_with_context());
        }
    }

    impl<G: PluginGroup> Plugins<PluginGroupMarker> for G {
        fn try_add_to_app(self, app: &mut App) -> Result<(), AppError> {
            self.build().try_finish(app)
        }

        #[track_caller]
        fn add_to_app(self, app: &mut App) {
            self.build().finish(app);
        }
    }

    macro_rules! impl_plugins_tuple {
        ($(($param:ident, $marker:ident, $idx:tt)),+) => {
            impl<$($param, $marker),+> Plugins<PluginTupleMarker<($($marker,)+)>> for ($($param,)+)
            where
                $($param: Plugins<$marker>),+
            {
                fn try_add_to_app(self, app: &mut App) -> Result<(), AppError> {
                    $(self.$idx.try_add_to_app(app)?;)+
                    Ok(())
                }

                #[track_caller]
                fn add_to_app(self, app: &mut App) {
                    $(self.$idx.add_to_app(app);)+
                }
            }
        };
    }

    impl_plugins_tuple!((P0, M0, 0));
    impl_plugins_tuple!((P0, M0, 0), (P1, M1, 1));
    impl_plugins_tuple!((P0, M0, 0), (P1, M1, 1), (P2, M2, 2));
    impl_plugins_tuple!((P0, M0, 0), (P1, M1, 1), (P2, M2, 2), (P3, M3, 3));
    impl_plugins_tuple!(
        (P0, M0, 0),
        (P1, M1, 1),
        (P2, M2, 2),
        (P3, M3, 3),
        (P4, M4, 4)
    );
    impl_plugins_tuple!(
        (P0, M0, 0),
        (P1, M1, 1),
        (P2, M2, 2),
        (P3, M3, 3),
        (P4, M4, 4),
        (P5, M5, 5)
    );
    impl_plugins_tuple!(
        (P0, M0, 0),
        (P1, M1, 1),
        (P2, M2, 2),
        (P3, M3, 3),
        (P4, M4, 4),
        (P5, M5, 5),
        (P6, M6, 6)
    );
    impl_plugins_tuple!(
        (P0, M0, 0),
        (P1, M1, 1),
        (P2, M2, 2),
        (P3, M3, 3),
        (P4, M4, 4),
        (P5, M5, 5),
        (P6, M6, 6),
        (P7, M7, 7)
    );
}
