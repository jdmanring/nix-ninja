use super::uses_precompiled_header;

/// zxing-cpp's own compile line, trimmed to the flags that matter.
#[test]
fn cmake_pch_use_is_recognised() {
    assert!(uses_precompiled_header(
            "g++ -Winvalid-pch -include /build/source/build/core/CMakeFiles/ZXing.dir/cmake_pch.hxx -c a.cpp"
        ));
}

#[test]
fn an_ordinary_compile_is_not() {
    assert!(!uses_precompiled_header("g++ -O2 -I. -c a.cpp -o a.o"));
}

/// MESON puts this on every compile. Reading it as a PCH signal turned
/// the read-back off for every meson package there is.
#[test]
fn the_meson_default_warning_flag_is_not_a_pch() {
    assert!(!uses_precompiled_header(
        "c++ -Ihello.p -I. -Wall -Winvalid-pch -O0 -g -MD -MF x.d -o x.o -c ../src/main.cpp"
    ));
}

/// A substring is not a flag. `-includedir=` and a path ending in the
/// letters must not be read as `-include`, which a `contains` would do.
#[test]
fn a_flag_that_merely_starts_with_the_same_letters_is_not() {
    assert!(!uses_precompiled_header(
        "g++ --includedir=/usr/include -c a.cpp"
    ));
}
