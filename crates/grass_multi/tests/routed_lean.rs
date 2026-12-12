#![cfg(feature = "mpi")]

use grass_multi::{CoupledPairRunner, CouplingEpoch, EntityId, RoleLaunch, RoutedPayload};
use std::{collections::BTreeSet, env, process::Command, thread, time::Duration};

const FIXTURE: &str = "GRASS_LEAN_ROUTES";
const CONFIG: &str = r#"
[topology]
mode = "split"
[[topology.role]]
name = "left"
ranks = 2
[[topology.role]]
name = "right"
ranks = 3
"#;

fn records(s: &str) -> Vec<(i32, EntityId, Vec<u8>)> {
    s.split_terminator(';')
        .map(|row| {
            let mut fields = row.split(',');
            let rank = fields.next().unwrap().parse().unwrap();
            let id = EntityId(fields.next().unwrap().parse().unwrap());
            let byte = fields.next().unwrap().parse().unwrap();
            let len = fields.next().unwrap().parse().unwrap();
            assert!(fields.next().is_none());
            (rank, id, vec![byte; len])
        })
        .collect()
}

fn run_rank(launch: RoleLaunch) {
    let side = usize::from(launch.role() == "right");
    let exchange = launch.into_routed_exchange();
    let (rank, size) = exchange.role_position();
    assert_eq!(size, 2 + side as i32);
    let fixture = env::var(FIXTURE).unwrap().replace('~', "\n");
    let cases: Vec<_> = (0..7)
        .map(|case| {
            let key = format!("{case}:{side}:{rank}|");
            let (sent, expected) = fixture
                .lines()
                .find_map(|line| line.strip_prefix(&key))
                .unwrap()
                .split_once('|')
                .unwrap();
            let out: Vec<_> = records(sent)
                .into_iter()
                .map(|(dst, id, bytes)| RoutedPayload::new(dst, id, bytes))
                .collect();
            (out, records(expected))
        })
        .collect();
    let mut first_mismatch = None;
    for round in 0..1027 {
        let case = match round {
            0..=6 => round,
            1026 => 0,
            _ => 2 + round % 5,
        };
        if case == 1 && side == 0 && rank == 1 {
            thread::sleep(Duration::from_millis(75));
        }
        let (sent, expected) = &cases[case];
        let got = exchange
            .exchange(CouplingEpoch(7000 + 3 * round as u64), sent)
            .unwrap();
        let actual: Vec<_> = got
            .into_iter()
            .map(|r| (r.source, r.entity_id, r.payload))
            .collect();
        if actual != *expected {
            first_mismatch.get_or_insert((round, case));
        }
    }
    if let Some((round, case)) = first_mismatch {
        panic!("delivery mismatch: side {side} rank {rank} round {round} case {case}");
    }
    println!("verified:{side}:{rank}");
}

#[test]
#[ignore = "requires a built Lean project and five Open MPI ranks"]
fn sparse_delivery_matches_lean() {
    if env::var_os(FIXTURE).is_some() {
        CoupledPairRunner::from_source(CONFIG)
            .and_then(|runner| runner.run(run_rank, run_rank))
            .unwrap();
        return;
    }
    let oracle = Command::new("lake")
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../proof"))
        .args(["env", "lean", "--run", "RoutedCases.lean"])
        .output()
        .unwrap();
    assert!(
        oracle.status.success(),
        "{}{}",
        String::from_utf8_lossy(&oracle.stdout),
        String::from_utf8_lossy(&oracle.stderr)
    );
    let rows = String::from_utf8(oracle.stdout).unwrap();
    let keys: BTreeSet<_> = rows
        .lines()
        .map(|row| row.split_once('|').unwrap().0)
        .collect();
    assert_eq!(rows.lines().count(), 35);
    assert_eq!(keys.len(), 35);
    let output = Command::new("mpirun")
        .args(["--timeout", "15", "--oversubscribe", "-np", "5"])
        .arg(env::current_exe().unwrap())
        .args([
            "--exact",
            "sparse_delivery_matches_lean",
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(FIXTURE, rows.replace('\n', "~"))
        .env("OMPI_MCA_btl", "self,vader")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "{}\n{stdout}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    for side in 0..2 {
        for rank in 0..2 + side {
            assert!(
                stdout.contains(&format!("verified:{side}:{rank}")),
                "{stdout}"
            );
        }
    }
}
