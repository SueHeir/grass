//! MPI communication abstraction and process-level communicator lifecycle.
//!
//! Provides [`CommBackend`], [`CommResource`], a serial [`SingleProcessComm`],
//! and (behind `mpi_backend`) `MpiCommBackend` plus `MpiRuntime` bootstrap.
//!
//! # Lifecycle (`mpi_backend`)
//!
//! - Call `init_app_color` (or `MpiRuntime::bootstrap`) before the first
//!   `get_mpi_world` to split `MPI_COMM_WORLD` by role/color.
//! - `get_mpi_world` returns the split intra-comm when initialized, else raw
//!   `MPI_COMM_WORLD`; `get_mpi_world_raw`, `world_rank`, and `world_size`
//!   always query raw `MPI_COMM_WORLD`.
//! - Call [`finalize_mpi`] only after all communicator-backed resources drop.
//! - All MPI calls must happen on a single thread per rank.
//! - Once MPI has started, a process that ends with an error code skips the exit handlers of
//!   C libraries (Linux with GNU libc), because Open MPI 5 can hang `mpirun` in them.

#![warn(missing_docs)]

use std::ops::{Deref, DerefMut};

#[cfg(feature = "mpi_backend")]
mod error_end;
mod runtime;
pub use runtime::{
    config_digest, BootstrapError, RoleAssignment, RoleConfig, RoleSpec, RoleTopology,
    RoleTopologyError, TopologyConfig, TopologyMode, TopologyPlan,
};
#[cfg(feature = "mpi_backend")]
pub use runtime::{Bootstrap, MpiRuntime, MpiRuntimeError};

/// Application-wiring prelude; omits [`CommBackend`] so backend callers name it explicitly.
///
/// ```compile_fail
/// use grass_mpi::prelude::*;
///
/// let comm = SingleProcessComm::new();
/// let _rank = comm.rank();
/// ```
///
/// ```no_run
/// # #[cfg(feature = "mpi_backend")]
/// # {
/// use grass_mpi::prelude::*;
///
/// init_app_color(0);
/// let comm = CommResource(Box::new(MpiCommBackend::new(get_mpi_world())));
/// drop(comm);
/// finalize_mpi();
/// # }
/// ```
pub mod prelude {
    pub use crate::{
        config_digest, CommResource, RoleAssignment, RoleConfig, RoleSpec, RoleTopology,
        SingleProcessComm, TopologyConfig, TopologyMode, TopologyPlan,
    };
    #[cfg(feature = "mpi_backend")]
    pub use crate::{
        finalize_mpi, get_mpi_world, init_app_color, Bootstrap, MpiCommBackend, MpiRuntime,
        MpiRuntimeError,
    };
}

#[cfg(feature = "mpi_backend")]
use std::sync::Mutex;

#[cfg(feature = "mpi_backend")]
use mpi::collective::SystemOperation;
#[cfg(feature = "mpi_backend")]
use mpi::traits::{Communicator, CommunicatorCollectives, Destination, Source};

/// One independent send/recv pair for [`CommBackend::sendrecv_batch_f64_into`].
///
/// A `dest` or `source` of `-1` disables that half. `recv_buf` must be
/// pre-sized to the exact expected element count, and ops in a batch must be
/// mutually independent with disjoint buffers.
pub struct SendRecvOp<'a> {
    /// Destination rank, or `-1` for recv-only.
    pub dest: i32,
    /// Elements sent to `dest`.
    pub send_buf: &'a [f64],
    /// Source rank, or `-1` for send-only.
    pub source: i32,
    /// Pre-sized buffer for elements received from `source`.
    pub recv_buf: &'a mut [f64],
}

