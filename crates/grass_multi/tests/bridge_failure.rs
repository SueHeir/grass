#![cfg(feature = "mpi")]

use grass_multi::{MpiRoleExchange, RoleExchange, RoleExchangeError};
use mpi::collective::SystemOperation;
use mpi::traits::*;
use std::process::Command;

const CHILD: &str = "GRASS_BRIDGE_FAILURE_CHILD";
const PEER: i32 = 3;

fn cases() -> Vec<(Vec<u8>, &'static str, bool)> {
    let frame = |length: u64, bytes: &[u8]| {
        [1_u64.to_le_bytes().as_slice(), &length.to_le_bytes(), bytes].concat()
    };
    vec![
        (frame(2, &[7, 9]), "ok [[7, 9]]", false),
        (frame(2, &[7]), "malformed", true),
        (vec![], "malformed", true),
        (vec![1; 7], "malformed", true),
        (1_u64.to_le_bytes().to_vec(), "malformed", true),
        (frame(u64::MAX, &[]), "malformed", true),
        (frame(0, &[7]), "malformed", true),
        (0_u64.to_le_bytes().to_vec(), "count 1 0", true),
        (2_u64.to_le_bytes().to_vec(), "count 1 2", true),
        (frame(0, &[]), "ok [[]]", false),
    ]
}

fn run_rank() {
    let world = grass_mpi::get_mpi_world_raw();
    assert_eq!(world.size(), PEER + 1);
    let rank = world.rank();
    grass_mpi::init_app_color(i32::from(rank == PEER));
    if rank == PEER {
        let coupling = world.duplicate();
        let root = coupling.process_at_rank(0);
        for (frame, _, _) in cases() {
            root.receive_vec::<u8>();
            root.send(&frame);
            let mut failed = 0_u8;
            coupling.all_reduce_into(&0_u8, &mut failed, SystemOperation::max());
            world.process_at_rank(0).send(&failed);
        }
    } else {
        let bridge = MpiRoleExchange::new(PEER, 1);
        for (round, _) in cases().iter().enumerate() {
            let result = bridge.exchange(&[rank as u8]);
            eprintln!("rank {rank} round {round} entering agreement with {result:?}");
            let failed = bridge.agree_failure(result.is_err());
            let outcome = match result {
                Ok(shards) => format!("ok {shards:?}"),
                Err(RoleExchangeError::MalformedFrame) => "malformed".into(),
                Err(RoleExchangeError::ShardCount { expected, actual }) => {
                    format!("count {expected} {actual}")
                }
            };
            let observation = format!("{outcome}:{failed}");
            if rank == 0 {
                let mut row = vec![observation];
                for source in 1..PEER {
                    let (bytes, _) = world.process_at_rank(source).receive_vec::<u8>();
                    row.push(String::from_utf8(bytes).unwrap());
                }
                let (peer, _) = world.process_at_rank(PEER).receive::<u8>();
                println!("\nbridge {}|{}", row.join("|"), peer != 0);
            } else {
                world.process_at_rank(0).send(observation.as_bytes());
            }
        }
    }
}

fn observations() -> Vec<String> {
    let output = Command::new("mpirun")
        .args([
            "--timeout",
            "15",
            "--oversubscribe",
            "-np",
            &(PEER + 1).to_string(),
        ])
        .arg(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "bridge_forwards_before_decode",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(CHILD, "1")
        .env("OMPI_MCA_btl", "self,vader")
        .output()
        .expect("run bounded MPI root bridge");
    assert!(
        output.status.success(),
        "MPI bridge failed ({}):\n{}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let rows: Vec<_> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .filter_map(|line| line.strip_prefix("bridge ").map(str::to_owned))
        .collect();
    assert_eq!(rows.len(), cases().len());
    rows
}

#[test]
fn bridge_forwards_before_decode() {
    if std::env::var_os(CHILD).is_some() {
        run_rank();
        grass_mpi::finalize_mpi();
        return;
    }
    for (observed, (_, outcome, failed)) in observations().iter().zip(cases()) {
        let role = vec![format!("{outcome}:{failed}"); PEER as usize].join("|");
        assert_eq!(observed, &format!("{role}|{failed}"));
    }
}

#[test]
#[ignore = "requires lake build GrassProof.BridgeFailure in proof/; run by Lean CI"]
fn bridge_matches_lean() {
    let oracle = Command::new("lake")
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../proof"))
        .args(["env", "lean", "--run", "BridgeCases.lean"])
        .output()
        .expect("run Lean root bridge model");
    assert!(
        oracle.status.success(),
        "{}{}",
        String::from_utf8_lossy(&oracle.stdout),
        String::from_utf8_lossy(&oracle.stderr)
    );
    let expected = String::from_utf8(oracle.stdout).unwrap();
    let actual: Vec<_> = cases()
        .into_iter()
        .zip(observations())
        .map(|((frame, _, _), row)| format!("{frame:?} => {row}"))
        .collect();
    assert_eq!(actual, expected.lines().collect::<Vec<_>>());
}
