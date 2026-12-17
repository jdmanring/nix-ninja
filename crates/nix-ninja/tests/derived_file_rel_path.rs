//! An encoded derived file's location inside its store path is joined onto
//! that store path, so it must stay inside it.

use harmonia_store_path::StoreDir;
use nix_ninja_task::derived_file::DerivedFile;

fn parses(rel: &str) -> bool {
    let store_dir = StoreDir::new("/nix/store").unwrap();
    let encoded = format!("/nix/store/1aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-x:out/a.o:{rel}");
    DerivedFile::from_encoded(&store_dir, &encoded).is_ok()
}

#[test]
fn a_rel_path_that_leaves_its_store_path_is_refused() {
    assert!(!parses("/abs/escape"), "absolute");
    assert!(!parses("../escape"), "climbing");
    assert!(!parses("a/../../b"), "climbing from inside");
    // Controls, encoded the same way: what the driver emits.
    assert!(parses("a/b.o"), "plain");
    assert!(parses("./a.o"), "current dir");
    assert!(parses(".nn-up/bin/libx.so"), "the driver's spelling of ..");
}
