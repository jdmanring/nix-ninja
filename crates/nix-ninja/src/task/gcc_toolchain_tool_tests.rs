use super::gcc_toolchain_tools_named;

/// dtc's own command, and it is the shape that matters: the tool is
/// execed by a shell command after `&&`, which is why an execve trace
/// over a link could not enumerate it.
#[test]
fn an_archive_command_names_gcc_ar() {
    let got = gcc_toolchain_tools_named(
        "/bin/sh -c \"rm -f tests/libtrees.a && \
             gcc-ar csrDT tests/libtrees.a tests/libtrees.a.p/trees.S.o\"",
    );
    assert_eq!(got, vec!["gcc-ar"]);
}

/// THE GATE IS WHAT KEEPS THIS FREE. The emitted PATH is part of every
/// derivation's key, so a command naming none of these must add no
/// entry - an unconditional one re-keys every task there is.
#[test]
fn an_ordinary_compile_names_none() {
    assert!(gcc_toolchain_tools_named("gcc -c a.c -o a.o").is_empty());
    assert!(gcc_toolchain_tools_named("ar rcs libx.a a.o").is_empty());
}

/// A WHOLE TOKEN, never a substring. A path that ends in the tool's name
/// is already resolved and needs no PATH entry, and matching it would
/// re-key the task that carries it for nothing.
#[test]
fn a_path_ending_in_the_name_is_not_a_bare_name() {
    assert!(gcc_toolchain_tools_named("/nix/store/x/bin/gcc-ar rcs libx.a a.o").is_empty());
    assert!(gcc_toolchain_tools_named("gcc -o gcc-arch a.o").is_empty());
}

/// All three are the same wrapper family and a package using one may use
/// the others in the same command.
#[test]
fn the_family_is_three() {
    let got = gcc_toolchain_tools_named("sh -c \"gcc-ranlib x.a && gcc-nm x.a\"");
    assert_eq!(got, vec!["gcc-nm", "gcc-ranlib"]);
}
