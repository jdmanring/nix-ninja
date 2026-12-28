use super::{scan_root, scan_source_tree, Scratch};

/// c-ares 1.34.9's packed `src` through mkCMakePackage: a file is refused
/// naming it; the builders' unpacked tree wins over `src`; `src` alone
/// still serves a builder that sets nothing.
#[test]
fn a_dynamic_task_scans_a_directory_and_refuses_an_archive() {
    let d = std::env::temp_dir().join(format!("nn-scan-src-{}", std::process::id()));
    let tree = d.join("tree");
    std::fs::create_dir_all(&tree).unwrap();
    let archive = d.join("c-ares-1.34.9.tar.gz");
    std::fs::write(&archive, b"\x1f\x8b").unwrap();
    let (t, a) = (tree.display().to_string(), archive.display().to_string());
    let packed = scan_source_tree(None, Some(a.clone()));
    let chosen = scan_source_tree(Some(t.clone()), Some(a.clone()));
    let plain = scan_source_tree(None, Some(t.clone()));
    let _ = std::fs::remove_dir_all(&d);
    assert!(packed.unwrap_err().to_string().contains(&a));
    assert_eq!(chosen.unwrap(), t);
    assert_eq!(plain.unwrap(), t);
    assert!(scan_source_tree(None, None).is_err());
}

#[test]
fn the_unpacked_tree_is_found_above_a_build_directory_of_any_depth() {
    let d = Scratch::new(format!("nn-scan-root-{}", std::process::id()));
    let (tree, project) = (d.join("store"), d.join("zlib-1.3"));
    for top in [&tree, &project] {
        std::fs::create_dir_all(top.join("src")).unwrap();
        std::fs::write(top.join("CMakeLists.txt"), "").unwrap();
    }
    let deep = project.join("out/rel");
    std::fs::create_dir_all(&deep).unwrap();
    assert_eq!(scan_root(&deep, &tree).unwrap(), Some(project.clone()));
    // The one beside the build directory is what a dynamic task takes itself.
    assert_eq!(scan_root(&project.join("out"), &tree).unwrap(), None);
    assert_eq!(scan_root(&d.join("other/out"), &tree).unwrap(), None);
}
