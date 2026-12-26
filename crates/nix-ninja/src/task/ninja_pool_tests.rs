use super::OUT_ENV_LOCK;

/// `scan_lto_flags` with no wrapper baseline, which is the state
/// `task_is_lto` starts from when the environment sets none. Written as
/// a helper so these read as the command-line question they ask.
fn scan_lto_flags_no_baseline(cmdline: &str) -> bool {
    super::scan_lto_flags(cmdline, false)
}

#[test]
fn last_lto_flag_wins_and_fat_changes_nothing() {
    assert!(scan_lto_flags_no_baseline("gcc -O3 -flto=8 -c a.c -o a.o"));
    assert!(scan_lto_flags_no_baseline("gcc -flto -c a.c"));
    assert!(scan_lto_flags_no_baseline(
        "gcc -flto=auto -ffat-lto-objects -c a.c"
    ));
    assert!(
        !scan_lto_flags_no_baseline("gcc -flto=8 -fno-lto -c a.c"),
        "later -fno-lto wins"
    );
    assert!(
        scan_lto_flags_no_baseline("gcc -fno-lto -flto -c a.c"),
        "later -flto wins"
    );
    assert!(!scan_lto_flags_no_baseline("gcc -O3 -c a.c -o a.o"));
    // the placeholder-restore hazard is about IR, not the word: a
    // path containing 'flto' is not a flag
    assert!(!scan_lto_flags_no_baseline("gcc -c /src/flto/a.c"));
}

#[test]
fn task_is_lto_sees_the_wrapper_baseline_and_the_opt_out_after_it() {
    // Never read the real environment here; the baseline is
    // exercised through scan_lto_flags's start state, which is what
    // task_is_lto folds NIX_NINJA_ASSUME_LTO into.
    let mut vars: rustc_hash::FxHashMap<String, String> = Default::default();
    // no baseline, nothing on the line: not LTO
    assert!(!super::scan_lto_flags("gcc -O2 -c a.c", false));
    // wrapper baseline with a bare command line (the bison shape): LTO
    assert!(super::scan_lto_flags("gcc -O2 -c a.c", true));
    // a package's -fno-lto opt-out arrives via NIX_CFLAGS_COMPILE and
    // wins over the baseline, as the wrapper appends it last
    vars.insert("NIX_CFLAGS_COMPILE".into(), "-O3 -fno-lto".into());
    assert!(!super::scan_lto_flags(
        vars["NIX_CFLAGS_COMPILE"].as_str(),
        super::scan_lto_flags("gcc -O2 -c a.c", true)
    ));
    // and the env-driven path with no baseline set in this process,
    // under the lock every other env-mutating arm in this file takes
    let _env = OUT_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    std::env::remove_var("NIX_NINJA_ASSUME_LTO");
    assert!(!super::task_is_lto("gcc -O2 -c a.c", &vars));
    vars.insert("NIX_CFLAGS_COMPILE".into(), "-O3 -flto=8".into());
    assert!(super::task_is_lto("gcc -O2 -c a.c", &vars));
}

#[test]
fn outer_rewrite_map_is_same_length_stable_and_reversible() {
    let _env = OUT_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    std::env::set_var("outputs", "out dev");
    std::env::set_var(
        "out",
        "/nix/store/29byqlv4flilwli8hc23rm9v1cpn32pl-alsa-lib-1.2.16.1",
    );
    std::env::set_var(
        "dev",
        "/nix/store/npbwm562dyvwjim6j7qa1cish2vxlqr0-alsa-lib-1.2.16.1-dev",
    );
    let m = super::outer_rewrite_map();
    assert_eq!(m.len(), 2);
    for (real, fake) in &m {
        assert_eq!(real.len(), fake.len());
        assert_ne!(real, fake);
        assert!(fake.starts_with("/nix/store/"));
    }
    // Stable under a different $out hash: the placeholder depends on the
    // output NAME only.
    std::env::set_var(
        "out",
        "/nix/store/zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz-alsa-lib-1.2.16.1",
    );
    assert_eq!(super::outer_rewrite_map()[0].1, m[0].1);
    let data = format!("#define DIR \"{}/share\"\0bin", m[0].0);
    let fwd = super::rewrite_bytes(data.as_bytes(), &m).expect("rewritten");
    assert!(!fwd.windows(m[0].0.len()).any(|w| w == m[0].0.as_bytes()));
    let back: Vec<(String, String)> = m.iter().map(|(r, p)| (p.clone(), r.clone())).collect();
    assert_eq!(super::rewrite_bytes(&fwd, &back).unwrap(), data.as_bytes());
    assert!(super::rewrite_bytes(b"nothing here", &m).is_none());
}

