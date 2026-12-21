use super::include_dirs_named;
use std::path::Path;

/// glib's gio shape: the build-tree twin of an in-tree subproject,
/// relative, beside the source-tree one that climbs out.
#[test]
fn every_spelling_gcc_checks_is_read_relative_to_the_build_dir() {
    let bd = Path::new("/build/source/build");
    let got = include_dirs_named(
        "gcc -Isubprojects/gvdb -I../subprojects/gvdb -iquote . -isystem /build/source/build/gen/ \
             -idirafter/nix/store/x-glibc/include -I /build/source/build/gio -c a.c -o a.o",
        bd,
    );
    assert_eq!(
        got,
        vec![
            "subprojects/gvdb".to_string(),
            "../subprojects/gvdb".to_string(),
            ".".to_string(),
            "gen".to_string(),
            "gio".to_string(),
        ]
    );
}
