use super::depfile_read_back;
use std::path::{Path, PathBuf};

fn set_mtime(p: &Path, t: std::time::SystemTime) {
    std::fs::File::options()
        .write(true)
        .open(p)
        .unwrap()
        .set_times(std::fs::FileTimes::new().set_modified(t))
        .unwrap();
}

#[test]
fn fresh_stale_and_empty() {
    // REMOVED FIRST. The name is only per-process, and a pid is reused:
    // a leftover `linked.o.d` from an earlier run made the symlink below
    // fail with EEXIST, intermittently and only under the full suite.
    let d = super::Scratch::new(format!("nndf{}", std::process::id()));
    let src = d.join("a.c");
    std::fs::write(&src, "int x;\n").unwrap();
    let dep = d.join("a.o.d");
    std::fs::write(&dep, "a.o: a.c \\\n hdr/one.h\n").unwrap();
    // THE HEADER HAS TO EXIST for the answer to be usable, and the
    // fixture did not create it. A depfile records what the compiler
    // OPENED, so every path in a real one was present when it was
    // written; a fixture naming a file that never existed describes a
    // depfile no compiler produces.
    std::fs::create_dir_all(d.join("hdr")).unwrap();
    std::fs::write(d.join("hdr/one.h"), "#pragma once\n").unwrap();
    // THE ORDER OF THE WRITES IS NOT THE ORDER OF THE TIMES, so the
    // freshness the first assertion needs is set rather than assumed.
    // Written this way the test passed everywhere it was run by hand and
    // failed once inside the build sandbox, where nothing distinguishes a
    // genuine regression from the ambient clock; a fixture for a
    // comparison of two timestamps has to own both of them.
    //
    // The racer is the HEADER, not the source. It is created after the
    // depfile, a header newer than the depfile is exactly what invalidates
    // a read-back, and the two times differed by whatever the filesystem
    // resolved between two adjacent writes - so the assertion was decided
    // by rounding.
    let base = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
    set_mtime(&src, base);
    set_mtime(&d.join("hdr/one.h"), base);
    set_mtime(&dep, base + std::time::Duration::from_secs(10));
    // Fresh depfile (written after the source): its answer is used.
    let got = depfile_read_back(
        &d,
        Path::new("/nonexistent-store"),
        Some(PathBuf::from("a.o.d").as_path()),
        &[PathBuf::from("a.c")],
        None,
    )
    .unwrap();
    assert_eq!(got, vec![PathBuf::from("a.c"), PathBuf::from("hdr/one.h")]);
    // Source newer than the depfile: no answer, fall back to the scan.
    set_mtime(&src, base + std::time::Duration::from_secs(20));
    assert!(depfile_read_back(
        &d,
        Path::new("/nonexistent-store"),
        Some(PathBuf::from("a.o.d").as_path()),
        &[PathBuf::from("a.c")],
        None
    )
    .is_none());
    // A HEADER newer than the depfile is stale too, and checking only
    // the TUs missed it: editing a header to add an include does not
    // touch the .c file. This is the D2 regression.
    //
    // The fixture has to put the depfile BETWEEN the source and the
    // header in time, or the sources loop returns None first and this
    // asserts nothing - which is exactly what the first version of this
    // test did.
    let t0 = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
    let t1 = std::time::SystemTime::now() - std::time::Duration::from_secs(30);
    let t2 = std::time::SystemTime::now();
    std::fs::write(&dep, "a.o: a.c \\\n hdr/one.h\n").unwrap();
    let hdr_dir = d.join("hdr");
    std::fs::create_dir_all(&hdr_dir).unwrap();
    let hdr = hdr_dir.join("one.h");
    std::fs::write(&hdr, "// h\n").unwrap();
    let set = |f: &std::path::Path, t: std::time::SystemTime| {
        std::fs::File::open(f)
            .unwrap()
            .set_times(std::fs::FileTimes::new().set_modified(t))
            .unwrap();
    };
    set(&src, t0);
    set(&dep, t1);
    set(&hdr, t0);
    // Source older, header older: the depfile's answer stands.
    assert!(
        depfile_read_back(
            &d,
            Path::new("/nonexistent-store"),
            Some(PathBuf::from("a.o.d").as_path()),
            &[PathBuf::from("a.c")],
            None
        )
        .is_some(),
        "with everything older than the depfile the read-back must fire"
    );
    // Only the HEADER moves, and the source is untouched.
    set(&hdr, t2);
    assert!(
        depfile_read_back(
            &d,
            Path::new("/nonexistent-store"),
            Some(PathBuf::from("a.o.d").as_path()),
            &[PathBuf::from("a.c")],
            None
        )
        .is_none(),
        "a header newer than the depfile must fall back to the scan"
    );
    std::fs::remove_file(&hdr).unwrap();

    // A DEPFILE THAT RESOLVES INTO THE STORE IS REFUSED OUTRIGHT.
    // Store files carry mtime 1, so comparing against one is not a
    // freshness test at all - it silently answers "stale" forever, which
    // is how the whole read-back was inert for a day. Faked with a
    // directory standing in for the store, which is why the function
    // takes the prefix instead of hardcoding /nix/store.
    let fake_store = d.join("fake-store");
    std::fs::create_dir_all(&fake_store).unwrap();
    let in_store = fake_store.join("b.o.d");
    std::fs::write(&in_store, "a.o: a.c\n").unwrap();
    let linked = d.join("linked.o.d");
    std::os::unix::fs::symlink(&in_store, &linked).unwrap();
    assert!(
        depfile_read_back(
            &d,
            &fake_store,
            Some(PathBuf::from("linked.o.d").as_path()),
            &[],
            None
        )
        .is_none(),
        "a depfile resolving into the store must be refused, not compared"
    );
    // ...and the SAME file, not in the store, is read normally. Without
    // this half the assertion above would also pass if the function
    // simply never worked.
    assert!(
        depfile_read_back(
            &d,
            Path::new("/nonexistent-store"),
            Some(PathBuf::from("linked.o.d").as_path()),
            &[],
            None
        )
        .is_some(),
        "outside the store the same depfile must be read"
    );

    // Empty depfile is no answer, not an empty answer.
    std::fs::write(&dep, "").unwrap();
    assert!(depfile_read_back(
        &d,
        Path::new("/nonexistent-store"),
        Some(PathBuf::from("a.o.d").as_path()),
        &[],
        None
    )
    .is_none());
    // No depfile declared: the scan is the only source.
    assert!(depfile_read_back(&d, Path::new("/nonexistent-store"), None, &[], None).is_none());
}