/// Abstraction over MPI and single-process communication.
///
/// On [`SingleProcessComm`], collectives are identities, point-to-point methods
/// are `unreachable!` (callers handle local copies directly), and
/// [`sendrecv_batch_f64_into`](Self::sendrecv_batch_f64_into) copies each op's
/// send buffer into its receive buffer.
pub trait CommBackend: Send + Sync + 'static {
    /// Rank within the communicator (`0` for serial).
    fn rank(&self) -> i32;
    /// Number of ranks in the communicator (`1` for serial).
    fn size(&self) -> i32;
    /// Cartesian process-grid dimensions `[nx, ny, nz]`.
    fn processor_decomposition(&self) -> [i32; 3];
    /// This rank's `[ix, iy, iz]` coordinate in the process grid.
    fn processor_position(&self) -> [i32; 3];
    /// Record the process-grid shape and this rank's coordinate.
    fn set_processor_grid(&mut self, decomp: [i32; 3], position: [i32; 3]);
    /// Sum `local` across all ranks.
    fn all_reduce_sum_f64(&self, local: f64) -> f64;
    /// Minimum of `local` across all ranks.
    fn all_reduce_min_f64(&self, local: f64) -> f64;
    /// Block until every rank reaches this barrier.
    fn barrier(&self);
    /// Send `buf` to rank `dest`. Panics (`unreachable!`) on [`SingleProcessComm`].
    fn send_f64(&self, dest: i32, buf: &[f64]);
    /// Receive a `Vec<f64>` from rank `source`. Panics (`unreachable!`) on [`SingleProcessComm`].
    fn recv_f64(&self, source: i32) -> Vec<f64>;
    /// Receive a `Vec<f64>` from any rank. Panics (`unreachable!`) on [`SingleProcessComm`].
    fn recv_f64_any(&self) -> Vec<f64>;
    /// Deadlock-free send to `dest` and probe-allocated receive from `source`.
    fn sendrecv_f64(&self, dest: i32, send_buf: &[f64], source: i32) -> Vec<f64>;
    /// Probe-free, deadlock-free sendrecv into a caller-sized `recv_buf`.
    fn sendrecv_f64_into(&self, dest: i32, send_buf: &[f64], source: i32, recv_buf: &mut [f64]);
    /// Post all [`SendRecvOp`]s concurrently and wait for completion.
    fn sendrecv_batch_f64_into(&self, ops: &mut [SendRecvOp<'_>]);
    /// Post all [`SendRecvOp`]s, run `overlap` while in flight, then wait.
    ///
    /// `overlap` must not access any op's send or receive buffer. The default
    /// implementation runs `overlap` before blocking on the batch.
    fn sendrecv_batch_overlap_f64_into(
        &self,
        ops: &mut [SendRecvOp<'_>],
        overlap: &mut dyn FnMut(),
    ) {
        overlap();
        self.sendrecv_batch_f64_into(ops);
    }
}

/// Resource wrapper around a boxed [`CommBackend`].
pub struct CommResource(pub Box<dyn CommBackend>);

impl Deref for CommResource {
    type Target = dyn CommBackend;
    fn deref(&self) -> &(dyn CommBackend + 'static) {
        &*self.0
    }
}

impl DerefMut for CommResource {
    fn deref_mut(&mut self) -> &mut (dyn CommBackend + 'static) {
        &mut *self.0
    }
}

/// No-op communication backend for single-process runs.
pub struct SingleProcessComm {
    processor_decomposition: [i32; 3],
    processor_position: [i32; 3],
}

impl Default for SingleProcessComm {
    fn default() -> Self {
        Self::new()
    }
}

impl SingleProcessComm {
    /// Creates a single-process (no-op) backend with a 1×1×1 decomposition.
    pub fn new() -> Self {
        SingleProcessComm {
            processor_decomposition: [1, 1, 1],
            processor_position: [0, 0, 0],
        }
    }
}

impl CommBackend for SingleProcessComm {
    fn rank(&self) -> i32 {
        0
    }
    fn size(&self) -> i32 {
        1
    }
    fn processor_decomposition(&self) -> [i32; 3] {
        self.processor_decomposition
    }
    fn processor_position(&self) -> [i32; 3] {
        self.processor_position
    }

    fn set_processor_grid(&mut self, decomp: [i32; 3], position: [i32; 3]) {
        self.processor_decomposition = decomp;
        self.processor_position = position;
    }

    fn all_reduce_sum_f64(&self, local: f64) -> f64 {
        local
    }
    fn all_reduce_min_f64(&self, local: f64) -> f64 {
        local
    }
    fn barrier(&self) {}

    fn send_f64(&self, _dest: i32, _buf: &[f64]) {
        unreachable!("SingleProcessComm::send_f64 should never be called");
    }
    fn recv_f64(&self, _source: i32) -> Vec<f64> {
        unreachable!("SingleProcessComm::recv_f64 should never be called");
    }
    fn recv_f64_any(&self) -> Vec<f64> {
        unreachable!("SingleProcessComm::recv_f64_any should never be called");
    }
    fn sendrecv_f64(&self, _dest: i32, _send_buf: &[f64], _source: i32) -> Vec<f64> {
        unreachable!("SingleProcessComm::sendrecv_f64 should never be called");
    }
    fn sendrecv_f64_into(
        &self,
        _dest: i32,
        _send_buf: &[f64],
        _source: i32,
        _recv_buf: &mut [f64],
    ) {
        unreachable!("SingleProcessComm::sendrecv_f64_into should never be called");
    }
    fn sendrecv_batch_f64_into(&self, ops: &mut [SendRecvOp<'_>]) {
        for op in ops.iter_mut() {
            if op.dest == -1 || op.source == -1 {
                continue;
            }
            let n = op.send_buf.len().min(op.recv_buf.len());
            op.recv_buf[..n].copy_from_slice(&op.send_buf[..n]);
        }
    }
}

#[cfg(feature = "mpi_backend")]
static MPI_UNIVERSE: Mutex<Option<mpi::environment::Universe>> = Mutex::new(None);

#[cfg(feature = "mpi_backend")]
struct IntraComm {
    color: i32,
    comm: mpi::topology::SimpleCommunicator,
}

// SAFETY: GRASS executes MPI calls on a single thread per rank; static storage requires Send + Sync.
#[cfg(feature = "mpi_backend")]
unsafe impl Send for IntraComm {}
// SAFETY: See `Send` impl above.
#[cfg(feature = "mpi_backend")]
unsafe impl Sync for IntraComm {}

#[cfg(feature = "mpi_backend")]
#[derive(Default)]
struct MpiLifecycle {
    intra: Option<IntraComm>,
    raw_world_fixed: bool,
}

#[cfg(feature = "mpi_backend")]
static MPI_LIFECYCLE: Mutex<MpiLifecycle> = Mutex::new(MpiLifecycle {
    intra: None,
    raw_world_fixed: false,
});

/// Error returned when [`try_init_app_color`] violates the MPI bootstrap lifecycle.
#[cfg(feature = "mpi_backend")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InitAppColorError {
    /// [`get_mpi_world`] already returned raw `MPI_COMM_WORLD`.
    CommunicatorAlreadyFixed {
        /// Requested MPMD color.
        requested: i32,
    },
    /// The process was already initialized with a different color.
    DifferentColor {
        /// Existing split color.
        existing: i32,
        /// Newly requested color.
        requested: i32,
    },
}

#[cfg(feature = "mpi_backend")]
impl std::fmt::Display for InitAppColorError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::CommunicatorAlreadyFixed { requested } => write!(
                f,
                "init_app_color({requested}) must run before get_mpi_world(); \
                 raw MPI_COMM_WORLD has already been handed out"
            ),
            Self::DifferentColor {
                existing,
                requested,
            } => write!(
                f,
                "init_app_color({requested}) conflicts with the existing app color \
                 {existing}; repeated calls are only idempotent for the same color"
            ),
        }
    }
}