#[test]
fn a_self_rpath_is_forwarded_as_a_placeholder_not_dropped() {
    let _env = OUT_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    std::env::set_var("outputs", "out lib");
    std::env::set_var(
        "out",
        "/nix/store/29byqlv4flilwli8hc23rm9v1cpn32pl-brotli-1.2.0",
    );
    std::env::set_var(
        "lib",
        "/nix/store/npbwm562dyvwjim6j7qa1cish2vxlqr0-brotli-1.2.0-lib",
    );
    let v = "-rpath /nix/store/npbwm562dyvwjim6j7qa1cish2vxlqr0-brotli-1.2.0-lib/lib -L/nix/store/klkb81wkzlz3bpfv6brnh3gwcapy5b4w-boost-1.89.0/lib";
    let fwd = super::rewrite_str(v, &super::outer_rewrite_map());
    assert!(
        fwd.starts_with("-rpath /nix/store/"),
        "the pair is kept: {fwd}"
    );
    assert!(
        !fwd.contains("npbwm562dyvwjim6j7qa1cish2vxlqr0"),
        "and names the placeholder: {fwd}"
    );
    assert_eq!(fwd.len(), v.len());
}
#[test]
fn output_names_come_from_the_attrs_file_under_structured_attrs() {
    let _env = OUT_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    std::env::remove_var("outputs");
    let d = std::env::temp_dir().join(format!(
        "nn-attrs-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&d).unwrap();
    let f = d.join(".attrs.json");
    std::fs::write(
        &f,
        br#"{"outputs":{"out":"/o","dev":"/d","lib":"/l"},"name":"x"}"#,
    )
    .unwrap();
    std::env::set_var("NIX_ATTRS_JSON_FILE", &f);
    std::env::set_var(
        "out",
        "/nix/store/29byqlv4flilwli8hc23rm9v1cpn32pl-brotli-1.2.0",
    );
    std::env::set_var(
        "dev",
        "/nix/store/8xflmr65ja7ydycn7gxzcnipi7l9wip4-brotli-1.2.0-dev",
    );
    std::env::set_var(
        "lib",
        "/nix/store/npbwm562dyvwjim6j7qa1cish2vxlqr0-brotli-1.2.0-lib",
    );
    let mut names = super::outer_output_names();
    names.sort();
    assert_eq!(names, vec!["dev", "lib", "out"]);
    assert_eq!(
        super::outer_rewrite_map().len(),
        3,
        "all three outputs get placeholders"
    );
    std::env::remove_var("NIX_ATTRS_JSON_FILE");
    std::fs::remove_dir_all(&d).ok();
}

use super::pool_permits_from_depths;
use rustc_hash::FxHashMap as HashMap;

/// Depth 0 is ninja's unbounded. A semaphore built at 0 admits nothing
/// and hangs every edge in that pool - a wrong limit shows up as a slow
/// build, this one as no build, and the difference is one comparison.
#[test]
fn depth_zero_is_unbounded_and_gets_no_semaphore() {
    let depths: HashMap<String, usize> = [
        ("unbounded".to_string(), 0usize),
        ("link_pool".to_string(), 10),
        ("action_pool".to_string(), 24),
    ]
    .into_iter()
    .collect();
    let permits = pool_permits_from_depths(&depths);
    assert!(
        !permits.contains_key("unbounded"),
        "a depth-0 pool must have no semaphore, or its edges never run"
    );
    assert_eq!(permits.get("link_pool").map(|p| p.cap), Some(10));
    assert_eq!(permits.get("action_pool").map(|p| p.cap), Some(24));
}

/// No declared pools is the common case for hand-written build files and
/// must not error or fabricate one.
#[test]
fn no_pools_is_an_empty_map() {
    assert!(pool_permits_from_depths(&HashMap::default()).is_empty());
}
