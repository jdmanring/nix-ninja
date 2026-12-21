//! What the build-dir walk takes on the first pass (the disk) and on a
//! later one (configure's record), with the record the first pass saves.
use super::{plan_build_dir_walk, Scratch};
use std::collections::BTreeSet;
use std::path::Path;

fn rels(bd: &Path, v: &[std::path::PathBuf]) -> BTreeSet<String> {
    v.iter()
        .map(|p| p.strip_prefix(bd).unwrap().to_string_lossy().into_owned())
        .collect()
}

#[test]
fn a_later_pass_takes_only_what_configure_left() {
    let d = Scratch::new(format!("nn-walkplan-{}", std::process::id()));
    let bd = d.join("build");
    std::fs::create_dir_all(bd.join("emptyconf")).unwrap();
    std::fs::create_dir_all(bd.join(".nix-ninja-state/0123")).unwrap();
    std::fs::write(bd.join(".nix-ninja-state/0123/placed.v1"), "x").unwrap();
    std::fs::write(bd.join("build.ninja"), "default all\n").unwrap();
    std::fs::write(bd.join("conf.h"), "cfg").unwrap();
    std::fs::write(bd.join("prod.json"), "").unwrap();
    std::fs::write(bd.join(crate::resolve_cache::NAR_FILE), "stamps").unwrap();
    let tmp = format!("{}.tmp.1.0", crate::resolve_cache::NAR_FILE);
    std::fs::write(bd.join(&tmp), "a save in flight").unwrap();
    let produced = |rel: &str| rel == "prod.json";

    std::fs::create_dir_all(d.join("inc")).unwrap();
    std::os::unix::fs::symlink("../inc", bd.join("inclink")).unwrap();
    let first = plan_build_dir_walk(&bd, None, produced).unwrap();
    assert!(
        first.seen.dirs.contains("inclink") && first.seen.files.contains("inclink"),
        "a link to a directory is recorded as both"
    );
    assert_eq!(
        super::named_dirs_to_create("cc -Iinclink -c a.c -o a.o", &bd, Some(&first.seen)),
        vec!["inclink"],
        "and a later pass carries it as the first did"
    );
    assert_eq!(
        rels(&bd, &first.uploads),
        ["build.ninja", "conf.h"].map(String::from).into(),
        "a produced file is not uploaded, the state dir is not walked"
    );
    assert_eq!(first.empty_dirs, vec!["emptyconf"]);
    assert!(
        !first
            .seen
            .files
            .iter()
            .any(|f| f.ends_with(crate::resolve_cache::NAR_FILE)),
        "the driver's stamp file is not configure's"
    );
    assert!(
        first.seen.files.contains("prod.json") && first.seen.dirs.contains("emptyconf"),
        "the record holds what configure left"
    );
    assert!(
        !first
            .seen
            .dirs
            .iter()
            .any(|d| d.starts_with(".nix-ninja-state")),
        "and not the driver's state"
    );

    // What a pass places afterwards: a file, a library with its soname
    // link, an empty directory, and a file in configure's empty one.
    std::fs::create_dir_all(bd.join("gen")).unwrap();
    std::fs::write(bd.join("gen/out.h"), "placed").unwrap();
    std::fs::write(bd.join("libfoo.so.1"), "elf").unwrap();
    std::os::unix::fs::symlink("libfoo.so.1", bd.join("libfoo.so")).unwrap();
    std::fs::create_dir_all(bd.join("emptyplaced")).unwrap();
    std::fs::write(bd.join("emptyconf/hook.log"), "hook").unwrap();

    let disk = plan_build_dir_walk(&bd, None, produced).unwrap();
    assert!(
        disk.aliases.iter().any(|(l, _)| l == "libfoo.so")
            && rels(&bd, &disk.uploads).contains("gen/out.h")
            && disk.empty_dirs == vec!["emptyplaced"],
        "the disk alone would take what was placed"
    );
    let later = plan_build_dir_walk(&bd, Some(&first.seen), produced).unwrap();
    assert_eq!(rels(&bd, &later.uploads), rels(&bd, &first.uploads));
    assert_eq!(later.aliases, first.aliases, "configure's aliases only");
    assert_eq!(later.empty_dirs, first.empty_dirs);
}
