use super::{
    cmake_autogen_info_arg, cmake_autogen_referenced_dirs, cmake_autogen_referenced_files,
};

/// `HEADERS` and `SOURCES` entries are `[path, flags, ...]`, as in qtbase
/// 6.11.2's kept `Core_autogen.dir/AutogenInfo.json`; the sibling-dir
/// header is the one `QTlsBackendCertOnlyPlugin`'s autogen died on.
#[test]
fn an_autogen_plan_names_its_header_and_source_files() {
    let plan = r#"{
  "HEADERS": [
    ["/b/build/include/QtCore/qtcoreexports.h", "Mu", "LYSTEIFZSX/moc_qtcoreexports.cpp", null],
    ["/b/src/plugins/tls/shared/qasn1element_p.h", "Mu", "X/moc_qasn1element_p.cpp", null]
  ],
  "SOURCES": [["/b/src/plugins/tls/certonly/qtlsbackend_cert.cpp", "Mu", null]],
  "MOC_INCLUDES": ["/b/src/plugins/tls/certonly"]
}"#;
    assert_eq!(
        cmake_autogen_referenced_files(plan),
        vec![
            "/b/build/include/QtCore/qtcoreexports.h".to_string(),
            "/b/src/plugins/tls/shared/qasn1element_p.h".to_string(),
            "/b/src/plugins/tls/certonly/qtlsbackend_cert.cpp".to_string(),
        ]
    );
    assert!(cmake_autogen_referenced_files("not json").is_empty());
    assert!(cmake_autogen_referenced_files(r#"{"HEADERS": [["rel.h", "Mu"], "x"]}"#).is_empty());
}

/// THE REAL PLAN, reduced to the lists that matter, from qtbase 6.11.2's
/// `Core_autogen.dir/AutogenInfo.json`. The directories are what cmake
/// expands to find its headers, and `forkfd` is the one it died on.
#[test]
fn an_autogen_plan_names_the_directories_its_headers_live_in() {
    let plan = r#"{
  "MOC_INCLUDES": ["/b/build/include", "/b/src/3rdparty/forkfd", "/b/src/corelib"],
  "CMAKE_LIST_FILES": ["/b/src/corelib/CMakeLists.txt"],
  "CMAKE_SOURCE_DIR": "/b",
  "CMAKE_BINARY_DIR": "/b/build"
}"#;
    let got = cmake_autogen_referenced_dirs(plan);
    assert_eq!(
        got,
        vec![
            "/b/build/include".to_string(),
            "/b/src/3rdparty/forkfd".to_string(),
            "/b/src/corelib".to_string(),
            "/b/src/corelib/CMakeLists.txt".to_string(),
        ],
        "every absolute entry of both lists, in order, deduped"
    );
}

/// THE NEGATIVE CONTROLS. A plan that is not JSON, one with no lists, and
/// one whose entries are RELATIVE all contribute nothing: the caller
/// resolves these against a build dir it owns, and a relative path here
/// would be a guess.
#[test]
fn an_autogen_plan_that_names_nothing_absolute_contributes_nothing() {
    assert!(cmake_autogen_referenced_dirs("not json").is_empty());
    assert!(cmake_autogen_referenced_dirs("{}").is_empty());
    assert!(cmake_autogen_referenced_dirs(r#"{"MOC_INCLUDES": ["rel/path", 7]}"#).is_empty());
    assert!(cmake_autogen_referenced_dirs(r#"{"MOC_INCLUDES": null}"#).is_empty());
}

/// The trigger is the SUBTOOL, not the word: a cmake invocation that does
/// not run `cmake_autogen` has no plan.
#[test]
fn the_plan_is_taken_from_the_autogen_subtool() {
    assert_eq!(
        cmake_autogen_info_arg(&[
            "cmake".into(),
            "-E".into(),
            "cmake_autogen".into(),
            "/b/pi.json".into()
        ]),
        Some("/b/pi.json")
    );
    assert_eq!(
        cmake_autogen_info_arg(&["cmake".into(), "-E".into(), "touch".into(), "y".into()]),
        None
    );
}
