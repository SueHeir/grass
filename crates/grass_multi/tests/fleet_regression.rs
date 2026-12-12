#![cfg(feature = "mpi")]

use grass_mpi::{CommBackend, MpiCommBackend};
use grass_multi::{CoupledPairRunner, CouplingEpoch, EntityId, RoleLaunch, RoutedPayload};
use std::process::Command;

const CHILD_ENV: &str = "GRASS_FLEET_EMPTY_EPOCH_CHILD";
const CONFIG: &str = r#"
    [topology]
    mode = "split"
    [[topology.role]]
    name = "left"
    ranks = 1
    [[topology.role]]
    name = "right"
    ranks = 1
"#;

fn check_rounds(launch: RoleLaunch) {
    let left = launch.role() == "left";
    let exchange = launch.into_routed_exchange();
    let world = MpiCommBackend::new(grass_mpi::get_mpi_world_raw());
    let epoch = CouplingEpoch(if left { 4 } else { 5 });
    let result = exchange.exchange(epoch, &[]);
    let rejected = world.all_reduce_sum_f64(if result.is_err() { 1.0 } else { 0.0 });
    assert_eq!(
        rejected, 2.0,
        "both ranks must reject empty epochs 4 vs 5; local {epoch:?}: {result:?}"
    );

    let sent = if left {
        vec![RoutedPayload::new(0, EntityId(17), vec![6, 7])]
    } else {
        vec![]
    };
    let received = exchange.exchange(CouplingEpoch(6), &sent).unwrap();
    if left {
        assert!(received.is_empty());
    } else {
        assert_eq!(received.len(), 1);
        assert_eq!(received[0].source, 0);
        assert_eq!(received[0].entity_id, EntityId(17));
        assert_eq!(received[0].payload, [6, 7]);
    }
}

#[test]
fn fleet_regression_empty_epoch_mismatch() {
    if std::env::var_os(CHILD_ENV).is_some() {
        CoupledPairRunner::from_source(CONFIG)
            .and_then(|runner| runner.run(check_rounds, check_rounds))
            .expect("run empty epoch campaign");
        return;
    }
    let status = Command::new("mpirun")
        .args(["--timeout", "30", "--oversubscribe", "-np", "2"])
        .arg(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "fleet_regression_empty_epoch_mismatch",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(CHILD_ENV, "1")
        .env("OMPI_MCA_btl", "self,vader")
        .status()
        .expect("launch two MPI ranks");
    assert!(status.success(), "empty epoch campaign failed: {status}");
}
