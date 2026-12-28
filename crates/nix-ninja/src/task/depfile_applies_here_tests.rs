use super::depfile_read_back;
use rustc_hash::FxHashMap as HashMap;
use std::path::{Path, PathBuf};

fn fixture(tag: &str, dep_body: &str) -> super::Scratch {
    let d = super::Scratch::new(format!("nnapp-{tag}-{}", std::process::id()));
    std::fs::write(d.join("a.c"), "int x;\n").unwrap();
    std::fs::write(d.join("a.o.d"), dep_body).unwrap();
    d
}

/// A depfile from another filesystem is not an answer. The task that
/// wrote it had a generated header materialized in its sandbox; a later
/// invocation reads it back against the outer build directory, which
/// never received one. A path that is neither on disk nor declared is a
/// file this build cannot supply, so the record does not apply and the
/// scan runs instead.
#[test]
fn a_path_this_build_cannot_supply_refuses_the_read_back() {
    let d = fixture("absent", "a.o: a.c \\\n gen/version.h\n");
    assert!(depfile_read_back(
        &d,
        Path::new("/nonexistent-store"),
        Some(Path::new("a.o.d")),
        &[PathBuf::from("a.c")],
        None,
    )
    .is_none());
}

/// The same path, declared, is fine. A generated header that is an input
/// of this task is supplied by its producing edge, and the upload filter
/// skips it - refusing here would throw away the read-back for the case
/// it handles correctly.
#[test]
fn a_declared_generated_header_keeps_the_read_back() {
    let d = fixture("declared", "a.o: a.c \\\n gen/version.h\n");
    let declared: HashMap<PathBuf, PathBuf> = HashMap::from_iter([(
        PathBuf::from("gen/version.h"),
        PathBuf::from("gen/version.h"),
    )]);
    let got = depfile_read_back(
        &d,
        Path::new("/nonexistent-store"),
        Some(Path::new("a.o.d")),
        &[PathBuf::from("a.c")],
        Some(&declared),
    );
    assert_eq!(
        got,
        Some(vec![PathBuf::from("a.c"), PathBuf::from("gen/version.h")])
    );
}

/// The two above are one claim and nothing said so. They are the same
/// depfile answered two ways, and the property is that the map argument
/// changes the ANSWER rather than supplying a default: a caller that has
/// a map and passes `None` silently takes the no-evidence branch and
/// loses its read-back. Split across two tests with two fixtures, an
/// edit can move one and leave the other green, and the asymmetry that
/// makes the argument load-bearing is what disappears.
///
/// Asserted here on one fixture, so the two outcomes cannot drift apart.
/// The `assert_ne` is the half that matters - equal results would mean
/// the argument is inert, which is exactly what a passing pair of
/// separate tests would still allow.
#[test]
fn the_map_argument_changes_the_answer_not_a_default() {
    let d = fixture("asymmetry", "a.o: a.c \\\n gen/version.h\n");
    let declared: HashMap<PathBuf, PathBuf> = HashMap::from_iter([(
        PathBuf::from("gen/version.h"),
        PathBuf::from("gen/version.h"),
    )]);
    let without = depfile_read_back(
        &d,
        Path::new("/nonexistent-store"),
        Some(Path::new("a.o.d")),
        &[PathBuf::from("a.c")],
        None,
    );
    let with = depfile_read_back(
        &d,
        Path::new("/nonexistent-store"),
        Some(Path::new("a.o.d")),
        &[PathBuf::from("a.c")],
        Some(&declared),
    );
    assert_ne!(without, with, "the map argument must not be inert");
    assert!(without.is_none(), "no map means no evidence, so refuse");
    assert_eq!(
        with,
        Some(vec![PathBuf::from("a.c"), PathBuf::from("gen/version.h")]),
        "a declared path keeps the read-back"
    );
}

/// A store path needs neither, because inputSrcs carries it into the
/// sandbox whether or not it is on this disk.
#[test]
fn a_store_path_is_not_refused() {
    let store = std::env::temp_dir().join(format!("nnstore-{}", std::process::id()));
    let d = fixture(
        "store",
        &format!(
            "a.o: a.c \\\n {}/aaa-glibc/include/stdio.h\n",
            store.display()
        ),
    );
    assert!(depfile_read_back(
        &d,
        &store,
        Some(Path::new("a.o.d")),
        &[PathBuf::from("a.c")],
        None,
    )
    .is_some());
}
