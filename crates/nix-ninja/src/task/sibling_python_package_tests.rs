use super::{sibling_python_package, Scratch};
use std::fs;

#[test]
fn a_namespace_directory_counts_only_where_a_sibling_imports_it() {
    let d = Scratch::new(format!("nn-nspkg-{}", std::process::id()));
    for sub in ["mojo/public/tools", "regular", "data", "json"] {
        fs::create_dir_all(d.join(sub)).unwrap();
    }
    fs::write(d.join("regular/__init__.py"), "").unwrap();
    let imported: Vec<String> = ["mojo", "json"].map(String::from).to_vec();
    assert!(sibling_python_package(&d.join("mojo"), &imported));
    assert!(sibling_python_package(&d.join("regular"), &[]));
    // Not imported, and no __init__.py: a data directory.
    assert!(!sibling_python_package(&d.join("data"), &imported));
    // A stdlib name resolves to the stdlib, never a directory beside it.
    assert!(!sibling_python_package(&d.join("json"), &imported));
    assert!(!sibling_python_package(&d.join("absent"), &imported));
}
