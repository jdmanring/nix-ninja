use super::rewrite_str;

const REAL: &str = "/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-clang-22.1.8-lib";
const FAKE: &str = "/nix/store/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb-clang-22.1.8-lib";

fn map() -> Vec<(String, String)> {
    vec![(REAL.to_string(), FAKE.to_string())]
}

#[test]
fn an_occurrence_that_names_the_outer_output_is_rewritten() {
    let cmd = format!("clang -I{REAL}/include -c a.c -o a.o");
    assert!(rewrite_str(&cmd, &map()).contains(FAKE));
}

#[test]
fn a_bare_occurrence_at_the_start_of_a_token_is_rewritten() {
    assert_eq!(rewrite_str(REAL, &map()), FAKE);
}

#[test]
fn an_occurrence_inside_a_build_tree_path_is_left_alone() {
    // llvm/clang 22.1.8: cmake composes the install prefix onto a
    // BUILD-TREE path, so the file really is
    // <build_dir>/nix/store/<hash>-clang-22.1.8-lib/... and its NAME
    // merely contains the outer output. Rewriting that occurrence sends
    // the command to a path nothing declares, while the declared output
    // keeps the real spelling, so the task writes one place and is
    // checked at another. Normalized against the build directory the two
    // are identical but for the hash, which is why two readings of this
    // command line were published as the outer-output class before
    // either session opened the derivation.
    let cmd = format!("cp x.h /build/source{REAL}/lib/clang/22/include/x.h");
    assert_eq!(rewrite_str(&cmd, &map()), cmd);
}
