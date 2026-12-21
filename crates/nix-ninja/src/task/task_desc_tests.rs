use super::task_desc;
use std::path::Path;

#[test]
fn build_dir_paths_in_a_description_are_relative() {
    let build_dir = Path::new("/home/u/src/proj/build");
    assert_eq!(
        task_desc(
            Some("Generating /home/u/src/proj/build/relu_hip/relu.hip"),
            build_dir
        )
        .as_deref(),
        Some("Generating relu_hip/relu.hip")
    );
    assert_eq!(
        task_desc(Some("Linking C shared library libx.so"), build_dir).as_deref(),
        Some("Linking C shared library libx.so")
    );
    assert_eq!(task_desc(None, build_dir), None);
    // Text, not a command: a leading `cd` is kept, its path relativized.
    assert_eq!(
        task_desc(
            Some("cd /home/u/src/proj/build/docs && Generating docs"),
            build_dir
        )
        .as_deref(),
        Some("cd docs && Generating docs")
    );
}

/// At the exact mirror the command line ships verbatim, and so does the
/// description: the path is the same on every machine there, so a
/// rewrite would only re-key the task.
#[test]
fn a_description_at_the_exact_mirror_is_kept_verbatim() {
    let build_dir = Path::new("/build/source/build");
    let desc = "Generating /build/source/build/gen/x.h";
    assert_eq!(task_desc(Some(desc), build_dir).as_deref(), Some(desc));
}
