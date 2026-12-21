use super::{upload_ahead_spelling, Scratch};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;

#[test]
fn only_a_regular_file_of_the_tree_named_as_its_target_is_uploaded_ahead() {
    let root = Scratch::new(format!("nn-upahead-{}", std::process::id()));
    let at = |rel: &str| root.join(rel).to_string_lossy().into_owned();
    fs::create_dir_all(root.join("real/sub")).unwrap();
    fs::write(root.join("real/a.c"), "").unwrap();
    symlink(root.join("real"), root.join("linkdir")).unwrap();
    symlink(root.join("real/a.c"), root.join("other.c")).unwrap();
    fs::create_dir_all(root.join("store")).unwrap();
    fs::write(root.join("store/s.c"), "").unwrap();
    symlink(root.join("store/s.c"), root.join("s.c")).unwrap();
    let store = at("store");
    let ahead = |rel: &str| upload_ahead_spelling(&at(rel), &store, &root);

    assert_eq!(ahead("real/a.c"), Some(root.join("real/a.c")));
    // Through a linked directory the file name is the target's.
    assert_eq!(ahead("linkdir/a.c"), Some(root.join("linkdir/a.c")));
    // A link named otherwise would name the shared upload `other.c`.
    assert_eq!(ahead("other.c"), None);
    assert_eq!(ahead("real/sub"), None);
    assert_eq!(ahead("real/missing.c"), None);
    assert_eq!(ahead("store/s.c"), None);
    // Same name, outside the store by spelling, inside it by target.
    assert_eq!(ahead("s.c"), None);
    // The control for the tree check: the same file, a build directory in
    // another top-level tree.
    assert_eq!(
        upload_ahead_spelling(&at("real/a.c"), &store, Path::new("/nn-elsewhere/build")),
        None
    );
}
