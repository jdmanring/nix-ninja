use super::{importable_subpackages, Scratch};
use std::fs;

// Scratch, the helper this file already has, rather than a dev
// dependency: `Cargo.toml` and `Cargo.lock` are inside the task binary's
// fileset, so adding a crate for a unit test re-keys every banked
// compile in the consumer's store.
fn dir(name: &str, entries: &[(&str, bool)]) -> Scratch {
    let td = Scratch::new(format!("nn-subpkg-{name}-{}", std::process::id()));
    for (entry, is_pkg) in entries {
        let p = td.join(entry);
        fs::create_dir_all(&p).expect("mkdir");
        if *is_pkg {
            fs::write(p.join("__init__.py"), b"").expect("write");
        }
    }
    td
}

#[test]
fn a_sys_path_root_reports_its_packages() {
    let td = dir(
        "root",
        &[("jinja2", true), ("markupsafe", true), ("docs", false)],
    );
    let mut got: Vec<String> = importable_subpackages(&td)
        .expect("read")
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    got.sort();
    assert_eq!(got, vec!["jinja2", "markupsafe"]);
}

#[test]
fn a_data_tree_reports_none() {
    // gobject-introspection's shape: directories and files, no package.
    // The over-cap fallback keys on this being empty, and answering with
    // an empty upload instead of refusing is what took 110 derivations.
    let td = dir("data", &[("annotations", false), ("scanner", false)]);
    fs::write(td.join("test.h"), b"int x;").expect("write");
    assert!(importable_subpackages(&td).expect("read").is_empty());
}

#[test]
fn a_loose_init_py_is_not_a_package_directory() {
    // An __init__.py at the ROOT makes `dir` itself a package; it does
    // not make `dir` a sys.path root holding packages. Counting it would
    // let the fallback proceed on a directory whose files it never
    // uploads, which is the silent case wearing a different shape.
    let td = dir("loose", &[("data", false)]);
    fs::write(td.join("__init__.py"), b"").expect("write");
    assert!(importable_subpackages(&td).expect("read").is_empty());
}

#[test]
fn a_plain_file_named_like_a_package_is_not_one() {
    let td = dir("file", &[]);
    fs::write(td.join("jinja2"), b"not a directory").expect("write");
    assert!(importable_subpackages(&td).expect("read").is_empty());
}

#[test]
fn an_unreadable_directory_is_an_error_not_an_empty_answer() {
    // The zero case that matters: a read failure must not arrive as "no
    // packages here", because the caller turns that into a refusal whose
    // message names the wrong cause.
    let missing = std::path::Path::new("/nonexistent-dir-for-this-test/x");
    assert!(importable_subpackages(missing).is_err());
}
