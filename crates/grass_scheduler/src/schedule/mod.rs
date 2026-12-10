//! Hierarchical schedule tree for sequences, convergence loops, branches, and exported seams.

use crate::{Condition, IntoCondition, ScheduleSet};
use std::any::TypeId;

/// Stable identifier for an exported scheduler yield point.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ScheduleSeam {
    pub(crate) id: &'static str,
}

impl ScheduleSeam {
    /// Creates a seam with a stable identifier.
    pub const fn new(id: &'static str) -> Self {
        Self { id }
    }

    /// Returns the seam identifier.
    pub const fn id(self) -> &'static str {
        self.id
    }
}

/// Policy when a [`ScheduleNode::Loop`] reaches `max_iters` without `until` returning `true`.
pub enum OnMax {
    /// Continue past the loop without error.
    AcceptUnconverged,
    /// Panic with a convergence diagnostic.
    Panic,
    /// Run a rollback subtree once, then continue past the loop.
    Rollback(Box<ScheduleNode>),
}

impl std::fmt::Debug for OnMax {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AcceptUnconverged => f.write_str("AcceptUnconverged"),
            Self::Panic => f.write_str("Panic"),
            Self::Rollback(n) => f.debug_tuple("Rollback").field(n).finish(),
        }
    }
}

/// Execution node in a [`Schedule`] tree.
pub enum ScheduleNode {
    /// Dispatches systems registered under a [`ScheduleSet`] type (or one variant thereof).
    Phase {
        /// Type name of the [`ScheduleSet`] for diagnostics.
        type_name: &'static str,
        /// [`TypeId`] of the [`ScheduleSet`] enum.
        type_id: TypeId,
        /// `None` for whole-enum dispatch, or `Some(index)` for a single variant.
        variant: Option<u32>,
        /// Namespace assigned during [`Scheduler::set_schedule`](crate::Scheduler::set_schedule) (`0` until installed).
        namespace: u32,
    },
    /// Runs child nodes in order.
    Sequence(Vec<ScheduleNode>),
    /// Repeats `body` until `until` returns `true` (checked after each iteration) or `max_iters` is reached.
    Loop {
        /// Loop body subtree.
        body: Box<ScheduleNode>,
        /// Termination predicate evaluated after each iteration.
        until: Box<dyn Condition + 'static>,
        /// Maximum number of iterations before applying `on_max`.
        max_iters: usize,
        /// Action taken when `max_iters` is reached without convergence.
        on_max: OnMax,
    },
    /// Evaluates arms in order and runs the first whose condition returns `true` (no-op if none match).
    Branch {
        /// Ordered `(condition, subtree)` arms.
        arms: Vec<(Box<dyn Condition + 'static>, ScheduleNode)>,
    },
    /// Yield boundary where [`Scheduler::resume`](crate::Scheduler::resume) pauses and returns control.
    ExportedSeam(ScheduleSeam),
}

impl std::fmt::Debug for ScheduleNode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Phase {
                type_name,
                variant,
                namespace,
                ..
            } => f
                .debug_struct("Phase")
                .field("type_name", type_name)
                .field("variant", variant)
                .field("namespace", namespace)
                .finish(),
            Self::Sequence(c) => f.debug_tuple("Sequence").field(c).finish(),
            Self::Loop {
                body,
                max_iters,
                on_max,
                ..
            } => f
                .debug_struct("Loop")
                .field("body", body)
                .field("max_iters", max_iters)
                .field("on_max", on_max)
                .finish_non_exhaustive(),
            Self::Branch { arms } => {
                let bodies: Vec<&ScheduleNode> = arms.iter().map(|(_, n)| n).collect();
                f.debug_struct("Branch")
                    .field("arm_count", &arms.len())
                    .field("bodies", &bodies)
                    .finish()
            }
            Self::ExportedSeam(seam) => f.debug_tuple("ExportedSeam").field(seam).finish(),
        }
    }
}

/// Hierarchical execution schedule installed via [`Scheduler::set_schedule`](crate::Scheduler::set_schedule).
pub struct Schedule {
    pub(crate) root: ScheduleNode,
}

impl Schedule {
    /// Starts a new [`ScheduleBuilder`].
    pub fn builder() -> ScheduleBuilder {
        ScheduleBuilder::new()
    }

    /// Wraps a root [`ScheduleNode`] directly.
    pub fn from_node(root: ScheduleNode) -> Self {
        Self { root }
    }

