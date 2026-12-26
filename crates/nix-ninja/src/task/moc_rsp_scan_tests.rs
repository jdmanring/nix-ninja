use super::{include_dir_dotdots, moc_rsp_scan, rewrite_ancestor_paths, CHDIR_LOCK};
use deps_infer::c_include_parser;
use rustc_hash::FxHashMap as HashMap;
use std::path::{Path, PathBuf};

/// kdsoap 2.2.0's `moc_wsdl_helloworld.cpp_parameters` as the KDE round
/// emitted it (task `y2hixv9c`), over a tree of the same shape: the
/// generated header sits in the build dir and is read from a separate
/// copy, as the task reads it from the store, and the interface header
/// it includes is in the source tree, named only by a `-I` flag.
#[test]
fn a_moc_over_a_generated_header_walks_its_source_tree_includes() {
    let _g = CHDIR_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let uniq = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!("nn-moc-{}-{uniq}", std::process::id()));
    let src = root.join("kdsoap-2.2.0");
    let build = src.join("build");
    std::fs::create_dir_all(src.join("src/KDSoapServer")).unwrap();
    std::fs::create_dir_all(src.join("examples/helloworld_server")).unwrap();
    std::fs::create_dir_all(build.join("examples/helloworld_server")).unwrap();
    std::fs::write(
            src.join("src/KDSoapServer/KDSoapServerObjectInterface.h"),
            "#include \"KDSoapServerGlobal.h\"\nQ_DECLARE_INTERFACE(KDSoapServerObjectInterface, \"x\")\n",
        )
        .unwrap();
    std::fs::write(src.join("src/KDSoapServer/KDSoapServerGlobal.h"), "\n").unwrap();
    let realised = root.join("realised-wsdl_helloworld.h");
    std::fs::write(
            &realised,
            "#include <KDSoapServer/KDSoapServerObjectInterface.h>\nQ_INTERFACES(KDSoapServerObjectInterface)\n",
        )
        .unwrap();
    let b = build.display();
    let s = src.display();
    let raw = format!(
        "-I/nix/store/afi66ica100hgzl8ik05n5bkcvpyclry-boost-1.89.0-dev/include\n\
             -I{s}/examples/../src\n-I{s}/examples/../src/KDSoapClient\n\
             -I{s}/examples/../src/KDSoapServer\n-I{s}/examples/helloworld_server\n\
             -I{b}/examples/helloworld_server\n-DQT_NO_CAST_TO_ASCII\n-DNDEBUG\n-o\n\
             {b}/examples/helloworld_server/moc_wsdl_helloworld.cpp\n\
             {b}/examples/helloworld_server/wsdl_helloworld.h\n"
    );
    let cmdline = format!(
            "cd {b}/examples/helloworld_server && /nix/store/7csri55pcaybx5axmvkfph9x97zs477s-qtbase-6.11.2/libexec/moc @{b}/examples/helloworld_server/moc_wsdl_helloworld.cpp_parameters.nn-rsp"
        );
    let header = PathBuf::from("examples/helloworld_server/wsdl_helloworld.h");
    let root_view = rewrite_ancestor_paths(&raw, &build);
    let produced = |p: &Path| p == header;

    let (scan, seeds) =
        moc_rsp_scan(&cmdline, &root_view, produced).expect("a moc over a generated header");
    assert_eq!(
        seeds,
        vec![header.clone()],
        "the output after -o is not a seed"
    );
    assert!(!scan.contains("moc_wsdl_helloworld.cpp"), "{scan}");

    let prev = std::env::current_dir().unwrap();
    std::env::set_current_dir(&build).unwrap();
    let virt: HashMap<PathBuf, PathBuf> =
        [(header.clone(), realised.clone())].into_iter().collect();
    let walked = c_include_parser::retrieve_c_includes_checked(&scan, seeds.clone(), Some(&virt));
    let dotdot = c_include_parser::seed_dotdot_dirs(&scan, &seeds, Some(&virt));
    std::env::set_current_dir(prev).unwrap();
    let names: Vec<String> = walked
        .unwrap()
        .includes
        .iter()
        .map(|p| p.display().to_string())
        .collect();
    for want in ["KDSoapServerObjectInterface.h", "KDSoapServerGlobal.h"] {
        assert!(
            names
                .iter()
                .any(|n| n.ends_with(&format!("src/KDSoapServer/{want}"))),
            "{want} must be reached through the -I flags: {names:?}"
        );
    }
    // The scanner's own `..` reading cannot see a leading climb.
    assert!(dotdot.is_empty(), "{dotdot:?}");
    assert_eq!(
        include_dir_dotdots(&scan, &build),
        vec![src.join("examples")],
        "`../examples/../src` must enter the source tree's examples/ and nothing else"
    );
    // A dir the scan command had to quote is read back whole.
    let paren = format!("moc {}", shell_words::quote("-I../ex(1)/../src"));
    assert_eq!(include_dir_dotdots(&paren, &build), vec![src.join("ex(1)")]);
    // An absolute dir is not this tree's to create, `..` or not.
    assert!(include_dir_dotdots(
        "moc -I/nix/store/afi66ica100hgzl8ik05n5bkcvpyclry-boost-1.89.0-dev/x/../include",
        &build
    )
    .is_empty());

    // A `-D` value holding a quote stays one parseable token.
    let quoted = format!("{root_view}-DAUTHOR=\"O'Brien\"\n");
    let (qscan, _) = moc_rsp_scan(&cmdline, &quoted, produced).unwrap();
    let toks = shell_words::split(&qscan).expect("the scan command must parse");
    assert!(toks.iter().any(|t| t == "-DAUTHOR=\"O'Brien\""), "{toks:?}");
    // A token that is not header-shaped is not a seed (a `-M` value split
    // over two lines, a directory).
    let noisy = format!("{root_view}-M\nuri=org.kde.x\nexamples\n");
    let (_, nseeds) = moc_rsp_scan(&cmdline, &noisy, produced).unwrap();
    assert_eq!(nseeds, vec![header.clone()]);
    // Metatype collection reads JSON lists, not headers.
    let collect = format!("--collect-json\n{root_view}");
    assert!(moc_rsp_scan(&cmdline, &collect, produced).is_none());
    // A moc edge over source headers only, and a program that is not moc.
    assert!(moc_rsp_scan(&cmdline, &root_view, |_| false).is_none());
    let syncqt = cmdline.replace("libexec/moc", "libexec/syncqt");
    assert!(moc_rsp_scan(&syncqt, &root_view, produced).is_none());
    let _ = std::fs::remove_dir_all(&root);
}
