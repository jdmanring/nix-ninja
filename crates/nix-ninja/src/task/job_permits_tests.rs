use super::{
    admission_weight, budget_for_load, budget_for_memory, capped_available_gib,
    cgroup_available_bytes, cgroup_max_mib, cgroup_oom_kills, wait_child_watched_with, JobPermits,
    OUT_ENV_LOCK,
};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// A WEDGED CHILD IS KILLED AND A WORKING ONE IS NOT.
///
/// The negative control is the working half: without it, a watchdog that
/// killed everything immediately would pass, and a local edge that
/// legitimately runs for hours is the common case (qtwebengine's nested
/// ninja is the whole build).
#[test]
fn a_stalled_local_edge_is_killed_and_a_working_one_is_not() {
    let bail = std::time::Duration::from_millis(300);
    let tick = std::time::Duration::from_millis(50);

    // Wedged: sleeps, so its subtree CPU never moves.
    let mut idle = std::process::Command::new("sh")
        .arg("-c")
        .arg("sleep 30")
        .spawn()
        .expect("spawn the wedged fixture");
    let id = idle.id();
    let out = wait_child_watched_with(&mut idle, id, bail, tick).expect("watchdog returns");
    assert!(
        out.stalled_for.is_some(),
        "a child whose CPU never moves must be killed"
    );
    // The kill line's numbers must be real, and for a bare `sleep` they
    // must show the dead-child shape: the watched pid is the child, and a
    // subtree that never did anything sits at the same value at both ends.
    assert_eq!(out.watched_pid, id, "the line must name the pid sampled");
    assert_eq!(
        out.cpu_at_open, out.cpu_at_kill,
        "a never-active subtree is flat at both ends; \
             got {} -> {}",
        out.cpu_at_open, out.cpu_at_kill
    );

    // Working: burns CPU past the bail window and must NOT be killed.
    // Run it on its own thread and stop it from outside, since it never
    // exits on its own.
    //
    // `ulimit -t` bounds the fixture from INSIDE the shell. Cleanup here
    // is a kill issued after an assertion, so any abort of this binary
    // (a caller's timeout, a panic, Ctrl-C) used to orphan an unbounded
    // loop to init: one burned a core for 95 minutes. SIGXCPU needs no
    // tool the sandbox may lack, and the limit is far above the bail
    // window so the kill decision is still the watchdog's.
    let mut busy = std::process::Command::new("sh")
        .arg("-c")
        .arg("ulimit -t 30; while :; do :; done")
        .spawn()
        .expect("spawn the busy fixture");
    let id = busy.id();
    let (tx, rx) = std::sync::mpsc::channel();
    let handles = std::thread::spawn(move || {
        let out = wait_child_watched_with(
            &mut busy,
            id,
            std::time::Duration::from_millis(300),
            std::time::Duration::from_millis(50),
        );
        let _ = tx.send(out.map(|o| o.stalled_for));
    });
    // Well past bail + several ticks. A watchdog that killed on any quiet
    // sample would have fired here.
    match rx.recv_timeout(std::time::Duration::from_millis(900)) {
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
        other => panic!("a child still burning CPU must not be killed; got {other:?}"),
    }
    // The busy child IS the shell (no descendants), and `kill_subtree`
    // kills descendants only, so the pid itself takes the signal.
    if let Ok(p) = i32::try_from(id) {
        unsafe { libc::kill(p, libc::SIGKILL) };
    }
    let _ = handles.join();
}

/// A LIVE WEDGE IS NOT KILLED, and that is the watchdog's real blind spot.
///
/// The progress signal is CPU consumed, so a child that keeps burning CPU
/// while completing nothing reads as healthy forever. No round has shown
/// one: the qtwebengine stall this watchdog followed was a working child
/// holding the budget while the outer scheduler parked, not a spinning
/// one. This arm PINS the limitation rather than closing it, so the next
/// reader does not mistake "the watchdog is green" for "a wedge is now
/// survivable".
#[test]
fn a_child_that_burns_cpu_without_completing_is_not_killed() {
    let bail = std::time::Duration::from_millis(300);
    let tick = std::time::Duration::from_millis(50);
    let mut busy = std::process::Command::new("sh")
        .arg("-c")
        .arg("ulimit -t 30; while :; do :; done")
        .spawn()
        .expect("spawn the live-wedge fixture");
    let id = busy.id();
    let (tx, rx) = std::sync::mpsc::channel();
    let handles = std::thread::spawn(move || {
        let out = wait_child_watched_with(&mut busy, id, bail, tick);
        let _ = tx.send(out.map(|o| o.stalled_for));
    });
    match rx.recv_timeout(std::time::Duration::from_millis(900)) {
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
        other => panic!("a spinning child is not a stalled one; got {other:?}"),
    }
    if let Ok(p) = i32::try_from(id) {
        unsafe { libc::kill(p, libc::SIGKILL) };
    }
    let _ = handles.join();
}

