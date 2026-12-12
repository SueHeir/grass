//! Geometry-agnostic routed record exchange between solver roles.

use crate::{RoleExchange, RoleExchangeError};
use mpi::collective::{CommunicatorCollectives, SystemOperation};
use mpi::topology::SimpleCommunicator;
use mpi::traits::{Communicator, Destination, MatchedReceiveVec, Source};
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};

const MAGIC: &[u8; 4] = b"GRRT";
const VERSION: u8 = 1;
const RECORD_HEADER_BYTES: usize = 4 + 8 + 8;

// NBX barrier bounds live round spread across ranks to <= 1, so any modulus >= 2 prevents tag aliasing.
const EPOCH_TAG_MODULUS: u64 = 1024;

/// Monotonic identifier for one coupling exchange.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CouplingEpoch(pub u64);

/// Stable identifier supplied by the coupling package for one exchanged item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EntityId(pub u64);

/// One opaque record addressed to a rank in the peer solver role.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutedPayload {
    /// Rank within the peer role communicator, not a raw-world rank.
    pub destination: i32,
    /// Stable scientific entity or contribution identifier.
    pub entity_id: EntityId,
    /// Coupling-package-owned bytes.
    pub payload: Vec<u8>,
}

impl RoutedPayload {
    /// Construct one routed opaque record.
    pub fn new(destination: i32, entity_id: EntityId, payload: Vec<u8>) -> Self {
        Self {
            destination,
            entity_id,
            payload,
        }
    }
}

/// One record delivered to this role-rank.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceivedPayload {
    /// Rank within the peer role that produced this record.
    pub source: i32,
    /// Stable identifier supplied by the peer coupling code.
    pub entity_id: EntityId,
    /// Coupling-package-owned bytes.
    pub payload: Vec<u8>,
}

/// Routed exchange with interchangeable root-bridge and direct sparse MPI
/// backends.
pub struct RoutedRoleExchange {
    backend: RoutedBackend,
}

enum RoutedBackend {
    RootBridge(Box<dyn RoleExchange>),
    Sparse(MpiSparseRoutedExchange),
}

struct MpiSparseRoutedExchange {
    role: SimpleCommunicator,
    coupling: SimpleCommunicator,
    peer_root: i32,
    peer_size: i32,
    transport_round: AtomicU64,
}

// SAFETY: GRASS executes MPI calls on a single thread; `RoutedRoleExchange` requires Send + Sync.
unsafe impl Send for MpiSparseRoutedExchange {}
// SAFETY: See `Send` impl above.
unsafe impl Sync for MpiSparseRoutedExchange {}

impl RoutedRoleExchange {
    /// Wrap an existing collective role exchange.
    pub fn new(exchange: Box<dyn RoleExchange>) -> Self {
        Self {
            backend: RoutedBackend::RootBridge(exchange),
        }
    }

    /// Build a direct sparse MPI exchange from validated peer-role metadata.
    pub(crate) fn new_sparse(peer_root: i32, peer_size: i32) -> Self {
        Self {
            backend: RoutedBackend::Sparse(MpiSparseRoutedExchange {
                role: grass_mpi::get_mpi_world(),
                // Isolated communicator context prevents coupling messages from matching solver traffic.
                coupling: grass_mpi::get_mpi_world_raw().duplicate(),
                peer_root,
                peer_size,
                transport_round: AtomicU64::new(0),
            }),
        }
    }

    /// Rank and size within the local solver role.
    pub fn role_position(&self) -> (i32, i32) {
        match &self.backend {
            RoutedBackend::RootBridge(exchange) => exchange.role_position(),
            RoutedBackend::Sparse(exchange) => (exchange.role.rank(), exchange.role.size()),
        }
    }

    /// Size of the peer solver role.
    pub fn peer_size(&self) -> i32 {
        match &self.backend {
            RoutedBackend::RootBridge(exchange) => exchange.peer_size(),
            RoutedBackend::Sparse(exchange) => exchange.peer_size,
        }
    }

