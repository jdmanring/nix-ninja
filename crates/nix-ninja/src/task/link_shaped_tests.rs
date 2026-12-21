use super::link_shaped_outputs;

/// THE REGRESSION. libaio compiles to `.ol` and keyutils to `.os`;
/// neither is in any object allowlist, and both packages died with one
/// declared input after discovery was gated on being provably a compile.
#[test]
fn an_unfamiliar_object_suffix_is_not_a_link() {
    // THREE PACKAGES, THREE SUFFIXES, ONE DEFECT. All measured from a
    // distribution round: libaio writes `.ol`, keyutils `.os`, dhcpcd
    // `.So` with a capital S. None is in any object allowlist anyone
    // would write, which is the argument for asking the other question.
    assert!(!link_shaped_outputs(["io_queue_init.ol"].into_iter()));
    assert!(!link_shaped_outputs(["keyutils.os"].into_iter()));
    assert!(!link_shaped_outputs(["udev.So"].into_iter()));
    assert!(!link_shaped_outputs(["a.o"].into_iter()));
    assert!(!link_shaped_outputs(["a.obj", "b.o"].into_iter()));
}

/// THE CASE THE GATE EXISTS FOR. CMake writes a depfile on its linker
/// rules, so a link reaching discovery is what routed every CMake target
/// through the dynamic path and named its output `out`.
#[test]
fn a_library_or_executable_is_a_link() {
    assert!(link_shaped_outputs(["libZXing.so.3.1.1"].into_iter()));
    assert!(link_shaped_outputs(["libfoo.so"].into_iter()));
    assert!(link_shaped_outputs(["libfoo.a"].into_iter()));
    assert!(link_shaped_outputs(["hello"].into_iter()));
    assert!(link_shaped_outputs(["build/bin/app"].into_iter()));
}

/// A DOT IN A DIRECTORY IS NOT AN EXTENSION. `build.dir/app` is an
/// executable, and testing the whole path for a dot calls it a compile.
#[test]
fn a_dot_in_a_parent_directory_does_not_make_it_an_object() {
    assert!(link_shaped_outputs(["CMakeFiles/x.dir/app"].into_iter()));
}

/// AND THE SAME MISTAKE IN THE OTHER DIRECTION, which shipped: meson
/// puts a shared library's objects under `<target>.so.p/`, so the path
/// carries `.so.` in a directory component while the file is an object.
/// Testing the whole path switched discovery off for every object of
/// every shared library, and `example-shared-lib` died on its own
/// header.
#[test]
fn a_shared_library_object_directory_does_not_make_an_object_a_link() {
    assert!(!link_shaped_outputs(
        ["libword1.so.p/word1lib.c.o"].into_iter()
    ));
    assert!(!link_shaped_outputs(["foo.so.p/bar.c.o"].into_iter()));
    // The library itself, in the same tree, still is one.
    assert!(link_shaped_outputs(["libword1.so.1.2.3"].into_iter()));
}

/// MIXED OUTPUTS ARE NOT A LINK, so a rule emitting an object beside
/// anything else still discovers.
#[test]
fn a_mixed_output_set_is_not_a_link() {
    assert!(!link_shaped_outputs(["libfoo.so", "foo.o"].into_iter()));
}

/// No outputs is not a link, and must not switch discovery off.
#[test]
fn no_outputs_is_not_a_link() {
    assert!(!link_shaped_outputs(std::iter::empty()));
}
