//! A tree output keeps its dot FILES; only tools' state directories are
//! dropped, `.syncqt_staging` excepted. wayland 1.25.0's mdbook `book` tree
//! lost `.nojekyll`, which the plain build ships.

use nix_ninja_task::derived_file::copy_tree;
use std::fs;

#[test]
fn a_tree_copy_keeps_dot_files_and_drops_dot_directories() {
    let d = std::env::temp_dir().join(format!("nn-tree-dotfiles-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    let src = d.join("src/book");
    fs::create_dir_all(src.join(".cache")).unwrap();
    fs::create_dir_all(src.join(".syncqt_staging")).unwrap();
    fs::create_dir_all(src.join("sub")).unwrap();
    fs::write(src.join(".nojekyll"), "").unwrap();
    fs::write(src.join("sub/.keep"), "k").unwrap();
    fs::write(src.join("index.html"), "i").unwrap();
    fs::write(src.join(".cache/state"), "s").unwrap();
    fs::write(src.join(".syncqt_staging/qsvg.h"), "h").unwrap();

    let dst = d.join("dst/book");
    copy_tree(&src, &dst, |from, to| std::fs::copy(from, to)).unwrap();

    assert!(dst.join(".nojekyll").is_file(), "a dot file is content");
    assert!(dst.join("sub/.keep").is_file(), "at any depth");
    assert!(dst.join("index.html").is_file());
    assert!(
        dst.join(".syncqt_staging/qsvg.h").is_file(),
        "Qt installs from it"
    );
    assert!(
        !dst.join(".cache").exists(),
        "a tool's state directory stays out"
    );
    let _ = fs::remove_dir_all(&d);
}

/// A step that goes on from what another one left in a directory is given the
/// files of both ways: placed one by one, as links into the store, and in the
/// tree that is copied over them to be edited.
#[test]
fn a_tree_is_copied_over_links_to_read_only_files() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let top = std::env::temp_dir().join(format!("nn-over-links-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&top);
    let (store, src, dst) = (top.join("store"), top.join("src"), top.join("dst"));
    for dir in [&store, &src, &dst] {
        std::fs::create_dir_all(dir).unwrap();
    }
    std::fs::write(src.join("a"), "of the tree").unwrap();
    let placed = store.join("a");
    std::fs::write(&placed, "placed").unwrap();
    std::fs::set_permissions(&placed, std::fs::Permissions::from_mode(0o444)).unwrap();
    symlink(&placed, dst.join("a")).unwrap();
    copy_tree(&src, &dst, |from, to| std::fs::copy(from, to)).unwrap();
    assert!(!dst.join("a").is_symlink());
    assert_eq!(
        std::fs::read_to_string(dst.join("a")).unwrap(),
        "of the tree"
    );
    assert_eq!(std::fs::read_to_string(&placed).unwrap(), "placed");
    std::fs::remove_dir_all(&top).unwrap();
}