    /// Collectively exchanges routed records and returns those addressed to this rank in source-rank, record order.
    ///
    /// Failure is agreed across both roles: valid ranks return [`RoutedExchangeError::PeerAborted`] if any peer failed.
    pub fn exchange(
        &self,
        epoch: CouplingEpoch,
        outgoing: &[RoutedPayload],
    ) -> Result<Vec<ReceivedPayload>, RoutedExchangeError> {
        let local_outcome = self.exchange_local(epoch, outgoing);
        let any_failed = self.agree_failure(epoch, local_outcome.is_err());
        match local_outcome {
            Err(error) => Err(error),
            Ok(_) if any_failed => Err(RoutedExchangeError::PeerAborted),
            Ok(received) => Ok(received),
        }
    }

    fn exchange_local(
        &self,
        epoch: CouplingEpoch,
        outgoing: &[RoutedPayload],
    ) -> Result<Vec<ReceivedPayload>, RoutedExchangeError> {
        // Defer returning local route errors until after the collective so peers do not deadlock.
        let local_error = outgoing.iter().find_map(|record| {
            (record.destination < 0 || record.destination >= self.peer_size()).then_some(
                RoutedExchangeError::DestinationOutOfRange {
                    destination: record.destination,
                    peer_size: self.peer_size(),
                },
            )
        });

        let peer_frames = match &self.backend {
            RoutedBackend::RootBridge(exchange) => {
                let local_frame = encode_frame(epoch, outgoing);
                exchange.exchange(&local_frame)?
            }
            RoutedBackend::Sparse(exchange) => exchange.exchange(epoch, outgoing)?,
        };
        if let Some(error) = local_error {
            return Err(error);
        }
        deliver_frames(peer_frames, epoch, self.role_position())
    }

    fn agree_failure(&self, epoch: CouplingEpoch, local_failed: bool) -> bool {
        match &self.backend {
            RoutedBackend::RootBridge(exchange) => exchange.agree_failure(local_failed),
            RoutedBackend::Sparse(exchange) => exchange.agree_failure(epoch, local_failed),
        }
    }
}

fn deliver_frames(
    peer_frames: Vec<Vec<u8>>,
    epoch: CouplingEpoch,
    (local_rank, local_size): (i32, i32),
) -> Result<Vec<ReceivedPayload>, RoutedExchangeError> {
    let mut received = Vec::new();
    for (source, frame) in peer_frames.iter().enumerate() {
        let records = decode_frame(frame, epoch)?;
        for record in records {
            if record.destination < 0 || record.destination >= local_size {
                return Err(RoutedExchangeError::DestinationOutOfRange {
                    destination: record.destination,
                    peer_size: local_size,
                });
            }
            if record.destination == local_rank {
                received.push(ReceivedPayload {
                    source: source as i32,
                    entity_id: record.entity_id,
                    payload: record.payload,
                });
            }
        }
    }
    Ok(received)
}

