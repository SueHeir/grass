#![cfg(feature = "mpi")]
//! Ranks with a run configuration that `App::prepare` refuses all stop, and none waits for another.

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use grass_app::prelude::*;
use grass_io::{Config, RunPlugin};
use grass_mpi::{get_mpi_world, CommBackend, MpiCommBackend};

const CHILD_ENV: &str = "GRASS_PREPARE_REFUSAL_CHILD";
const TWO_STAGES: &str = "[[run]]\nsteps = 1\n[[run]]\nsteps = 1";
const REASON: &str = "has 2 [[run]] stages";

/// An app whose setup waits for every rank.
fn app(stages: &str) -> App {
    let mut app = App::new();
    app.add_resource(Config::from_str(stages));
    app.add_plugins(RunPlugin);
    app.add_setup_system(
        || MpiCommBackend::new(get_mpi_world()).barrier(),
        ScheduleSetupSet::Setup,
    );
    app
}

fn child(case: &str) {
    let comm = MpiCommBackend::new(get_mpi_world());
    let launched = std::env::var("OMPI_COMM_WORLD_SIZE").unwrap();
    assert_eq!(comm.size().to_string(), launched);
    match case {
        "all" => {
            let error = app(TWO_STAGES).try_prepare().err().unwrap().to_string();
            assert!(error.contains(REASON), "{error}");
            // Every rank is still here and can talk to the others.
            assert_eq!(comm.all_reduce_sum_f64(1.0), f64::from(comm.size()));
            app("[run]\nsteps = 1").prepare();
        }
        "one" => {
            let refused = comm.rank() == comm.size() - 1;
            app(if refused { TWO_STAGES } else { "" }).prepare();
            unreachable!("rank {} passed a setup that waits for all", comm.rank());
        }
        _ => unreachable!(),
    }
    drop(comm);
    grass_mpi::finalize_mpi();
}

/// Output and success of `case` on `ranks` ranks; fails if it does not end.
fn launch(test: &str, case: &str, ranks: usize) -> (bool, String) {
    let log = std::env::temp_dir().join(format!("grass_{case}_{ranks}_{}", std::process::id()));
    let file = std::fs::File::create(&log).unwrap();
    let mut run = Command::new("mpirun")
        .args(["--oversubscribe", "-np", &ranks.to_string()])
        .arg(std::env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture", "--test-threads=1"])
        .env(CHILD_ENV, case)
        .stdout(Stdio::from(file.try_clone().unwrap()))
        .stderr(Stdio::from(file))
        .spawn()
        .unwrap();
    let start = Instant::now();
    let status = loop {
        if let Some(status) = run.try_wait().unwrap() {
            break status;
        }
        if start.elapsed() > Duration::from_secs(60) {
            run.kill().unwrap();
            run.wait().unwrap();
            panic!("{case} on {ranks} ranks did not end");
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let output = std::fs::read_to_string(&log).unwrap();
    std::fs::remove_file(&log).unwrap();
    (status.success(), output)
}

fn no_mpirun() -> bool {
    let missing = Command::new("mpirun").arg("--version").output().is_err();
    if missing {
        eprintln!("SKIP refusal on several ranks: `mpirun` not found");
    }
    missing
}

#[test]
fn every_rank_is_refused_before_any_communication() {
    if let Ok(case) = std::env::var(CHILD_ENV) {
        return child(&case);
    }
    if no_mpirun() {
        return;
    }
    for ranks in [1, 2, 4] {
        let test = "every_rank_is_refused_before_any_communication";
        let (success, output) = launch(test, "all", ranks);
        assert!(success, "{ranks} ranks: {output}");
    }
}

#[test]
fn one_refused_rank_ends_the_others() {
    if let Ok(case) = std::env::var(CHILD_ENV) {
        return child(&case);
    }
    if no_mpirun() {
        return;
    }
    for ranks in [2, 4] {
        let (success, output) = launch("one_refused_rank_ends_the_others", "one", ranks);
        assert!(
            !success && output.contains(REASON),
            "{ranks} ranks: {output}"
        );
    }
}