#[test]
fn concurrency_never_exceeds_cap() {
    let permits = Arc::new(JobPermits::roomy(3));
    let running = Arc::new(AtomicUsize::new(0));
    let peak = Arc::new(AtomicUsize::new(0));
    let mut handles = Vec::new();
    for _ in 0..20 {
        let permits = permits.clone();
        let running = running.clone();
        let peak = peak.clone();
        handles.push(std::thread::spawn(move || {
            let _permit = permits.acquire_weighted(1, "test").unwrap();
            let now = running.fetch_add(1, Ordering::SeqCst) + 1;
            peak.fetch_max(now, Ordering::SeqCst);
            std::thread::sleep(std::time::Duration::from_millis(10));
            running.fetch_sub(1, Ordering::SeqCst);
        }));
    }
    for h in handles {
        h.join().unwrap();
    }
    assert_eq!(running.load(Ordering::SeqCst), 0, "all tasks completed");
    assert!(
        peak.load(Ordering::SeqCst) <= 3,
        "peak concurrency {} exceeded cap 3",
        peak.load(Ordering::SeqCst)
    );
    assert!(
        peak.load(Ordering::SeqCst) >= 2,
        "peak {} suspiciously low - the test exercised no parallelism",
        peak.load(Ordering::SeqCst)
    );
}

/// The weight curve is the whole point of the change: one round must run
/// the shallow strata wide and the deep ones nearly serial. A weight of 0
/// admits unboundedly and a weight above the budget never admits at all,
/// and both present only as a stall, so the boundaries are pinned.
#[test]
fn weight_tracks_input_count_and_stays_inside_the_budget() {
    assert_eq!(
        admission_weight(0, 24, super::INPUTS_PER_WEIGHT),
        1,
        "a leaf task must be weight 1"
    );
    assert_eq!(
        admission_weight(20, 24, super::INPUTS_PER_WEIGHT),
        1,
        "tens of inputs is still 1"
    );
    // The 6,134-input realise measured in round 87: heavy enough that only
    // a few run together, not so heavy that it serializes the machine.
    let deep = admission_weight(6134, 24, super::INPUTS_PER_WEIGHT);
    assert!(
        (8..=16).contains(&deep),
        "a 6,134-input task weighed {deep}, outside the intended band"
    );
    // Never zero, never past the budget - the two stalling failures.
    for inputs in [0, 1, 511, 512, 513, 100_000] {
        for budget in [1, 2, 24] {
            let w = admission_weight(inputs, budget, super::INPUTS_PER_WEIGHT);
            assert!(w >= 1, "weight 0 for {inputs}/{budget} admits unboundedly");
            assert!(w <= budget, "weight {w} exceeds budget {budget}");
        }
    }
}

/// The taper is the point: a step function over a smooth resource makes
/// the machine oscillate - admit wide, overshoot, collapse to serial,
/// recover, repeat. The two ends and monotonicity are what must hold.
#[test]
fn budget_tapers_with_memory_instead_of_cliffing() {
    let (cap, reserve, full) = (24usize, 6u64, 15u64);
    assert_eq!(budget_for_memory(cap, 30, reserve, full), 24, "plenty free");
    assert_eq!(
        budget_for_memory(cap, 15, reserve, full),
        24,
        "at full mark"
    );
    assert_eq!(
        budget_for_memory(cap, 6, reserve, full),
        1,
        "at the reserve"
    );
    assert_eq!(budget_for_memory(cap, 2, reserve, full), 1, "below reserve");
    // Strictly non-decreasing in available memory, and never outside
    // [1, cap] - a 0 hangs the round, a value over cap thrashes it.
    let mut prev = 0;
    for avail in 0..=40 {
        let b = budget_for_memory(cap, avail, reserve, full);
        assert!((1..=cap).contains(&b), "budget {b} outside [1,{cap}]");
        assert!(b >= prev, "budget fell from {prev} to {b} as memory ROSE");
        prev = b;
    }
    // Mid-range must actually be in the middle, not pinned to an end -
    // otherwise the taper is a cliff wearing a linear formula.
    let mid = budget_for_memory(cap, 10, reserve, full);
    assert!(
        (2..cap).contains(&mid),
        "mid-range budget {mid} is an endpoint"
    );
}

/// `-l` is ninja's contract: stop starting work above the limit. 0.0
/// disables it, which is the default and must never throttle.
#[test]
fn load_limit_matches_ninja_and_zero_disables() {
    assert_eq!(budget_for_load(24, 99.0, 0.0), 24, "0.0 must disable -l");
    assert_eq!(
        budget_for_load(24, 3.0, 8.0),
        24,
        "under the limit runs wide"
    );
    assert_eq!(budget_for_load(24, 8.0, 8.0), 1, "at the limit throttles");
    assert_eq!(
        budget_for_load(24, 40.0, 8.0),
        1,
        "over the limit throttles"
    );
    // Never zero: a throttled round must crawl, never stop.
    for load in [0.0, 1.0, 7.9, 8.0, 100.0] {
        assert!(budget_for_load(24, load, 8.0) >= 1);
    }
}

