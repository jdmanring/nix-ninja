use super::*;

fn scratch(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("nn-leaf-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("build/src")).unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    root
}

/// What bison 3.8.2 wrote for each spelling, measured. raptor2's edge is the
/// first: it declares `turtle_parser.tab.c` and bison writes neither that
/// name nor anything the edge declares.
#[test]
fn a_bison_run_carries_the_parser_and_header_its_edge_does_not_declare() {
    let root = scratch("bison-undeclared");
    let b = root.join("build");
    let src = root.join("src");
    std::fs::write(src.join("plain.y"), "%%\n").unwrap();
    std::fs::write(src.join("defs.y"), "%defines\n%%\n").unwrap();
    std::fs::write(src.join("named.y"), "%header \"own.h\"\n%%\n").unwrap();
    let twice = "%header \"first.h\"\n%defines \"last.h\"\n%%\n";
    std::fs::write(src.join("twice.y"), twice).unwrap();
    let run = |args: &str, declared: &[&str]| {
        let cmd = format!("cd {}/src && /bin/bison {args}", b.display());
        let declared: Vec<PathBuf> = declared.iter().map(PathBuf::from).collect();
        let names = |v: Vec<PathBuf>| {
            v.iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
        };
        (
            names(bison_undeclared_writes(&cmd, &b, &declared)),
            names(bison_unwritten_outputs(&cmd, &b, &declared)),
        )
    };
    let pair = |a: &[&str], u: &[&str]| {
        let own = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        (own(a), own(u))
    };
    assert_eq!(
        run("-o p.c ../../src/defs.y", &["src/p.tab.c"]),
        pair(&["src/p.c", "src/p.h"], &["src/p.tab.c"])
    );
    // Declared: nothing to carry and nothing to stamp.
    assert_eq!(
        run(
            "-d -o p.tab.c ../../src/plain.y",
            &["src/p.tab.c", "src/p.tab.h"]
        ),
        pair(&[], &[])
    );
    assert_eq!(
        run("-o p.c ../../src/plain.y", &["src/p.c"]),
        pair(&[], &[])
    );
    for (args, header) in [
        ("-d -o p.cc ../../src/plain.y", "src/p.hh"),
        ("-d -o p.c++ ../../src/plain.y", "src/p.h++"),
        ("-o p.c ../../src/named.y", "src/own.h"),
        ("--defines=flag.h -o p.c ../../src/plain.y", "src/flag.h"),
        ("--defines=flag.h -o p.c ../../src/defs.y", "src/flag.h"),
        ("--defines=flag.h -o p.c ../../src/named.y", "src/own.h"),
        ("-o p.c ../../src/twice.y", "src/last.h"),
    ] {
        let out = format!(
            "src/{}",
            args.split(' ').find(|w| w.starts_with("p.")).unwrap()
        );
        assert_eq!(run(args, &[&out]), pair(&[header], &[]), "{args}");
    }
    // An absent output that is not bison's default name, and one beside
    // another command that may write it, stay the task's error.
    assert_eq!(
        run("-o p.c ../../src/plain.y", &["src/p.c", "src/q.c"]),
        pair(&[], &[])
    );
    assert_eq!(
        run(
            "-o p.c ../../src/plain.y && cp p.c p.tab.c",
            &["src/p.tab.c"]
        ),
        pair(&["src/p.c"], &[])
    );
    // Outside the build directory, a file is no output of the task.
    assert_eq!(run("-o ../../p.c ../../src/plain.y", &[]), pair(&[], &[]));
    // Another command before it may write the name; a leading `cd` does not.
    let tab = [PathBuf::from("p.tab.c")];
    let unwritten = |c: &str| bison_unwritten_outputs(c, &b, &tab).len();
    assert_eq!(unwritten("bison -o p.c ../src/plain.y"), 1);
    assert_eq!(unwritten("cd . && bison -o p.c ../src/plain.y"), 1);
    assert_eq!(unwritten("gen p.tab.c && bison -o p.c ../src/plain.y"), 0);
    assert_eq!(unwritten("cd . ; bison -o p.c ../src/plain.y"), 0);
    assert_eq!(unwritten("cd . && gen && bison -o p.c ../src/plain.y"), 0);
}

/// The names are spelled from where the command ends, or in full where that is
/// not known.
#[test]
fn touched_outputs_are_spelled_from_the_directory_the_command_ends_in() {
    let touch = |cmd: &str| {
        let got = with_touched_outputs(cmd, Path::new("/w/b"), &["s/o'p".into(), "q".into()]);
        got.strip_prefix(cmd).unwrap().to_string()
    };
    let full = " && touch '/w/b/s/o'\\''p' '/w/b/q'";
    assert_eq!(touch("gen"), " && touch 's/o'\\''p' 'q'");
    assert_eq!(touch("cd s && gen"), " && touch 'o'\\''p' '../q'");
    for elsewhere in [
        "cd /x && gen",
        "cd \"s\" && gen",
        "cd $D && gen",
        "gen && cd s",
        "cd s && cd t && gen",
    ] {
        assert_eq!(touch(elsewhere), full, "{elsewhere}");
    }
    assert_eq!(with_touched_outputs("gen", Path::new("/w/b"), &[]), "gen");
}

/// flex 2.6.4 takes the scanner's own header name before the flag's.
#[test]
fn a_flex_run_carries_the_header_its_edge_does_not_declare() {
    let root = scratch("flex-header");
    let b = root.join("build");
    let own = "%option reentrant\n%option header-file=\"lx.h\"\n%%\n";
    std::fs::write(root.join("src/own.l"), own).unwrap();
    std::fs::write(
        root.join("src/plain.l"),
        "%%\n%option header-file=\"no.h\"\n",
    )
    .unwrap();
    let run = |args: &str, declared: &str| {
        let cmd = format!("cd {}/src && /bin/flex {args}", b.display());
        flex_undeclared_header(&cmd, &b, &[PathBuf::from(declared)])
    };
    let h = |n: &str| Some(PathBuf::from(n));
    assert_eq!(run("-o l.t ../../src/own.l", "src/l.t"), h("src/lx.h"));
    assert_eq!(
        run("--header-file=z.h -o l.t ../../src/own.l", "src/l.t"),
        h("src/lx.h")
    );
    assert_eq!(
        run("--header-file=z.h -o l.t ../../src/plain.l", "src/l.t"),
        h("src/z.h")
    );
    assert_eq!(run("-o l.t ../../src/plain.l", "src/l.t"), None);
    assert_eq!(run("-o l.t ../../src/own.l", "src/lx.h"), None);
    // The scanner an earlier run left behind is not the source.
    let left = "%option header-file=\"wrong.h\"\n";
    std::fs::write(b.join("src/l.t"), left).unwrap();
    assert_eq!(run("-o l.t ../../src/own.l", "src/l.t"), h("src/lx.h"));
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
    // Below an include dir of the build dir, which the step makes itself.
    std::fs::create_dir_all(b.join("inc/sub")).unwrap();
    std::fs::write(b.join("inc/x.h"), "").unwrap();
    let text = "#include <sub/../x.h>\n#include <../inc/x.h>\n";
    std::fs::write(b.join("a.h"), text).unwrap();
    let below = with_transitive_climbs(
        "g++ -Iinc -c gen.cpp",
        &b,
        Path::new("/nix/store"),
        &[PathBuf::from("a.h")],
        &[b.join("inc/x.h")],
        None,
        Vec::new(),
    );
    assert_eq!(below, vec![b.join("inc/sub")]);
    let _ = std::fs::remove_dir_all(&root);
}

/// Where an include leaves the build directory and enters it again by name.
#[test]
fn an_include_that_comes_back_by_name_says_from_where() {
    let root = scratch("climb-back");
    let b = root.join("src/gen");
    let from = |flags: &str, at: &str, text: &str| {
        let file = root.join("t.h");
        std::fs::write(&file, text).unwrap();
        let scan = c_include_parser::scan_directives(&file).unwrap();
        let cmd = format!("cc {flags} -c a.c");
        let up = left_and_entered_again(&cmd, &b, [(Path::new(at), &*scan)].into_iter());
        up.map(|up| up.strip_prefix(&root).unwrap().to_path_buf())
    };
    let is = |s: &str| Some(PathBuf::from(s));
    assert_eq!(
        from("", "inc/x.h", "#include \"../../gen/own.h\"\n"),
        is("src")
    );
    assert_eq!(
        from("", "../inc/x.h", "#include \"../../src/n.h\"\n"),
        is("")
    );
    assert_eq!(
        from("-I../inc", "a.c", "#include <../../src/gen/n.h>\n"),
        is("")
    );
    assert_eq!(from("-I../../inc/../src", "a.c", ""), is(""));
    // Out and to another place, or never out.
    assert_eq!(from("-I../inc", "a.c", "#include \"../inc/x.h\"\n"), None);
    assert_eq!(from("-Iinc/..", "inc/x.h", "#include \"../own.h\"\n"), None);
    std::fs::remove_dir_all(&root).unwrap();
}

/// A step gets no directory that the tree lacks: gcc would search it there,
/// and here leaves it out.
#[test]
fn a_climb_out_of_a_missing_source_dir_makes_none() {
    let root = scratch("climb-none");
    let b = root.join("build");
    std::fs::create_dir_all(&b).unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    let mut made: HashMap<PathBuf, PathBuf> = HashMap::default();
    made.insert("../gen/deep/x.h".into(), "/nix/store/x".into());
    for (dir, wanted) in [
        ("../src", true),
        ("../none", false),
        ("../gen", true),
        ("../gen/deep/x", false),
        ("later", true),
    ] {
        assert_eq!(
            is_or_may_be_made(Path::new(dir), &b, Some(&made)),
            wanted,
            "{dir}"
        );
        assert_eq!(
            is_or_may_be_made(&root.join("build").join(dir), &b, Some(&made)),
            wanted
        );
    }
    assert!(!is_or_may_be_made(Path::new("../gen"), &b, None));
    std::fs::remove_dir_all(&root).unwrap();
}

/// Where the walk's own answer says that nothing can climb, asking every file
/// finds nothing: each spelling of the include directory with each of the
/// directive, and both answers are met.
#[test]
fn what_cannot_climb_adds_no_directory() {
    let root = scratch("may-climb");
    let b = root.join("build");
    for dir in ["build/gen", "one/in", "far", "one..two"] {
        std::fs::create_dir_all(root.join(dir)).unwrap();
    }
    for h in ["far/A.h", "one/A.h", "one..two/A.h"] {
        std::fs::write(root.join(h), "").unwrap();
    }
    let at = root.display();
    let (mut skipped, mut added) = (0, 0);
    for (n, name) in ["A.h", "../far/A.h", "./A.h", "../one..two/A.h"]
        .iter()
        .enumerate()
    {
        let header = b.join(format!("gen/gen{n}.h"));
        std::fs::write(&header, format!("#include \"{name}\"\n")).unwrap();
        for dir in [
            format!("{at}/one"),
            format!("{at}/one/in/.."),
            format!("{at}/one/../far"),
            format!("{at}/one..two"),
            "../one".into(),
            "../one/in/..".into(),
            "../one..two".into(),
            "..".into(),
        ] {
            let cmd = format!("g++ -I{dir} -c gen.cpp");
            let seeds = vec![header.clone()];
            let _g = super::CHDIR_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            let prev = std::env::current_dir().unwrap();
            std::env::set_current_dir(&b).unwrap();
            let scan = deps_infer::c_include_parser::retrieve_c_includes_checked(
                &cmd,
                seeds.clone(),
                None,
            );
            std::env::set_current_dir(prev).unwrap();
            let scan = scan.unwrap();
            let store = Path::new("/nix/store");
            let may = super::may_climb(scan.dirs_climb, &b, store, &scan.scans);
            let got =
                with_transitive_climbs(&cmd, &b, store, &seeds, &seeds[..0], None, Vec::new());
            assert!(may || got.is_empty(), "{name} {dir}: {got:?}");
            skipped += usize::from(!may);
            added += usize::from(!got.is_empty());
        }
    }
    assert!(skipped > 5 && added > 5, "{skipped} skipped, {added} added");
    let _ = std::fs::remove_dir_all(&root);
}

/// The memo of climbs tells two commands apart that name the same include
/// directories in the same places under other flags: an `-idirafter` one is
/// searched last, so the climb starts from the other directory.
#[test]
fn a_climb_is_remembered_under_the_kind_of_each_include_flag() {
    let root = scratch("climb-kind");
    let b = root.join("build");
    for dir in ["build/gen", "one", "two", "far"] {
        std::fs::create_dir_all(root.join(dir)).unwrap();
    }
    std::fs::write(root.join("far/A.h"), "").unwrap();
    std::fs::write(b.join("gen/gen.h"), "#include \"../far/A.h\"\n").unwrap();
    let climbs = |flags: &str| {
        with_transitive_climbs(
            &format!("g++ {flags} -c gen.cpp"),
            &b,
            Path::new("/nix/store"),
            &[PathBuf::from("gen/gen.h")],
            &[root.join("far/A.h")],
            None,
            Vec::new(),
        )
    };
    let (one, two) = (root.join("one"), root.join("two"));
    let (o, t) = (one.display(), two.display());
    assert_eq!(climbs(&format!("-I{o} -I{t}")), std::slice::from_ref(&one));
    assert_eq!(
        climbs(&format!("-idirafter {o} -I{t}")),
        std::slice::from_ref(&two)
    );
    // However a relative one is spelled, first met or remembered.
    for flag in [
        "-I\"../one\"",
        "-I../one",
        "-I '../one'",
        "-idirafter ../one",
    ] {
        assert_eq!(climbs(flag), std::slice::from_ref(&one), "{flag}");
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// CMake names one build file twice, relative and absolute, and a carried
/// output must be found under both nodes.
#[test]
fn a_build_file_is_found_under_its_absolute_node_too() {
    let mut files = graph::GraphFiles::default();
    let rel = files.id_from_canonical("src/p.h".into());
    let abs = files.id_from_canonical("/w/b/src/p.h".into());
    files.id_from_canonical("/w/s/q.h".into());
    let twin = |p: &str, fid| absolute_twin(&files, Path::new("/w/b"), Path::new(p), fid);
    assert_eq!(twin("src/p.h", rel), Some(abs));
    assert_eq!(twin("src/p.h", abs), None, "its own node");
    assert_eq!(twin("src/other.h", rel), None);
    // Not a file the build directory holds.
    assert_eq!(twin("../s/q.h", rel), None);
    assert_eq!(twin("/w/b/src/p.h", rel), None);
}

/// What a step makes is read from its copy in the store, and includes from the
/// place it has in the build.
#[test]
fn a_made_source_climbs_from_its_place_in_the_build() {
    let root = scratch("climb-made");
    let b = root.join("build");
    for dir in ["build/gen", "far", "a", "copy"] {
        std::fs::create_dir_all(root.join(dir)).unwrap();
    }
    std::fs::write(root.join("a/n.h"), "").unwrap();
    let climbs = |place: &str, copy: &str, text: &str| {
        std::fs::write(root.join("copy").join(copy), text).unwrap();
        let made: HashMap<PathBuf, PathBuf> =
            HashMap::from_iter([(place.into(), root.join("copy").join(copy))]);
        with_transitive_climbs(
            "gcc -c u.c",
            &b,
            Path::new("/nix/store"),
            &[place.into()],
            &[root.join("a/n.h")],
            Some(&made),
            Vec::new(),
        )
    };
    let text = "#include \"../far/../a/n.h\"\n";
    assert_eq!(climbs("u.c", "1", text), [root.join("far")]);
    // From one directory further down it leads elsewhere, and what was made
    // there anew is read anew.
    assert!(climbs("gen/u.c", "2", text).is_empty());
    let text = "#include \"../../far/../a/n.h\"\n";
    assert_eq!(climbs("gen/u.c", "3", text), [root.join("far")]);
    let _ = std::fs::remove_dir_all(&root);
}
