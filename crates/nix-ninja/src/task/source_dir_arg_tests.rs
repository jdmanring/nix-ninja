use super::{source_dir_arg, Scratch};
use std::path::{Path, PathBuf};

#[test]
fn a_dir_argument_is_read_against_the_directory_the_command_runs_in() {
    let s = Scratch::new(format!("nn-source-dir-arg-{}", std::process::id()));
    let bd = s.join("build");
    for d in [
        "build/bin",
        "build/src/qmlcontrols/graphicaleffects",
        "src/qml",
    ] {
        std::fs::create_dir_all(s.join(d)).unwrap();
    }
    let cd = Path::new("src/qmlcontrols/graphicaleffects");
    let none = Path::new("");

    // kdeclarative 6.30.0: `-I <build>/bin/` after the `cd` is the
    // BUILD dir's bin, the task's own output space, never carried.
    assert_eq!(source_dir_arg(&bd, cd, "../../../bin/", &[]), None);
    // A source dir above the build dir, spelled from the `cd`.
    assert_eq!(
        source_dir_arg(&bd, cd, "../../../../src/qml", &[]),
        Some(bd.join("../src/qml"))
    );
    // The same dir with no `cd`.
    assert_eq!(
        source_dir_arg(&bd, none, "../src/qml", &[]),
        Some(bd.join("../src/qml"))
    );
    // A pure climb names a root, not a directory of interest.
    assert_eq!(source_dir_arg(&bd, cd, "../../../..", &[]), None);
    // Flags, absolute paths and absent dirs are not this arm's.
    assert_eq!(source_dir_arg(&bd, none, "-I", &[]), None);
    assert_eq!(source_dir_arg(&bd, none, "/usr/include", &[]), None);
    assert_eq!(source_dir_arg(&bd, none, "../src/absent", &[]), None);
    // A protoc import root is resolved by its own reader, never carried.
    assert_eq!(
        source_dir_arg(&bd, none, "../src/qml", &["../src/qml".to_string()]),
        None
    );
    // A climb out of the project tree to a host directory.
    let depth = bd.components().count() - 1;
    let host = format!("{}bin", "../".repeat(depth));
    assert_eq!(source_dir_arg(&bd, none, &host, &[]), None::<PathBuf>);
}
