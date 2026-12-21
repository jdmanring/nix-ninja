use super::ical_glib_generator_writes;
use std::path::{Path, PathBuf};

#[test]
fn the_libical_generator_declares_the_header_it_writes_where_it_runs() {
    let bd = Path::new("/build/source/build");
    let want = vec![PathBuf::from("src/libical-glib/libical-glib.h")];
    // As CMake writes it: an absolute `cd` into the subdirectory.
    assert_eq!(
            ical_glib_generator_writes(
                "cd /build/source/build/src/libical-glib && /build/source/build/bin/ical-glib-src-generator /build/source/src/libical-glib/tools /build/source/src/libical-glib/api",
                bd
            ),
            want
        );
    // As the driver rewrites it: relative spellings.
    assert_eq!(
            ical_glib_generator_writes(
                "cd src/libical-glib && ../../bin/ical-glib-src-generator ../../../src/libical-glib/tools ../../../src/libical-glib/api",
                bd
            ),
            want
        );
    // The cross-compiling import, run without a `cd`: the build root.
    assert_eq!(
        ical_glib_generator_writes("/x/bin/native-ical-glib-src-generator t a", bd),
        vec![PathBuf::from("libical-glib.h")]
    );
    // Controls: another program, and the name as an argument.
    assert!(
        ical_glib_generator_writes("cd src/libical-glib && ../../bin/other-generator t a", bd)
            .is_empty()
    );
    assert!(ical_glib_generator_writes("cp bin/ical-glib-src-generator x", bd).is_empty());
}
