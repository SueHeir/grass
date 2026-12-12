//! Correctness-first exchange of variable-sized interface shards between MPI roles.

#[cfg(any(feature = "mpi", test))]
use crate::LocalTransport;
use crate::{Transport, TransportError, TransportOperation};
#[cfg(feature = "mpi")]
use mpi::collective::{CommunicatorCollectives, SystemOperation};
#[cfg(feature = "mpi")]
use mpi::topology::SimpleCommunicator;
#[cfg(feature = "mpi")]
use mpi::traits::{Communicator, Destination, Source};
use std::collections::VecDeque;
use std::fmt;
use std::sync::Mutex;

/// Collective cross-role exchange. Every rank in a role contributes one shard
/// and receives every peer-role shard in deterministic role-rank order.
pub trait RoleExchange: Send + Sync + 'static {
    /// Rank and size within the local solver role.
    fn role_position(&self) -> (i32, i32);
    /// Number of shards expected from the peer role.
    fn peer_size(&self) -> i32;
    /// Collectively exchange one local interface shard for all peer shards.
    fn exchange(&self, local: &[u8]) -> Result<Vec<Vec<u8>>, RoleExchangeError>;

    /// Collectively agrees across both roles whether any rank failed this round.
    ///
    /// Returns `true` if any rank in either role reports `local_failed`; default echoes `local_failed`.
    fn agree_failure(&self, local_failed: bool) -> bool {
        local_failed
    }
}

#[cfg(any(feature = "mpi", test))]
pub(crate) struct LocalRoleExchange(LocalTransport);

#[cfg(any(feature = "mpi", test))]
impl LocalRoleExchange {
    pub(crate) fn pair() -> (Box<dyn RoleExchange>, Box<dyn RoleExchange>) {
        let (first, second) = LocalTransport::pair();
        (Box::new(Self(first)), Box::new(Self(second)))
    }
}

#[cfg(any(feature = "mpi", test))]
impl RoleExchange for LocalRoleExchange {
    fn role_position(&self) -> (i32, i32) {
        (0, 1)
    }
    fn peer_size(&self) -> i32 {
        1
    }
    fn exchange(&self, local: &[u8]) -> Result<Vec<Vec<u8>>, RoleExchangeError> {
        self.0.send(local);
        Ok(vec![self.0.recv()])
    }

    fn agree_failure(&self, local_failed: bool) -> bool {
        self.0.send(&[u8::from(local_failed)]);
        let peer = self.0.recv();
        local_failed || peer.first().copied().unwrap_or(0) != 0
    }
}

/// Root-bridge implementation: gather locally, exchange between role roots,
/// then broadcast the complete peer shard set within each role.
#[cfg(feature = "mpi")]
pub struct MpiRoleExchange {
    role: SimpleCommunicator,
    coupling: SimpleCommunicator,
    peer_root: i32,
    peer_size: i32,
}

// SAFETY: GRASS executes MPI calls on a single thread; `RoleExchange` requires Send + Sync.
#[cfg(feature = "mpi")]
unsafe impl Send for MpiRoleExchange {}
// SAFETY: See `Send` impl above.
#[cfg(feature = "mpi")]
unsafe impl Sync for MpiRoleExchange {}

#[cfg(feature = "mpi")]
impl MpiRoleExchange {
    /// Build from the already-split role communicator and peer role metadata.
    pub fn new(peer_root: i32, peer_size: i32) -> Self {
        Self {
            role: grass_mpi::get_mpi_world(),
            // Isolated communicator context prevents coupling messages from matching solver traffic.
            coupling: grass_mpi::get_mpi_world_raw().duplicate(),
            peer_root,
            peer_size,
        }
    }
}

#[cfg(feature = "mpi")]
impl RoleExchange for MpiRoleExchange {
    fn role_position(&self) -> (i32, i32) {
        (self.role.rank(), self.role.size())
    }

