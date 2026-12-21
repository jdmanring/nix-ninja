use super::*;

// fontforge's compile, the include flags as spelled: a source-tree `-I`
// above the build dir must stay a climb, a store `-isystem` must go.
#[test]
fn a_store_include_dir_is_dropped_and_a_source_dir_is_climbed_to() {
    let cmd = "gcc -I/build/source/fontforge -I/build/source/build/inc \
                   -isystem /nix/store/dmfq3354-freetype-2.14.3-dev/include/freetype2 \
                   -c /build/source/fontforge/freetype.c";
    let dirs = macro_arm_include_dirs(cmd, Path::new("/build/source/build"));
    assert_eq!(
        dirs,
        vec![PathBuf::from("../fontforge"), PathBuf::from("inc")],
        "{dirs:?}"
    );
}
