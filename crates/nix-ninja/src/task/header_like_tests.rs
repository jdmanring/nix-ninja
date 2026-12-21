use super::header_like;
use std::path::Path;

/// THE ONE THAT MATTERED. CMake generates `cmake_pch.hxx`, and `.hxx`
/// was in none of the three copies of this list. A generated header
/// reached through a phony would have been dropped from the compile's
/// inputs and the task would have died on its own include, which is the
/// `.ol` regression wearing a different suffix.
#[test]
fn the_cmake_precompiled_header_spelling_is_a_header() {
    assert!(header_like(Path::new(
        "core/CMakeFiles/x.dir/cmake_pch.hxx"
    )));
}

#[test]
fn the_conventional_spellings_are_headers() {
    for h in [
        "a.h", "a.H", "a.hh", "a.hp", "a.hpp", "a.hxx", "a.h++", "a.inc", "a.ipp", "a.inl", "a.tcc",
    ] {
        assert!(header_like(Path::new(h)), "{h} should be header-shaped");
    }
}

/// THE FILTER'S PURPOSE, which is why this list is an allowlist rather
/// than an inverted test: expanding a phony otherwise drags generated
/// objects and sources into one translation unit's closure.
#[test]
fn objects_and_sources_are_not_headers() {
    for n in ["a.o", "a.c", "a.cpp", "a.gen.cc", "a.so", "app"] {
        assert!(!header_like(Path::new(n)), "{n} must not be header-shaped");
    }
}