    /// Returns a reference to the root [`ScheduleNode`].
    pub fn root(&self) -> &ScheduleNode {
        &self.root
    }
}

impl std::fmt::Debug for Schedule {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Schedule")
            .field("root", &self.root)
            .finish()
    }
}

/// Fluent builder for [`Schedule`].
pub struct ScheduleBuilder {
    nodes: Vec<ScheduleNode>,
}

impl Default for ScheduleBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl ScheduleBuilder {
    /// Creates an empty builder.
    pub fn new() -> Self {
        Self { nodes: Vec::new() }
    }

    /// Appends a whole-enum phase dispatching all systems registered under `P`.
    ///
    /// Mixing `then::<P>()` and `then_variant(P::V)` for the same `P` panics in
    /// [`Scheduler::set_schedule`](crate::Scheduler::set_schedule).
    pub fn then<P: ScheduleSet + 'static>(mut self) -> Self {
        self.nodes.push(ScheduleNode::Phase {
            type_name: std::any::type_name::<P>(),
            type_id: TypeId::of::<P>(),
            variant: None,
            namespace: 0,
        });
        self
    }

    /// Appends a phase dispatching only systems registered under the specific variant `value`.
    ///
    /// Mixing `then::<P>()` and `then_variant(P::V)` for the same `P` panics in
    /// [`Scheduler::set_schedule`](crate::Scheduler::set_schedule).
    pub fn then_variant<P: ScheduleSet + 'static>(mut self, value: P) -> Self {
        self.nodes.push(ScheduleNode::Phase {
            type_name: std::any::type_name::<P>(),
            type_id: TypeId::of::<P>(),
            variant: Some(value.to_index()),
            namespace: 0,
        });
        self
    }

    /// Appends an exported yield seam with a unique, non-empty `id`.
    pub fn export_seam(mut self, id: &'static str) -> Self {
        self.nodes
            .push(ScheduleNode::ExportedSeam(ScheduleSeam::new(id)));
        self
    }

    /// Appends a loop that repeats `body_fn` until `until` returns `true` or `max_iters` is reached.
    pub fn loop_until<I, C: IntoCondition<I>>(
        mut self,
        until: C,
        max_iters: usize,
        on_max: OnMax,
        body_fn: impl FnOnce(ScheduleBuilder) -> ScheduleBuilder,
    ) -> Self
    where
        C::Condition: Condition + 'static,
    {
        let body_builder = body_fn(ScheduleBuilder::new());
        let body = body_builder.into_node();
        self.nodes.push(ScheduleNode::Loop {
            body: Box::new(body),
            until: Box::new(until.into_condition()),
            max_iters,
            on_max,
        });
        self
    }

    /// Appends a loop with an [`OnMax::Rollback`] subtree executed once if `max_iters` is reached without convergence.
    pub fn loop_with_rollback<I, C: IntoCondition<I>>(
        mut self,
        until: C,
        max_iters: usize,
        body_fn: impl FnOnce(ScheduleBuilder) -> ScheduleBuilder,
        rollback_fn: impl FnOnce(ScheduleBuilder) -> ScheduleBuilder,
    ) -> Self
    where
        C::Condition: Condition + 'static,
    {
        let body = body_fn(ScheduleBuilder::new()).into_node();
        let rollback = rollback_fn(ScheduleBuilder::new()).into_node();
        self.nodes.push(ScheduleNode::Loop {
            body: Box::new(body),
            until: Box::new(until.into_condition()),
            max_iters,
            on_max: OnMax::Rollback(Box::new(rollback)),
        });
        self
    }

    /// Appends a first-match-wins conditional branch built by `builder_fn`.
    pub fn branch(mut self, builder_fn: impl FnOnce(BranchBuilder) -> BranchBuilder) -> Self {
        let bb = builder_fn(BranchBuilder::new());
        self.nodes.push(ScheduleNode::Branch { arms: bb.arms });
        self
    }

    fn into_node(self) -> ScheduleNode {
        match self.nodes.len() {
            0 => ScheduleNode::Sequence(Vec::new()),
            1 => self.nodes.into_iter().next().unwrap(),
            _ => ScheduleNode::Sequence(self.nodes),
        }
    }

    /// Finalizes the builder into a [`Schedule`].
    pub fn build(self) -> Schedule {
        Schedule {
            root: self.into_node(),
        }
    }
}

/// Fluent builder for [`ScheduleNode::Branch`] arms.
pub struct BranchBuilder {
    arms: Vec<(Box<dyn Condition + 'static>, ScheduleNode)>,
}

impl Default for BranchBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl BranchBuilder {
    /// Creates an empty branch builder.
    pub fn new() -> Self {
        Self { arms: Vec::new() }
    }

