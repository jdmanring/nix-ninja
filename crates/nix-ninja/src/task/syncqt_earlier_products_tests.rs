use super::syncqt_earlier_products;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// qtbase 6.11.2's WaylandGlobalPrivate syncqt edge as the install pass
/// emitted it (`3i6i6j4p...-ninja-build.drv`), with the mtimes the kept
/// outer build dir held: Depends at configure, the rest placed later.
#[test]
fn a_syncqt_edge_drops_what_an_earlier_pass_placed_and_keeps_configure_files() {
    let declared: Vec<PathBuf> = [
        "include/QtWaylandGlobal/QtWaylandGlobal",
        "src/plugins/platforms/wayland/WaylandGlobalPrivate_syncqt_timestamp",
    ]
    .map(PathBuf::from)
    .to_vec();
    let configured = SystemTime::UNIX_EPOCH + Duration::from_secs(1000);
    let old = configured - Duration::from_secs(1);
    let new = configured + Duration::from_secs(600);
    let inputs: Vec<PathBuf> = [
        "include/QtWaylandGlobal/QtWaylandGlobalDepends",
        "include/QtWaylandGlobal/QtWaylandGlobalVersion",
        "include/QtWaylandGlobal/.syncqt_staging/QtWaylandGlobalVersion",
        "include/QtWaylandGlobal/6.11.2/QtWaylandGlobal/private/qtwaylandglobal-config_p.h",
        // Another edge's declared output in the tree keeps its route.
        "include/QtWaylandGlobal/6.11.2/QtWaylandGlobal/private/qwayland-x.h",
        // No readable time: kept.
        "include/QtWaylandGlobal/unreadable",
        // Newer but outside the tree.
        "include/QtCore/QtCoreVersion",
        "src/plugins/platforms/wayland/qtwaylandglobal-config.h",
    ]
    .map(PathBuf::from)
    .to_vec();
    let produced = |p: &Path| p.ends_with("qwayland-x.h");
    let mtime = |p: &Path| {
        if p.ends_with("QtWaylandGlobalDepends") {
            Some(old)
        } else if p.ends_with("unreadable") {
            None
        } else {
            Some(new)
        }
    };
    let mut got =
        syncqt_earlier_products(&declared, Some(configured), inputs.iter(), produced, mtime);
    got.sort();
    assert_eq!(
        got,
        [
            "include/QtWaylandGlobal/.syncqt_staging/QtWaylandGlobalVersion",
            "include/QtWaylandGlobal/6.11.2/QtWaylandGlobal/private/qtwaylandglobal-config_p.h",
            "include/QtWaylandGlobal/QtWaylandGlobalVersion",
        ]
        .map(PathBuf::from)
        .to_vec()
    );
    // The tree itself, and a file exactly as old as the manifest: kept.
    let tree = [PathBuf::from("include/QtWaylandGlobal")];
    assert!(
        syncqt_earlier_products(&declared, Some(configured), tree.iter(), produced, mtime)
            .is_empty()
    );
    let tie = [PathBuf::from(
        "include/QtWaylandGlobal/QtWaylandGlobalVersion",
    )];
    assert!(syncqt_earlier_products(
        &declared,
        Some(configured),
        tie.iter(),
        produced,
        |_: &Path| Some(configured)
    )
    .is_empty());
    // An edge with an output under a CMake `include/` subdir is not
    // syncqt's: FreeRDP's `include/CMakeFiles/ct-...`.
    let cmake_subdir = [PathBuf::from("include/CMakeFiles/ct-59613f42")];
    let beside = [PathBuf::from("include/CMakeFiles/placed.txt")];
    assert!(syncqt_earlier_products(
        &cmake_subdir,
        Some(configured),
        beside.iter(),
        produced,
        mtime
    )
    .is_empty());
    // No manifest time: nothing dropped.
    assert!(syncqt_earlier_products(&declared, None, inputs.iter(), produced, mtime).is_empty());
    // An autogen edge is the other rule's, not this one's.
    let autogen: Vec<PathBuf> = ["src/corelib/Core_autogen/timestamp"]
        .map(PathBuf::from)
        .to_vec();
    let under = [PathBuf::from("src/corelib/Core_autogen/include/moc_x.cpp")];
    assert!(
        syncqt_earlier_products(&autogen, Some(configured), under.iter(), produced, mtime)
            .is_empty()
    );
}
