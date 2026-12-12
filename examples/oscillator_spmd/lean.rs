use super::*;
use grass_mpi::{CommBackend, MpiCommBackend};
use grass_multi::{CouplingEpoch, EntityId, RoutedPayload};
use grass_scheduler::Scheduler;
use oscillator_demo::{
    integrate, OscillatorParameters, OscillatorSchedule, OscillatorState, PeerPosition,
};
use std::{collections::BTreeMap, env, process::Command};

const CASE: &str = "GRASS_OSCILLATOR_CASE";
const TRACE: &str = "GRASS_OSCILLATOR_TRACE";
const STEPS: usize = 40;
type Sample = [u64; 3];

fn bits(state: OscillatorState, peer: f64) -> Sample {
    [state.x, state.v, peer].map(f64::to_bits)
}

fn expected(role: &str) -> Vec<Vec<Sample>> {
    let trace = env::var(TRACE).unwrap();
    let rows: BTreeMap<_, _> = trace
        .split_terminator('~')
        .map(|line| line.split_once('|').unwrap())
        .collect();
    assert_eq!(rows.len(), 2 * (STEPS + 1));
    (0..=STEPS)
        .map(|step| {
            rows[format!("{role}:{step}").as_str()]
                .split(';')
                .map(|record| {
                    let fields: Vec<u64> = record.split(',').map(|v| v.parse().unwrap()).collect();
                    assert!(fields.iter().all(|&v| f64::from_bits(v).is_finite()));
                    fields.try_into().unwrap()
                })
                .collect()
        })
        .collect()
}

fn pair(launch: RoleLaunch) {
    let role = launch.role().to_owned();
    let (_, trace) = run_role(launch);
    let reference = expected(&role);
    assert_eq!(trace.len(), STEPS);
    for (i, side) in trace.iter().enumerate() {
        assert_eq!(
            [bits(side.state, side.mirrored_peer.0)].as_slice(),
            reference[i + 1],
            "{role} step {}",
            i + 1
        );
    }
    println!("verified:{role}:0");
}

fn member([x, v, peer]: Sample) -> Scheduler {
    let mut s = Scheduler::default();
    s.add_resource(OscillatorState {
        x: f64::from_bits(x),
        v: f64::from_bits(v),
    });
    s.add_resource(PeerPosition(f64::from_bits(peer)));
    s.add_resource(OscillatorParameters {
        stiffness: 1.0,
        damping: 0.0,
        coupling_stiffness: 0.2,
        mass: 1.0,
        dt: 0.0025,
    });
    s.add_update_system(integrate, OscillatorSchedule::Integrate);
    s.organize_systems();
    s
}

fn sum(xs: impl Iterator<Item = f64>) -> f64 {
    xs.reduce(|a, b| a + b).unwrap_or(0.0)
}

fn ensemble(launch: RoleLaunch) {
    let role = launch.role().to_owned();
    let reference = expected(&role);
    let other = expected(if role == "a" { "b" } else { "a" });
    let route = launch.into_routed_exchange();
    let (rank, size) = route.role_position();
    let comm = (size > 1).then(|| MpiCommBackend::new(grass_mpi::get_mpi_world()));
    let n = if role == "a" { 3 } else { 5 };
    assert!(reference.iter().all(|row| row.len() == n));
    let shard = n * rank as usize / size as usize..n * (rank + 1) as usize / size as usize;
    let mut solvers: Vec<_> = reference[0][shard.clone()]
        .iter()
        .copied()
        .map(member)
        .collect();
    let mut observed = Vec::new();
    let mut inputs = Vec::new();
    let mut cancellation = false;
    for step in 1..=STEPS {
        let sent: Vec<_> = solvers
            .iter_mut()
            .map(|s| {
                s.run();
                let x = s.get_resource_ref::<OscillatorState>().unwrap().x;
                RoutedPayload::new(0, EntityId(0), x.to_le_bytes().to_vec())
            })
            .collect();
        let records = route.exchange(CouplingEpoch(step as u64), &sent).unwrap();
        let peer = if rank == 0 {
            let positions: Vec<_> = records
                .iter()
                .map(|r| {
                    (
                        r.source,
                        u64::from_le_bytes(r.payload.as_slice().try_into().unwrap()),
                    )
                })
                .collect();
            let total = sum(positions.iter().map(|&(_, x)| f64::from_bits(x)));
            if role == "b" && route.peer_size() == 2 && step == 1 {
                let grouped = sum(positions
                    .chunk_by(|a, b| a.0 == b.0)
                    .map(|chunk| sum(chunk.iter().map(|&(_, x)| f64::from_bits(x)))));
                cancellation = grouped.to_bits() != total.to_bits();
            }
            inputs.push(positions);
            if let Some(c) = &comm {
                for dst in 1..size {
                    c.send_f64(dst, &[total]);
                }
            }
            total
        } else {
            assert!(records.is_empty());
            comm.as_ref().unwrap().recv_f64(0)[0]
        };
        let states: Vec<_> = solvers
            .iter()
            .map(|s| {
                s.get_resource_mut::<PeerPosition>().unwrap().0 = peer;
                bits(*s.get_resource_ref::<OscillatorState>().unwrap(), peer)
            })
            .collect();
        observed.push(states);
    }
    let ranks = route.peer_size() as usize;
    for (i, positions) in inputs.iter().enumerate() {
        let xs = &other[i + 1];
        let ordered: Vec<_> = (0..ranks)
            .flat_map(|src| {
                xs[xs.len() * src / ranks..xs.len() * (src + 1) / ranks]
                    .iter()
                    .map(move |x| (src as i32, x[0]))
            })
            .collect();
        assert_eq!(
            *positions,
            ordered,
            "{role} reduction inputs step {}",
            i + 1
        );
    }
    for (i, actual) in observed.iter().enumerate() {
        assert_eq!(
            *actual,
            reference[i + 1][shard.clone()],
            "{role} rank {rank} step {}",
            i + 1
        );
    }
    if role == "b" && rank == 0 && route.peer_size() == 2 {
        assert!(
            cancellation,
            "the fixture must distinguish rank partial sums"
        );
    }
    println!("verified:{role}:{rank}");
}

