use super::compiler_assignment_bare_programs;

#[test]
fn a_bare_compiler_handed_by_assignment_is_a_program_and_a_path_is_not() {
    // meson's g-ir-scanner wrapper, as NetworkManager's NM-1.0 gir edge runs it.
    assert_eq!(
            compiler_assignment_bare_programs(
                "env PKG_CONFIG=/nix/store/x-pkg-config/bin/pkg-config CC=gcc CFLAGS= /nix/store/y/bin/g-ir-scanner --quiet"
            ),
            vec!["gcc".to_string()]
        );
    assert_eq!(
        compiler_assignment_bare_programs("env CC=\"clang\" CXX=clang++ tool"),
        vec!["clang".to_string(), "clang++".to_string()]
    );
    // Controls: an absolute compiler asks PATH for nothing; other
    // assignments and a `CC` operand are not compiler assignments.
    assert!(compiler_assignment_bare_programs("env CC=/nix/store/z/bin/gcc tool").is_empty());
    assert!(compiler_assignment_bare_programs("env CFLAGS= LD=ld tool CC").is_empty());
}

/// The program that lets a `-c` with no depfile stand as a compile.
#[test]
fn a_c_compiler_driver_is_named_by_its_file_name_only() {
    use super::is_c_compiler_driver as cc;
    for yes in [
        "/nix/store/x-clang-wrapper/bin/clang",
        "gcc",
        "g++",
        "cc",
        "c++",
        "clang++",
        "clang-22",
        "gcc-14.2",
        "x86_64-unknown-linux-musl-gcc",
        "aarch64-linux-gnu-g++",
    ] {
        assert!(cc(yes), "{yes}");
    }
    // Controls: `-c` means something else to these.
    for no in [
        "tar",
        "python3",
        "grep",
        "/bin/sh",
        "gcc-ar",
        "clang-format",
        "ccache",
        "ld",
    ] {
        assert!(!cc(no), "{no}");
    }
}