impl MpiSparseRoutedExchange {
    fn exchange(
        &self,
        epoch: CouplingEpoch,
        outgoing: &[RoutedPayload],
    ) -> Result<Vec<Vec<u8>>, RoutedExchangeError> {
        let mut by_destination = vec![Vec::new(); self.peer_size as usize];
        for record in outgoing {
            if let Some(records) = by_destination.get_mut(record.destination as usize) {
                records.push(record.clone());
            }
        }

        let frames: Vec<Vec<u8>> = by_destination
            .iter()
            .map(|records| encode_frame(epoch, records))
            .collect();

        // Placeholder empty frames preserve peer source indexing to match the root-bridge oracle.
        let mut received: Vec<Vec<u8>> = (0..self.peer_size)
            .map(|_| encode_frame(epoch, &[]))
            .collect();

        // NBX sparse consensus: each rank posts issend only for non-empty routes, drains
        // matched probes tagged by transport round (keeping scientific epoch inside the frame so
        // mismatches diagnose instead of deadlocking), and enters ibarrier once its own sends
        // are locally matched; ibarrier completes only after every send has been received.
        let transport_round = self.transport_round.fetch_add(1, Ordering::Relaxed);
        let tag = (transport_round % EPOCH_TAG_MODULUS) as mpi::Tag;
        let sends = by_destination
            .iter()
            .filter(|records| !records.is_empty())
            .count();
        let mut malformed = false;
        mpi::request::multiple_scope(sends, |scope, requests| {
            for (destination, records) in by_destination.iter().enumerate() {
                if !records.is_empty() {
                    requests.add(
                        self.coupling
                            .process_at_rank(self.peer_root + destination as i32)
                            .immediate_synchronous_send_with_tag(scope, &frames[destination], tag),
                    );
                }
            }

            let mut completed = Vec::with_capacity(sends);
            let mut sends_matched = sends == 0;
            let mut barrier: Option<mpi::request::Request<'static, ()>> = None;
            loop {
                while let Some(probe) = self
                    .coupling
                    .any_process()
                    .immediate_matched_probe_with_tag(tag)
                {
                    let source = probe.1.source_rank() - self.peer_root;
                    let (frame, _) = probe.matched_receive_vec::<u8>();
                    match received.get_mut(source as usize) {
                        Some(slot) => *slot = frame,
                        None => malformed = true,
                    }
                }
                match barrier.take() {
                    None => {
                        if !sends_matched && requests.test_all(&mut completed) {
                            sends_matched = true;
                        }
                        if sends_matched {
                            barrier = Some(self.coupling.immediate_barrier());
                        }
                    }
                    Some(request) => match request.test() {
                        Ok(_) => break,
                        Err(pending) => barrier = Some(pending),
                    },
                }
            }
        });
        if malformed {
            return Err(RoutedExchangeError::MalformedFrame);
        }
        Ok(received)
    }

    fn agree_failure(&self, epoch: CouplingEpoch, local_failed: bool) -> bool {
        // Silent ranks have no wire epoch to check. Reduce both extrema alongside
        // the failure flag: max(!epoch) is the complement of min(epoch).
        let local = [u64::from(local_failed), epoch.0, !epoch.0];
        let mut global = [0_u64; 3];
        self.coupling
            .all_reduce_into(&local, &mut global, SystemOperation::max());
        let [failed, max_epoch, inverted_min_epoch] = global;
        failed != 0 || max_epoch != !inverted_min_epoch
    }
}

fn encode_frame(epoch: CouplingEpoch, records: &[RoutedPayload]) -> Vec<u8> {
    let mut frame = Vec::with_capacity(
        4 + 1
            + 8
            + 8
            + records
                .iter()
                .map(|r| RECORD_HEADER_BYTES + r.payload.len())
                .sum::<usize>(),
    );
    frame.extend_from_slice(MAGIC);
    frame.push(VERSION);
    frame.extend_from_slice(&epoch.0.to_le_bytes());
    frame.extend_from_slice(&(records.len() as u64).to_le_bytes());
    for record in records {
        frame.extend_from_slice(&record.destination.to_le_bytes());
        frame.extend_from_slice(&record.entity_id.0.to_le_bytes());
        frame.extend_from_slice(&(record.payload.len() as u64).to_le_bytes());
        frame.extend_from_slice(&record.payload);
    }
    frame
}

