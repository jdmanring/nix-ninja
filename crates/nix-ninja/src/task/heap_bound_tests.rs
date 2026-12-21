//! The bound refuses on the live heap it measured, never on a
//! projection of it. The env knob wins over the machine-derived
//! default, and garbage in the knob falls back to the default rather
//! than refusing everything or nothing.
use super::{parse_heap_limit, progress_tasks_fragment};

#[test]
fn the_knob_wins_garbage_falls_back() {
    assert_eq!(parse_heap_limit(Some("8192"), Some(64000)), 8192);
    assert_eq!(parse_heap_limit(Some(" 4096 "), Some(64000)), 4096);
    assert_eq!(parse_heap_limit(Some("0"), Some(64000)), 32000);
    assert_eq!(parse_heap_limit(Some("much"), Some(64000)), 32000);
    assert_eq!(parse_heap_limit(None, Some(64000)), 32000);
    assert_eq!(parse_heap_limit(None, None), u64::MAX);
}

#[test]
fn the_fragment_carries_the_denominator() {
    assert_eq!(progress_tasks_fragment(500, 15500), "500/15500");
    assert_eq!(progress_tasks_fragment(500, 0), "500");
}

#[test]
fn the_bound_fires_on_a_live_schedule_and_not_without_one() {
    use super::{check_heap_bound, self_heap_mib, HEAP_BASE_LIVE, OUT_ENV_LOCK, TOTAL_TASKS};
    use std::sync::atomic::Ordering;
    // Under the lock every other env-mutating test takes; the globals
    // rigged here are restored before asserting so a failure still
    // leaves the process clean.
    let _env = OUT_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let old_total = TOTAL_TASKS.load(Ordering::Relaxed);
    let old_base = HEAP_BASE_LIVE.load(Ordering::Relaxed);
    let old_var = std::env::var("NIX_NINJA_HEAP_LIMIT_MIB").ok();
    // Four live MiB the allocator cannot round away. The seed comes
    // from black_box: with a literal fill the optimizer knows every
    // byte is zero and folds the checksum without reading, eliding
    // the allocation it was meant to keep alive (which is exactly
    // how this test failed under --release the first time).
    let seed: u8 = std::hint::black_box(7);
    let hold = vec![seed; 4 * 1024 * 1024];
    let checksum: u64 = hold.iter().map(|&b| b as u64).sum();
    std::hint::black_box(checksum);
    TOTAL_TASKS.store(15500, Ordering::Relaxed);
    // The baseline is what a projection would grow from. It is set
    // below the measured live heap so a reintroduced projection reads
    // real growth rather than zero: an arm that leaves the baseline at
    // live, or inherits whatever a prior test stored, passes under the
    // mutant because there is nothing to extrapolate.
    let (live_now, _) = self_heap_mib().expect("glibc allocator");
    HEAP_BASE_LIVE.store(live_now.saturating_sub(4), Ordering::Relaxed);
    std::env::set_var("NIX_NINJA_HEAP_LIMIT_MIB", "1");
    let refused = check_heap_bound(500);
    std::env::set_var("NIX_NINJA_HEAP_LIMIT_MIB", "18446744073709551615");
    let allowed = check_heap_bound(500);
    // A schedule the measurement admits and a projection refuses: the
    // limit sits just above live, so any growth read from a prefix
    // crosses it. This is the qtwebengine shape - 2,272 MiB live at
    // task 500 of 24,410, refused at a projected 82,657 MiB against a
    // 47,825 MiB limit - in miniature, and the drive it killed ran 74 s.
    std::env::set_var("NIX_NINJA_HEAP_LIMIT_MIB", (live_now + 1).to_string());
    let admitted = check_heap_bound(500);
    TOTAL_TASKS.store(old_total, Ordering::Relaxed);
    HEAP_BASE_LIVE.store(old_base, Ordering::Relaxed);
    match old_var {
        Some(v) => std::env::set_var("NIX_NINJA_HEAP_LIMIT_MIB", v),
        None => std::env::remove_var("NIX_NINJA_HEAP_LIMIT_MIB"),
    }
    assert!(refused.is_err(), "a 1 MiB limit refuses a live schedule");
    assert!(allowed.is_ok(), "no bound means no refusal");
    assert!(
        admitted.is_ok(),
        "a live heap far under the limit is admitted whatever the schedule size: {}",
        admitted.unwrap_err()
    );
}

/// The heap default reads the killer's ceiling: a 1 GiB cgroup caps
/// the bound at 1024 MiB no matter what the host reports, and unsetting
/// the variable restores the host value. Cutting the min out of
/// heap_limit_mib returns the host half and fails the first assertion.
/// Under the same env lock as the bound test above; both variables are
/// restored before asserting.
#[test]
fn the_heap_default_bows_to_the_cgroup_ceiling() {
    use super::{heap_limit_mib, Scratch, OUT_ENV_LOCK};
    let _env = OUT_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let old_cgroup = std::env::var_os("NIX_NINJA_MEMORY_CGROUP");
    let old_limit = std::env::var_os("NIX_NINJA_HEAP_LIMIT_MIB");
    let dir = Scratch::new(format!("nn-heap-cgroup-{}", std::process::id()));
    std::fs::write(dir.join("memory.max"), "1073741824\n").unwrap();
    std::env::set_var("NIX_NINJA_MEMORY_CGROUP", &dir.0);
    std::env::remove_var("NIX_NINJA_HEAP_LIMIT_MIB");
    let capped = heap_limit_mib();
    std::env::remove_var("NIX_NINJA_MEMORY_CGROUP");
    let uncapped = heap_limit_mib();
    match old_cgroup {
        Some(v) => std::env::set_var("NIX_NINJA_MEMORY_CGROUP", v),
        None => std::env::remove_var("NIX_NINJA_MEMORY_CGROUP"),
    }
    match old_limit {
        Some(v) => std::env::set_var("NIX_NINJA_HEAP_LIMIT_MIB", v),
        None => std::env::remove_var("NIX_NINJA_HEAP_LIMIT_MIB"),
    }
    assert_eq!(capped, 1024, "a 1 GiB cgroup caps the heap default");
    assert!(
        uncapped >= capped,
        "unsetting the cgroup restores the host half: {uncapped} < {capped}"
    );
}
