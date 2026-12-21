use super::{build_dir_disposition, BuildDirDisposition};
use std::os::unix::fs::symlink;

/// Walks a real tree the way `read_build_dir` does and records what each
/// entry would become. The x265 shape is the case that regressed: an
/// archive linked in from a sibling directory outside the build root.
#[test]
fn a_link_out_of_the_tree_is_uploaded_and_a_dangling_one_is_not() {
    let d = std::env::temp_dir().join(format!("nn-disp-{}", std::process::id()));
    let build = d.join("build");
    let sib = d.join("build-10bits");
    std::fs::create_dir_all(build.join("sub")).unwrap();
    std::fs::create_dir_all(&sib).unwrap();
    std::fs::write(sib.join("libx265.a"), b"!<arch>\n").unwrap();
    std::fs::write(build.join("real.o"), b"obj").unwrap();
    symlink("../build-10bits/libx265.a", build.join("libx265-10.a")).unwrap();
    symlink("../build-12bits/libx265.a", build.join("libx265-12.a")).unwrap();
    symlink("real.o", build.join("alias.o")).unwrap();

    let mut got: Vec<(String, BuildDirDisposition)> = Vec::new();
    for entry in walkdir::WalkDir::new(&build) {
        let entry = entry.unwrap();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == "build" {
            continue;
        }
        got.push((
            name,
            build_dir_disposition(
                &build,
                entry.file_type().is_symlink(),
                entry.file_type().is_file(),
                entry.path(),
            ),
        ));
    }
    got.sort_by(|a, b| a.0.cmp(&b.0));

    let find = |n: &str| got.iter().find(|(k, _)| k == n).map(|(_, v)| v).unwrap();
    // The regression: a link out of the tree carries real bytes.
    assert_eq!(
        *find("libx265-10.a"),
        BuildDirDisposition::AliasAndUpload(
            "libx265-10.a".into(),
            "../build-10bits/libx265.a".into()
        )
    );
    // A link out of the tree with no target is not an input.
    assert_eq!(*find("libx265-12.a"), BuildDirDisposition::Skip);
    // An in-tree link stays a link rather than being uploaded twice.
    assert_eq!(
        *find("alias.o"),
        BuildDirDisposition::Alias("alias.o".into(), "real.o".into())
    );
    // Ordinary file, and a directory which is not an input.
    assert_eq!(*find("real.o"), BuildDirDisposition::Upload);
    assert_eq!(*find("sub"), BuildDirDisposition::Skip);

    std::fs::remove_dir_all(&d).ok();
}
