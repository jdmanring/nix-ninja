use super::phony_ordering_only;
use std::path::PathBuf;

/// PER TEST and cleared on entry. Per-process alone is two mistakes at
/// once: tests run on parallel threads, so they wipe each other's
/// fixtures, and a pid is reused, so an old run's leftovers arrive as
/// this run's state.
fn scratch(tag: &str) -> super::Scratch {
    super::Scratch::new(format!("nn-phony-{tag}-{}", std::process::id()))
}

/// CMake's `phony || .`, the case the guard exists for.
#[test]
fn the_build_directory_itself_is_ordering_only() {
    assert!(phony_ordering_only(&scratch("dot"), "."));
}

/// A real file below the build directory is an input, not ordering.
#[test]
fn a_regular_file_is_an_input() {
    let d = scratch("file");
    std::fs::create_dir_all(d.join("gen")).unwrap();
    std::fs::write(d.join("gen/version.h"), b"#define V 1\n").unwrap();
    assert!(!phony_ordering_only(&d, "gen/version.h"));
}

/// THE RESOLUTION BASE. The same relative name answers differently
/// depending on the directory it is joined to, which is why the
/// directory is an argument rather than the process working directory.
#[test]
fn resolution_is_against_the_given_directory() {
    let d = scratch("base");
    std::fs::write(d.join("a.h"), b"x").unwrap();
    assert!(!phony_ordering_only(&d, "a.h"));
    assert!(phony_ordering_only(&PathBuf::from("/nonexistent"), "a.h"));
}
