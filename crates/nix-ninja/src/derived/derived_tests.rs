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

/// A path is found under every spelling `Path` holds equal, by the hash kept
/// from an earlier set as by a new one, and a changed path has a new hash.
#[test]
fn a_kept_hash_is_the_one_its_path_has() {
    let spelled = [
        "a.h", "./a.h", "x/a.h", "x//a.h", "x/./a.h", "x/a.h/", "../a.h", "/x/a.h", "",
    ];
    for one in spelled {
        let mut f = file("a", one);
        let mut set = InputSet::default();
        set.put(f.clone());
        for other in spelled {
            let same = Path::new(one) == Path::new(other);
            assert_eq!(set.contains(Path::new(other)), same, "{one} {other}");
            let mut both = InputSet::default();
            both.put(f.clone());
            both.put_if_absent(&file("b", other));
            assert_eq!(
                both.iter().count(),
                if same { 1 } else { 2 },
                "{one} {other}"
            );
        }
        f.build_path = PathBuf::from("moved.h");
        let mut set = InputSet::default();
        set.put(f);
        assert!(set.contains(Path::new("moved.h")), "{one}");
    }
}

/// The order files are met in is that of a set hashing the path itself: a
/// reader that takes the first of several takes the one it did.
#[test]
fn a_kept_hash_leaves_the_order_as_it_was() {
    let paths = (0..300).map(|i| format!("../d{}/f{i}.h", i % 7));
    let mut set = InputSet::default();
    let mut plain = rustc_hash::FxHashSet::default();
    for p in paths {
        set.put(file("a", &p));
        plain.replace(PathBuf::from(p));
    }
    assert!(set.paths().eq(plain.iter()));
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