#[cfg(feature = "mpi_backend")]
impl std::error::Error for InitAppColorError {}

#[cfg(feature = "mpi_backend")]
fn world_from_universe_or_external_init(
    guard: &mut Option<mpi::environment::Universe>,
) -> mpi::topology::SimpleCommunicator {
    if guard.is_none() {
        let universe = mpi::initialize();
        error_end::skip_exit_handlers();
        if let Some(universe) = universe {
            *guard = Some(universe);
        } else {
            // MPI was initialized externally (e.g. by a C library); wrap the live world without owning Universe.
            return mpi::topology::SimpleCommunicator::world();
        }
    }
    guard.as_ref().unwrap().world()
}

/// Return this app's communicator: the split intra-comm from [`init_app_color`] if set, else raw `MPI_COMM_WORLD`.
#[cfg(feature = "mpi_backend")]
pub fn get_mpi_world() -> mpi::topology::SimpleCommunicator {
    let mut lifecycle = MPI_LIFECYCLE.lock().unwrap();
    if let Some(intra) = lifecycle.intra.as_ref() {
        // Duplicate so each caller owns and frees its communicator independently of `MPI_LIFECYCLE`.
        use mpi::topology::Communicator;
        return intra.comm.duplicate();
    }

    let mut guard = MPI_UNIVERSE.lock().unwrap();
    lifecycle.raw_world_fixed = true;
    world_from_universe_or_external_init(&mut guard)
}

