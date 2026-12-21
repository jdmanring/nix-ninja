use super::configure_time_outputs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// libical's shape: configure wrote `i-cal-object.c` before the
/// manifest. Excluded: a file an earlier pass placed (newer), an old
/// link (an inherited store link reads mtime 1), the manifest itself,
/// a declared output absent from disk, and no manifest time at all.
#[test]
fn only_a_regular_file_older_than_the_manifest_is_a_configure_time_output() {
    let root = std::env::temp_dir().join(format!("nn-cfgout-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("src")).unwrap();
    let t0 = SystemTime::now() - Duration::from_secs(3600);
    let set = |p: &str, t: SystemTime| {
        let f = std::fs::File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .open(root.join(p))
            .unwrap();
        f.set_modified(t).unwrap();
    };
    set("src/i-cal-object.c", t0);
    set("build.ninja", t0 + Duration::from_secs(10));
    set("src/placed.c", t0 + Duration::from_secs(20));
    std::os::unix::fs::symlink(root.join("src/i-cal-object.c"), root.join("src/old-link.h"))
        .unwrap();
    let configured = std::fs::metadata(root.join("build.ninja"))
        .unwrap()
        .modified()
        .ok();
    let declared: Vec<PathBuf> = [
        "src/i-cal-object.c",
        "src/placed.c",
        "src/old-link.h",
        "build.ninja",
        "src/absent.c",
    ]
    .iter()
    .map(PathBuf::from)
    .collect();
    let meta = |p: &Path| std::fs::symlink_metadata(root.join(p)).ok();
    assert_eq!(
        configure_time_outputs(&declared, configured, meta),
        vec![PathBuf::from("src/i-cal-object.c")]
    );
    assert!(configure_time_outputs(&declared, None, meta).is_empty());
    let _ = std::fs::remove_dir_all(&root);
}
