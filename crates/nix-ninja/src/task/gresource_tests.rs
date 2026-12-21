use super::{gresource_file_names, gresource_invocation, gresource_referenced_files};
use std::path::{Path, PathBuf};

/// glib's own manifest, and the tag shapes a hand-written scan gets
/// wrong: a self-closing `<file/>`, an element whose name only STARTS
/// with "file", and attributes before the content.
#[test]
fn every_file_element_yields_its_content_and_nothing_else_does() {
    let text = r#"<?xml version="1.0" encoding="UTF-8"?>
<gresources>
  <gresource prefix="/digit_test">
    <file>test1.txt</file>
    <file alias="two.txt" compressed="true">sub/test2.txt</file>
    <file/>
    <fileset>not-a-file.txt</fileset>
  </gresource>
</gresources>"#;
    assert_eq!(
        gresource_file_names(text),
        vec!["test1.txt".to_string(), "sub/test2.txt".to_string()]
    );
}

/// KEYED ON THE TOOL. A `.gresource.xml` token on any other command line
/// names a document nothing reads the interior of.
#[test]
fn only_the_tool_opens_the_manifest() {
    let other: Vec<String> = ["cp", "a.gresource.xml", "b.gresource.xml"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert!(gresource_invocation(&other).is_none());

    let args: Vec<String> = [
        "/nix/store/x/bin/glib-compile-resources",
        "--target=gio/tests/digit_test_resources.h",
        "--sourcedir=/build/glib-2.88.3/gio/tests",
        "--internal",
        "--generate",
        "--manual-register",
        "../gio/tests/111_digit_test.gresource.xml",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let (docs, dirs) = gresource_invocation(&args).expect("the tool is named");
    assert_eq!(
        docs,
        vec![PathBuf::from("../gio/tests/111_digit_test.gresource.xml")]
    );
    assert_eq!(dirs, vec![PathBuf::from("/build/glib-2.88.3/gio/tests")]);
}

/// The candidate set is every base crossed with every name: the caller's
/// existence check picks the one that is there, exactly as the tool's
/// own search does. The manifest's own directory is a base because that
/// is the tool's default when no `--sourcedir` is given.
#[test]
fn a_listed_file_is_offered_under_every_source_directory() {
    let root = &std::env::temp_dir().join(format!("nn-gres-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(root);
    std::fs::create_dir_all(root.join("gio/tests")).expect("mkdir");
    std::fs::write(
        root.join("gio/tests/d.gresource.xml"),
        "<gresources><gresource><file>test1.txt</file></gresource></gresources>",
    )
    .expect("write");

    let got = gresource_referenced_files(
        root,
        &[PathBuf::from("gio/tests/d.gresource.xml")],
        &[PathBuf::from("/build/glib-2.88.3/gio/tests")],
    );
    assert_eq!(
        got,
        vec![
            PathBuf::from("/build/glib-2.88.3/gio/tests/test1.txt"),
            root.join("gio/tests/test1.txt"),
        ]
    );
    let _ = std::fs::remove_dir_all(root);
}

/// An unreadable manifest is not an error here: the reader is one route
/// among several and a missing document means it has nothing to say.
#[test]
fn an_absent_manifest_yields_nothing() {
    assert!(gresource_referenced_files(
        Path::new("/nonexistent"),
        &[PathBuf::from("gone.gresource.xml")],
        &[]
    )
    .is_empty());
}
