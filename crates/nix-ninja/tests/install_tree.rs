//! The install step's two tree operations (`--source`, `--materialize` of
//! `nix-ninja-task`): a configured source tree copied with its links kept
//! and its files writable, and an installed tree whose links into the store
//! become copies while its own aliases stay links.

use nix_ninja_task::derived_file::{copy_tree_keeping_links, materialize_store_links};
use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};

fn scratch(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("nn-install-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn a_source_copy_keeps_links_dangling_ones_included_and_makes_files_writable() {
    let d = scratch("source");
    let src = d.join("src");
    fs::create_dir_all(src.join("build")).unwrap();
    fs::write(src.join("build/cmake_install.cmake"), "x").unwrap();
    fs::set_permissions(
        src.join("build/cmake_install.cmake"),
        fs::Permissions::from_mode(0o444),
    )
    .unwrap();
    // A configure-time alias whose target the build has not produced yet.
    symlink("libfoo.so.1", src.join("build/libfoo.so")).unwrap();

    let dst = d.join("dst");
    copy_tree_keeping_links(&src, &dst).unwrap();

    let link = dst.join("build/libfoo.so");
    assert_eq!(
        fs::read_link(&link).unwrap(),
        std::path::Path::new("libfoo.so.1"),
        "an alias stays the link it was, dangling until its target is placed"
    );
    let mode = fs::metadata(dst.join("build/cmake_install.cmake"))
        .unwrap()
        .permissions()
        .mode();
    assert_ne!(
        mode & 0o200,
        0,
        "the copy is a working tree, so it is writable"
    );
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn an_installed_link_into_the_store_becomes_a_copy_and_an_alias_stays() {
    let d = scratch("materialize");
    let store = d.join("store");
    fs::create_dir_all(store.join("aaa-step/lib")).unwrap();
    fs::write(store.join("aaa-step/lib/libgreet.so.0.1.0"), "elf").unwrap();
    fs::create_dir_all(store.join("bbb-tree/share")).unwrap();
    fs::write(store.join("bbb-tree/share/data"), "d").unwrap();
    let out = store.join("ccc-out");
    fs::create_dir_all(out.join("lib")).unwrap();
    symlink(
        store.join("aaa-step/lib/libgreet.so.0.1.0"),
        out.join("lib/libgreet.so.0.1.0"),
    )
    .unwrap();
    symlink("libgreet.so.0.1.0", out.join("lib/libgreet.so.0")).unwrap();
    symlink(store.join("bbb-tree/share"), out.join("share")).unwrap();
    symlink(store.join("missing"), out.join("lib/dangling")).unwrap();
    fs::create_dir_all(d.join("host")).unwrap();
    fs::write(d.join("host/tool"), "t").unwrap();
    symlink(d.join("host/tool"), out.join("lib/host-tool")).unwrap();

    let n = materialize_store_links(&store, &out).unwrap();

    assert_eq!(n, 2, "the file link and the directory link");
    let lib = out.join("lib/libgreet.so.0.1.0");
    assert!(!fs::symlink_metadata(&lib).unwrap().is_symlink());
    assert_eq!(fs::read_to_string(&lib).unwrap(), "elf");
    assert!(
        fs::symlink_metadata(out.join("lib/libgreet.so.0"))
            .unwrap()
            .is_symlink(),
        "an alias resolving inside the output stays a link"
    );
    assert!(!fs::symlink_metadata(out.join("share"))
        .unwrap()
        .is_symlink());
    assert_eq!(fs::read_to_string(out.join("share/data")).unwrap(), "d");
    assert!(
        fs::symlink_metadata(out.join("lib/dangling"))
            .unwrap()
            .is_symlink(),
        "a dangling link is left as it is"
    );
    assert!(
        fs::symlink_metadata(out.join("lib/host-tool"))
            .unwrap()
            .is_symlink(),
        "only a link into the store is copied"
    );
    let _ = fs::remove_dir_all(&d);
}