    fn peer_size(&self) -> i32 {
        self.peer_size
    }

    fn exchange(&self, local: &[u8]) -> Result<Vec<Vec<u8>>, RoleExchangeError> {
        let rank = self.role.rank();
        let size = self.role.size();
        if rank != 0 {
            self.role.process_at_rank(0).send(local);
            let (peer_frame, _) = self.role.process_at_rank(0).receive_vec::<u8>();
            return decode_shards(&peer_frame, self.peer_size);
        }

        let mut local_shards = Vec::with_capacity(size as usize);
        local_shards.push(local.to_vec());
        for source in 1..size {
            let (shard, _) = self.role.process_at_rank(source).receive_vec::<u8>();
            local_shards.push(shard);
        }
        let local_frame = encode_shards(&local_shards);
        let peer_frame = mpi::request::scope(|scope| {
            let request = self
                .coupling
                .process_at_rank(self.peer_root)
                .immediate_send(scope, &local_frame);
            let (frame, _) = self
                .coupling
                .process_at_rank(self.peer_root)
                .receive_vec::<u8>();
            request.wait();
            frame
        });
        for destination in 1..size {
            self.role.process_at_rank(destination).send(&peer_frame);
        }
        decode_shards(&peer_frame, self.peer_size)
    }

    fn agree_failure(&self, local_failed: bool) -> bool {
        let local = u8::from(local_failed);
        let mut any = 0_u8;
        self.coupling
            .all_reduce_into(&local, &mut any, SystemOperation::max());
        any != 0
    }
}

#[cfg(any(feature = "mpi", test))]
fn encode_shards(shards: &[Vec<u8>]) -> Vec<u8> {
    let mut frame = Vec::with_capacity(8 + shards.iter().map(|s| 8 + s.len()).sum::<usize>());
    frame.extend_from_slice(&(shards.len() as u64).to_le_bytes());
    for shard in shards {
        frame.extend_from_slice(&(shard.len() as u64).to_le_bytes());
        frame.extend_from_slice(shard);
    }
    frame
}

#[cfg(any(feature = "mpi", test))]
fn decode_shards(frame: &[u8], expected: i32) -> Result<Vec<Vec<u8>>, RoleExchangeError> {
    let mut cursor = 0;
    let count = read_u64(frame, &mut cursor)? as usize;
    if count != expected as usize {
        return Err(RoleExchangeError::ShardCount {
            expected,
            actual: count,
        });
    }
    let mut shards = Vec::with_capacity(count);
    for _ in 0..count {
        let len = read_u64(frame, &mut cursor)? as usize;
        let end = cursor
            .checked_add(len)
            .ok_or(RoleExchangeError::MalformedFrame)?;
        let bytes = frame
            .get(cursor..end)
            .ok_or(RoleExchangeError::MalformedFrame)?;
        shards.push(bytes.to_vec());
        cursor = end;
    }
    if cursor != frame.len() {
        return Err(RoleExchangeError::MalformedFrame);
    }
    Ok(shards)
}

#[cfg(any(feature = "mpi", test))]
fn read_u64(frame: &[u8], cursor: &mut usize) -> Result<u64, RoleExchangeError> {
    let end = cursor
        .checked_add(8)
        .ok_or(RoleExchangeError::MalformedFrame)?;
    let bytes: [u8; 8] = frame
        .get(*cursor..end)
        .ok_or(RoleExchangeError::MalformedFrame)?
        .try_into()
        .map_err(|_| RoleExchangeError::MalformedFrame)?;
    *cursor = end;
    Ok(u64::from_le_bytes(bytes))
}

/// Adapts a single-rank peer [`RoleExchange`] to [`Transport`].
pub struct SinglePeerTransport {
    exchange: Box<dyn RoleExchange>,
    pending: Mutex<VecDeque<Vec<u8>>>,
}

