use super::{walk_paths_capped, Scratch};
use std::fs;
use std::os::unix::fs::symlink;

// The subject is the shipped walk, not a copy of it: a fixture against a
// copy passes with the guard removed and proves nothing.
fn walked(dir: &std::path::Path) -> Vec<String> {
    let mut got: Vec<String> = walk_paths_capped(dir, 4096, |_| true)
        .expect("a walk of a tree")
        .expect("under the cap")
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    got.sort();
    got
}

#[test]
fn a_link_to_its_own_directory_neither_loops_nor_loses_the_siblings() {
    // plasma-workspace ships testdata/default/symlinktoitself/itself -> ./,
    // and the walk descended it until the kernel refused: read_dir(...) for
    // dir arg: Too many levels of symbolic links.
    let td = Scratch::new(format!("nn-walk-cycle-{}", std::process::id()));
    fs::create_dir_all(td.join("testdata/package")).expect("mkdir");
    fs::write(td.join("testdata/package/a.h"), b"").expect("write");
    fs::write(td.join("testdata/top.txt"), b"").expect("write");
    symlink("./", td.join("testdata/symlinktoitself")).expect("symlink");
    assert_eq!(walked(&td), vec!["a.h", "top.txt"]);
}

#[test]
fn a_link_to_an_ancestor_is_visited_once() {
    let td = Scratch::new(format!("nn-walk-ancestor-{}", std::process::id()));
    fs::create_dir_all(td.join("sub")).expect("mkdir");
    fs::write(td.join("sub/b.txt"), b"").expect("write");
    fs::write(td.join("c.txt"), b"").expect("write");
    symlink("..", td.join("sub/up")).expect("symlink");
    assert_eq!(walked(&td), vec!["b.txt", "c.txt"]);
}

#[test]
fn a_tree_without_a_cycle_carries_every_file() {
    // The control: a guard that also stopped an ordinary tree would pass
    // both tests above and carry nothing.
    let td = Scratch::new(format!("nn-walk-plain-{}", std::process::id()));
    fs::create_dir_all(td.join("a/b/c")).expect("mkdir");
    fs::write(td.join("top.txt"), b"").expect("write");
    fs::write(td.join("a/b/c/deep.txt"), b"").expect("write");
    fs::write(td.join("a/mid.txt"), b"").expect("write");
    assert_eq!(walked(&td), vec!["deep.txt", "mid.txt", "top.txt"]);
}

#[test]
fn a_link_to_a_sibling_directory_reaches_it_once() {
    // A build tree aliases a directory with a link on purpose. The guard
    // stops a second visit, not the link: a file only the link reaches is
    // still carried.
    let td = Scratch::new(format!("nn-walk-alias-{}", std::process::id()));
    fs::create_dir_all(td.join("real")).expect("mkdir");
    fs::write(td.join("real/only.txt"), b"").expect("write");
    symlink("real", td.join("alias")).expect("symlink");
    assert_eq!(walked(&td), vec!["only.txt"]);
}

#[test]
fn the_cap_still_refuses_a_tree_over_it() {
    let td = Scratch::new(format!("nn-walk-cap-{}", std::process::id()));
    for n in 0..5 {
        fs::write(td.join(format!("f{n}")), b"").expect("write");
    }
    assert!(walk_paths_capped(&td, 4, |_| true).expect("walk").is_none());
    assert!(walk_paths_capped(&td, 5, |_| true).expect("walk").is_some());
}
