use super::{autogen_moved_trees, autogen_own_products};
use std::path::{Path, PathBuf};

/// qtbase 6.11.2's Core_autogen edge as the install pass emitted it
/// (`kw0ja5vj...-ninja-build.drv`): its two declared outputs, its plan,
/// and inputs of every kind that drv carried.
#[test]
fn an_autogen_edge_drops_its_earlier_output_and_keeps_its_plan() {
    let declared: Vec<PathBuf> = [
        "src/corelib/Core_autogen/timestamp",
        "src/corelib/Core_autogen/mocs_compilation.cpp",
    ]
    .map(PathBuf::from)
    .to_vec();
    let plan = Path::new("src/corelib/CMakeFiles/Core_autogen.dir/AutogenInfo.json");
    let inputs: Vec<PathBuf> = [
        "src/corelib/CMakeFiles/Core_autogen.dir/AutogenInfo.json",
        "src/corelib/CMakeFiles/Core_autogen.dir/ParseCache.txt",
        "src/corelib/Core_autogen/include/moc_qfile.cpp",
        "src/corelib/Core_autogen/HR73DCNJIQ/moc_qdirlisting.cpp.json",
        "src/corelib/Core_autogen/deps",
        // The compile of mocs_compilation.cpp: an `_autogen` component,
        // not beneath either tree.
        "src/corelib/CMakeFiles/Core.dir/Core_autogen/mocs_compilation.cpp.o",
        // The project's own file.
        "src/corelib/Core_autogen/config.h",
        // Configure-time headers syncqt's tree holds, not this edge's.
        "include/QtCore/qtcoreexports.h",
    ]
    .map(PathBuf::from)
    .to_vec();
    let mut got = autogen_own_products(&declared, &[], Some(plan), inputs.iter());
    got.sort();
    assert_eq!(
        got,
        [
            "src/corelib/CMakeFiles/Core_autogen.dir/ParseCache.txt",
            "src/corelib/Core_autogen/HR73DCNJIQ/moc_qdirlisting.cpp.json",
            "src/corelib/Core_autogen/deps",
            "src/corelib/Core_autogen/include/moc_qfile.cpp",
        ]
        .map(PathBuf::from)
        .to_vec()
    );
    // Not an autogen edge: its outputs name no `<T>_autogen` root.
    let other = [PathBuf::from("src/corelib/Core_autogen/include/x.o")];
    assert!(autogen_own_products(&other, &[], None, inputs.iter()).is_empty());
}

/// The edge CMake 4.5 writes for `AUTOGEN_BUILD_DIR ${CMAKE_BINARY_DIR}/gen`:
/// its trees come from the plan, since no name shows them.
#[test]
fn a_moved_autogen_directory_is_read_from_the_plan() {
    let b = &std::env::temp_dir().join(format!("nn-moved-autogen-{}", std::process::id()));
    let cache = Path::new("CMakeFiles/app_autogen.dir");
    std::fs::create_dir_all(b.join(cache)).expect("the plan's directory");
    let plan = cache.join("AutogenInfo.json");
    let write = |to: &Path| {
        let text = format!(r#"{{"BUILD_DIR": "{}"}}"#, to.display());
        std::fs::write(b.join(&plan), text).expect("the plan");
    };
    let cmd = format!(
        "cd {0} && /x/bin/cmake -E cmake_autogen {0}/{1} \"\" && /x/bin/cmake -E touch {0}/gen/timestamp",
        b.display(),
        plan.display()
    );
    let declared = ["gen/timestamp", "gen/mocs_compilation.cpp"].map(PathBuf::from);
    write(&b.join("gen"));
    let moved = autogen_moved_trees(&declared, &cmd, b);
    assert_eq!(moved, [PathBuf::from("gen"), cache.to_path_buf()]);

    // Its own products of an earlier pass go; the project's file stays.
    let inputs = [
        "CMakeFiles/app_autogen.dir/AutogenInfo.json",
        "CMakeFiles/app_autogen.dir/ParseCache.txt",
        "gen/config.h",
        "gen/include/main.moc",
        "gen/EWIEGA46WW/moc_thing.cpp",
        "gen/moc_predefs.h",
        "./gen/deps",
        "other/include/main.moc",
    ]
    .map(PathBuf::from);
    assert_eq!(
        autogen_own_products(&declared, &moved, Some(&plan), inputs.iter()),
        [
            "CMakeFiles/app_autogen.dir/ParseCache.txt",
            "gen/include/main.moc",
            "gen/EWIEGA46WW/moc_thing.cpp",
            "gen/moc_predefs.h",
            "./gen/deps",
        ]
        .map(PathBuf::from)
    );

    // The build directory itself, a place outside it, another command, and a
    // directory that has its usual name.
    write(b);
    assert!(autogen_moved_trees(&declared, &cmd, b).is_empty());
    write(Path::new("/elsewhere/gen"));
    assert!(autogen_moved_trees(&declared, &cmd, b).is_empty());
    write(&b.join("gen"));
    assert!(autogen_moved_trees(&declared, "cc -c a.c", b).is_empty());
    let usual = [PathBuf::from("app_autogen/timestamp")];
    assert!(autogen_moved_trees(&usual, &cmd, b).is_empty());
    std::fs::remove_dir_all(b).expect("remove the build directory");
}
