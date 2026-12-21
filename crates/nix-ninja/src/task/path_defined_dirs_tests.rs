use super::path_defined_dirs;
use std::path::Path;

/// libjxl's define on test_utils.cc, against a tree where the directory
/// exists; a file-valued define and an absent directory contribute
/// nothing, and a store path is left to the sandbox.
#[test]
fn a_define_naming_an_in_tree_directory_is_read_and_others_are_not() {
    let root = std::env::temp_dir().join(format!("nn-pathdef-{}", std::process::id()));
    let src = root.join("source");
    let build = src.join("build");
    std::fs::create_dir_all(src.join("testdata")).unwrap();
    std::fs::create_dir_all(&build).unwrap();
    std::fs::write(src.join("config.h"), "").unwrap();
    let store = super::StoreDir::new(Path::new("/nix/store")).unwrap();
    let cmd = format!(
            "g++ -DTEST_DATA_PATH=\"{s}/testdata\" -D FOO={s}/config.h -DBAR={s}/absent -DBAZ=/nix/store/x-y/share -c a.cc",
            s = src.display()
        );
    let got = path_defined_dirs(&cmd, &store, &build);
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(got, vec![src.join("testdata")]);
    assert!(path_defined_dirs("g++ -O2 -c a.cc", &store, Path::new("/b")).is_empty());
}
