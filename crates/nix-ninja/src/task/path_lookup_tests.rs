use super::stays_on_path;
use std::ffi::OsStr;
use std::path::Path;

/// A lookup is kept only where every directory up to the one that has the
/// program is in the store: a build may put a program into any other.
#[test]
fn a_lookup_is_kept_only_where_nothing_before_it_can_change() {
    let stays = |dirs: &str, name: &str, at: &str| {
        stays_on_path(Path::new("/s"), OsStr::new(dirs), name, Path::new(at))
    };
    assert!(stays("/s/a/bin:/s/b/bin", "cc", "/s/b/bin/cc"));
    assert!(stays("/s/a/bin:/usr/bin", "cc", "/s/a/bin/cc"));
    assert!(!stays("/build/bin:/s/b/bin", "cc", "/s/b/bin/cc"));
    assert!(!stays(":/s/b/bin", "cc", "/s/b/bin/cc"));
    assert!(!stays("/s/a/bin:/usr/bin", "cc", "/usr/bin/cc"));
    assert!(!stays("/sbin", "cc", "/sbin/cc"));
    assert!(stays("", "/s/b/bin/cc", "/s/b/bin/cc"));
    assert!(!stays("/s/b/bin", "tools/cc", "tools/cc"));
}
