use super::shiboken_written_headers;
use std::path::PathBuf;

/// kcoreaddons' declared outputs: the module wrapper names the header.
#[test]
fn the_module_wrapper_names_the_module_header() {
    let outs = vec![
        PathBuf::from("python/KCoreAddons/kcoreaddons_module_wrapper.cpp"),
        PathBuf::from("python/KCoreAddons/kprocesslist_wrapper.cpp"),
    ];
    let cmd = "cd /b/python && /nix/store/x-shiboken6/bin/shiboken6 --include-paths=a h.h t.xml";
    assert_eq!(
        shiboken_written_headers(cmd, &outs),
        vec![
            PathBuf::from("python/KCoreAddons/kcoreaddons_python.h"),
            PathBuf::from("python/KCoreAddons/kprocesslist_wrapper.h"),
        ]
    );
    // A different program writing a file of that name declares nothing.
    assert!(shiboken_written_headers("cp a b", &outs).is_empty());
}

/// Both readers split the command as the shell does: a quoted program
/// token plans the include walk AND declares the headers, never one
/// without the other.
#[test]
fn a_quoted_program_is_shiboken_to_both_readers() {
    let outs = vec![PathBuf::from("python/M/m_module_wrapper.cpp")];
    let cmd = "cd /b/python && \"/nix/store/x-shiboken6/bin/shiboken6\" \
                   --include-paths=a:b bindings.h t.xml";
    assert_eq!(
        shiboken_written_headers(cmd, &outs),
        vec![PathBuf::from("python/M/m_python.h")]
    );
    let (_, seeds) = super::shiboken_scan(cmd).expect("the walk is planned");
    assert_eq!(seeds, vec![PathBuf::from("bindings.h")]);
}

/// Each predicted header is a function of one declared wrapper source in
/// its own directory, so distinct declared sources (ninja lets no two
/// edges declare one) never predict one header.
#[test]
fn distinct_wrapper_sources_predict_distinct_headers() {
    let outs: Vec<PathBuf> = [
        "p/a_module_wrapper.cpp",
        "p/a_wrapper.cpp",
        "p/a_python_wrapper.cpp",
        "p/b_module_wrapper.cpp",
        "q/a_module_wrapper.cpp",
    ]
    .iter()
    .map(PathBuf::from)
    .collect();
    let got = shiboken_written_headers("shiboken6 x.h t.xml", &outs);
    let unique: std::collections::HashSet<_> = got.iter().collect();
    assert_eq!((got.len(), unique.len()), (5, 5), "{got:?}");
}

/// THE WIRING: the header must be a derivation OUTPUT
/// (`undeclared_outputs`) as well as ride to consumers; listed in only
/// the second, it stayed in the sandbox and the compile still failed.
#[test]
fn the_module_header_is_an_output_of_the_edge() {
    let outs = vec![PathBuf::from(
        "python/KCoreAddons/kcoreaddons_module_wrapper.cpp",
    )];
    let cmd = "cd /b/python && /nix/store/x-shiboken6/bin/shiboken6 --include-paths=a h.h t.xml";
    assert!(
        super::undeclared_outputs(&outs, Some(cmd), std::path::Path::new("/b"))
            .contains(&PathBuf::from("python/KCoreAddons/kcoreaddons_python.h"))
    );
}

/// THE STAMP: the list `build_task_derivation` touches. kcoreaddons'
/// edge, spelled as the real one (`cd` then bare `shiboken6`), carried
/// each wrapper source twice and touched each header twice; each is
/// named once, in first-seen order.
#[test]
fn each_written_header_is_stamped_once() {
    let src = |n: &str| PathBuf::from(format!("python/KCoreAddons/{n}"));
    let outs = vec![
        src("kcoreaddons_module_wrapper.cpp"),
        src("kaboutdata_wrapper.cpp"),
        src("kcoreaddons_module_wrapper.cpp"),
        src("kaboutdata_wrapper.cpp"),
    ];
    let cmd = "cd /b/python && shiboken6 --include-paths=/b/src:/s/lib h.h t.xml";
    assert_eq!(
        super::stamped_outputs(cmd, std::path::Path::new("/b"), &outs),
        vec![src("kcoreaddons_python.h"), src("kaboutdata_wrapper.h")]
    );
    assert!(super::stamped_outputs("cp a b", std::path::Path::new("/b"), &outs).is_empty());
}
