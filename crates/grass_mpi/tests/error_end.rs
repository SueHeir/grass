#![cfg(all(feature = "mpi_backend", target_os = "linux", target_env = "gnu"))]
//! After MPI has started, a process that ends with an error skips the exit handlers of C, in which
//! Open MPI 5 can hang `mpirun`. Its exit code and all output stay.

use std::io::Write;
use std::os::raw::c_int;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use grass_mpi::{finalize_mpi, get_mpi_world, CommBackend, MpiCommBackend};

const CHILD_ENV: &str = "GRASS_MPI_ERROR_END_CHILD";
const HANDLER: &str = "exit handler ran";
/// Ways to end, with the exit code.
const CASES: [(&str, i32); 5] = [
    ("panic", 101),
    ("exit", 3),
    ("finalized", 3),
    ("one", 3),
    ("normal", 0),
];

extern "C" {
    fn atexit(handler: extern "C" fn()) -> c_int;
}

extern "C" fn handler() {
    let _ = writeln!(std::io::stderr(), "{HANDLER}");
}

fn child(case: &str) {
    // Registered before MPI starts, like the handlers of the libraries that it loads.
    // SAFETY: `handler` is a function of this program and does not unwind.
    assert_eq!(unsafe { atexit(handler) }, 0);
    let comm = MpiCommBackend::new(get_mpi_world());
    comm.barrier();
    match case {
        "panic" => panic!("reason"),
        "exit" => {
            eprintln!("reason");
            std::process::exit(3);
        }
        "finalized" => {
            drop(comm);
            finalize_mpi();
            eprintln!("reason");
            std::process::exit(3);
        }
        "one" => {
            println!("before the error");
            if comm.rank() == comm.size() - 1 {
                // Without a newline it is still in the buffer.
                print!("reason");
                std::process::exit(3);
            }
            comm.barrier();
            unreachable!("the last rank never arrives");
        }
        "normal" => {
            println!("reason");
            drop(comm);
            finalize_mpi();
        }
        _ => unreachable!(),
    }
}

/// Exit code and output of `case` on `ranks` ranks, or `None` if `mpirun` hangs.
fn launch(case: &str, ranks: usize) -> Option<(Option<i32>, String)> {
    let name = format!("grass_end_{case}_{ranks}_{}", std::process::id());
    let log = std::env::temp_dir().join(name);
    let file = std::fs::File::create(&log).unwrap();
    let mut run = Command::new("mpirun")
        .args(["--oversubscribe", "-np", &ranks.to_string()])
        .arg(std::env::current_exe().unwrap())
        .args(["--exact", "only_an_error_skips_the_exit_handlers"])
        .args(["--nocapture", "--test-threads=1"])
        .env(CHILD_ENV, case)
        .stdin(Stdio::null())
        .stdout(file.try_clone().unwrap())
        .stderr(file)
        .spawn()
        .unwrap();
    let start = Instant::now();
    let status = loop {
        if let Some(status) = run.try_wait().unwrap() {
            break Some(status);
        }
        if start.elapsed() > Duration::from_secs(60) {
            run.kill().unwrap();
            run.wait().unwrap();
            break None;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let output = String::from_utf8_lossy(&std::fs::read(&log).unwrap()).into_owned();
    std::fs::remove_file(&log).unwrap();
    status.map(|status| (status.code(), output))
}

fn no_mpirun() -> bool {
    let missing = Command::new("mpirun").arg("--version").output().is_err();
    if missing {
        eprintln!("SKIP the end of several ranks: `mpirun` not found");
    }
    missing
}

#[test]
fn only_an_error_skips_the_exit_handlers() {
    if let Ok(case) = std::env::var(CHILD_ENV) {
        return child(&case);
    }
    if no_mpirun() {
        return;
    }
    for (case, code) in CASES {
        for ranks in [1, 2, 4] {
            // `mpirun` still hangs in about 1 of 1000 starts.
            let (status, output) = launch(case, ranks)
                .or_else(|| launch(case, ranks))
                .unwrap_or_else(|| panic!("{case} on {ranks} ranks hung twice"));
            let place = format!("{case} on {ranks} ranks: {output}");
            assert_eq!(status, Some(code), "{place}");
            assert!(output.contains("reason"), "{place}");
            let handlers = output.matches(HANDLER).count();
            assert_eq!(handlers, if code == 0 { ranks } else { 0 }, "{place}");
            if case == "one" {
                let lines = output.matches("before the error").count();
                assert_eq!(lines, ranks, "{place}");
            }
        }
    }
}

/// Without the handler, 3 to 6 of 100 starts hung.
#[test]
#[ignore = "a measurement of several minutes: cargo test -p grass_mpi --test error_end -- --ignored --nocapture"]
fn rate_of_hangs_on_four_ranks() {
    const STARTS: usize = 100;
    for (case, _) in &CASES[..3] {
        let hangs = (0..STARTS).filter(|_| launch(case, 4).is_none()).count();
        println!("{case}: {hangs} of {STARTS} starts hung");
        assert!(hangs <= 2, "{case}: {hangs} of {STARTS} starts hung");
    }
}