/// A machine that reports nothing must not serialize the round: unknown
/// memory means fall back to the asked-for cap, never to 1.
#[test]
fn degenerate_bounds_fall_back_to_the_full_cap() {
    assert_eq!(budget_for_memory(24, 0, 0, 0), 24, "unreadable meminfo");
    assert_eq!(budget_for_memory(1, 0, 6, 15), 1, "cap of 1 stays 1");
}

/// A heavy task must still be admitted when it alone exceeds the budget,
/// or a low-memory moment turns into a hang instead of a slowdown.
#[test]
fn an_oversized_task_still_runs_alone() {
    let permits = std::sync::Arc::new(JobPermits::roomy(2));
    let _p = permits.acquire_weighted(usize::MAX, "test").unwrap();
    // Acquiring it at all proves the empty-pool escape hatch works.
}

/// THE WIRING, which nothing pinned until this arm existed. Every other
/// concurrency arm here runs at readings under which neither control
/// throttles, so all of them stay green when the whole budget
/// computation is replaced by `self.cap` - deleting the reach of
/// `budget_for_memory`, `budget_for_load`, `available_gib` and
/// `load_average` in one edit, with a governor left connected to
/// nothing. Pinning the two curves is not the same as pinning that
/// admission consults them, which is this file's own "pin the WIRING,
/// not only the rule".
///
/// Readings chosen so the expected number is arithmetic rather than a
/// property of the host: 10 GiB between a 6 GiB reserve and a 15 GiB
/// full point is four ninths of the way up an 8-slot cap, so the taper
/// answers 4. A test that read the machine could assert no such thing.
#[test]
fn admission_throttles_below_the_cap_when_memory_is_tight() {
    let tight = super::Readings {
        avail_gib: 10,
        cgroup_avail_gib: None,
        load: 0.0,
        reserve_gib: 6,
        full_gib: 15,
    };
    assert_eq!(
        budget_for_memory(8, tight.avail_gib, tight.reserve_gib, tight.full_gib),
        4,
        "the fixture must sit BELOW the cap or this arm asserts nothing"
    );

    let permits = Arc::new(JobPermits::with_readings(8, tight));
    let running = Arc::new(AtomicUsize::new(0));
    let peak = Arc::new(AtomicUsize::new(0));
    let mut handles = Vec::new();
    for _ in 0..24 {
        let (permits, running, peak) = (permits.clone(), running.clone(), peak.clone());
        handles.push(std::thread::spawn(move || {
            let _permit = permits.acquire_weighted(1, "test").unwrap();
            let now = running.fetch_add(1, Ordering::SeqCst) + 1;
            peak.fetch_max(now, Ordering::SeqCst);
            std::thread::sleep(std::time::Duration::from_millis(10));
            running.fetch_sub(1, Ordering::SeqCst);
        }));
    }
    for h in handles {
        h.join().unwrap();
    }
    let peak = peak.load(Ordering::SeqCst);
    assert!(
        peak <= 4,
        "peak {peak} exceeded the memory budget of 4 under a cap of 8, \
             so admission is not consulting budget_for_memory"
    );
    assert!(
        peak >= 2,
        "peak {peak} means this arm exercised no parallelism, so the \
             ceiling above it was never tested"
    );
}

/// The same for the OTHER control, because the two are combined with a
/// `min` and an arm that only tightens memory leaves the load half
/// reachable by nothing. Load at the limit throttles to 1, so the round
/// goes serial rather than stalling - the distinction budget_for_load's
/// own arm asserts on the number and not on admission.
#[test]
fn admission_goes_serial_when_the_load_limit_is_met() {
    let permits = Arc::new(
        JobPermits::with_readings(
            8,
            super::Readings {
                avail_gib: 64,
                cgroup_avail_gib: None,
                load: 9.0,
                reserve_gib: 6,
                full_gib: 15,
            },
        )
        .with_load_limit(8.0),
    );
    let running = Arc::new(AtomicUsize::new(0));
    let peak = Arc::new(AtomicUsize::new(0));
    let mut handles = Vec::new();
    for _ in 0..8 {
        let (permits, running, peak) = (permits.clone(), running.clone(), peak.clone());
        handles.push(std::thread::spawn(move || {
            let _permit = permits.acquire_weighted(1, "test").unwrap();
            let now = running.fetch_add(1, Ordering::SeqCst) + 1;
            peak.fetch_max(now, Ordering::SeqCst);
            std::thread::sleep(std::time::Duration::from_millis(5));
            running.fetch_sub(1, Ordering::SeqCst);
        }));
    }
    for h in handles {
        h.join().unwrap();
    }
    let peak = peak.load(Ordering::SeqCst);
    assert_eq!(
        peak, 1,
        "peak {peak} under a met load limit: admission is not consulting \
             budget_for_load, or -l is not reaching it"
    );
}

