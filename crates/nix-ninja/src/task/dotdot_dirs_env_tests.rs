use super::dotdot_dirs_env;
use std::path::{Path, PathBuf};

/// openblas's case: the prefix is a SIBLING of the build directory, so
/// it climbs, and the climb is what the task recreates.
#[test]
fn a_sibling_directory_is_emitted_as_a_climb() {
    assert_eq!(
        dotdot_dirs_env(
            "",
            Path::new("/build/source/build"),
            &[PathBuf::from("/build/source/kernel/x86_64")]
        ),
        "../kernel/x86_64"
    );
}

/// THE HOST PATH IS NOT THE SANDBOX PATH. A build directory outside
/// /build still yields a climb rather than the host absolute spelling,
/// which the task would refuse.
#[test]
fn a_host_directory_outside_build_still_yields_a_relative_path() {
    assert_eq!(
        dotdot_dirs_env(
            "",
            Path::new("/tmp/nn-xyz/build"),
            &[PathBuf::from("/tmp/nn-xyz/src")]
        ),
        "../src"
    );
}

/// MERGED, NOT REPLACED. The static pass and the dynamic pass both
/// declare, and the second must not drop the first.
#[test]
fn an_existing_value_is_kept() {
    assert_eq!(
        dotdot_dirs_env(
            "../a",
            Path::new("/build/source/build"),
            &[PathBuf::from("/build/source/b")]
        ),
        "../a ../b"
    );
}

/// A repeat is one entry, so two routes to the same directory do not
/// grow the value and move the key.
#[test]
fn a_repeat_is_not_added_twice() {
    assert_eq!(
        dotdot_dirs_env(
            "../a",
            Path::new("/build/source/build"),
            &[PathBuf::from("/build/source/a")]
        ),
        "../a"
    );
}

/// A PATH WITH A SPACE CANNOT SURVIVE THE ENCODING, and emitting it
/// would hand the task two tokens that each name something else.
#[test]
fn a_path_carrying_a_space_is_dropped() {
    assert_eq!(
        dotdot_dirs_env(
            "",
            Path::new("/build/source/build"),
            &[PathBuf::from("/build/source/two words")]
        ),
        ""
    );
}

/// `-Isrc` and `#include <sub/../x.h>` climb out of `src/sub`, which was left
/// out for being relative already: with nothing else in it, the step had no
/// such directory and the compiler found no `x.h`.
#[test]
fn a_relative_directory_is_one_of_the_build_directory() {
    let dirs = ["src/sub", "./more", "../a"].map(PathBuf::from);
    assert_eq!(
        dotdot_dirs_env("", Path::new("/build/source/build"), &dirs),
        "../a more src/sub"
    );
}
