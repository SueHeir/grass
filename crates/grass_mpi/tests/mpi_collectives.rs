//! Collective-operation tests for [`MpiCommBackend`].
//!
//! All MPI calls run sequentially in a single `#[test]` function so the
//! single-threaded MPI contract holds under `cargo test`.
#![cfg(feature = "mpi_backend")]

use grass_mpi::{finalize_mpi, get_mpi_world, CommBackend, MpiCommBackend};

#[test]
fn mpi_backend_collectives() {
    let world = get_mpi_world();
    let backend = MpiCommBackend::new(world);

    let rank = backend.rank();
    let size = backend.size();
    assert!(size >= 1, "communicator size must be positive, got {size}");
    assert!(
        rank >= 0 && rank < size,
        "rank {rank} out of range for size {size}"
    );

    let n = size as f64;

    let sum = backend.all_reduce_sum_f64((rank + 1) as f64);
    let expected_sum = n * (n + 1.0) / 2.0;
    assert_eq!(
        sum, expected_sum,
        "all_reduce_sum_f64: expected {expected_sum}, got {sum}"
    );

    let count = backend.all_reduce_sum_f64(1.0);
    assert_eq!(count, n, "all_reduce_sum_f64 of ones should equal size");

    let min = backend.all_reduce_min_f64((rank + 1) as f64);
    assert_eq!(min, 1.0, "all_reduce_min_f64: expected 1.0, got {min}");

    let sentinel = if rank == size - 1 { -3.0 } else { 1.0e9 };
    let min2 = backend.all_reduce_min_f64(sentinel);
    assert_eq!(
        min2, -3.0,
        "all_reduce_min_f64 should surface the last rank's value"
    );

    backend.barrier();

    let post_barrier = backend.all_reduce_sum_f64(2.0);
    assert_eq!(post_barrier, 2.0 * n, "reduction after barrier");

    drop(backend);
    finalize_mpi();
}
