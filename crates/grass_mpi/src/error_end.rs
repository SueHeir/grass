//! A process that ends with an error leaves without the exit handlers of the MPI library.

/// Makes a later end of this process with an error code immediate.
///
/// Every panic in `main` and every `std::process::exit` with an error runs the exit handlers of
/// C. In Open MPI 5 `mpirun` then sometimes never ends, although all of its ranks have: in 3 to 6
/// of 100 starts on four ranks, whether MPI was finalized before or not. A job would hold its
/// processors until its time limit. Without those handlers it was 1 of 1000 starts.
///
/// The exit code and the output stay, and `mpirun` ends the other ranks as before. A normal end,
/// and one by a signal such as `panic = "abort"`, are not touched. `MPI_Abort` is not better: it
/// hangs about as rarely, but sometimes loses output that other ranks have already written.
///
/// Only with the C library of GNU, whose handlers are told the exit code; elsewhere this does
/// nothing. Call it after `MPI_Init`, because the last handler registered runs first.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
pub(crate) fn skip_exit_handlers() {
    use std::os::raw::{c_int, c_void};

    extern "C" {
        fn on_exit(handler: extern "C" fn(c_int, *mut c_void), argument: *mut c_void) -> c_int;
        fn fflush(stream: *mut c_void) -> c_int;
        fn _exit(status: c_int) -> !;
    }

    extern "C" fn handler(status: c_int, _: *mut c_void) {
        // The system keeps only the last eight bits of the code.
        if status & 0xff != 0 {
            // SAFETY: a null stream flushes all output of C libraries; `_exit` has no conditions.
            // Rust has flushed its own output before the handlers run.
            unsafe {
                fflush(std::ptr::null_mut());
                _exit(status);
            }
        }
    }

    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        // SAFETY: `handler` is a function of this program, does not unwind and ignores its argument.
        // If the registration fails, the process ends as it did without it.
        unsafe {
            on_exit(handler, std::ptr::null_mut());
        }
    });
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
pub(crate) fn skip_exit_handlers() {}
