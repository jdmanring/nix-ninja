use super::*;

fn scratch(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("nn-leaf-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("build/src")).unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    root
}

/// kholidays 6.30.0's bison edge, with the grammar's own directives;
/// the expected files are what bison 3.8.2 wrote for them, measured.
#[test]
fn a_cpp_bison_run_declares_the_headers_it_writes_beside_its_output() {
    let root = scratch("bison");
    let b = root.join("build");
    let gram = root.join("src/p.ypp");
    let cmd = |g: &Path| {
        format!(
                "cd {b}/src && /bin/cmake -E make_directory {b}/src && /bin/bison -d -o {b}/src/p.cpp {g}",
                b = b.display(),
                g = g.display()
            )
    };
    let run = |text: &str| {
        std::fs::write(&gram, text).unwrap();
        let mut got = bison_side_headers(&cmd(&gram), &b);
        got.sort();
        got
    };
    let p = |n: &str| PathBuf::from(format!("src/{n}"));
    let base = "%defines\n%skeleton \"lalr1.cc\"\n%locations\n";
    assert_eq!(
        run(base),
        vec![p("location.hh"), p("position.hh"), p("stack.hh")]
    );
    // A quoted program is the same program (`token_program`).
    let mut quoted = bison_side_headers(&cmd(&gram).replace("/bin/bison", "\"/bin/bison\""), &b);
    quoted.sort();
    assert_eq!(quoted, run(base), "quoted program");
    std::fs::write(&gram, "%skeleton \"lalr1.cc\"\n%locations\n").unwrap();
    assert!(
        bison_side_headers(&cmd(&gram).replace(" -d ", " "), &b).is_empty(),
        "no header asked for"
    );
    assert_eq!(
        run("%defines\n%skeleton \"lalr1.cc\"\n"),
        vec![p("stack.hh")]
    );
    assert_eq!(
        run("%require \"3.2\"\n%defines\n%skeleton \"lalr1.cc\"\n%locations\n"),
        vec![p("location.hh")]
    );
    assert_eq!(
        run("%defines\n%skeleton \"lalr1.cc\"\n%locations\n%define api.location.file none\n"),
        vec![p("stack.hh")]
    );
    // nix 2.36.0's libexpr/parser.y: its own location type, so bison 3.8.2
    // writes stack.hh and no location.hh or position.hh (measured).
    assert_eq!(
            run("%define api.location.type { ::nix::ParserLocation }\n%locations\n%defines\n%skeleton \"lalr1.cc\"\n"),
            vec![p("stack.hh")]
        );
    assert_eq!(
        run("%defines\n%locations\n"),
        Vec::<PathBuf>::new(),
        "a C grammar"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn particleshadergen_declares_its_collection_and_other_tools_nothing() {
    let b = Path::new("/build/q/build");
    let cmd = "cd /build/q/build/src/quick3dparticles && /build/q/build/libexec/qt-cmake-private-tool-wrapper /build/q/build/bin/particleshadergen -o /build/q/build/src/quick3dparticles/.rcc -r generated_res_particle_shaders.qrc";
    assert_eq!(
        particleshadergen_writes(cmd, b),
        vec![PathBuf::from(
            "src/quick3dparticles/.rcc/res/rhishaders/qtparticleshaders.qsbc"
        )]
    );
    assert!(particleshadergen_writes("cd /build/q/build && /bin/rcc -o x.cpp x.qrc", b).is_empty());
}

/// breeze-icons 6.30.0's qrc producer, verbatim shape: only the build
/// tree directories qrcAlias lists are trees; the source dir is not.
#[test]
fn qrcalias_declares_the_build_tree_dirs_it_lists() {
    let b = Path::new("/build/breeze-icons-6.30.0/build");
    let cmd = "cd /build/breeze-icons-6.30.0/build/icons && /build/breeze-icons-6.30.0/build/bin/qrcAlias -o /build/breeze-icons-6.30.0/build/icons/breeze-icons.qrc /build/breeze-icons-6.30.0/icons /build/breeze-icons-6.30.0/build/breeze/icons && /build/breeze-icons-6.30.0/build/bin/qrcAlias -o /build/breeze-icons-6.30.0/build/icons/breeze-icons.qrc.dark.dummy /build/breeze-icons-6.30.0/icons /build/breeze-icons-6.30.0/build/breeze/icons /build/breeze-icons-6.30.0/build/breeze/icons-dark";
    assert_eq!(
        qrcalias_trees(cmd, b),
        vec![
            PathBuf::from("breeze/icons"),
            PathBuf::from("breeze/icons-dark")
        ]
    );
    assert!(qrcalias_trees("cd /x && /bin/rcc --binary -o a.rcc a.qrc", b).is_empty());
}

/// plasma-activities 6.7.5: a generated header reached by the scan
/// climbs through a source include dir no input lives in. The climb is
/// added; an ordinary `../x.h` out of a dir an input already supplies is
/// not, so a compile that builds today keeps its emission.
#[test]
fn a_reached_header_climbing_through_an_empty_source_dir_adds_that_dir() {
    let root = scratch("climb");
    let b = root.join("build");
    std::fs::create_dir_all(b.join("src/lib")).unwrap();
    std::fs::create_dir_all(root.join("src/lib")).unwrap();
    std::fs::create_dir_all(root.join("src/common/dbus")).unwrap();
    std::fs::write(root.join("src/common/dbus/A.h"), "").unwrap();
    std::fs::write(b.join("src/lib/gen.h"), "#include \"../common/dbus/A.h\"\n").unwrap();
    let cmd = "g++ -I../build/src/lib -I../src/lib -c gen.cpp";
    let seeds = vec![PathBuf::from("src/lib/gen.h")];
    let got = with_transitive_climbs(
        cmd,
        &b,
        Path::new("/nix/store"),
        &seeds,
        &[root.join("src/common/dbus/A.h")],
        None,
        Vec::new(),
    );
    assert_eq!(got, vec![root.join("src/lib")]);
    // The same unit again answers from the memo, and must answer the same.
    let again = with_transitive_climbs(
        cmd,
        &b,
        Path::new("/nix/store"),
        &seeds,
        &[root.join("src/common/dbus/A.h")],
        None,
        Vec::new(),
    );
    assert_eq!(again, got, "a memoized climb must answer as the first did");
    // An input under the dir: the sandbox already has it.
    std::fs::write(root.join("src/lib/held.h"), "").unwrap();
    let held = with_transitive_climbs(
        cmd,
        &b,
        Path::new("/nix/store"),
        &seeds,
        &[
            root.join("src/common/dbus/A.h"),
            root.join("src/lib/held.h"),
        ],
        None,
        Vec::new(),
    );
    assert!(held.is_empty(), "{held:?}");
    let _ = std::fs::remove_dir_all(&root);
}