fn decode_frame(
    frame: &[u8],
    expected_epoch: CouplingEpoch,
) -> Result<Vec<RoutedPayload>, RoutedExchangeError> {
    if frame.get(..4) != Some(MAGIC) || frame.get(4).copied() != Some(VERSION) {
        return Err(RoutedExchangeError::MalformedFrame);
    }
    let mut cursor = 5;
    let actual_epoch = CouplingEpoch(read_u64(frame, &mut cursor)?);
    if actual_epoch != expected_epoch {
        return Err(RoutedExchangeError::EpochMismatch {
            expected: expected_epoch,
            actual: actual_epoch,
        });
    }
    let count = read_size(frame, &mut cursor)?;
    if count > (frame.len() - cursor) / RECORD_HEADER_BYTES {
        return Err(RoutedExchangeError::MalformedFrame);
    }
    let mut records = Vec::new();
    records
        .try_reserve_exact(count)
        .map_err(|_| RoutedExchangeError::MalformedFrame)?;
    for _ in 0..count {
        let destination = read_i32(frame, &mut cursor)?;
        let entity_id = EntityId(read_u64(frame, &mut cursor)?);
        let len = read_size(frame, &mut cursor)?;
        let end = cursor
            .checked_add(len)
            .ok_or(RoutedExchangeError::MalformedFrame)?;
        let payload = frame
            .get(cursor..end)
            .ok_or(RoutedExchangeError::MalformedFrame)?
            .to_vec();
        cursor = end;
        records.push(RoutedPayload::new(destination, entity_id, payload));
    }
    if cursor != frame.len() {
        return Err(RoutedExchangeError::MalformedFrame);
    }
    Ok(records)
}

fn read_size(frame: &[u8], cursor: &mut usize) -> Result<usize, RoutedExchangeError> {
    usize::try_from(read_u64(frame, cursor)?).map_err(|_| RoutedExchangeError::MalformedFrame)
}

fn read_u64(frame: &[u8], cursor: &mut usize) -> Result<u64, RoutedExchangeError> {
    let end = cursor
        .checked_add(8)
        .ok_or(RoutedExchangeError::MalformedFrame)?;
    let bytes = frame
        .get(*cursor..end)
        .ok_or(RoutedExchangeError::MalformedFrame)?;
    *cursor = end;
    Ok(u64::from_le_bytes(
        bytes
            .try_into()
            .map_err(|_| RoutedExchangeError::MalformedFrame)?,
    ))
}

fn read_i32(frame: &[u8], cursor: &mut usize) -> Result<i32, RoutedExchangeError> {
    let end = cursor
        .checked_add(4)
        .ok_or(RoutedExchangeError::MalformedFrame)?;
    let bytes = frame
        .get(*cursor..end)
        .ok_or(RoutedExchangeError::MalformedFrame)?;
    *cursor = end;
    Ok(i32::from_le_bytes(
        bytes
            .try_into()
            .map_err(|_| RoutedExchangeError::MalformedFrame)?,
    ))
}

/// Invalid routed exchange or underlying role transport.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoutedExchangeError {
    /// The opaque routed frame was truncated or had an unknown header.
    MalformedFrame,
    /// A peer participated in a different coupling exchange.
    EpochMismatch {
        /// Epoch requested by this rank.
        expected: CouplingEpoch,
        /// Epoch encoded by the peer.
        actual: CouplingEpoch,
    },
    /// A coupling package addressed a rank outside the destination role.
    DestinationOutOfRange {
        /// Supplied role-local destination rank.
        destination: i32,
        /// Number of ranks in the destination role.
        peer_size: i32,
    },
    /// This rank's round was valid, but a peer rank in the coupled exchange
    /// failed. This rank aborts in lockstep instead of entering the next
    /// collective alone. Inspect the failing peer's log for the root cause.
    PeerAborted,
    /// The correctness-first role exchange failed.
    Role(RoleExchangeError),
}

impl From<RoleExchangeError> for RoutedExchangeError {
    fn from(value: RoleExchangeError) -> Self {
        Self::Role(value)
    }
}

impl fmt::Display for RoutedExchangeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MalformedFrame => f.write_str("malformed routed-exchange frame"),
            Self::EpochMismatch { expected, actual } => write!(
                f,
                "coupling epoch mismatch: expected {}, received {}",
                expected.0, actual.0
            ),
            Self::DestinationOutOfRange {
                destination,
                peer_size,
            } => write!(
                f,
                "destination role-rank {destination} is outside peer role size {peer_size}"
            ),
            Self::PeerAborted => f.write_str(
                "coupled routed exchange aborted: a peer rank failed this round; \
                 see that rank's diagnostic for the root cause",
            ),
            Self::Role(error) => write!(f, "role exchange: {error}"),
        }
    }
}

