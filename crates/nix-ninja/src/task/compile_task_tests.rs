use super::is_compile_task;

// THE CASE THAT REGRESSED. CMake emits link depfiles, so its
// CMakeFiles/rules.ninja carries `deps = gcc` on the LINKER rules as
// well as the compiler ones - read off a generated file 2026-08-26,
// rule C_SHARED_LIBRARY_LINKER__capstone_shared_Release. Classifying
// that as a compile withheld the implicit-input blanket from every
// link, and zlib-ng died on a configure-generated version script its
// edge does not declare.
#[test]
fn a_link_with_gcc_deps_is_not_a_compile() {
    assert!(!is_compile_task(
        Some("gcc"),
        ["libz-ng.so.2.3.3"].into_iter()
    ));
    assert!(!is_compile_task(Some("gcc"), ["libcapstone.a"].into_iter()));
    assert!(!is_compile_task(Some("gcc"), ["zlib-ng-test"].into_iter()));
}

#[test]
fn a_compile_still_is_one() {
    assert!(is_compile_task(
        Some("gcc"),
        ["CMakeFiles/z.dir/deflate.c.o"].into_iter()
    ));
    assert!(is_compile_task(Some("gcc"), [".libs/hf_64.lo"].into_iter()));
    assert!(is_compile_task(Some("gcc"), ["a.o", "b.obj"].into_iter()));
}

// A mixed edge is not a compile: one non-object output is enough,
// because the rules this gates are all about a TU's closure.
#[test]
fn mixed_outputs_are_not_a_compile() {
    assert!(!is_compile_task(
        Some("gcc"),
        ["a.o", "libz.so"].into_iter()
    ));
}

// No outputs cannot be a compile, and the old expression would have
// said true for it: `all` over an empty iterator is vacuously true.
#[test]
fn no_outputs_is_not_a_compile() {
    let empty: [&str; 0] = [];
    assert!(!is_compile_task(Some("gcc"), empty.into_iter()));
}

// The deps half still gates: a custom command producing an object is
// not a compile edge, and never was.
#[test]
fn other_deps_are_never_a_compile() {
    assert!(!is_compile_task(None, ["x.o"].into_iter()));
    assert!(!is_compile_task(Some("msvc"), ["x.o"].into_iter()));
}
