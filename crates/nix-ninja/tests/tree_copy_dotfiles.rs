//! A tree output keeps its dot FILES; only tools' state DIRECTORIES are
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