/// Return this app's communicator as an MPI Fortran handle (`MPI_Comm_f2c`), valid until [`finalize_mpi`].
#[cfg(feature = "mpi_backend")]
pub fn get_mpi_world_fortran_handle() -> std::os::raw::c_int {
    use mpi::raw::AsRaw;

    let mut lifecycle = MPI_LIFECYCLE.lock().unwrap();
    if let Some(intra) = lifecycle.intra.as_ref() {
        // SAFETY: `intra.comm` is a live MPI communicator held by `MPI_LIFECYCLE`.
        return unsafe { mpi::ffi::RSMPI_Comm_c2f(intra.comm.as_raw()) };
    }

    let mut guard = MPI_UNIVERSE.lock().unwrap();
    lifecycle.raw_world_fixed = true;
    let world = world_from_universe_or_external_init(&mut guard);
    // SAFETY: `world` is a live MPI communicator.
    unsafe { mpi::ffi::RSMPI_Comm_c2f(world.as_raw()) }
}

/// Split `MPI_COMM_WORLD` by `color` so [`get_mpi_world`] returns this color's intra-comm.
///
/// Idempotent for the same `color`; returns [`InitAppColorError`] on a
/// different color or if [`get_mpi_world`] already returned raw `MPI_COMM_WORLD`.
#[cfg(feature = "mpi_backend")]
pub fn try_init_app_color(color: i32) -> Result<(), InitAppColorError> {
    use mpi::topology::Communicator;
    let mut lifecycle = MPI_LIFECYCLE.lock().unwrap();
    if let Some(intra) = lifecycle.intra.as_ref() {
        return if intra.color == color {
            Ok(())
        } else {
            Err(InitAppColorError::DifferentColor {
                existing: intra.color,
                requested: color,
            })
        };
    }
    if lifecycle.raw_world_fixed {
        return Err(InitAppColorError::CommunicatorAlreadyFixed { requested: color });
    }

    let world = {
        let mut universe_guard = MPI_UNIVERSE.lock().unwrap();
        world_from_universe_or_external_init(&mut universe_guard)
    };
    let key = world.rank();
    let intra = world
        .split_by_color_with_key(
            mpi::topology::Color::with_value(color),
            key as mpi::topology::Key,
        )
        .expect("init_app_color: split_by_color returned no communicator (color undefined?)");
    lifecycle.intra = Some(IntraComm { color, comm: intra });
    Ok(())
}

/// Split `MPI_COMM_WORLD` by `color` before the first [`get_mpi_world`].
///
/// Idempotent for the same `color`; panics on a different color or after
/// [`get_mpi_world`] has already returned raw `MPI_COMM_WORLD`.
#[cfg(feature = "mpi_backend")]
pub fn init_app_color(color: i32) {
    try_init_app_color(color).expect("init_app_color lifecycle violation");
}

/// Drop the MPI universe and call `MPI_Finalize`; call only after all communicators drop.
#[cfg(feature = "mpi_backend")]
pub fn finalize_mpi() {
    let mut lifecycle = MPI_LIFECYCLE.lock().unwrap();
    *lifecycle = MpiLifecycle::default();
    let mut guard = MPI_UNIVERSE.lock().unwrap();
    *guard = None;
}

/// Return raw `MPI_COMM_WORLD`, bypassing any [`init_app_color`] split.
#[cfg(feature = "mpi_backend")]
pub fn get_mpi_world_raw() -> mpi::topology::SimpleCommunicator {
    let mut guard = MPI_UNIVERSE.lock().unwrap();
    world_from_universe_or_external_init(&mut guard)
}

/// Return this process's rank in raw `MPI_COMM_WORLD`.
#[cfg(feature = "mpi_backend")]
pub fn world_rank() -> i32 {
    use mpi::topology::Communicator;
    let mut guard = MPI_UNIVERSE.lock().unwrap();
    world_from_universe_or_external_init(&mut guard).rank()
}

