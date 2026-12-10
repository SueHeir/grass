//! Bidirectional byte [`Transport`] trait and built-in in-memory / MPI implementations.

#[cfg(feature = "mpi")]
use std::collections::VecDeque;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Mutex;
use std::{any, fmt};

/// Transport operation that failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportOperation {
    /// Sending one payload to the peer failed.
    Send,
    /// Receiving one payload from the peer failed.
    Recv,
}

impl fmt::Display for TransportOperation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Send => f.write_str("send"),
            Self::Recv => f.write_str("recv"),
        }
    }
}

/// Actionable error from a byte transport.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransportError {
    transport: String,
    operation: TransportOperation,
    detail: String,
}

impl TransportError {
    /// Construct a transport error from a named transport, failed operation,
    /// and implementation-specific detail.
    pub fn new(
        transport: impl Into<String>,
        operation: TransportOperation,
        detail: impl Into<String>,
    ) -> Self {
        Self {
            transport: transport.into(),
            operation,
            detail: detail.into(),
        }
    }

    /// Human-readable transport name.
    pub fn transport(&self) -> &str {
        &self.transport
    }

    /// Operation that failed.
    pub fn operation(&self) -> TransportOperation {
        self.operation
    }

    /// Implementation-specific failure detail.
    pub fn detail(&self) -> &str {
        &self.detail
    }
}

impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} {} failed: {}",
            self.transport, self.operation, self.detail
        )
    }
}

impl std::error::Error for TransportError {}

/// A bidirectional byte channel between this process and a peer.
pub trait Transport: Send + Sync + 'static {
    /// Human-readable transport name for diagnostics.
    fn transport_name(&self) -> &str {
        any::type_name::<Self>()
    }

    /// Send one payload to the peer.
    fn try_send(&self, payload: &[u8]) -> Result<(), TransportError>;

    /// Block until the peer sends a payload; return its bytes.
    fn try_recv(&self) -> Result<Vec<u8>, TransportError>;

    /// Send one payload to the peer, panicking with transport context on
    /// disconnect.
    fn send(&self, payload: &[u8]) {
        self.try_send(payload).unwrap_or_else(|err| panic!("{err}"));
    }

    /// Block until the peer sends a payload, panicking with transport context
    /// on disconnect.
    fn recv(&self) -> Vec<u8> {
        self.try_recv().unwrap_or_else(|err| panic!("{err}"))
    }
}

impl Transport for Box<dyn Transport> {
    fn transport_name(&self) -> &str {
        (**self).transport_name()
    }

    fn try_send(&self, payload: &[u8]) -> Result<(), TransportError> {
        (**self).try_send(payload)
    }

    fn try_recv(&self) -> Result<Vec<u8>, TransportError> {
        (**self).try_recv()
    }
}

/// Paired in-memory [`Transport`] backed by `mpsc` channels.
pub struct LocalTransport {
    incoming: Mutex<Receiver<Vec<u8>>>,
    outgoing: Mutex<Sender<Vec<u8>>>,
}

impl LocalTransport {
    /// Returns a paired (server, client) transport.
    pub fn pair() -> (Self, Self) {
        let (s_to_c, c_from_s) = channel::<Vec<u8>>();
        let (c_to_s, s_from_c) = channel::<Vec<u8>>();
        let server = Self {
            incoming: Mutex::new(s_from_c),
            outgoing: Mutex::new(s_to_c),
        };
        let client = Self {
            incoming: Mutex::new(c_from_s),
            outgoing: Mutex::new(c_to_s),
        };
        (server, client)
    }
}

impl Transport for LocalTransport {
    fn transport_name(&self) -> &str {
        "LocalTransport"
    }

    fn try_send(&self, payload: &[u8]) -> Result<(), TransportError> {
        let tx = self.outgoing.lock().unwrap();
        tx.send(payload.to_vec()).map_err(|_| {
            TransportError::new(
                self.transport_name(),
                TransportOperation::Send,
                "peer dropped before it could receive the payload",
            )
        })
    }

    fn try_recv(&self) -> Result<Vec<u8>, TransportError> {
        let rx = self.incoming.lock().unwrap();
        rx.recv().map_err(|_| {
            TransportError::new(
                self.transport_name(),
                TransportOperation::Recv,
                "peer dropped before sending a payload",
            )
        })
    }
}

/// Point-to-point MPI [`Transport`] addressing a peer by absolute rank in `MPI_COMM_WORLD`.
#[cfg(feature = "mpi")]
pub struct MpiInterCommTransport {
    world: mpi::topology::SimpleCommunicator,
    peer_rank: i32,
    pending: Mutex<VecDeque<Vec<u8>>>,
}

// SAFETY: GRASS executes MPI calls on a single thread; `Transport` requires Send + Sync.
#[cfg(feature = "mpi")]
unsafe impl Send for MpiInterCommTransport {}
// SAFETY: See `Send` impl above.
#[cfg(feature = "mpi")]
unsafe impl Sync for MpiInterCommTransport {}

#[cfg(feature = "mpi")]
impl MpiInterCommTransport {
    /// Creates a transport targeting `peer_rank` in raw `MPI_COMM_WORLD`.
    pub fn new(peer_rank: i32) -> Self {
        let world = grass_mpi::get_mpi_world_raw();
        Self {
            world,
            peer_rank,
            pending: Mutex::new(VecDeque::new()),
        }
    }
}

#[cfg(feature = "mpi")]
impl Transport for MpiInterCommTransport {
    fn transport_name(&self) -> &str {
        "MpiInterCommTransport"
    }

    fn try_send(&self, payload: &[u8]) -> Result<(), TransportError> {
        self.pending.lock().unwrap().push_back(payload.to_vec());
        Ok(())
    }

    fn try_recv(&self) -> Result<Vec<u8>, TransportError> {
        use mpi::topology::Communicator;
        let payload = self.pending.lock().unwrap().pop_front().ok_or_else(|| {
            TransportError::new(
                self.transport_name(),
                TransportOperation::Recv,
                "recv called before send; MPI coupling exchanges are symmetric framed rounds",
            )
        })?;
        let process = self.world.process_at_rank(self.peer_rank);
        let send_len = payload.len() as u64;
        let (recv_len, _) =
            mpi::point_to_point::send_receive::<u64, _, _, _>(&send_len, &process, &process);
        let mut data = vec![0; recv_len as usize];
        mpi::point_to_point::send_receive_into(
            payload.as_slice(),
            &process,
            data.as_mut_slice(),
            &process,
        );
        Ok(data)
    }
}
