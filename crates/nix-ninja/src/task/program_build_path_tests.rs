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

fn input(at: &str, built: bool) -> DerivedFile {
    let store = "ffffffffffffffffffffffffffffffff-x";
    DerivedFile {
        derived_path: if built {
            SingleDerivedPath::Built {
                drv_path: std::sync::Arc::new(SingleDerivedPath::Opaque(
                    format!("{store}.drv").parse().unwrap(),
                )),
                output: "out".parse().unwrap(),
            }
        } else {
            SingleDerivedPath::Opaque(store.parse().unwrap())
        },
        build_path: PathBuf::from(at),
        rel_path: None,
    }
}

/// Corrosion's install test runs `<binary dir>/rust_bin/bin/my_rust_bin`,
/// where `rust_bin` is the prefix an ExternalProject installs into.
#[test]
fn a_program_inside_a_tree_another_task_writes_is_an_input() {
    let prog = Path::new("rust_bin/bin/my_rust_bin");
    let abs = "/b/rust_bin/bin/my_rust_bin";
    assert!(program_among_inputs(&[input("rust_bin", true)], prog, abs));
    // An uploaded directory was on disk, so a program missing there is missing.
    assert!(!program_among_inputs(
        &[input("rust_bin", false)],
        prog,
        abs
    ));
    // A sibling whose name only begins the same way holds nothing of it.
    assert!(!program_among_inputs(&[input("rust_b", true)], prog, abs));
    assert!(!program_among_inputs(&[input("", true)], prog, abs));
    assert!(program_among_inputs(
        &[input("rust_bin/bin/my_rust_bin", false)],
        prog,
        abs
    ));
}
