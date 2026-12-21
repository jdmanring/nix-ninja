use super::{sandbox_build_dir, TASK_SANDBOX_BUILD_DIR};
use std::path::{Path, PathBuf};

/// THE CASE THAT BROKE FORTRAN. nixpkgs names the build directory after
/// the unpacked source root, so anything but a `source` root gave a
/// rewrite target that did not exist where the task ran.
#[test]
fn a_build_dir_under_build_is_mirrored_exactly() {
    assert_eq!(
        sandbox_build_dir(Path::new("/build/fortran-c-interface/build")),
        PathBuf::from("/build/fortran-c-interface/build")
    );
}

/// The spelling the constant assumes still answers itself, so packages
/// that unpack to `source` are unaffected by the fix.
#[test]
fn the_conventional_spelling_is_unchanged() {
    assert_eq!(
        sandbox_build_dir(Path::new(TASK_SANDBOX_BUILD_DIR)),
        PathBuf::from(TASK_SANDBOX_BUILD_DIR)
    );
}

/// Outside a derivation the task is told nothing and uses its default,
/// so that is what a file's contents must be rewritten to.
#[test]
fn a_build_dir_outside_build_falls_back_to_the_default() {
    assert_eq!(
        sandbox_build_dir(Path::new("/home/user/project/build")),
        PathBuf::from(TASK_SANDBOX_BUILD_DIR)
    );
}

/// `/buildsomething` is not under `/build`, and a prefix test on the
/// string rather than the components would say it is.
#[test]
fn a_sibling_directory_sharing_the_prefix_is_not_under_build() {
    assert_eq!(
        sandbox_build_dir(Path::new("/buildroot/pkg/build")),
        PathBuf::from(TASK_SANDBOX_BUILD_DIR)
    );
}
