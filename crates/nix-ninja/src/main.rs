#![cfg_attr(all(not(test), target_os = "linux", target_env = "gnu"), no_main)]

use nix_builder_rpc_client::eprintln;
use nix_ninja::cli;
use std::os::unix::process::CommandExt as _;
use std::process::Command;

nix_ninja_task::start!(run);

/// Returning `Result` from `main` hands the error to Rust's own reporter,
/// which prints `Error:` and an unprefixed `Caused by:` chain. Every other
/// line this binary writes carries a `nix-ninja:` prefix so a consumer can
/// recover its output from an interleaved build log by grepping for it, and
/// the failure path was the one place that broke the contract: a round
/// reporting zero `nix-ninja: FAILED` had four failed tasks in it, each
/// announced by a line the grep could not match.
///
/// The token is ABORTED rather than FAILED, and the distinction is a
/// counting one: `FAILED` is emitted once per failed edge by the scheduler,
/// and a consumer counts those to size a round's damage. An invocation that
/// dies is one event about the whole run, so reusing the token would add one
/// phantom task per failing package to every such count.
///
/// Every line of the chain is prefixed rather than folded into one with
/// `{:#}`, because the cause chain is what names the failing operation and a
/// single line long enough to hold it is the length that gets spliced when
/// many drivers share one fd.
fn run() -> bool {
    grow_heaps_in_steps();
    let run = hand_off_test_suite().and_then(|()| cli::run());
    let report = cli::report_pass();
    let run = run.and(report);
    match run {
        Ok(()) => true,
        Err(err) => {
            eprintln!("nix-ninja: ABORTED: {err}");
            for cause in err.chain().skip(1) {
                eprintln!("nix-ninja:   caused by: {cause}");
            }
            false
        }
    }
}

/// Has malloc extend a heap by megabytes. A thread's heap grew by the page: a
/// compile that reaches 800 headers asked the kernel for 1,300 pages one at a
/// time, and touched each as a page of its own.
///
/// To set one of the three ends malloc's own raising of the other two, so they
/// are set where it takes them to at most.
fn grow_heaps_in_steps() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    for (what, bytes) in [
        (libc::M_TOP_PAD, 16 << 20),
        (libc::M_MMAP_THRESHOLD, 32 << 20),
        (libc::M_TRIM_THRESHOLD, 64 << 20),
    ] {
        // SAFETY: sets a number, before there is a second thread. One that is
        // refused leaves malloc as it was.
        unsafe { libc::mallopt(what, bytes) };
    }
    // What the heap grows by next begins a little before a multiple of 2 MiB.
    // A small compile then takes single pages, and one that goes past them is
    // given 2 MiB at once, which takes as long as some hundred of those.
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: moves the end of the heap up, which malloc allows for. Where it
    // does not move, the heap goes on from where it is.
    unsafe {
        const HUGE: usize = 2 << 20;
        const SINGLE: usize = 256 << 10;
        let end = libc::sbrk(0) as usize;
        let begin = (end + SINGLE).next_multiple_of(HUGE) - SINGLE;
        libc::sbrk((begin - end) as libc::intptr_t);
    }
}

/// Replaces this process with real ninja, arguments unchanged, when the build is a
/// test suite's own (`cli::test_suite_real_ninja`); returns only when it is
/// not, or with the reason the exec failed.
fn hand_off_test_suite() -> anyhow::Result<()> {
    let Some(real) = cli::test_suite_real_ninja(|k| std::env::var_os(k))? else {
        return Ok(());
    };
    eprintln!(
        "nix-ninja: PYTEST_CURRENT_TEST is set, a test suite's own build: handing it to {}",
        real.display()
    );
    let err = Command::new(&real)
        .args(std::env::args_os().skip(1))
        .env(cli::HANDED_OFF_VAR, "1")
        .exec();
    Err(anyhow::anyhow!("exec {}: {err}", real.display()))
}