impl SinglePeerTransport {
    /// Wraps a collective role exchange for a single-rank peer.
    pub fn new(exchange: Box<dyn RoleExchange>) -> Self {
        Self {
            exchange,
            pending: Mutex::new(VecDeque::new()),
        }
    }
}

impl Transport for SinglePeerTransport {
    fn transport_name(&self) -> &str {
        "SinglePeerTransport"
    }

    fn try_send(&self, payload: &[u8]) -> Result<(), TransportError> {
        self.pending.lock().unwrap().push_back(payload.to_vec());
        Ok(())
    }

    fn try_recv(&self) -> Result<Vec<u8>, TransportError> {
        let local = self.pending.lock().unwrap().pop_front().ok_or_else(|| {
            TransportError::new(
                self.transport_name(),
                TransportOperation::Recv,
                "recv called before send",
            )
        })?;
        let mut peers = self.exchange.exchange(&local).map_err(|error| {
            TransportError::new(
                self.transport_name(),
                TransportOperation::Recv,
                error.to_string(),
            )
        })?;
        if peers.len() != 1 {
            return Err(TransportError::new(
                self.transport_name(),
                TransportOperation::Recv,
                format!("legacy Transport requires one peer shard, received {}; use RoleExchange for multi-rank coupling", peers.len()),
            ));
        }
        Ok(peers.remove(0))
    }
}

/// Invalid framed role exchange.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoleExchangeError {
    /// Frame did not contain complete length-prefixed shards.
    MalformedFrame,
    /// Peer root sent a shard count inconsistent with topology.
    ShardCount {
        /// Peer-role size declared by the validated topology.
        expected: i32,
        /// Shards actually present in the received frame.
        actual: usize,
    },
}

impl fmt::Display for RoleExchangeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MalformedFrame => f.write_str("malformed role-shard frame"),
            Self::ShardCount { expected, actual } => {
                write!(f, "expected {expected} peer shards, received {actual}")
            }
        }
    }
}

