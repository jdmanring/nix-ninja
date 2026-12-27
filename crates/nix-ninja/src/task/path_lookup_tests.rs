use super::{on_path, stays_on_path};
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

/// Found where `which` finds it, passing over a directory of the name and a
/// file that may not run.
#[test]
fn a_tool_is_found_where_which_finds_it() {
    use std::os::unix::fs::PermissionsExt;
    let d = std::env::temp_dir().join(format!("nn-on-path-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let make = |at: &str, mode: u32| {
        let at = d.join(at);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(&at, "").unwrap();
        std::fs::set_permissions(&at, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    make("a/cc/below", 0o755);
    make("b/cc", 0o644);
    make("c/cc", 0o755);
    make("d/cc", 0o755);
    make("d/late", 0o755);
    std::os::unix::fs::symlink("../c/cc", d.join("a/link")).unwrap();
    std::os::unix::fs::symlink("nowhere", d.join("a/late")).unwrap();
    let dirs = ["a", "missing", "b", "c/", "d"].map(|dir| d.join(dir));
    let path = std::env::join_paths(&dirs).unwrap();
    for name in ["cc", "link", "late", "absent", "below"] {
        let which = which::which_in(name, Some(&path), "/").ok();
        assert_eq!(on_path(name, &path).ok(), which, "{name}");
    }
    assert_eq!(on_path("cc", &path).unwrap(), d.join("c/cc"));
    assert!(on_path("absent", &path).is_err());
    std::fs::remove_dir_all(&d).unwrap();
}
