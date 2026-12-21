use super::{rewrite_ancestor_paths, shiboken_scan, CHDIR_LOCK};
use deps_infer::c_include_parser;
use std::path::PathBuf;

/// kcoreaddons 6.26's binding edge, over a tree of its shape: shiboken
/// parses `python/bindings.h`, which includes the generated forwarding
/// header `KAboutComponent` in the build tree, which includes the source
/// header `kaboutdata.h`, reachable only through `--include-paths`.
#[test]
fn a_binding_edge_walks_through_its_include_paths() {
    let _g = CHDIR_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let root = std::env::temp_dir().join(format!("nn-shiboken-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let src = root.join("kcoreaddons-6.26.0");
    let build = src.join("build");
    std::fs::create_dir_all(src.join("python")).unwrap();
    std::fs::create_dir_all(src.join("src/lib")).unwrap();
    std::fs::create_dir_all(build.join("src/lib")).unwrap();
    std::fs::create_dir_all(build.join("python")).unwrap();
    std::fs::write(
        src.join("python/bindings.h"),
        "#include <KAboutComponent>\n",
    )
    .unwrap();
    std::fs::write(
        build.join("src/lib/KAboutComponent"),
        "#include \"kaboutdata.h\"\n",
    )
    .unwrap();
    std::fs::write(src.join("src/lib/kaboutdata.h"), "class KAboutData;\n").unwrap();
    let (b, s) = (build.display(), src.display());
    let raw = format!(
            "cd {b}/python && /nix/store/00000000000000000000000000000001-shiboken6/bin/shiboken6 \
             --enable-pyside-extensions --include-paths={b}/src/lib:{s}/src/lib:/nix/store/00000000000000000000000000000002-qtbase/include \
             --typesystem-paths={s} --output-directory={b}/python \
             {s}/python/bindings.h {s}/python/typesystem_kcoreaddons.xml"
        );
    let (scan, seeds) =
        shiboken_scan(&rewrite_ancestor_paths(&raw, &build)).expect("a shiboken run over a header");
    assert_eq!(
        seeds,
        vec![PathBuf::from("../python/bindings.h")],
        "the xml is not a seed"
    );

    let prev = std::env::current_dir().unwrap();
    std::env::set_current_dir(&build).unwrap();
    let walked = c_include_parser::retrieve_c_includes_checked(&scan, seeds.clone(), None);
    // THE CONTROL: the same walk with no roots cannot reach the header.
    let bare = c_include_parser::retrieve_c_includes_checked("shiboken", seeds, None);
    std::env::set_current_dir(prev).unwrap();
    let _ = std::fs::remove_dir_all(&root);
    let reaches = |w: &c_include_parser::Scan| {
        w.includes
            .iter()
            .any(|p| p.ends_with("src/lib/kaboutdata.h"))
    };
    assert!(reaches(&walked.unwrap()), "{scan}");
    assert!(!reaches(&bare.unwrap()), "the roots are what reach it");
}

/// Every root spelling shiboken takes becomes one include flag, in argv
/// order: each `:` entry of `--include-paths=` and
/// `--system-include-paths=`, and `-I`; an empty entry is dropped.
#[test]
fn every_root_spelling_becomes_an_include_flag() {
    let (scan, seeds) = shiboken_scan(
        "shiboken6 --include-paths=a:b: --system-include-paths=c:d -Ie \
             --typesystem-paths=t x.h t.xml",
    )
    .expect("a shiboken run over a header");
    assert_eq!(scan, "shiboken -Ia -Ib -Ic -Id -Ie");
    assert_eq!(seeds, vec![PathBuf::from("x.h")]);
}

/// Only shiboken triggers it, and only when it is handed a header.
#[test]
fn other_programs_and_headerless_runs_plan_nothing() {
    assert_eq!(shiboken_scan("moc --include-paths=a -o x.cpp x.h"), None);
    assert_eq!(shiboken_scan("shiboken6 --include-paths=a t.xml"), None);
    assert_eq!(
        shiboken_scan("shiboken6-genpyi --include-paths=a x.h"),
        None
    );
}
