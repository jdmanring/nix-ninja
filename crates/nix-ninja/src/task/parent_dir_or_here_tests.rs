use super::parent_dir_or_here;
use std::path::{Path, PathBuf};

/// THE CASE THAT KILLED A PACKAGE. `parent()` answers `Some("")` here,
/// which is a directory that cannot be opened.
#[test]
fn a_bare_name_resolves_to_the_working_directory() {
    assert_eq!(parent_dir_or_here(Path::new("gen.py")), PathBuf::from("."));
}

#[test]
fn a_relative_name_keeps_its_directory() {
    assert_eq!(
        parent_dir_or_here(Path::new("tools/gen.py")),
        PathBuf::from("tools")
    );
}

#[test]
fn an_absolute_name_keeps_its_directory() {
    assert_eq!(
        parent_dir_or_here(Path::new("/build/source/tools/gen.py")),
        PathBuf::from("/build/source/tools")
    );
}

/// The root's parent is `None`, which must not become an empty path
/// either.
#[test]
fn a_root_level_name_resolves_to_a_real_directory() {
    assert_eq!(parent_dir_or_here(Path::new("/gen.py")), PathBuf::from("/"));
}

/// EVERY RESULT MUST BE OPENABLE, which is the property all four call
/// sites depend on: each hands this to a directory read, and an empty
/// path is ENOENT rather than the current directory. The first fix
/// covered one site and openh264 failed identically at the revision
/// carrying it.
#[test]
fn no_input_yields_an_unopenable_path() {
    for p in ["gen.py", "a/gen.py", "/a/gen.py", "/gen.py", ".", "a", ""] {
        let got = parent_dir_or_here(Path::new(p));
        assert!(
            !got.as_os_str().is_empty(),
            "{p} produced an empty directory"
        );
    }
}
