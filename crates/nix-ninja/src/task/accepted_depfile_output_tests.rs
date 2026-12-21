use super::accepted_depfile_output_of;
use std::path::PathBuf;

const CC: &str = "cc -MD -MF foo.o.d -c foo.c -o foo.o";

#[test]
fn a_compile_edge_with_a_relative_depfile_is_accepted() {
    assert_eq!(
        accepted_depfile_output_of(Some("foo.o.d"), Some(CC), None),
        Some(PathBuf::from("foo.o.d"))
    );
}

/// THE MESON-PYTHON CASE. meson's cython rule carries `depfile =
/// $out.dep` and NO `deps` line; the command is `cython -M $ARGS $in -o
/// $out`, which writes `<out>.dep`, and real ninja reads that file from
/// disk on every check. Refusing it here left the file out of the task's
/// outputs, so it was never placed and the edge could not be recorded:
/// `ninja explain: depfile '...pyx.c.dep' is missing` on every tree the
/// driver built, however many times it was built.
#[test]
fn a_rule_naming_a_generation_flag_needs_no_deps_line() {
    let cython = "cython -M $ARGS $in -o $out";
    assert_eq!(
        accepted_depfile_output_of(Some("t.pyx.c.dep"), Some(cython), None),
        Some(PathBuf::from("t.pyx.c.dep"))
    );
}

/// And a command that declares no depfile flag writes nothing, however
/// the rule is spelled.
#[test]
fn a_command_that_writes_no_depfile_is_refused() {
    assert_eq!(
        accepted_depfile_output_of(Some("foo.o.d"), Some("cc -c foo.c"), None),
        None
    );
}

/// An absolute or escaping path would be silently rebased into the
/// build dir, so it is left alone entirely.
#[test]
fn a_depfile_outside_the_build_dir_is_refused() {
    for d in ["/tmp/foo.o.d", "../foo.o.d"] {
        assert_eq!(
            accepted_depfile_output_of(Some(d), Some(CC), None),
            None,
            "{d} must not be adopted as an output"
        );
    }
}

#[test]
fn an_empty_depfile_path_is_refused() {
    assert_eq!(accepted_depfile_output_of(Some(""), Some(CC), None), None);
}

/// THE libvmaf REGRESSION. meson's nasm rule is `deps = gcc` with
/// `-MQ <target> -MF <path>` and NO generation flag. nasm writes nothing,
/// exits 0, and declaring the depfile an output fails the task on an
/// output the command never produces. `-MF` names a destination; it does
/// not ask for a depfile.
#[test]
fn nasm_naming_a_depfile_without_asking_for_one_is_refused() {
    let nasm = "nasm -f elf64 -I ../src/ -MQ src/cpuid.obj \
                    -MF src/cpuid.obj.ndep ../src/x86/cpuid.asm -o src/cpuid.obj";
    assert_eq!(
        accepted_depfile_output_of(Some("src/cpuid.obj.ndep"), Some(nasm), None),
        None,
        "-MF alone must not be read as a promise that anything writes it"
    );
}

/// And the same command WITH a generation flag is accepted, so the fix
/// narrows the gate rather than closing it.
#[test]
fn the_same_command_with_a_generation_flag_is_accepted() {
    let nasm = "nasm -f elf64 -MD -MQ src/cpuid.obj -MF src/cpuid.obj.ndep ../src/x86/cpuid.asm";
    assert_eq!(
        accepted_depfile_output_of(Some("src/cpuid.obj.ndep"), Some(nasm), None),
        Some(PathBuf::from("src/cpuid.obj.ndep"))
    );
}

/// The flag can live in the rspfile rather than the command line.
#[test]
fn the_depfile_flag_is_honoured_from_the_rspfile() {
    assert_eq!(
        accepted_depfile_output_of(
            Some("foo.o.d"),
            Some("cc @foo.rsp"),
            Some("-MD -MF foo.o.d -c foo.c")
        ),
        Some(PathBuf::from("foo.o.d"))
    );
}
