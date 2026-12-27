//! How both programs start: from C's `main`, not from the standard library's.
//!
//! The library's start reads and scans `/proc/self/maps` to know the main
//! thread's stack, and gives every thread a second one, so that a stack
//! overflow is worded where the kernel only ends the process. That was a
//! tenth of the time it takes to start one of these programs and end it, and
//! a build does so once a step and once a compile.

use std::panic::{catch_unwind, UnwindSafe};

/// Runs `main` as the program and ends the process: 0 where it says it did
/// what it was asked, 1 where not, 101 after a panic, as the library has it.
pub fn run(main: impl FnOnce() -> bool + UnwindSafe) -> ! {
    // The rest of what the library's start does. No file the program opens is
    // to be taken for its output, and a reader that left is an error to
    // handle, not the end of the process.
    // SAFETY: plain calls, made before there is a second thread.
    unsafe {
        for fd in 0..3 {
            if libc::fcntl(fd, libc::F_GETFD) == -1 {
                libc::open(c"/dev/null".as_ptr(), libc::O_RDWR);
            }
        }
        libc::signal(libc::SIGPIPE, libc::SIG_IGN);
    }
    let code = match catch_unwind(main) {
        Ok(done) => i32::from(!done),
        Err(_) => 101,
    };
    // Writes what is left in stdout's buffer, as a return to C would not.
    std::process::exit(code)
}

/// Makes `$main` the program. The crate is `no_main` under the same condition:
/// elsewhere the library has the arguments only from its own start.
#[macro_export]
macro_rules! start {
    ($main:expr) => {
        #[cfg(all(not(test), target_os = "linux", target_env = "gnu"))]
        #[no_mangle]
        extern "C" fn main() -> std::ffi::c_int {
            $crate::start::run($main)
        }
        #[cfg(not(all(not(test), target_os = "linux", target_env = "gnu")))]
        fn main() {
            $crate::start::run($main)
        }
    };
}