/// The cgroup ceiling caps host availability: the governor reads the
/// killer's ceiling, never the host's optimism. Roomy host numbers plus
/// a 2 GiB ceiling must serialize; cutting the min out of the loop
/// admits wide and fails the peak assertion. Unset (None) keeps the
/// host reading, which the tight-memory arm above already pins.
#[test]
fn admission_serializes_under_the_cgroup_ceiling() {
    let capped = super::Readings {
        avail_gib: 64,
        cgroup_avail_gib: Some(2),
        load: 0.0,
        reserve_gib: 6,
        full_gib: 15,
    };
    assert_eq!(
        budget_for_memory(
            8,
            capped_available_gib(capped.avail_gib, capped.cgroup_avail_gib),
            capped.reserve_gib,
            capped.full_gib
        ),
        1,
        "a 2 GiB cgroup ceiling must serialize an 8-slot cap"
    );
    assert_eq!(
        capped_available_gib(64, None),
        64,
        "no cgroup keeps the host reading"
    );
    assert_eq!(
        capped_available_gib(3, Some(20)),
        3,
        "the min runs both ways: a fuller host still caps"
    );

    let permits = Arc::new(JobPermits::with_readings(8, capped));
    let running = Arc::new(AtomicUsize::new(0));
    let peak = Arc::new(AtomicUsize::new(0));
    let mut handles = Vec::new();
    for _ in 0..8 {
        let (permits, running, peak) = (permits.clone(), running.clone(), peak.clone());
        handles.push(std::thread::spawn(move || {
            let _permit = permits.acquire_weighted(1, "test").unwrap();
            let now = running.fetch_add(1, Ordering::SeqCst) + 1;
            peak.fetch_max(now, Ordering::SeqCst);
            std::thread::sleep(std::time::Duration::from_millis(5));
            running.fetch_sub(1, Ordering::SeqCst);
        }));
    }
    for h in handles {
        h.join().unwrap();
    }
    assert_eq!(
        peak.load(Ordering::SeqCst),
        1,
        "peak under a 2 GiB cgroup ceiling: admission is not consulting it"
    );
}

/// The cgroup file readers: a normal pair answers the difference, a
/// current past max saturates at zero, `max` means no ceiling (None,
/// and the host reading stands), and unreadable files are None rather
/// than a zero that would serialize every round on a machine whose
/// cgroup fs hides them.
#[test]
fn cgroup_reader_parses_ceiling_and_current() {
    use std::io::Write as _;
    // The heap test next door sets NIX_NINJA_MEMORY_CGROUP under this
    // same lock; without it this reader observes its 1 GiB scratch dir.
    let _env = OUT_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = super::Scratch::new(format!("nn-cgroup-{}", std::process::id()));
    let write = |name: &str, body: &str| {
        let mut f = std::fs::File::create(dir.join(name)).unwrap();
        f.write_all(body.as_bytes()).unwrap();
    };
    write("memory.max", "4294967296\n");
    write("memory.current", "3221225472\n");
    assert_eq!(
        cgroup_available_bytes(&dir),
        Some(1024 * 1024 * 1024),
        "1 GiB of headroom in bytes"
    );
    assert_eq!(
        cgroup_max_mib(),
        None,
        "the env var is unset in the test process"
    );
    // A current past max saturates rather than wrapping.
    write("memory.current", "8589934592\n");
    assert_eq!(cgroup_available_bytes(&dir), Some(0));
    // `max` is no ceiling: None, and the host reading stands.
    write("memory.max", "max\n");
    assert_eq!(cgroup_available_bytes(&dir), None);
    // Unreadable files are None, never a zero that serializes the round.
    std::fs::remove_file(dir.join("memory.current")).unwrap();
    assert_eq!(cgroup_available_bytes(&dir), None);
    // The OOM counter: present, absent, and missing file.
    let events = dir.join("memory.events");
    std::fs::write(&events, "low 0\nhigh 0\nmax 0\noom 0\noom_kill 32\n").unwrap();
    assert_eq!(cgroup_oom_kills(&dir), Some(32));
    std::fs::write(&events, "low 0\nhigh 0\nmax 0\noom 0\n").unwrap();
    assert_eq!(cgroup_oom_kills(&dir), None);
    std::fs::remove_file(&events).unwrap();
    assert_eq!(cgroup_oom_kills(&dir), None);
}

#[test]
fn permit_released_on_panic() {
    let permits = Arc::new(JobPermits::roomy(1));
    let p2 = permits.clone();
    let _ = std::thread::spawn(move || {
        let _permit = p2.acquire_weighted(1, "test").unwrap();
        panic!("task died");
    })
    .join();
    // If the panicking thread leaked its permit, this blocks forever
    // and the test times out; acquiring proves the Drop ran.
    let _permit = permits.acquire_weighted(1, "test").unwrap();
}