/// Return total ranks in raw `MPI_COMM_WORLD`.
#[cfg(feature = "mpi_backend")]
pub fn world_size() -> i32 {
    use mpi::topology::Communicator;
    let mut guard = MPI_UNIVERSE.lock().unwrap();
    world_from_universe_or_external_init(&mut guard).size()
}

/// Collective over raw `MPI_COMM_WORLD` returning `true` iff every rank passes the same `value`.
#[cfg(feature = "mpi_backend")]
pub fn all_uniform_u64(value: u64) -> bool {
    let world = get_mpi_world_raw();
    let mut min = value;
    let mut max = value;
    world.all_reduce_into(&value, &mut min, SystemOperation::min());
    world.all_reduce_into(&value, &mut max, SystemOperation::max());
    min == max
}

#[cfg(not(feature = "mpi_backend"))]
/// No-op finalizer when `mpi_backend` is disabled.
pub fn finalize_mpi() {}

#[cfg(feature = "mpi_backend")]
/// MPI-backed [`CommBackend`] wrapping an `rsmpi` [`SimpleCommunicator`](mpi::topology::SimpleCommunicator).
pub struct MpiCommBackend {
    world: mpi::topology::SimpleCommunicator,
    rank: i32,
    size: i32,
    processor_decomposition: [i32; 3],
    processor_position: [i32; 3],
}

// SAFETY: GRASS executes MPI operations on a single thread; `CommBackend` requires Send + Sync.
#[cfg(feature = "mpi_backend")]
unsafe impl Send for MpiCommBackend {}
// SAFETY: See `Send` impl above.
#[cfg(feature = "mpi_backend")]
unsafe impl Sync for MpiCommBackend {}

#[cfg(feature = "mpi_backend")]
impl MpiCommBackend {
    /// Wraps an existing MPI communicator, caching its rank and size.
    pub fn new(world: mpi::topology::SimpleCommunicator) -> Self {
        let rank = world.rank();
        let size = world.size();
        MpiCommBackend {
            world,
            rank,
            size,
            processor_decomposition: [1, 1, 1],
            processor_position: [0; 3],
        }
    }
}

#[cfg(feature = "mpi_backend")]
impl CommBackend for MpiCommBackend {
    fn rank(&self) -> i32 {
        self.rank
    }
    fn size(&self) -> i32 {
        self.size
    }
    fn processor_decomposition(&self) -> [i32; 3] {
        self.processor_decomposition
    }
    fn processor_position(&self) -> [i32; 3] {
        self.processor_position
    }

    fn set_processor_grid(&mut self, decomp: [i32; 3], position: [i32; 3]) {
        self.processor_decomposition = decomp;
        self.processor_position = position;
    }

    fn all_reduce_sum_f64(&self, local: f64) -> f64 {
        let mut result = 0.0f64;
        self.world
            .all_reduce_into(&local, &mut result, SystemOperation::sum());
        result
    }

    fn all_reduce_min_f64(&self, local: f64) -> f64 {
        let mut result = 0.0f64;
        self.world
            .all_reduce_into(&local, &mut result, SystemOperation::min());
        result
    }

    fn barrier(&self) {
        self.world.barrier();
    }

    fn send_f64(&self, dest: i32, buf: &[f64]) {
        self.world.process_at_rank(dest).send(buf);
    }

    fn recv_f64(&self, source: i32) -> Vec<f64> {
        let (msg, _status) = self.world.process_at_rank(source).receive_vec::<f64>();
        msg
    }

    fn recv_f64_any(&self) -> Vec<f64> {
        let (msg, _status) = self.world.any_process().receive_vec::<f64>();
        msg
    }

    fn sendrecv_f64(&self, dest: i32, send_buf: &[f64], source: i32) -> Vec<f64> {
        let world = &self.world;
        mpi::request::scope(|scope| {
            let sreq = world.process_at_rank(dest).immediate_send(scope, send_buf);
            let (msg, _status) = world.process_at_rank(source).receive_vec::<f64>();
            sreq.wait();
            msg
        })
    }

    fn sendrecv_f64_into(&self, dest: i32, send_buf: &[f64], source: i32, recv_buf: &mut [f64]) {
        let world = &self.world;
        mpi::request::scope(|scope| {
            let sreq = world.process_at_rank(dest).immediate_send(scope, send_buf);
            world.process_at_rank(source).receive_into(recv_buf);
            sreq.wait();
        });
    }

