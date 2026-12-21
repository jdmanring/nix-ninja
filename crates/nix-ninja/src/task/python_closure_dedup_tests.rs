use super::*;

#[test]
fn below_carried_is_lexical_and_refuses_a_climb() {
    let carried = vec![PathBuf::from("third_party/catapult/tracing")];
    assert!(is_below_carried(
        Path::new("third_party/catapult/tracing"),
        &carried
    ));
    assert!(is_below_carried(
        Path::new("third_party/catapult/tracing/tracing/ui"),
        &carried
    ));
    // A climb after the prefix names a directory the walk never reached.
    assert!(!is_below_carried(
        Path::new("third_party/catapult/tracing/../devil"),
        &carried
    ));
    // A sibling sharing a string prefix is not below it.
    assert!(!is_below_carried(
        Path::new("third_party/catapult/tracing_build"),
        &carried
    ));
    assert!(!is_below_carried(
        Path::new("third_party/catapult"),
        &carried
    ));
    assert!(!is_below_carried(Path::new("build"), &[]));
}

#[test]
fn dedup_keeps_the_first_of_each_build_path_in_order() {
    let sd = StoreDir::new("/nix/store").unwrap();
    let f = |h: char, p: &str| {
        let hash: String = std::iter::repeat_n(h, 32).collect();
        DerivedFile::from_encoded(&sd, &format!("/nix/store/{hash}-x:{p}:")).unwrap()
    };
    // Nix base32 lacks e, o, u and t.
    let mut v = vec![
        f('a', "b/x.py"),
        f('b', "b/y.py"),
        f('c', "b/x.py"),
        f('d', "z.py"),
        f('f', "b/y.py"),
    ];
    dedup_by_build_path(&mut v);
    let paths: Vec<_> = v
        .iter()
        .map(|d| d.build_path.display().to_string())
        .collect();
    assert_eq!(paths, ["b/x.py", "b/y.py", "z.py"]);
    // DerivedFile has no Debug (its crate is in the task fileset).
    assert!(v[0] == f('a', "b/x.py"), "the FIRST b/x.py survives");
}
