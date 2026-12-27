//! Multi-physics coupling primitives for composing [`grass_app::App`] sub-Apps under a parent schedule.

#![warn(missing_docs)]

mod converge;
mod multi;
mod outer_iter;
mod physics;
mod port;
mod relax;
mod remote;
mod role_exchange;
#[cfg(feature = "mpi")]
mod routed_exchange;
#[cfg(feature = "mpi")]
mod runner;
mod snapshot;
mod transport;
mod typed_multi;
mod wire;

pub use grass_derive::Namespace;

pub use converge::converge_outer_iter;
pub use multi::{
    advance_to_seam, complete_subapp_step, tick_n_times, tick_subapp, Multi, MultiAppExt,
    MultiContext, MultiMut, MultiRef, Namespace, RemoteSubAppBuilder, SubApps,
};
pub use outer_iter::{check_done_outer_iter, NIters, OuterIter, OuterIterStopPlugin};
pub use physics::{AppPhysics, Physics, PhysicsProgress, StepResult};
pub use port::{consume_field, expose_field, Port};
pub use relax::{OuterIteration, Relaxation};
pub use remote::{
    RemoteMirrorPhysics, RemotePumpDirection, RemotePumpError, RemotePumpPhase,
    RemoteResourceCoherence, RemoteTransportError, RemoteUnpackError,
};
#[cfg(feature = "mpi")]
pub use role_exchange::MpiRoleExchange;
pub use role_exchange::{RoleExchange, RoleExchangeError, SinglePeerTransport};
#[cfg(feature = "mpi")]
pub use routed_exchange::{
    CouplingEpoch, EntityId, ReceivedPayload, RoutedExchangeError, RoutedPayload,
    RoutedRoleExchange,
};
#[cfg(feature = "mpi")]
pub use runner::{CoupledPairRunner, PairRun, RoleLaunch, RunnerError};
pub use snapshot::{restore_subapp_resource, snapshot_subapp_resource};
#[cfg(feature = "mpi")]
pub use transport::MpiInterCommTransport;
pub use transport::{LocalTransport, Transport, TransportError, TransportOperation};
pub use typed_multi::{MultiRes, MultiResMut};
pub use wire::{Wire, WireUnpackError};

/// Common parent-App wiring and exchange-port imports.
pub mod prelude {
    pub use crate::{
        consume_field, expose_field, tick_n_times, tick_subapp, MultiAppExt, MultiRes, MultiResMut,
        Namespace, Port,
    };
}