/// The bail: a wait with zero drain must fail loudly instead of parking
/// forever. The holder never releases, so the drain clock runs out;
/// short clocks keep the test in milliseconds. The waiter answers
/// through a channel, so a mutant that deletes the bail fails on a
/// timeout instead of hanging the suite.
#[test]
fn permit_wait_bails_on_zero_drain() {
    let permits = Arc::new(JobPermits::roomy(1));
    let _held = permits.acquire_weighted(1, "test").unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let waiter = permits.clone();
    std::thread::spawn(move || {
        let res = waiter
            .acquire_weighted_with(
                1,
                "test",
                std::time::Duration::from_millis(10),
                std::time::Duration::from_millis(10),
                std::time::Duration::from_millis(100),
                std::time::Duration::from_millis(5),
            )
            .map(|_| ());
        let _ = tx.send(res);
    });
    let res = rx
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("a starved waiter must answer, not park forever");
    let err = res.expect_err("a wait with zero drain must bail");
    let msg = format!("{err:#}");
    assert!(
        msg.contains("no released permits"),
        "the bail must name the cause: {msg}"
    );
    assert!(msg.contains("held 1"), "the bail must name held: {msg}");
    assert!(msg.contains("budget 1"), "the bail must name budget: {msg}");
    assert!(msg.contains("weight 1"), "the bail must name weight: {msg}");
}

/// The reset half: releases must hold the bail off. The waiter wants both
/// units while the test holds one the whole time, so it can never be
/// admitted; a helper cycling the other unit supplies drain without
/// admission. The waiter must stay silent through the cycling and bail
/// only after it stops. A bail keyed on elapsed time fires mid-cycle and
/// a deleted bail never fires at all, so this arm fails on both mutants.
///
/// Weight 2 of cap 3 with two units held: the waiter can never admit
/// (2+2 > 3) while the helper cycles the third unit, and neither is
/// the full-budget class so the exclusive latch stays out of it.
static REQUESTS_IN_FLIGHT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
fn requests_in_flight() -> u32 {
    REQUESTS_IN_FLIGHT.load(std::sync::atomic::Ordering::Relaxed)
}

/// The QtWebEngineCore abort: a task holder held the whole budget for
/// one silent daemon request longer than the bail window. While a
/// request is in flight the waiter stays parked; once none is, the bail
/// fires as before.
#[test]
fn permit_wait_counts_a_daemon_request_in_flight_as_drain() {
    REQUESTS_IN_FLIGHT.store(1, std::sync::atomic::Ordering::Relaxed);
    let permits = Arc::new(JobPermits {
        in_flight: requests_in_flight,
        ..JobPermits::roomy(2)
    });
    let _held = permits.acquire_weighted(2, "holder").unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let waiter = permits.clone();
    std::thread::spawn(move || {
        let res = waiter
            .acquire_weighted_with(
                1,
                "waiter",
                std::time::Duration::from_millis(10),
                std::time::Duration::from_millis(50),
                std::time::Duration::from_millis(300),
                std::time::Duration::from_millis(5),
            )
            .map(|_| ());
        let _ = tx.send(res);
    });
    std::thread::sleep(std::time::Duration::from_millis(900));
    assert!(
        rx.try_recv().is_err(),
        "the waiter bailed while a daemon request was in flight"
    );
    REQUESTS_IN_FLIGHT.store(0, std::sync::atomic::Ordering::Relaxed);
    let res = rx
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("the waiter never bailed once no request was in flight");
    let msg = format!("{:#}", res.expect_err("nothing was released, so no permit"));
    assert!(msg.contains("no released permits"), "{msg}");
}

/// The production constructor reads the client's own gauge.
#[test]
fn permits_read_the_clients_in_flight_gauge() {
    use std::sync::atomic::Ordering::Relaxed;
    let gauge = &nix_builder_rpc_client::IN_FLIGHT;
    let before = gauge.fetch_add(7, Relaxed);
    let read = (JobPermits::new(1).in_flight)();
    gauge.fetch_sub(7, Relaxed);
    assert!(read >= before + 7, "read {read}, gauge was {before} + 7");
}