impl std::error::Error for RoleExchangeError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variable_shards_round_trip_in_rank_order() {
        let shards = vec![vec![], vec![1], vec![2, 3, 4], vec![5; 1024]];
        assert_eq!(decode_shards(&encode_shards(&shards), 4).unwrap(), shards);
    }

    #[test]
    fn incomplete_or_trailing_shard_bytes_fail_closed() {
        let mut frame = encode_shards(&[vec![1], vec![], vec![2, 3]]);
        for end in 0..frame.len() {
            assert_eq!(
                decode_shards(&frame[..end], 3),
                Err(RoleExchangeError::MalformedFrame),
                "prefix length {end}"
            );
        }
        frame.push(0);
        assert_eq!(
            decode_shards(&frame, 3),
            Err(RoleExchangeError::MalformedFrame)
        );
    }

    #[test]
    fn shard_count_mismatch_fails_closed() {
        let error = decode_shards(&encode_shards(&[vec![1]]), 2).unwrap_err();
        assert_eq!(
            error,
            RoleExchangeError::ShardCount {
                expected: 2,
                actual: 1
            }
        );
    }

    #[test]
    fn single_peer_transport_with_remote_mirror_physics_round_trip() {
        use crate::{Physics, RemoteMirrorPhysics, Wire};
        use std::any::TypeId;

        #[derive(Debug, Default, PartialEq, Eq)]
        struct Msg(u64);
        impl Wire for Msg {
            fn pack(&self) -> Vec<u8> {
                self.0.to_le_bytes().to_vec()
            }
            fn unpack(buf: &[u8]) -> Self {
                Self(u64::from_le_bytes(buf.try_into().unwrap()))
            }
        }

        let (ex_a, ex_b) = LocalRoleExchange::pair();
        let t_a = SinglePeerTransport::new(ex_a);
        let t_b = SinglePeerTransport::new(ex_b);

        let handle = std::thread::spawn(move || {
            let mut mirror_b = RemoteMirrorPhysics::new("a", Box::new(t_b));
            mirror_b.add_send_at_setup::<Msg>();
            mirror_b.add_recv_at_setup::<Msg>();
            mirror_b.add_send_each_iter::<Msg>();
            mirror_b.add_recv_each_iter::<Msg>();
            mirror_b
                .resource_cell(TypeId::of::<Msg>())
                .unwrap()
                .borrow_mut()
                .downcast_mut::<Msg>()
                .unwrap()
                .0 = 77;
            mirror_b.try_prepare().unwrap();
            let after_setup = mirror_b
                .resource_cell(TypeId::of::<Msg>())
                .unwrap()
                .borrow()
                .downcast_ref::<Msg>()
                .unwrap()
                .0;
            assert_eq!(after_setup, 11);
            mirror_b
                .resource_cell(TypeId::of::<Msg>())
                .unwrap()
                .borrow_mut()
                .downcast_mut::<Msg>()
                .unwrap()
                .0 = 88;
            mirror_b.try_step().unwrap();
            let final_val = mirror_b
                .resource_cell(TypeId::of::<Msg>())
                .unwrap()
                .borrow()
                .downcast_ref::<Msg>()
                .unwrap()
                .0;
            final_val
        });

        let mut mirror_a = RemoteMirrorPhysics::new("b", Box::new(t_a));
        mirror_a.add_send_at_setup::<Msg>();
        mirror_a.add_recv_at_setup::<Msg>();
        mirror_a.add_send_each_iter::<Msg>();
        mirror_a.add_recv_each_iter::<Msg>();
        mirror_a
            .resource_cell(TypeId::of::<Msg>())
            .unwrap()
            .borrow_mut()
            .downcast_mut::<Msg>()
            .unwrap()
            .0 = 11;
        Physics::mark_resource_written(&mirror_a, TypeId::of::<Msg>());
        assert!(mirror_a.resource_coherence::<Msg>().unwrap().dirty);

        mirror_a.try_prepare().unwrap();
        let coh = mirror_a.resource_coherence::<Msg>().unwrap();
        assert!(coh.fresh && !coh.dirty);
        assert_eq!(
            mirror_a
                .resource_cell(TypeId::of::<Msg>())
                .unwrap()
                .borrow()
                .downcast_ref::<Msg>()
                .unwrap()
                .0,
            77
        );

        mirror_a
            .resource_cell(TypeId::of::<Msg>())
            .unwrap()
            .borrow_mut()
            .downcast_mut::<Msg>()
            .unwrap()
            .0 = 22;
        mirror_a.try_step().unwrap();
        assert_eq!(
            mirror_a
                .resource_cell(TypeId::of::<Msg>())
                .unwrap()
                .borrow()
                .downcast_ref::<Msg>()
                .unwrap()
                .0,
            88
        );
        assert_eq!(handle.join().unwrap(), 22);
    }

    #[test]
    fn single_peer_transport_errors_on_recv_before_send_and_multi_shard() {
        struct MultiShardExchange;
        impl RoleExchange for MultiShardExchange {
            fn role_position(&self) -> (i32, i32) {
                (0, 1)
            }
            fn peer_size(&self) -> i32 {
                2
            }
            fn exchange(&self, _local: &[u8]) -> Result<Vec<Vec<u8>>, RoleExchangeError> {
                Ok(vec![vec![1], vec![2]])
            }
        }

        let transport = SinglePeerTransport::new(Box::new(MultiShardExchange));
        let err = transport.try_recv().unwrap_err();
        assert_eq!(err.operation(), TransportOperation::Recv);
        assert!(err.detail().contains("recv called before send"));

        transport.try_send(&[9]).unwrap();
        let err = transport.try_recv().unwrap_err();
        assert_eq!(err.operation(), TransportOperation::Recv);
        assert!(err.detail().contains("received 2"));
    }
}
