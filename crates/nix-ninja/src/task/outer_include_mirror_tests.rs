const OUT: &str = "/nix/store/g7j6jqwxfpqi1lra1kixyqplbisigk6m-nss-3.112.5";

/// THE ZERO IS THE POINT. A command that names no directory inside the
/// outer output must produce no flags, because that is what keeps every
/// task of every other package off this change's key.
#[test]
fn a_command_naming_no_outer_directory_gets_no_flags() {
    let outer = vec![OUT.to_string()];
    let f = super::outer_include_stage_dirs(
        "gcc -I/nix/store/aaa-nspr-dev/include -Ibuild/include -c a.c -o a.o",
        &outer,
    );
    assert!(f.is_empty(), "{f:?}");
}

/// And the control for it: the same call with a directory inside the
/// outer output DOES produce one, so the assertion above is not passing
/// because the function never returns anything.
#[test]
fn an_include_inside_the_outer_output_is_mirrored() {
    let outer = vec![OUT.to_string()];
    let f =
        super::outer_include_stage_dirs(&format!("gcc -I{OUT}/private/nss -c a.c -o a.o"), &outer);
    assert_eq!(f.len(), 1, "{f:?}");
    assert_eq!(f[0].1, std::path::Path::new(".nn-outer/private/nss"));
    assert_eq!(f[0].0, std::path::Path::new(OUT).join("private/nss"));
}

/// `-I dir` as two words, which is the spelling a hand-written rule
/// tends to use and the one a prefix-only parser drops.
#[test]
fn the_separated_spelling_is_read_too() {
    let outer = vec![OUT.to_string()];
    let f =
        super::outer_include_stage_dirs(&format!("gcc -I {OUT}/public/nss -c a.c -o a.o"), &outer);
    assert_eq!(f.len(), 1, "{f:?}");
    assert_eq!(f[0].1, std::path::Path::new(".nn-outer/public/nss"));
}

/// Outside a build there are no outer outputs at all, so nothing fires.
#[test]
fn no_outer_outputs_means_no_flags() {
    let f = super::outer_include_stage_dirs(&format!("gcc -I{OUT}/private/nss -c a.c"), &[]);
    assert!(f.is_empty(), "{f:?}");
}

/// NetworkManager 1.58.1's preBuild link (B, task `c1ygwnfh`): the
/// absolute link into the build tree is sent under the stand-in, and
/// the task accepts it. Controls: a link leaving the project tree, a
/// relative link, and on the task side a link outside the store, one
/// climbing out of it, a store entry itself, and a relative target.
#[test]
fn a_prebuild_link_in_the_outer_output_reaches_the_task() {
    let root = std::env::temp_dir().join(format!("nn-outer-links-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let build = root.join("NetworkManager-1.58.1/build");
    let lib = build.join("src/libnm-client-impl/libnm.so.0");
    let out = root.join("out");
    std::fs::create_dir_all(lib.parent().unwrap()).unwrap();
    std::fs::create_dir_all(out.join("lib")).unwrap();
    std::fs::write(&lib, "").unwrap();
    std::os::unix::fs::symlink(&lib, out.join("lib/libnm.so.0")).unwrap();
    std::os::unix::fs::symlink("/usr/lib/libx.so", out.join("lib/libx.so")).unwrap();
    std::os::unix::fs::symlink("libnm.so.0", out.join("lib/libnm.so")).unwrap();
    let fake = "/nix/store/hjbdq8s5j5dkn2a110sy8zlhfcs4lxsx-networkmanager-1.58.1";
    let map = vec![(out.display().to_string(), fake.to_string())];
    let got = super::outer_build_links_in(&map, &build);
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(
        got,
        vec![format!("{fake}/lib/libnm.so.0={}", lib.display())]
    );
    let store = std::path::Path::new("/nix/store");
    let link = nix_ninja_task::derived_file::outer_link;
    assert_eq!(
        link(&got[0], store).map(|(l, t)| (l, t.to_string())),
        Some((
            std::path::PathBuf::from(format!("{fake}/lib/libnm.so.0")),
            lib.display().to_string()
        ))
    );
    for bad in [
        "/etc/libnm.so.0=/build/a",
        "/nix/store/x-a/../../../etc/passwd=/build/a",
        "/nix/store/x-a=/build/a",
        "/nix/store/x-a/lib/l=build/a",
    ] {
        assert!(link(bad, store).is_none(), "{bad}");
    }
}

/// nss 3.125.1's `utilwrap.o` (B, task `wrx0n7xg`): `templates.c` in the
/// staged directory is an edge's output, so only its neighbor is
/// uploaded. Control: with no edge output, both are.
#[test]
fn a_staged_file_an_edge_produces_is_not_uploaded_again() {
    let dir = std::env::temp_dir().join(format!("nn-outer-stage-{}", std::process::id()));
    let real = dir.join("private/nss");
    std::fs::create_dir_all(&real).unwrap();
    std::fs::write(real.join("templates.c"), "x").unwrap();
    std::fs::write(real.join("basicutil.h"), "y").unwrap();
    let staged = std::path::Path::new(".nn-outer/private/nss");
    let mut built = rustc_hash::FxHashSet::default();
    built.insert(std::path::PathBuf::from(
        ".nn-outer/private/nss/templates.c",
    ));
    let got = super::outer_stage_uploads(&real, staged, &built);
    let none = super::outer_stage_uploads(&real, staged, &Default::default());
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        got,
        vec![(real.join("basicutil.h"), staged.join("basicutil.h"))]
    );
    assert_eq!(none.len(), 2, "{none:?}");
}
