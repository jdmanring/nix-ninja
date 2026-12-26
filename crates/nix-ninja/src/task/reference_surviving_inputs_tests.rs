use super::reference_surviving_inputs;
use harmonia_store_derivation::derivation::Derivation;
use harmonia_store_derivation::derived_path::SingleDerivedPath;
use harmonia_store_path::StoreDir;
use nix_ninja_task::derived_file::DerivedFile;
use rustc_hash::FxHashSet as HashSet;
use std::path::{Path, PathBuf};

fn store() -> StoreDir {
    StoreDir::new(Path::new("/nix/store")).unwrap()
}
fn upload(hash: &str, name: &str, build: &str) -> DerivedFile {
    DerivedFile {
        derived_path: SingleDerivedPath::Opaque(
            store().parse(&format!("/nix/store/{hash}-{name}")).unwrap(),
        ),
        build_path: PathBuf::from(build),
        rel_path: None,
    }
}

/// qtbase 6.11.2's Xml_autogen task: the upload of `include/QtCore/QtCore`
/// is dropped for the syncqt edge's output, and its store path also backs
/// the `.syncqt_staging` entry that stays. Dropping the first the way the
/// passes do leaves the second unreferenced; the reconciliation puts the
/// reference back, and only for an entry still in the manifest.
#[test]
fn a_dropped_entry_does_not_unreference_its_twin() {
    let st = store();
    let shown = upload(
        "qfy4xvpy89qp6pd8aj8ywzr7k4hdghqs",
        "QtCore",
        "include/QtCore/QtCore",
    );
    let staged = upload(
        "qfy4xvpy89qp6pd8aj8ywzr7k4hdghqs",
        "QtCore",
        "include/QtCore/.syncqt_staging/QtCore",
    );
    let gone = upload(
        "6zd1c66pp1qpjpryc2h3l8qgy3b94h4q",
        "qtaskbuilder.h",
        "../src/concurrent/qtaskbuilder.h",
    );
    let mut drv = Derivation::new(
        "ninja-build".parse().unwrap(),
        b"x86_64-linux".to_vec().into(),
        b"/b".to_vec().into(),
    );
    let mut set: HashSet<String> = HashSet::default();
    for i in [&shown, &staged, &gone] {
        drv.inputs.insert(i.derived_path.clone());
        set.insert(i.to_encoded(&st));
    }
    // The drop, as the shadowed-upload pass does it.
    for i in [&shown, &gone] {
        set.remove(&i.to_encoded(&st));
        drv.inputs.remove(&i.derived_path);
    }
    assert!(!drv.inputs.contains(&staged.derived_path), "the defect");

    let all = [shown.clone(), staged.clone(), gone.clone()];
    assert_eq!(
        reference_surviving_inputs(&mut drv, &set, all.iter(), &st),
        1
    );
    assert!(drv.inputs.contains(&staged.derived_path));
    assert!(
        !drv.inputs.contains(&gone.derived_path),
        "a dropped entry stays dropped"
    );
    // Complete references: nothing changes.
    let before = drv.inputs.clone();
    assert_eq!(
        reference_surviving_inputs(&mut drv, &set, all.iter(), &st),
        0
    );
    assert_eq!(drv.inputs, before);
}