impl std::error::Error for RoutedExchangeError {}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeRoleExchange {
        local_rank: i32,
        local_size: i32,
        peer_frames: Vec<Vec<u8>>,
        /// Simulate a peer rank that failed its round so the both-role
        /// agreement reports failure even when this rank's round was valid.
        peer_failed: bool,
    }

    impl FakeRoleExchange {
        fn new(local_rank: i32, local_size: i32, peer_frames: Vec<Vec<u8>>) -> Self {
            Self {
                local_rank,
                local_size,
                peer_frames,
                peer_failed: false,
            }
        }
    }

    impl RoleExchange for FakeRoleExchange {
        fn role_position(&self) -> (i32, i32) {
            (self.local_rank, self.local_size)
        }

        fn peer_size(&self) -> i32 {
            self.peer_frames.len() as i32
        }

        fn exchange(&self, _local: &[u8]) -> Result<Vec<Vec<u8>>, RoleExchangeError> {
            Ok(self.peer_frames.clone())
        }

        fn agree_failure(&self, local_failed: bool) -> bool {
            local_failed || self.peer_failed
        }
    }

    #[test]
    fn filters_for_local_rank_in_deterministic_source_order() {
        let epoch = CouplingEpoch(17);
        let peer_frames = vec![
            encode_frame(
                epoch,
                &[
                    RoutedPayload::new(1, EntityId(10), vec![1]),
                    RoutedPayload::new(0, EntityId(11), vec![2]),
                ],
            ),
            encode_frame(
                epoch,
                &[
                    RoutedPayload::new(2, EntityId(20), vec![3]),
                    RoutedPayload::new(1, EntityId(21), vec![4]),
                ],
            ),
        ];
        let routed = RoutedRoleExchange::new(Box::new(FakeRoleExchange::new(1, 3, peer_frames)));
        let received = routed.exchange(epoch, &[]).unwrap();
        assert_eq!(
            received,
            vec![
                ReceivedPayload {
                    source: 0,
                    entity_id: EntityId(10),
                    payload: vec![1],
                },
                ReceivedPayload {
                    source: 1,
                    entity_id: EntityId(21),
                    payload: vec![4],
                },
            ]
        );
    }

    #[test]
    fn stale_epoch_fails_closed() {
        let frame = encode_frame(CouplingEpoch(4), &[]);
        let error = decode_frame(&frame, CouplingEpoch(5)).unwrap_err();
        assert_eq!(
            error,
            RoutedExchangeError::EpochMismatch {
                expected: CouplingEpoch(5),
                actual: CouplingEpoch(4),
            }
        );
    }

    #[test]
    fn local_destination_is_checked_against_peer_role_size() {
        let epoch = CouplingEpoch(3);
        let routed = RoutedRoleExchange::new(Box::new(FakeRoleExchange::new(
            0,
            1,
            vec![encode_frame(epoch, &[])],
        )));
        let error = routed
            .exchange(epoch, &[RoutedPayload::new(1, EntityId(9), vec![])])
            .unwrap_err();
        assert_eq!(
            error,
            RoutedExchangeError::DestinationOutOfRange {
                destination: 1,
                peer_size: 1,
            }
        );
    }

    #[test]
    fn malformed_frame_fails_closed() {
        let mut frame = encode_frame(
            CouplingEpoch(1),
            &[RoutedPayload::new(0, EntityId(7), vec![1, 2, 3])],
        );
        frame.pop();
        assert_eq!(
            decode_frame(&frame, CouplingEpoch(1)).unwrap_err(),
            RoutedExchangeError::MalformedFrame
        );
    }

    #[test]
    fn locally_valid_round_aborts_when_a_peer_fails() {
        let epoch = CouplingEpoch(2);
        let mut fake = FakeRoleExchange::new(0, 1, vec![encode_frame(epoch, &[])]);
        fake.peer_failed = true;
        let routed = RoutedRoleExchange::new(Box::new(fake));
        assert_eq!(
            routed.exchange(epoch, &[]).unwrap_err(),
            RoutedExchangeError::PeerAborted
        );
    }

    #[test]
    fn locally_failed_round_reports_its_own_actionable_error() {
        let epoch = CouplingEpoch(3);
        let mut fake = FakeRoleExchange::new(0, 1, vec![encode_frame(epoch, &[])]);
        fake.peer_failed = true;
        let routed = RoutedRoleExchange::new(Box::new(fake));
        assert_eq!(
            routed
                .exchange(epoch, &[RoutedPayload::new(5, EntityId(1), vec![])])
                .unwrap_err(),
            RoutedExchangeError::DestinationOutOfRange {
                destination: 5,
                peer_size: 1,
            }
        );
    }

    #[test]
    fn sparse_peer_frames_match_root_bridge_delivery_with_source_holes() {
        let epoch = CouplingEpoch(8);
        let root_frames = vec![
            encode_frame(epoch, &[]),
            encode_frame(epoch, &[RoutedPayload::new(0, EntityId(41), vec![4, 1])]),
            encode_frame(epoch, &[]),
            encode_frame(epoch, &[RoutedPayload::new(0, EntityId(43), vec![4, 3])]),
        ];
        let mut sparse_frames = (0..4).map(|_| encode_frame(epoch, &[])).collect::<Vec<_>>();
        sparse_frames[1] = root_frames[1].clone();
        sparse_frames[3] = root_frames[3].clone();
        assert_eq!(
            deliver_frames(sparse_frames, epoch, (0, 1)).unwrap(),
            deliver_frames(root_frames, epoch, (0, 1)).unwrap()
        );
    }
}

