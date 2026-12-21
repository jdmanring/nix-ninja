use super::alias_symlink_entry;
use std::os::unix::fs::symlink;

// The measured case: meson's configure-time SONAME alias, dangling at
// scan time (the library links later). The old scan skipped every
// symlink; the entry must survive precisely because it does not read
// the target's content.
#[test]
fn a_dangling_soname_alias_is_carried_and_an_escape_is_not() {
    let d = std::env::temp_dir().join(format!("nn-alias-test-{}", std::process::id()));
    let orc = d.join("orc");
    std::fs::create_dir_all(&orc).unwrap();

    // Dangling relative alias inside the build dir: carried.
    let link = orc.join("liborc-0.4.so.0");
    symlink("liborc-0.4.so.0.42.0", &link).unwrap();
    assert_eq!(
        alias_symlink_entry(&d, &link),
        Some((
            "orc/liborc-0.4.so.0".to_string(),
            "liborc-0.4.so.0.42.0".to_string()
        ))
    );

    // A `..` that stays inside the build dir: carried.
    let up = orc.join("sibling");
    symlink("../orc/liborc-0.4.so.0.42.0", &up).unwrap();
    assert!(alias_symlink_entry(&d, &up).is_some());

    // Negative controls, each refused for a different reason, because
    // an entry that accepts everything passes the positives above.
    // Out of the build dir but inside the project tree and naming a
    // DIRECTORY: carried, the rdma-core shape (`build/include/ccan ->
    // ../../ccan`). Its own root, so the directory above the build dir
    // is this test's and not the machine's. A file out there is x265's
    // archive and stays an upload (its own test below).
    let root = std::env::temp_dir().join(format!("nn-alias-climb-{}", std::process::id()));
    let build = root.join("build");
    std::fs::create_dir_all(build.join("include")).unwrap();
    std::fs::create_dir_all(root.join("ccan")).unwrap();
    let src = build.join("include/ccan");
    symlink("../../ccan", &src).unwrap();
    assert_eq!(
        alias_symlink_entry(&build, &src),
        Some(("include/ccan".to_string(), "../../ccan".to_string()))
    );
    std::fs::remove_dir_all(&root).ok();

    // An ABSOLUTE target inside the project tree is respelled relative
    // to the link: rdma-core's published headers.
    let hdr_root = std::env::temp_dir().join(format!("nn-alias-abs-{}", std::process::id()));
    let hdr_build = hdr_root.join("build");
    std::fs::create_dir_all(hdr_build.join("include/ccan")).unwrap();
    std::fs::create_dir_all(hdr_root.join("ccan")).unwrap();
    std::fs::write(hdr_root.join("ccan/str.h"), b"").unwrap();
    let hdr = hdr_build.join("include/ccan/str.h");
    symlink(hdr_root.join("ccan/str.h"), &hdr).unwrap();
    assert_eq!(
        alias_symlink_entry(&hdr_build, &hdr),
        Some((
            "include/ccan/str.h".to_string(),
            "../../../ccan/str.h".to_string()
        ))
    );
    // And it climbs out, so the walk uploads the bytes as well.
    assert!(super::alias_target_climbs_out(&hdr_build, &hdr));
    assert_eq!(
        super::build_dir_disposition(&hdr_build, true, false, &hdr),
        super::BuildDirDisposition::AliasAndUpload(
            "include/ccan/str.h".into(),
            "../../../ccan/str.h".into()
        )
    );
    std::fs::remove_dir_all(&hdr_root).ok();

    // Past the project tree's root: refused. The build dir here is
    // /tmp/<name>/, so four steps up leave `/tmp`.
    let esc = orc.join("escape");
    symlink("../../../../etc/passwd", &esc).unwrap();
    assert_eq!(alias_symlink_entry(&d, &esc), None, "escaping target");

    let abs = orc.join("absolute");
    symlink("/nix/store/whatever", &abs).unwrap();
    assert_eq!(alias_symlink_entry(&d, &abs), None, "absolute target");

    let sp = orc.join("has space");
    symlink("target", &sp).unwrap();
    assert_eq!(alias_symlink_entry(&d, &sp), None, "space breaks encoding");

    // Not a symlink at all: refused (read_link fails).
    let plain = orc.join("plain");
    std::fs::write(&plain, b"x").unwrap();
    assert_eq!(alias_symlink_entry(&d, &plain), None, "regular file");

    std::fs::remove_dir_all(&d).unwrap();
}

// THE x265 SHAPE. `preBuild` links two static archives in from sibling
// build directories the walk never reaches:
//
//     ln -s ../build-10bits/libx265.a ./libx265-10.a
//
// The link escapes the build dir, so it is correctly refused as an
// alias - and refusing it is exactly why `read_build_dir` must fall
// through to a content upload rather than dropping the entry. This
// pins both halves: refused as an alias, and a readable regular file
// through the link, which is what the upload branch tests with
// `is_file`.
#[test]
fn a_climbing_symlink_to_a_real_file_is_an_alias_and_readable() {
    let d = std::env::temp_dir().join(format!("nn-x265-test-{}", std::process::id()));
    let build = d.join("build");
    let siblings = d.join("build-10bits");
    std::fs::create_dir_all(&build).unwrap();
    std::fs::create_dir_all(&siblings).unwrap();
    let archive = siblings.join("libx265.a");
    std::fs::write(&archive, b"!<arch>\n").unwrap();

    let link = build.join("libx265-10.a");
    let _ = std::fs::remove_file(&link);
    symlink("../build-10bits/libx265.a", &link).unwrap();

    assert_eq!(
        alias_symlink_entry(&build, &link),
        Some(("libx265-10.a".into(), "../build-10bits/libx265.a".into())),
        "in the project tree, so the link text is carried as well"
    );
    assert!(super::alias_target_climbs_out(&build, &link));
    assert!(
        link.is_file(),
        "is_file follows the link, so the upload branch reaches the archive"
    );

    // Negative control: a link whose target does NOT exist must still
    // fall out, or the branch uploads nothing and fails later.
    let dangling = build.join("libx265-12.a");
    let _ = std::fs::remove_file(&dangling);
    symlink("../build-12bits/libx265.a", &dangling).unwrap();
    assert_eq!(alias_symlink_entry(&build, &dangling), None);
    assert!(!dangling.is_file(), "dangling escape is skipped");

    std::fs::remove_dir_all(&d).ok();
}
