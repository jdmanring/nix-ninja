use super::self_rss_mib;

/// A running process has a nonzero resident size, so a zero here means
/// the read or the parse failed - which is the failure this returns 0
/// for deliberately, and the reason a test has to distinguish them.
#[test]
fn reports_a_plausible_resident_size() {
    // A filtered test process is about 4 MiB resident, and at that size
    // a relative tolerance admits a stub returning 1. Touch enough
    // memory that no constant can sit within a quarter of the reading.
    let ballast = vec![1u8; 16 << 20];
    let mib = self_rss_mib();
    assert!(mib > 0, "self_rss_mib returned 0 for a live process");
    // AGAINST AN INDEPENDENT READING, and INDEPENDENT MEANS A DIFFERENT
    // SOURCE, which this arm did not have. `self_rss_mib` now reads
    // `/proc/self/statm` field 1, and the arm below used to read THAT SAME
    // FILE'S SAME FIELD - so the assertion compared one measurement taken
    // twice, with `ballast` touching the heap in between, and it moved
    // with the machine rather than with the subject. It passed 25/25 on an
    // idle host and failed in CI's sandbox twice, once at `self_rss_mib
    // 129 MiB disagrees with statm 83 MiB` - a 45 percent swing in the
    // PROCESS's own RSS across two consecutive reads, which is the test
    // measuring its own churn. The comment above claimed the subject read
    // `VmRSS` from `status` and that stopped being true when the subject
    // changed; the comment was not updated and the arm silently stopped
    // being a control.
    //
    // `VmRSS` in `/proc/self/status` is a DIFFERENT FILE, parsed by a
    // different kernel path, reported in kB, so agreement between the two
    // is worth something again. The tolerance stays: allocation between
    // the two reads is real, and a band wide enough to hide a unit error
    // is the failure this pair exists to catch.
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let vmrss_kb: u64 = status
        .lines()
        .find_map(|l| l.strip_prefix("VmRSS:"))
        .and_then(|v| v.split_whitespace().next())
        .and_then(|kb| kb.parse().ok())
        .expect("VmRSS is in /proc/self/status");
    let independent = vmrss_kb / 1024;
    assert!(
        mib.abs_diff(independent) <= independent / 4 + 1,
        "self_rss_mib {mib} MiB disagrees with VmRSS {independent} MiB"
    );
    std::hint::black_box(ballast);
}

/// The point of the pair is that it MOVES with the live set while RSS
/// does not have to, so the check allocates and watches it. Asserting
/// only that the call returns something would pass against a stub
/// returning constants, which is the reading this tick exists to replace.
///
/// This assertion has already earned its place: against the first version
/// of `self_heap_mib`, which reported `uordblks` alone, it failed with
/// `0 -> 0 MiB` because a 128 MiB allocation is served by mmap and never
/// touches the arena. That is the whole class of defect here - a field
/// that is plausible, documented, and answers a different question.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[test]
fn in_use_tracks_a_real_allocation() {
    use super::self_heap_mib;

    // THE READING IS PROCESS-WIDE, so a test on another harness thread
    // that frees memory between the two reads cancels this allocation
    // out. It did once in CI (run 48913159908: `141 -> 151 MiB` across
    // 128 MiB) after 281 green runs. One trial cannot tell that from a
    // broken reading; five can, because a concurrent free can cancel a
    // trial but a stub or a `uordblks`-only reading moves in none.
    let mut seen = Vec::new();
    let mut kept = None;
    for _ in 0..5 {
        let (before, _) = self_heap_mib().expect("glibc reports mallinfo2");
        let big: Vec<u8> = vec![7u8; 128 * 1024 * 1024];
        let (during, retained) = self_heap_mib().expect("glibc reports mallinfo2");
        seen.push((before, during));
        if during >= before + 64 {
            kept = Some((big, during, retained));
            break;
        }
    }
    let Some((big, during, retained)) = kept else {
        panic!("in-use heap did not move across a 128 MiB allocation in any of five trials: {seen:?} (before, during) MiB");
    };
    // In-use blocks are drawn from the arena or from mmap, so this
    // ordering holds by construction; it fails if the two fields are
    // ever swapped, which is the one error the numbers alone would hide.
    assert!(
        during <= retained,
        "in-use {during} MiB exceeds retained {retained} MiB - fields swapped?"
    );
    // Keep the allocation live past the second reading.
    assert_eq!(std::hint::black_box(&big).len(), 128 * 1024 * 1024);
}