#[cfg(test)]
mod frame_tests {
    use super::*;

    const EPOCH: CouplingEpoch = CouplingEpoch(7);

    fn fixture() -> Vec<u8> {
        encode_frame(
            EPOCH,
            &[
                RoutedPayload::new(0, EntityId(9), vec![]),
                RoutedPayload::new(1, EntityId(88), vec![7]),
                RoutedPayload::new(0, EntityId(9), vec![255, 0]),
            ],
        )
    }

    fn changed(mut bytes: Vec<u8>, offset: usize, value: u64) -> Vec<u8> {
        bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
        bytes
    }

    fn malformed() -> Vec<Vec<u8>> {
        let bytes = fixture();
        let mut cases: Vec<_> = (0..bytes.len()).map(|n| bytes[..n].to_vec()).collect();
        for offset in [0, 4] {
            let mut bad = bytes.clone();
            bad[offset] ^= 1;
            cases.push(bad);
        }
        for value in [0, 2, 4, (1 << 32) + 3, u64::MAX] {
            cases.push(changed(bytes.clone(), 13, value));
        }
        for value in [0, 3, (1 << 32) + 2, u64::MAX] {
            cases.push(changed(bytes.clone(), 74, value));
        }
        cases.push([bytes, vec![0]].concat());
        cases
    }

    #[test]
    fn v1_fixture_and_repeated_entities_keep_source_and_record_order() {
        let empty = encode_frame(EPOCH, &[]);
        assert_eq!(&empty, b"GRRT\x01\x07\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0");
        let last = encode_frame(EPOCH, &[RoutedPayload::new(0, EntityId(9), vec![4])]);
        let got = deliver_frames(vec![fixture(), empty, last], EPOCH, (0, 3)).unwrap();
        let rows: Vec<_> = got
            .into_iter()
            .map(|r| (r.source, r.entity_id.0, r.payload))
            .collect();
        assert_eq!(
            rows,
            [(0, 9, vec![]), (0, 9, vec![255, 0]), (2, 9, vec![4])]
        );
    }

