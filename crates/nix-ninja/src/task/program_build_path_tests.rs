use super::*;

/// The arm-21 shape: `cd` below the build root, tool named absolute,
/// rewrite respelling it as a climb. The match spelling is the rebased
/// one the upload path used, not the climb the error named.
#[test]
fn a_rewritten_climb_matches_the_uploaded_spelling() {
    let build = Path::new("/tmp/nn-x/build");
    assert_eq!(
        program_build_path(
            "cd bindings/vala && /tmp/nn-x/build/tools/vapigen --library=x",
            build,
            "../../tools/vapigen"
        ),
        PathBuf::from("tools/vapigen")
    );
}

#[test]
fn absolute_programs_and_cd_less_commands_keep_the_old_reading() {
    let build = Path::new("/build/x/build");
    // Absolute: identical to the relative_from call this replaced.
    assert_eq!(
        program_build_path(
            "cd /build/x/src && /nix/store/h-cmake/bin/cmake -S /build/x/src",
            build,
            "/nix/store/h-cmake/bin/cmake"
        ),
        relative_from(Path::new("/nix/store/h-cmake/bin/cmake"), build).unwrap()
    );
    // No cd: the spelling stands as given, as before.
    assert_eq!(
        program_build_path("gcc -c a.c", build, "gcc"),
        PathBuf::from("gcc")
    );
}