fn child(case: &str) {
    let (kind, counts) = case.split_once(':').unwrap();
    let (a, b) = counts.split_once(':').unwrap();
    let local = a == "0";
    let config = if local {
        include_str!("local.toml").to_owned()
    } else {
        let mut doc = include_str!("split.toml").parse::<toml::Table>().unwrap();
        for (i, count) in [a, b].into_iter().enumerate() {
            doc["topology"]["role"][i]["ranks"] = toml::Value::Integer(count.parse().unwrap());
        }
        toml::to_string(&doc).unwrap()
    };
    let runner = CoupledPairRunner::from_source(&config).unwrap();
    let run = if kind == "pair" { pair } else { ensemble };
    let result = runner.run(run, run).unwrap();
    assert_eq!(matches!(result, PairRun::Local { .. }), local);
}

#[test]
#[ignore = "requires a built Lean project and Open MPI"]
fn placement_matches_lean() {
    if let Ok(case) = env::var(CASE) {
        return child(&case);
    }
    let oracle = Command::new("lake")
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/proof"))
        .args(["env", "lean", "--run", "OscillatorCases.lean"])
        .output()
        .unwrap();
    assert!(
        oracle.status.success(),
        "{}{}",
        String::from_utf8_lossy(&oracle.stdout),
        String::from_utf8_lossy(&oracle.stderr)
    );
    let rows = String::from_utf8(oracle.stdout).unwrap();
    assert_eq!(rows.lines().count(), 4 * (STEPS + 1));
    for (kind, a, b) in [
        ("pair", 0, 0),
        ("pair", 1, 1),
        ("ensemble", 0, 0),
        ("ensemble", 2, 3),
        ("ensemble", 4, 2),
    ] {
        let case = format!("{kind}:{a}:{b}");
        let trace = rows
            .lines()
            .filter_map(|line| line.strip_prefix(&format!("{kind}:")))
            .collect::<Vec<_>>()
            .join("~");
        let exe = env::current_exe().unwrap();
        let mut cmd = if a == 0 {
            Command::new(exe)
        } else {
            let mut mpi = Command::new("mpirun");
            mpi.args([
                "--timeout",
                "20",
                "--oversubscribe",
                "-np",
                &(a + b).to_string(),
            ])
            .arg(exe);
            mpi
        };
        let output = cmd
            .args([
                "--exact",
                "lean::placement_matches_lean",
                "--ignored",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(CASE, &case)
            .env(TRACE, trace)
            .env("OMPI_MCA_btl", "self,vader")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success(),
            "{case}: {}\n{stdout}\n{}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
        for (role, count) in [("a", a), ("b", b)] {
            for rank in 0..count.max(1) {
                assert!(
                    stdout.contains(&format!("verified:{role}:{rank}")),
                    "{case}: {stdout}"
                );
            }
        }
    }
}
