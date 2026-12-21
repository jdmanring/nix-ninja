use super::autogen_own_products;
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
        // Configure-time headers syncqt's tree holds, not this edge's.
        "include/QtCore/qtcoreexports.h",
    ]
    .map(PathBuf::from)
    .to_vec();
    let mut got = autogen_own_products(&declared, Some(plan), inputs.iter());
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
    assert!(autogen_own_products(&other, None, inputs.iter()).is_empty());
}