#[test]
fn permit_wait_resets_drain_on_release() {
    let permits = Arc::new(JobPermits::roomy(3));
    let _held1 = permits.acquire_weighted(1, "test").unwrap();
    let _held2 = permits.acquire_weighted(1, "test").unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let waiter = permits.clone();
    std::thread::spawn(move || {
        let res = waiter
            .acquire_weighted_with(
                2,
                "test",
                std::time::Duration::from_millis(10),
                std::time::Duration::from_millis(50),
                std::time::Duration::from_millis(300),
                std::time::Duration::from_millis(5),
            )
            .map(|_| ());
        let _ = tx.send(res);
    });
    // Let the waiter settle into the loop before the cycling starts.
    std::thread::sleep(std::time::Duration::from_millis(50));
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let helper_stop = stop.clone();
    let helper_permits = permits.clone();
    let helper = std::thread::spawn(move || {
        while !helper_stop.load(std::sync::atomic::Ordering::Relaxed) {
            let p = helper_permits.acquire_weighted(1, "test").unwrap();
            std::thread::sleep(std::time::Duration::from_millis(20));
            drop(p);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    });
    // Cycle for longer than the bail window: a bail keyed on elapsed
    // time fires here, a drain-keyed one stays silent.
    std::thread::sleep(std::time::Duration::from_millis(600));
    assert!(
        rx.try_recv().is_err(),
        "the waiter answered while permits were still releasing: \
             the drain clock is not resetting it"
    );
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    helper.join().unwrap();
    // Releases stopped with one unit still held: the waiter bails now.
    let res = rx
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("a starved waiter must answer, not park forever");
    res.expect_err("a wait with zero drain must bail once releases stop");
}

/// Finished builds must NOT hold the bail off, because the counter they
/// land in can never move while a waiter parks.
///
/// `build.rs`'s scheduler runs `start`, `start_local_edge` and `wait` on
/// ONE thread, and `note_build_completed` is called only from `wait`'s
/// success path. A waiter parked inside `acquire_weighted` is that same
/// thread, so `COMPLETED_BUILDS` is frozen for the whole park on BOTH
/// paths - which is why the read `449c1ca` added was dead and has been
/// removed. This arm bumps the counter hard for longer than the bail
/// window; the waiter must still answer on the releases clock.
/// Reinstating a completions read holds the bail off past the window and
/// fails the elapsed assertion.
#[test]
fn permit_wait_ignores_completions() {
    let permits = Arc::new(JobPermits::roomy(1));
    let _held = permits.acquire_weighted(1, "test").unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let waiter = permits.clone();
    let t0 = std::time::Instant::now();
    std::thread::spawn(move || {
        let res = waiter
            .acquire_weighted_with(
                1,
                "test",
                std::time::Duration::from_millis(10),
                std::time::Duration::from_millis(10),
                std::time::Duration::from_millis(300),
                std::time::Duration::from_millis(5),
            )
            .map(|_| ());
        let _ = tx.send(res);
    });
    // Bump completions for longer than the bail window. No release ever
    // lands: the unit stays held the whole time.
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let bumper_stop = stop.clone();
    let bumper = std::thread::spawn(move || {
        while !bumper_stop.load(std::sync::atomic::Ordering::Relaxed) {
            super::note_build_completed();
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
    });
    let res = rx
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("a starved waiter must answer, not park forever");
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    bumper.join().unwrap();
    res.expect_err("completions must not hold the bail off");
    assert!(
        t0.elapsed() < std::time::Duration::from_millis(1500),
        "waiter answered after {}ms: completions reset the drain clock",
        t0.elapsed().as_millis()
    );
}

/// THE ARM THE ABORT NEEDED, and the control it lacked.
///
/// A local edge's work runs in a CHILD PROCESS (`nn-ninja-shim.sh` execs
/// a separate driver), so no counter in this process moves while it runs:
/// neither `COMPLETED_BUILDS` (the outer scheduler's) nor the rpc client's
/// realise totals (the child's). The signal the waiter can read is the
/// child's own cumulative CPU.
///
/// Both directions, because either alone is passable by a clock that
/// ignores the child: a child BURNING CPU must hold the bail off, and a
/// child doing NOTHING must still bail. The second is what a
/// "reset on any held child" reading fails.
#[test]
fn a_local_edge_childs_cpu_decides_the_bail() {
    use std::time::Duration;
    // Killed on DROP, because a failing assert unwinds past the explicit
    // kill: a surviving spinner burned a core for two minutes while this
    // arm was being mutation-tested.
    //
    // KILLS THE WHOLE SUBTREE, which killing the child alone does not:
    // the fixture forks, so the spinner is a GRANDCHILD and survives a
    // kill of its parent (measured: one outlived the test by three
    // minutes at PPID 1, burning a core). No `setsid` either: the nix
    // build sandbox does not ship it, and a fixture that needs a tool the
    // toolchain may lack fails in the pricer rather than here. The
    // descendants are walked with the same helper the subject uses.
    struct KillChild(std::process::Child);
    impl KillChild {
        fn spawn(cmd: &str) -> Self {
            KillChild(
                std::process::Command::new("sh")
                    .arg("-c")
                    .arg(cmd)
                    .spawn()
                    .expect("spawn the fixture child"),
            )
        }
    }
    impl Drop for KillChild {
        fn drop(&mut self) {
            super::kill_subtree(self.0.id());
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    // A child that burns CPU ONE LEVEL BELOW the pid the driver stores.
    //
    // This is the shape every nested-ninja local edge has here: the
    // cmdline forks (production's is `cmake -E env ... ninja`), so the
    // stored pid idles at zero CPU while its child works. A fixture that
    // spawns the loop directly passes on a single-pid reader and proves
    // nothing (qtwebengine, 2026-11-10: the stored pid read 0 every tick
    // while its child moved 277,325 -> 278,638 ticks).
    //
    // The fork is a pure-shell SUBSHELL, not `cmake -E env`: the nix
    // build sandbox has no cmake, and a fixture that needs a tool the
    // toolchain may lack fails in the pricer rather than here. Measured:
    // `( loop ) & wait` leaves the stored pid at 0 ticks and its child
    // at 79.
    // Bounded the same way: `ulimit -t` reaches the subshell that burns,
    // so an aborted binary leaves nothing running behind it.
    let busy = KillChild::spawn("ulimit -t 30; ( while :; do :; done ) & wait");
    // A child that does nothing at all, so its CPU never moves.
    let idle = KillChild::spawn("sleep 30");

    let permits = Arc::new(JobPermits::roomy(2));
    let (busy_edge, busy_pid) = permits
        .acquire_local_edge(2, "local edge busy (nested ninja)")
        .unwrap();
    busy_pid
        .0
        .store(busy.0.id(), std::sync::atomic::Ordering::Relaxed);
    // The busy child must be admitted by the clock: park a lighter waiter
    // behind a full-budget holder for longer than the bail window.
    // The child has to win one 10 ms tick inside the window: 300 ms was not
    // enough at a load of three per core.
    let window = Duration::from_millis(1500);
    let (tx, rx) = std::sync::mpsc::channel();
    let waiter = permits.clone();
    std::thread::spawn(move || {
        let res = waiter
            .acquire_weighted_with(
                1,
                "test",
                Duration::from_millis(10),
                Duration::from_millis(10),
                window,
                Duration::from_millis(5),
            )
            .map(|_| ());
        let _ = tx.send(res);
    });
    std::thread::sleep(window * 2);
    let early = rx.try_recv();
    assert!(
        early.is_err(),
        "the waiter bailed while the local edge's child was burning CPU: \
             the drain clock cannot see a child process's work"
    );
    drop(busy_edge);
    let res = rx
        .recv_timeout(Duration::from_secs(5))
        .expect("the waiter must be admitted once the edge releases");
    res.expect("the waiter must be admitted, not answered with a bail");

    // The control: the same shape with a child whose CPU never moves must
    // still bail, or the clock is resetting on the child's EXISTENCE.
    let (idle_edge, idle_pid) = permits
        .acquire_local_edge(2, "local edge idle (nested ninja)")
        .unwrap();
    idle_pid
        .0
        .store(idle.0.id(), std::sync::atomic::Ordering::Relaxed);
    let (tx, rx) = std::sync::mpsc::channel();
    let waiter = permits.clone();
    std::thread::spawn(move || {
        let res = waiter
            .acquire_weighted_with(
                1,
                "test",
                Duration::from_millis(10),
                Duration::from_millis(10),
                Duration::from_millis(300),
                Duration::from_millis(5),
            )
            .map(|_| ());
        let _ = tx.send(res);
    });
    let res = rx
        .recv_timeout(Duration::from_secs(5))
        .expect("a waiter behind an idle child must answer, not park forever");
    assert!(
        res.is_err(),
        "the waiter was admitted past the bail window while the local \
             edge's child did nothing: the clock resets on the child's \
             existence rather than its work"
    );
    drop(idle_edge);
}

/// The pid parse reads the field layout the kernel actually writes, with
/// a comm containing a space and a parenthesis, which is where a naive
/// split lands one field off.
#[test]
fn child_cpu_ticks_reads_past_a_hostile_comm() {
    // Field 3 is state; utime and stime are 14 and 15, so after the last
    // ')' they are the 12th and 13th tokens.
    let stat = "1234 (a (b) c) S 1 1234 1234 0 -1 4194560 100 0 0 0 7 5 0 0 20 0 1 0";
    assert_eq!(super::child_cpu_ticks_from_stat(stat), 12);
    assert_eq!(super::subtree_cpu(0).ticks, 0);
    assert_eq!(super::subtree_cpu(u32::MAX).ticks, 0);
}

/// An exclusive waiter must not starve behind a stream of small tasks.
/// The link class takes the full budget so it runs alone once held is
/// zero; without fairness small tasks re-acquire on every wakeup, held
/// never rests at zero, and the exclusive waiter rides the zero-drain
/// bail (qtwebengine's QuickDelegatesQml link: held 24/budget 24 for
/// 1800s while completions rose). With the latch, light waiters queue
/// behind a parked exclusive waiter instead of racing ahead.
///
/// Deterministic shape: two units statically held, third free. A parked
/// exclusive waiter (needs all three) latches; a newly arriving light
/// waiter would admit at once pre-fix (2+1 <= 3) and must bail post-fix.
/// Releasing the held units then admits the exclusive waiter.
#[test]
fn light_waiters_queue_behind_a_parked_exclusive_waiter() {
    let permits = Arc::new(JobPermits::roomy(3));
    let _held1 = permits.acquire_weighted(1, "test").unwrap();
    let _held2 = permits.acquire_weighted(1, "test").unwrap();
    let waiter = permits.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let res = waiter
            .acquire_weighted_with(
                3,
                "test",
                std::time::Duration::from_millis(10),
                std::time::Duration::from_millis(10),
                std::time::Duration::from_millis(4000),
                std::time::Duration::from_millis(5),
            )
            .map(|_| ());
        let _ = tx.send(res);
    });
    // Let the exclusive waiter park and latch before the light one arrives.
    std::thread::sleep(std::time::Duration::from_millis(200));
    let light = permits.acquire_weighted_with(
        1,
        "test",
        std::time::Duration::from_millis(10),
        std::time::Duration::from_millis(10),
        std::time::Duration::from_millis(500),
        std::time::Duration::from_millis(5),
    );
    assert!(
        light.is_err(),
        "light waiter must queue behind a parked exclusive waiter, not race ahead",
    );
    // Drain to zero: the exclusive waiter must admit.
    drop(_held1);
    drop(_held2);
    let res = rx
        .recv_timeout(std::time::Duration::from_secs(10))
        .expect("a starved waiter must answer, not park forever");
    res.expect("exclusive waiter must admit once held drains to zero");
}

/// A stalled wait names WHO held, not just how many units: the 4823a3b
/// qtwebengine bail (held 24 / budget 24 for 1800 s) answered nothing
/// about which edges the 24 units belonged to, because the state kept a
/// count only. Held labels ride `summarize_holders` on the wait and bail
/// lines; released permits leave the list on drop.
#[test]
fn bail_names_the_edges_that_held() {
    let permits = JobPermits::roomy(2);
    let _held = permits.acquire_weighted(2, "edge-foo.o").unwrap();
    let inner = permits.inner.as_ref().0.lock().unwrap();
    let line = super::summarize_holders(&inner.held);
    assert!(
        line.contains("edge-foo.o"),
        "holder list must name the holding edge, got: {line}"
    );
    assert!(
        line.contains("2u"),
        "holder list must name the held weight, got: {line}"
    );
    drop(inner);
    drop(_held);
    let inner = permits.inner.as_ref().0.lock().unwrap();
    assert!(
        inner.held.is_empty(),
        "a released permit must leave the holder list"
    );
}

/// A bail on a local edge must say what the holder's subtree CPU READ and
/// whether it MOVED, so the next round is one log read rather than
/// process archaeology. A partial sum is marked, because an unmarked
/// partial reads as an absolute it is not.
///
/// A task holder has no child, so it carries no CPU clause: printing
/// `cpu 0 ticks` for an edge that has no child would be a reading that
/// claims something it never measured.
#[test]
fn the_holder_line_names_subtree_cpu_and_whether_it_moved() {
    let now = std::time::Instant::now();
    let local = super::Holder {
        id: 0,
        label: "local edge foo (nested ninja)".to_string(),
        weight: 2,
        since: now,
        child_pid: Some(std::sync::Arc::new(super::ChildPid::default())),
        last_cpu: 277_325,
        last_cpu_at: Some(now),
        last_cpu_capped: false,
    };
    let line = super::summarize_holders(&[local]);
    assert!(
        line.contains("cpu 277325 ticks"),
        "the line must name the subtree CPU, got: {line}"
    );
    assert!(
        line.contains("last moved 0s ago"),
        "the line must say how long since it moved, got: {line}"
    );
    assert!(
        !line.contains("partial"),
        "an uncapped walk must not be marked partial, got: {line}"
    );

    let capped = super::Holder {
        id: 0,
        label: "local edge foo (nested ninja)".to_string(),
        weight: 2,
        since: now,
        child_pid: Some(std::sync::Arc::new(super::ChildPid::default())),
        last_cpu: 277_325,
        last_cpu_at: Some(now),
        last_cpu_capped: true,
    };
    let line = super::summarize_holders(&[capped]);
    assert!(
        line.contains("partial"),
        "a capped walk must be marked, got: {line}"
    );

    let task = super::Holder {
        id: 0,
        label: "edge-foo.o".to_string(),
        weight: 1,
        since: now,
        child_pid: None,
        last_cpu: 0,
        last_cpu_at: None,
        last_cpu_capped: false,
    };
    let line = super::summarize_holders(&[task]);
    assert!(
        !line.contains("cpu"),
        "a task holder has no child and must carry no CPU clause, got: {line}"
    );
}

/// A wave of steps asking together shares one reading of the machine, and a
/// reading older than `READINGS_FRESH` is taken again. Fifty acquires, so a
/// loaded host that stalls one of them still leaves a shared reading to see.
#[test]
fn a_fresh_machine_reading_is_shared() {
    let permits = JobPermits::new(4);
    let read_at = || permits.inner.0.lock().unwrap().machine.map(|(at, _)| at);
    assert!(read_at().is_none());
    let mut readings = std::collections::HashSet::new();
    for _ in 0..50 {
        drop(permits.acquire_weighted(1, "a").unwrap());
        readings.insert(read_at().expect("an acquire reads the machine"));
    }
    assert!(readings.len() < 50, "no acquire reused a reading");
    let last = read_at().unwrap();
    std::thread::sleep(JobPermits::READINGS_FRESH);
    drop(permits.acquire_weighted(1, "b").unwrap());
    assert!(read_at().unwrap() > last, "a stale reading is replaced");
}
