use super::scan_source_tree;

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
