use super::libsize_report_writes;
use std::path::{Path, PathBuf};

/// pybind11's link edge as the B round ran it: the report is declared,
/// absolute or spelled under the command's `cd`; a link that runs no
/// libsize.py and a report outside the build dir declare nothing.
#[test]
fn the_report_a_libsize_run_writes_is_declared() {
    let b = Path::new("/build/source/build");
    let link = "/bin/g++ -shared -o tests/m.so tests/a.o && cd /build/source/build/tests && /nix/store/p-python3/bin/python3.14 /build/source/tests/../tools/libsize.py";
    assert_eq!(
        libsize_report_writes(
            &format!(
                "{link} /build/source/build/tests/m.so /build/source/build/tests/sosize-m.so.txt"
            ),
            b
        ),
        vec![PathBuf::from("tests/sosize-m.so.txt")]
    );
    assert_eq!(
        libsize_report_writes(&format!("{link} m.so sosize-m.so.txt"), b),
        vec![PathBuf::from("tests/sosize-m.so.txt")]
    );
    assert!(libsize_report_writes(&format!("{link} m.so /tmp/sosize.txt"), b).is_empty());
    assert!(libsize_report_writes("/bin/g++ -shared -o tests/m.so tests/a.o", b).is_empty());
    // The wiring: the link edge's undeclared outputs carry it.
    let cmd = format!("{link} m.so sosize-m.so.txt");
    assert!(
        super::undeclared_outputs(&[PathBuf::from("tests/m.so")], Some(&cmd), b)
            .contains(&PathBuf::from("tests/sosize-m.so.txt"))
    );
}
