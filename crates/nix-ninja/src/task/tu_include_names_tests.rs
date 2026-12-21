use super::{compile_artifact_shaped, tu_include_names};
use std::path::Path;

/// qtbase's shape: a generated `.cpp` the TU includes must be named, and
/// a generated `.cpp` it does not include must not be, or the filter's
/// control arm (perfetto's `.gen.cc` world) collapses.
#[test]
fn a_generated_source_the_tu_includes_is_named_and_a_sibling_is_not() {
    let dir = std::env::temp_dir().join(format!("nn-tu-includes-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let tu = dir.join("qobject.cpp");
    std::fs::write(
        &tu,
        "#include <QtCore/qobject.h>\n#include \"moc_qobject.cpp\"\n",
    )
    .unwrap();
    let names = tu_include_names([tu, dir.join("absent.cpp")]);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(names.contains(Path::new("moc_qobject.cpp").as_os_str()));
    assert!(names.contains(Path::new("qobject.h").as_os_str()));
    assert!(!names.contains(Path::new("moc_qdirlisting.cpp").as_os_str()));
    // Both are artifact shaped; only the named one may survive the filter.
    assert!(compile_artifact_shaped(Path::new("moc_qobject.cpp")));
    assert!(compile_artifact_shaped(Path::new("moc_qdirlisting.cpp")));
}
