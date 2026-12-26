use super::{DerivedFile, InputSet};
use harmonia_store_derivation::derived_path::SingleDerivedPath;
use std::path::{Path, PathBuf};

fn file(store: &str, build: &str) -> DerivedFile {
    let name = format!("00000000000000000000000000000000-{store}");
    DerivedFile::new(
        SingleDerivedPath::Opaque(name.parse().unwrap()),
        PathBuf::from(build),
        None,
    )
}

/// A clone shares the record until one of the two is changed, and the change
/// is that one's alone.
#[test]
fn a_changed_clone_leaves_the_other_as_it_was() {
    let one = file("a", "a.h");
    let mut two = one.clone();
    assert!(std::ptr::eq(&*one, &*two), "one record");
    two.build_path = PathBuf::from("b.h");
    assert_eq!(one.build_path, Path::new("a.h"));
    assert_eq!(two.build_path, Path::new("b.h"));
}

/// One file a build path: `put` takes the place of the one there,
/// `put_if_absent` leaves it.
#[test]
fn a_step_has_one_input_for_a_build_path() {
    let mut set = InputSet::default();
    let store = |set: &InputSet| set.get(Path::new("x/a.h")).map(|f| f.derived_path.clone());
    set.put_if_absent(&file("first", "x/a.h"));
    set.put_if_absent(&file("second", "x/a.h"));
    assert!(store(&set) == Some(file("first", "").derived_path.clone()));
    set.put(file("third", "x/a.h"));
    assert!(store(&set) == Some(file("third", "").derived_path.clone()));
    set.put(file("b", "x/b.h"));
    assert!(set.contains(Path::new("x/b.h")) && set.iter().count() == 2);
    assert!(set.remove(Path::new("x/a.h")) && !set.remove(Path::new("x/a.h")));
    assert_eq!(set.paths().collect::<Vec<_>>(), [Path::new("x/b.h")]);
    assert_eq!(set.into_files().len(), 1);
}