    /// Appends a `(cond, body)` arm; evaluated in declaration order with first-match-wins semantics.
    pub fn arm<I, C: IntoCondition<I>>(
        mut self,
        cond: C,
        body_fn: impl FnOnce(ScheduleBuilder) -> ScheduleBuilder,
    ) -> Self
    where
        C::Condition: Condition + 'static,
    {
        let body = body_fn(ScheduleBuilder::new()).into_node();
        self.arms.push((Box::new(cond.into_condition()), body));
        self
    }
}

pub(crate) fn assign_namespaces(
    node: &mut ScheduleNode,
    counter: &mut u32,
    seen: &mut std::collections::HashMap<(TypeId, Option<u32>), u32>,
) {
    match node {
        ScheduleNode::Phase {
            type_id,
            variant,
            namespace,
            ..
        } => {
            *namespace = *seen.entry((*type_id, *variant)).or_insert_with(|| {
                let ns = *counter;
                *counter += 1;
                ns
            });
        }
        ScheduleNode::Sequence(children) => {
            for c in children {
                assign_namespaces(c, counter, seen);
            }
        }
        ScheduleNode::Loop { body, on_max, .. } => {
            assign_namespaces(body, counter, seen);
            if let OnMax::Rollback(rb) = on_max {
                assign_namespaces(rb, counter, seen);
            }
        }
        ScheduleNode::Branch { arms } => {
            for (_, body) in arms {
                assign_namespaces(body, counter, seen);
            }
        }
        ScheduleNode::ExportedSeam(_) => {}
    }
}

pub(crate) fn contains_exported_seam(node: &ScheduleNode) -> bool {
    match node {
        ScheduleNode::ExportedSeam(_) => true,
        ScheduleNode::Sequence(nodes) => nodes.iter().any(contains_exported_seam),
        ScheduleNode::Loop { body, on_max, .. } => {
            contains_exported_seam(body)
                || matches!(on_max, OnMax::Rollback(rb) if contains_exported_seam(rb))
        }
        ScheduleNode::Branch { arms } => arms.iter().any(|(_, n)| contains_exported_seam(n)),
        ScheduleNode::Phase { .. } => false,
    }
}

pub(crate) struct PhaseAssignment {
    pub type_id: TypeId,
    pub variant: Option<u32>,
    pub namespace: u32,
}

pub(crate) fn collect_phase_assignments(node: &ScheduleNode, out: &mut Vec<PhaseAssignment>) {
    match node {
        ScheduleNode::Phase {
            type_id,
            variant,
            namespace,
            ..
        } => {
            out.push(PhaseAssignment {
                type_id: *type_id,
                variant: *variant,
                namespace: *namespace,
            });
        }
        ScheduleNode::Sequence(children) => {
            for c in children {
                collect_phase_assignments(c, out);
            }
        }
        ScheduleNode::Loop { body, on_max, .. } => {
            collect_phase_assignments(body, out);
            if let OnMax::Rollback(rb) = on_max {
                collect_phase_assignments(rb, out);
            }
        }
        ScheduleNode::Branch { arms } => {
            for (_, body) in arms {
                collect_phase_assignments(body, out);
            }
        }
        ScheduleNode::ExportedSeam(_) => {}
    }
}

pub(crate) fn prepare_conditions(
    node: &mut ScheduleNode,
    index: &std::collections::HashMap<TypeId, usize>,
    resources: &[std::cell::RefCell<Box<dyn std::any::Any>>],
) -> Vec<String> {
    let mut errors = Vec::new();
    match node {
        ScheduleNode::Phase { .. } => {}
        ScheduleNode::Sequence(children) => {
            for c in children {
                errors.extend(prepare_conditions(c, index, resources));
            }
        }
        ScheduleNode::Loop {
            body,
            until,
            on_max,
            ..
        } => {
            errors.extend(prepare_conditions(body, index, resources));
            errors.extend(until.prepare(index, resources));
            if let OnMax::Rollback(rb) = on_max {
                errors.extend(prepare_conditions(rb, index, resources));
            }
        }
        ScheduleNode::Branch { arms } => {
            for (cond, body) in arms {
                errors.extend(cond.prepare(index, resources));
                errors.extend(prepare_conditions(body, index, resources));
            }
        }
        ScheduleNode::ExportedSeam(_) => {}
    }
    errors
}
