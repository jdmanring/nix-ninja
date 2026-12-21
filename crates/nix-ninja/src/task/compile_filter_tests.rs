use super::compile_filter_drops as drops;
use std::path::Path;

/// A generated `.cpp` reached through a phony is dropped from a compile
/// unless the unit names it or the edge declares it: bluez-qt's units are
/// generated (nothing to read), and each declares `| src/moc_X.cpp`.
#[test]
fn a_declared_generated_source_survives_the_compile_filter() {
    let none = Default::default();
    let moc = Path::new("src/moc_dbusobjectmanager.cpp");
    assert!(
        drops(true, false, moc, &none),
        "an undeclared one is dropped"
    );
    assert!(!drops(true, true, moc, &none), "a declared one is kept");
    assert!(!drops(false, false, moc, &none), "a direct visit is kept");
    let mut named = rustc_hash::FxHashSet::default();
    named.insert(std::ffi::OsString::from("moc_dbusobjectmanager.cpp"));
    assert!(
        !drops(true, false, moc, &named),
        "one the unit names is kept"
    );
    assert!(!drops(true, false, Path::new("src/x.h"), &none));
}

/// A KEPT case only the artifact-shape guard can answer for. Every file
/// the arm above keeps is kept by another guard (declared, a direct
/// visit, a unit naming it, a header suffix), so a shape predicate that
/// also claimed data would still pass it. The names are the class's
/// (libid3tag, openal-soft), whose units do name the file and are kept
/// by `named_by_tu` today; the empty set here is the filter as it stood
/// when the class was found, before that guard existed.
#[test]
fn phony_reached_data_no_unit_names_is_kept() {
    let none = Default::default();
    for n in ["genre.dat", "default_hrtf.txt"] {
        assert!(!drops(true, false, Path::new(n), &none), "{n}");
    }
}
