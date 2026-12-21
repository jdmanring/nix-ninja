use super::soname_link_edge;

// onetbb 2022.3.0's own edge, from its build.ninja.
const CMD: &str = "cd /build/source/build/gnu_16.2_cxx11_64_release && \
        cmake -E cmake_symlink_library libtbbmalloc.so.2.17 libtbbmalloc.so.2 libtbbmalloc.so";

#[test]
fn the_symlink_edge_is_recognised() {
    assert!(soname_link_edge(
        CMD,
        &["gnu/libtbbmalloc.so.2.17"],
        &["gnu/libtbbmalloc.so.2", "gnu/libtbbmalloc.so"],
    ));
}

#[test]
fn a_link_with_the_same_shape_is_not() {
    assert!(!soname_link_edge(
        "g++ -shared -o gnu/libfoo.so gnu/libbar.so",
        &["gnu/libbar.so"],
        &["gnu/libfoo.so"],
    ));
    assert!(!soname_link_edge(CMD, &["a.o"], &["gnu/libtbbmalloc.so.2"]));
}