    #[test]
    fn malformed_metadata_never_returns_a_valid_prefix() {
        for bad in malformed() {
            assert_eq!(
                deliver_frames(vec![fixture(), bad], EPOCH, (0, 3)),
                Err(RoutedExchangeError::MalformedFrame)
            );
        }
    }

    #[test]
    fn epoch_before_count_and_whole_frame_before_destination() {
        let stale = changed(fixture(), 5, 8);
        assert_eq!(
            decode_frame(&stale[..13], EPOCH),
            Err(RoutedExchangeError::EpochMismatch {
                expected: EPOCH,
                actual: CouplingEpoch(8),
            })
        );
        for dst in [-1, 3] {
            let mut invalid = encode_frame(EPOCH, &[RoutedPayload::new(dst, EntityId(4), vec![])]);
            assert_eq!(
                deliver_frames(
                    vec![fixture(), invalid.clone(), stale.clone()],
                    EPOCH,
                    (0, 3)
                ),
                Err(RoutedExchangeError::DestinationOutOfRange {
                    destination: dst,
                    peer_size: 3,
                })
            );
            invalid.push(0);
            assert_eq!(
                deliver_frames(vec![invalid], EPOCH, (0, 3)),
                Err(RoutedExchangeError::MalformedFrame)
            );
        }
    }

    #[test]
    #[ignore = "requires a built Lean project"]
    fn frame_delivery_matches_lean() {
        use std::io::Write;
        use std::process::{Command, Stdio};

        let mut cases = malformed();
        cases.extend([
            fixture(),
            encode_frame(EPOCH, &[]),
            changed(fixture(), 5, u64::MAX),
            encode_frame(EPOCH, &[RoutedPayload::new(-1, EntityId(9), vec![])]),
        ]);
        let mut input = String::from(r#"
import GrassProof.RoutedExchange
open GrassProof.FrameDelivery GrassProof.RoutedExchange
def render (frames : List Bytes) : String :=
  match Framed.deliver USIZE 7 (fun i : Fin 3 => frames.getD i.val []) (0 : Fin 3) (List.finRange 3) with
  | .error .malformed => "bad"
  | .error (.epoch e) => s!"epoch {e}"
  | .error (.destination d) => s!"dst {d}"
  | .ok rs => rs.foldl (fun s r => s ++ s!"|{r.src.val}:{r.entityId}:{r.payload}") "ok"
"#).replace("USIZE", &usize::MAX.to_string());
        let mut expected = Vec::new();
        for candidate in cases {
            let frames = vec![fixture(), encode_frame(EPOCH, &[]), candidate];
            input.push_str(&format!("#eval IO.println (render {frames:?})\n"));
            expected.push(match deliver_frames(frames, EPOCH, (0, 3)) {
                Ok(rows) => rows.into_iter().fold(String::from("ok"), |s, r| {
                    format!("{s}|{}:{}:{:?}", r.source, r.entity_id.0, r.payload)
                }),
                Err(RoutedExchangeError::MalformedFrame) => "bad".into(),
                Err(RoutedExchangeError::EpochMismatch { actual, .. }) => {
                    format!("epoch {}", actual.0)
                }
                Err(RoutedExchangeError::DestinationOutOfRange { destination, .. }) => {
                    format!("dst {}", destination as u32)
                }
                Err(other) => panic!("{other:?}"),
            });
        }
        let mut child = Command::new("lake")
            .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../proof"))
            .args(["env", "lean", "--stdin"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
        let result = child.wait_with_output().unwrap();
        writer.join().unwrap().unwrap();
        let stdout = String::from_utf8(result.stdout).unwrap();
        assert!(
            result.status.success(),
            "{stdout}{}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert_eq!(stdout.lines().collect::<Vec<_>>(), expected);
    }
}
