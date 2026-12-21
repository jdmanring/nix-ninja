use super::shared_library_spelling;

// THE ZERO CASE. A predicate that answered yes to everything would pass
// every positive test below and would put the alias targets on every
// link, which is the emission shape this narrowing exists to avoid.
#[test]
fn an_object_and_an_archive_are_not_shared_libraries() {
    assert!(!shared_library_spelling("src/main.c.o"));
    assert!(!shared_library_spelling("lib/libfoo.a"));
    assert!(!shared_library_spelling("prog"));
    assert!(!shared_library_spelling(""));
}

#[test]
fn both_spellings_of_a_shared_library_are_named() {
    assert!(shared_library_spelling("lib/libfoo.so"));
    assert!(shared_library_spelling("lib/liblapack.so.3"));
    assert!(shared_library_spelling("lib/liblapacke.so.3.12.0"));
}

// A DIRECTORY IS NOT THE FILE. `.so` in a parent component says nothing
// about the entry, and meson names per-target directories after their
// product: `src/libdav1d.so.7.0.0.p/x.c.o` is an object under a
// directory whose name ends in the shape this looks for.
#[test]
fn only_the_basename_is_read() {
    assert!(!shared_library_spelling(
        "src/libdav1d.so.7.0.0.p/dav1d_lib.c.o"
    ));
    assert!(!shared_library_spelling("lib.so.d/notalib"));
}

// A suffix that merely CONTAINS the letters is not the extension, and
// the versioned branch must not reach it: `.solib`, `.source`.
#[test]
fn a_longer_suffix_is_not_a_shared_library() {
    assert!(!shared_library_spelling("gen/table.solib"));
    assert!(!shared_library_spelling("doc/readme.source"));
}
