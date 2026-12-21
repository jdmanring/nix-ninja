use super::define_names_outer_path;

const OUT: &str = "/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-nss-3.112.5";

fn outer() -> Vec<String> {
    vec![OUT.to_string()]
}

#[test]
fn a_define_naming_the_outer_output_takes_the_raw_arm() {
    assert!(define_names_outer_path(
        &format!("gcc -DNIX_NSS_LIBDIR=\"{OUT}/lib/\" -c a.c -o a.o"),
        &outer()
    ));
}

#[test]
fn a_separate_d_and_path_takes_the_raw_arm() {
    // `gcc -D FOO="<out>/lib"`: argv `-D`, `FOO="<out>/lib"`.
    assert!(define_names_outer_path(
        &format!("gcc -D FOO=\"{OUT}/lib\" -c a.c -o a.o"),
        &outer()
    ));
}

// THE ZERO CASE: an -I path and the output itself keep the placeholder.
#[test]
fn an_include_of_the_outer_output_keeps_the_placeholder() {
    assert!(!define_names_outer_path(
        &format!("gcc -I{OUT}/private/nss -c a.c -o a.o"),
        &outer()
    ));
}

#[test]
fn no_outer_output_means_no_raw_arm() {
    assert!(!define_names_outer_path("gcc -DFOO=1 -c a.c -o a.o", &[]));
}

#[test]
fn a_define_in_nix_cflags_compile_takes_the_raw_arm() {
    use std::collections::HashMap;
    let vars: HashMap<String, String> = [(
        "NIX_CFLAGS_COMPILE".to_string(),
        format!("-Wno-error -DNIX_NSS_LIBDIR=\"{OUT}/lib/\" -DNSS_USE_64=1 -fno-lto"),
    )]
    .into_iter()
    .collect();
    assert!(super::wrapper_defines_outer_path(&vars, &outer()));
}

#[test]
fn an_include_in_nix_cflags_compile_keeps_the_placeholder() {
    use std::collections::HashMap;
    let vars: HashMap<String, String> = [(
        "NIX_CFLAGS_COMPILE".to_string(),
        format!("-I{OUT}/private/nss"),
    )]
    .into_iter()
    .collect();
    assert!(!super::wrapper_defines_outer_path(&vars, &outer()));
}

// The rewritten value must NOT take the raw arm: after the placeholder
// rewrite the real path is gone and nothing compiled-time remains.
// The production call site reads the PRE-rewrite copy for exactly
// this reason (nss secload, 2026-11-04: the predicate fired on raw
// values and never in production until then).
#[test]
fn a_rewritten_define_keeps_the_placeholder() {
    use std::collections::HashMap;
    let placeholder = "/nix/store/hjbdq8s5j5dkn2a110sy8zlhfcs4lxsx-nss-3.112.5";
    let vars: HashMap<String, String> = [(
        "NIX_CFLAGS_COMPILE".to_string(),
        format!("-Wno-error -DNIX_NSS_LIBDIR=\"{placeholder}/lib/\" -DNSS_USE_64=1 -fno-lto"),
    )]
    .into_iter()
    .collect();
    assert!(!super::wrapper_defines_outer_path(&vars, &outer()));
}