    fn sendrecv_batch_f64_into(&self, ops: &mut [SendRecvOp<'_>]) {
        self.sendrecv_batch_overlap_f64_into(ops, &mut || {});
    }

    fn sendrecv_batch_overlap_f64_into(
        &self,
        ops: &mut [SendRecvOp<'_>],
        overlap: &mut dyn FnMut(),
    ) {
        let world = &self.world;
        let max_reqs = ops.len() * 2;
        mpi::request::multiple_scope(max_reqs, |scope, coll| {
            for op in ops.iter_mut() {
                let dest = op.dest;
                let source = op.source;
                let send_buf = op.send_buf;
                if source != -1 {
                    let rreq = world
                        .process_at_rank(source)
                        .immediate_receive_into(scope, &mut *op.recv_buf);
                    coll.add(rreq);
                }
                if dest != -1 {
                    let sreq = world.process_at_rank(dest).immediate_send(scope, send_buf);
                    coll.add(sreq);
                }
            }
            overlap();
            let mut completed = Vec::with_capacity(max_reqs);
            coll.wait_all(&mut completed);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_process_comm_rank_and_size() {
        let comm = SingleProcessComm::new();
        assert_eq!(comm.rank(), 0);
        assert_eq!(comm.size(), 1);
    }

    #[test]
    fn single_process_comm_reduce_identity() {
        let comm = SingleProcessComm::new();
        assert_eq!(comm.all_reduce_sum_f64(42.0), 42.0);
        assert_eq!(comm.all_reduce_min_f64(7.5), 7.5);
    }

    #[test]
    fn single_process_comm_set_grid() {
        let mut comm = SingleProcessComm::new();
        let decomp = [1, 1, 1];
        let pos = [0, 0, 0];
        comm.set_processor_grid(decomp, pos);
        assert_eq!(comm.processor_decomposition(), decomp);
        assert_eq!(comm.processor_position(), pos);
    }
}

// Re-spawns this test binary under `mpirun -np 4` (guarded by `CHILD_ENV`) to
// exercise multi-rank `sendrecv_batch_overlap_f64_into` against serial `sendrecv_f64_into`.
#[cfg(all(test, feature = "mpi_backend"))]
mod mpi_overlap_tests {
    use super::*;
    use std::process::Command;

    const CHILD_ENV: &str = "GRASS_MPI_OVERLAP_CHILD";
    const NRANKS: usize = 4;
    const NPER: usize = 17;
    const TAG_PLUS: u64 = 1;
    const TAG_MINUS: u64 = 2;

    fn payload(rank: i32, tag: u64, i: usize) -> f64 {
        let mut z = (rank as u64)
            .wrapping_mul(0x9E37_79B9_7F4A_7C15)
            .wrapping_add(tag.wrapping_mul(0xD1B5_4A32_D192_ED03))
            .wrapping_add(i as u64);
        z ^= z >> 30;
        z = z.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z ^= z >> 27;
        let frac = (z >> 11) as f64 / (1u64 << 53) as f64;
        (rank as f64) * 1000.0 + (tag as f64) * 10.0 + i as f64 + frac
    }

    fn bits_eq(a: &[f64], b: &[f64]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.to_bits() == y.to_bits())
    }

    fn run_body() {
        let world = get_mpi_world();
        let comm = MpiCommBackend::new(world);
        let rank = comm.rank();
        let size = comm.size();
        assert!(size >= 2, "overlap equivalence needs >=2 ranks, got {size}");

        let right = (rank + 1).rem_euclid(size);
        let left = (rank - 1).rem_euclid(size);

        let send_plus: Vec<f64> = (0..NPER).map(|i| payload(rank, TAG_PLUS, i)).collect();
        let send_minus: Vec<f64> = (0..NPER).map(|i| payload(rank, TAG_MINUS, i)).collect();

        let mut ref_from_left = vec![0.0f64; NPER];
        let mut ref_from_right = vec![0.0f64; NPER];
        comm.sendrecv_f64_into(right, &send_plus, left, &mut ref_from_left);
        comm.sendrecv_f64_into(left, &send_minus, right, &mut ref_from_right);

        let send_plus2: Vec<f64> = (0..NPER).map(|i| payload(rank, TAG_PLUS, i)).collect();
        let send_minus2: Vec<f64> = (0..NPER).map(|i| payload(rank, TAG_MINUS, i)).collect();
        assert!(
            bits_eq(&send_plus, &send_plus2) && bits_eq(&send_minus, &send_minus2),
            "rank {rank}: reseeded send buffers must be bit-identical to the originals"
        );

        let mut batch_from_left = vec![0.0f64; NPER];
        let mut batch_from_right = vec![0.0f64; NPER];

        let mut local_work = vec![0.0f64; 64];
        let mut overlap_ran = 0u32;
        {
            let mut ops = [
                SendRecvOp {
                    dest: right,
                    send_buf: &send_plus2,
                    source: left,
                    recv_buf: &mut batch_from_left,
                },
                SendRecvOp {
                    dest: left,
                    send_buf: &send_minus2,
                    source: right,
                    recv_buf: &mut batch_from_right,
                },
            ];
            let mut overlap = || {
                overlap_ran += 1;
                for (i, s) in local_work.iter_mut().enumerate() {
                    *s = (i as f64).mul_add(1.5, rank as f64);
                }
            };
            comm.sendrecv_batch_overlap_f64_into(&mut ops, &mut overlap);
        }

        assert_eq!(
            overlap_ran, 1,
            "rank {rank}: overlap closure must run exactly once"
        );
        for (i, s) in local_work.iter().enumerate() {
            assert_eq!(
                s.to_bits(),
                (i as f64).mul_add(1.5, rank as f64).to_bits(),
                "rank {rank}: overlap local work corrupted at index {i}"
            );
        }

        assert!(
            bits_eq(&send_plus2, &send_plus),
            "rank {rank}: send_plus scratch mutated during overlap"
        );
        assert!(
            bits_eq(&send_minus2, &send_minus),
            "rank {rank}: send_minus scratch mutated during overlap"
        );

        assert!(
            bits_eq(&batch_from_left, &ref_from_left),
            "rank {rank}: overlap recv(from left) != serial sendrecv_f64_into reference"
        );
        assert!(
            bits_eq(&batch_from_right, &ref_from_right),
            "rank {rank}: overlap recv(from right) != serial sendrecv_f64_into reference"
        );

        let expect_from_left: Vec<f64> = (0..NPER).map(|i| payload(left, TAG_PLUS, i)).collect();
        let expect_from_right: Vec<f64> = (0..NPER).map(|i| payload(right, TAG_MINUS, i)).collect();
        assert!(
            bits_eq(&batch_from_left, &expect_from_left),
            "rank {rank}: from-left buffer routed/corrupted (expected left rank's TAG_PLUS payload)"
        );
        assert!(
            bits_eq(&batch_from_right, &expect_from_right),
            "rank {rank}: from-right buffer routed/corrupted (expected right rank's TAG_MINUS payload)"
        );

        comm.barrier();
        if rank == 0 {
            eprintln!(
                "grass_mpi overlap-equivalence PASS: {size} ranks, {NPER} elems/swap \u{2014} \
                 overlap batch == serial sendrecv (bit-identical), scratch intact, overlap fired"
            );
        }
        drop(comm);
        finalize_mpi();
    }

    #[test]
    fn batch_overlap_matches_serial_across_ranks() {
        if std::env::var_os(CHILD_ENV).is_some() {
            run_body();
            return;
        }
        if Command::new("mpirun").arg("--version").output().is_err() {
            eprintln!(
                "SKIP batch_overlap_matches_serial_across_ranks: `mpirun` not found on PATH \
                 (multi-rank overlap-equivalence check not exercised)"
            );
            return;
        }
        let exe = std::env::current_exe().expect("locate current test binary");
        let status = Command::new("mpirun")
            .args(["--oversubscribe", "-np", &NRANKS.to_string()])
            .arg(&exe)
            .args([
                "--exact",
                "mpi_overlap_tests::batch_overlap_matches_serial_across_ranks",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(CHILD_ENV, "1")
            .status()
            .expect("spawn mpirun for multi-rank overlap-equivalence run");
        assert!(
            status.success(),
            "multi-rank overlap-equivalence run under mpirun failed: {status}"
        );
    }
}
