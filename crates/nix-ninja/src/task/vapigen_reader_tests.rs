use super::*;

#[test]
fn the_failing_argv_names_its_metadata_dir_and_gir() {
    let argv: Vec<String> = "/nix/store/x-vala-0.56.19/bin/vapigen --quiet \
            --library=packagekit-glib2 --directory=/build/source/build/lib --pkg=glib-2.0 \
            --metadatadir=/build/source/lib /build/source/build/lib/PackageKitGlib-1.0.gir"
        .split_whitespace()
        .map(String::from)
        .collect();
    let (dirs, girs) = vapigen_invocation(&argv).unwrap();
    assert_eq!(dirs, vec!["/build/source/lib"]);
    assert_eq!(girs, vec!["/build/source/build/lib/PackageKitGlib-1.0.gir"]);
    let valac: Vec<String> = "valac --pkg=x a.vala"
        .split(' ')
        .map(String::from)
        .collect();
    assert_eq!(vapigen_invocation(&valac), None);
}

#[test]
fn the_namespace_metadata_is_carried_and_an_absent_one_is_not() {
    let d = std::env::temp_dir().join(format!("nn-vapigen-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    let lib = d.join("src/lib");
    let build = d.join("src/build");
    fs::create_dir_all(&lib).unwrap();
    fs::create_dir_all(build.join("lib")).unwrap();
    let md = lib.join("PackageKitGlib-1.0.metadata");
    fs::write(&md, "ErrorEnum name=\"ErrorEnum\"\n").unwrap();
    let got = vapigen_referenced_paths(
        &build,
        Path::new(""),
        &["../lib".into()],
        &[
            "lib/PackageKitGlib-1.0.gir".into(),
            "lib/Other-1.0.gir".into(),
        ],
    );
    assert_eq!(got, vec![md.to_string_lossy().into_owned()]);
    let _ = fs::remove_dir_all(&d);
}
