use super::*;

fn words(cmdline: &str) -> Vec<String> {
    shell_words::split(cmdline).unwrap()
}

/// breeze-icons 6.30.0's rcc pass 1, verbatim from task
/// `1baa85s8g7i7d1i5bsvz9k3wbv2h4ccp-ninja-build.drv` (KDE round
/// 2026-10-18): the qrc is the only file-typed non-flag argument.
const BREEZE_RCC: &str = "cd /build/breeze-icons-6.30.0/build/icons && /nix/store/rzc3mabwyhph6f7fqdc9h1z7ydpnbdg9-qtbase-6.11.2/libexec/rcc --root /icons/breeze --name breeze-icons --pass 1 --output /build/breeze-icons-6.30.0/build/icons/qrc_breeze-iconstmp.cpp /build/breeze-icons-6.30.0/build/icons/breeze-icons.qrc";

/// qttools 6.11.2's designer rcc, verbatim from task
/// `kjfa9zlgnrbn8nx0bbwk4nkmwq81ydzj-ninja-build.drv`.
const DESIGNER_RCC: &str = "cd /build/qttools-everywhere-src-6.11.2/build/src/designer/src/designer && /nix/store/rzc3mabwyhph6f7fqdc9h1z7ydpnbdg9-qtbase-6.11.2/libexec/rcc --output /build/qttools-everywhere-src-6.11.2/build/src/designer/src/designer/.qt/rcc/qrc_qttoolbardialog.cpp --name qttoolbardialog /build/qttools-everywhere-src-6.11.2/build/src/designer/src/designer/.qt/rcc/qttoolbardialog.qrc";

/// qtquick3d 6.11.2's particles rcc, verbatim from task
/// `m2vvcf9kkln0v3l3y9zk0bn00v81bhcv-ninja-build.drv`.
const PARTICLES_RCC: &str = "cd /build/qtquick3d-everywhere-src-6.11.2/build/src/quick3dparticles && /nix/store/rzc3mabwyhph6f7fqdc9h1z7ydpnbdg9-qtbase-6.11.2/libexec/rcc --name res_particle_shaders --output /build/qtquick3d-everywhere-src-6.11.2/build/src/quick3dparticles/.rcc/qrc_res_particle_shaders.cpp /build/qtquick3d-everywhere-src-6.11.2/build/src/quick3dparticles/.rcc/generated_res_particle_shaders.qrc";

#[test]
fn rcc_names_its_qrc_in_production_spellings() {
    for (cmd, qrc) in [
            (
                BREEZE_RCC,
                "/build/breeze-icons-6.30.0/build/icons/breeze-icons.qrc",
            ),
            (
                DESIGNER_RCC,
                "/build/qttools-everywhere-src-6.11.2/build/src/designer/src/designer/.qt/rcc/qttoolbardialog.qrc",
            ),
            (
                PARTICLES_RCC,
                "/build/qtquick3d-everywhere-src-6.11.2/build/src/quick3dparticles/.rcc/generated_res_particle_shaders.qrc",
            ),
        ] {
            assert_eq!(rcc_invocation(&words(cmd)), Some(vec![qrc.to_string()]), "{cmd}");
        }
}

#[test]
fn rcc_without_a_qrc_or_without_rcc_is_not() {
    assert_eq!(
        rcc_invocation(&words(
            "cd /build/x && /nix/store/r-rcc/bin/rcc --output a.cpp --name n"
        )),
        None
    );
    assert_eq!(
        rcc_invocation(&words("cd /build/x && /nix/store/r-g++/bin/g++ -c a.cpp")),
        None
    );
}

/// The qttoolbardialog entries, verbatim from the kept task sandbox
/// (alias attribute, un-normalized absolute climb, plain entry).
const TOOLBAR_QRC: &str = "<RCC>\n  <qresource prefix=\"/x\">\n    <file alias=\"images/back.png\">/build/qttools-everywhere-src-6.11.2/src/designer/src/designer/../../../shared/qttoolbardialog/images/back.png</file>\n    <file>res/rhishaders/qtparticleshaders.qsbc</file>\n  </qresource>\n</RCC>\n";

#[test]
fn qrc_entries_cover_alias_and_climb_spellings() {
    assert_eq!(
            qrc_file_entries(TOOLBAR_QRC),
            vec![
                "/build/qttools-everywhere-src-6.11.2/src/designer/src/designer/../../../shared/qttoolbardialog/images/back.png".to_string(),
                "res/rhishaders/qtparticleshaders.qsbc".to_string(),
            ]
        );
    assert!(qrc_file_entries("<RCC></RCC>\n").is_empty());
}

#[test]
fn rewritten_relative_qrc_resolves_through_the_cd() {
    // The shape `rewrite_cmdline` produces for an in-tree qrc: the
    // command cds below the build root, so the qrc arrives as a climb
    // and the rebase root is the rewritten cd, not the build dir. A
    // reader that joined the climb onto the build dir would resolve
    // one level too high and carry nothing, the mkenums failure again.
    // The intermediate chain is three deep with three `..`, the
    // production geometry (`src/designer/src/designer/../../../shared`):
    // two of either and the normalized target lands somewhere else.
    let root = Scratch::new(format!("nn-qrc-rebase-{}", std::process::id()));
    std::fs::create_dir_all(root.join("build/icons")).unwrap();
    std::fs::create_dir_all(root.join("src/shared/img")).unwrap();
    std::fs::write(
            root.join("build/icons/app.qrc"),
            format!(
                "<RCC><qresource prefix=\"/\"><file alias=\"images/back.png\">{0}/src/c/icons/sub/../../../shared/img/back.png</file><file>res.dat</file></qresource></RCC>\n",
                root.to_str().unwrap()
            ),
        )
        .unwrap();
    std::fs::write(root.join("src/shared/img/back.png"), "<svg/>\n").unwrap();
    std::fs::write(root.join("build/icons/res.dat"), "data\n").unwrap();
    let build = root.join("build");
    let got = qrc_referenced_paths(
        &build,
        &build.join("icons"),
        Path::new("icons"),
        &["../icons/app.qrc".to_string()],
    );
    assert_eq!(got.len(), 1);
    let (files, cands, dirs) = &got[0];
    assert!(
        files.iter().any(|f| f.ends_with("shared/img/back.png")),
        "climbed file carried: {files:?}"
    );
    assert!(
        files.iter().any(|f| f.ends_with("icons/res.dat")),
        "cwd-relative file carried: {files:?}"
    );
    assert!(cands.is_empty(), "nothing generated here: {cands:?}");
    for want in ["../src/c", "../src/c/icons", "../src/c/icons/sub"] {
        assert!(dirs.contains(&want.to_string()), "make-dirs {dirs:?}");
    }
}

#[test]
fn candidate_spellings_match_the_producer_output() {
    let build = Path::new("/build/qtquick3d-everywhere-src-6.11.2/build");
    // The generated `.qsbc`: relative in the qrc, joined at both bases
    // so the spelling that matches the producing edge's output is
    // among them. The qrc-dir join is first, the command-dir join
    // second; the test asserts both spellings, not an order.
    let mut got = qrc_candidate_rels(
        build,
        &build.join("src/quick3dparticles/.rcc"),
        &build.join("src/quick3dparticles"),
        "res/rhishaders/qtparticleshaders.qsbc",
    );
    got.sort();
    assert_eq!(
        got,
        vec![
            PathBuf::from("src/quick3dparticles/.rcc/res/rhishaders/qtparticleshaders.qsbc"),
            PathBuf::from("src/quick3dparticles/res/rhishaders/qtparticleshaders.qsbc"),
        ]
    );
    // An absolute entry has exactly one spelling, build-relative.
    assert_eq!(
        qrc_candidate_rels(
            Path::new("/build/breeze-icons-6.30.0/build"),
            Path::new("/build/breeze-icons-6.30.0/build/icons"),
            Path::new("/build/breeze-icons-6.30.0/build/icons"),
            "/build/breeze-icons-6.30.0/icons/actions/12/open-link.svg",
        ),
        vec![PathBuf::from("../icons/actions/12/open-link.svg")]
    );
    // Outside the project tree there is no spelling worth routing.
    assert!(qrc_candidate_rels(
        build,
        &build.join("src/quick3dparticles/.rcc"),
        &build.join("src/quick3dparticles"),
        "/etc/passwd",
    )
    .is_empty());
}

#[test]
fn a_climbing_entry_reaches_the_producer_spelling() {
    // The only place the climbing spelling is covered: the gate twin
    // uses a non-climbing entry (so aaefd48 isolates the deferral),
    // so this test pins the normalized join (`../icons/gen.dat` from
    // `.qt/rcc` reaching the producer spelling `icons/gen.dat`). The
    // lexical join (`.qt/rcc/../icons/gen.dat`) never matches a graph
    // node; only the normalized one binds or defers.
    let build = Path::new("/build/x/build");
    let mut got = qrc_candidate_rels(
        build,
        &build.join(".qt/rcc"),
        &build.join("icons"),
        "../icons/gen.dat",
    );
    got.sort();
    // Both bases join and normalize; the producer spelling (the
    // command-dir join) is among them, which is the property the
    // routing loop needs. The qrc-dir join normalizes to its own
    // spelling, harmless: it matches no node and is skipped.
    assert_eq!(
        got,
        vec![
            PathBuf::from(".qt/icons/gen.dat"),
            PathBuf::from("icons/gen.dat"),
        ]
    );
}

#[test]
fn a_dotdot_spelled_qrc_binds_the_producer_spelling() {
    // The qrc-file push normalizes before relativizing: without it
    // the join keeps its `..` (`icons/../.qt/rcc/app.qrc`), which
    // `files.lookup` never matches, and the edge silently carries
    // nothing. Nonexistent paths proceed (only an existing file
    // returns None, and the reader carried that one).
    let build = Path::new("/build/x/build");
    assert_eq!(
        qrc_file_candidate_rel(build, Path::new("icons"), "../.qt/rcc/app.qrc",),
        Some(PathBuf::from(".qt/rcc/app.qrc"))
    );
    assert_eq!(
        qrc_file_candidate_rel(
            build,
            Path::new("icons"),
            "/build/x/build/icons/../.qt/rcc/app.qrc",
        ),
        Some(PathBuf::from(".qt/rcc/app.qrc"))
    );
}

#[test]
fn a_qrc_through_a_missing_intermediate_still_reads() {
    // The reader opens the normalized fallback: with no `cd` prologue
    // the join keeps the entry's `..` (`a/../icons/app.qrc`), so the
    // raw open fails on the missing intermediate although the
    // normalized path exists, and without the fallback the reader and
    // the candidate push both skip an existing qrc.
    let root = Scratch::new(format!("nn-qrc-missing-dir-{}", std::process::id()));
    let build = root.join("build");
    std::fs::create_dir_all(build.join("icons")).unwrap();
    std::fs::write(build.join("icons/app.qrc"), "<RCC/>\n").unwrap();
    // `a/` is never created. Empty cd: no prologue, so the join is
    // lexical and keeps the climb.
    let (files, cands, _) = qrc_referenced_paths(
        &build,
        &build,
        Path::new(""),
        &["a/../icons/app.qrc".to_string()],
    )
    .pop()
    .unwrap();
    assert!(
        files.iter().any(|f| f.ends_with("icons/app.qrc")),
        "{files:?}"
    );
    assert!(cands.is_empty(), "{cands:?}");
}

#[test]
fn climb_prefixes_skip_what_placement_creates() {
    let build = Path::new("/build/qttools-everywhere-src-6.11.2/build");
    let mut dirs = Vec::new();
    push_climb_prefixes(
            build,
            Path::new("/build/qttools-everywhere-src-6.11.2/src/designer/src/designer/../../../shared/qttoolbardialog/images/back.png"),
            &mut dirs,
        );
    // `../src` is the normalized file's own parent and is skipped;
    // the three intermediate levels are what the kernel needs.
    assert_eq!(
        dirs,
        vec![
            "../src/designer".to_string(),
            "../src/designer/src".to_string(),
            "../src/designer/src/designer".to_string(),
        ]
    );
    let mut none = Vec::new();
    push_climb_prefixes(
        build,
        Path::new("/build/qttools-everywhere-src-6.11.2/src/shared/x.png"),
        &mut none,
    );
    assert!(none.is_empty());
}

/// obs-studio 32.2.2's obs-browser link tail, verbatim from the kept
/// round log (KDE round 2026-10-18): the `copy_directory` source is a
/// CEF tree no edge declares, and the `touch` sibling must not read as
/// one. Files are NOT the subject: an absolute file rides the generic
/// absolute-file route (the pin carries it), while an absolute DIR is
/// refused there by construction - which is why only the directory
/// comes back.
const OBS_COPIES: &str = "cd /build/source/build/plugins/obs-browser && /nix/store/7yy1d055r9sdx22r02bqbpb0x66ms3m4-cmake-4.4.3/bin/cmake -E make_directory /build/source/build/rundir/Release/x/lib/obs-plugins && /nix/store/7yy1d055r9sdx22r02bqbpb0x66ms3m4-cmake-4.4.3/bin/cmake -E copy_if_different /build/cef/Release/libcef.so /build/cef/Release/chrome-sandbox /build/source/build/rundir/Release/x/lib/obs-plugins && /nix/store/7yy1d055r9sdx22r02bqbpb0x66ms3m4-cmake-4.4.3/bin/cmake -E copy_directory /build/cef/Resources/locales /build/source/build/rundir/Release/x/lib/obs-plugins/locales";

#[test]
fn copy_dirs_cover_the_obs_link_while_files_stay_generic() {
    let root = Scratch::new(format!("nn-copy-dirs-{}", std::process::id()));
    std::fs::create_dir_all(root.join("build/plugins/obs-browser")).unwrap();
    std::fs::create_dir_all(root.join("cef/Resources/locales")).unwrap();
    std::fs::write(root.join("cef/Resources/locales/en.pak"), "loc\n").unwrap();
    let cmd = OBS_COPIES.replace("/build/source/build", root.join("build").to_str().unwrap());
    let cmd = cmd.replace("/build/cef", root.join("cef").to_str().unwrap());
    let build = root.join("build");
    let store = StoreDir::new(Path::new("/nix/store")).unwrap();
    let got = cmake_e_copy_dirs(&cmd, &build, &store).unwrap();
    assert_eq!(got, vec![root.join("cef/Resources/locales")]);
}

#[test]
fn copy_without_cmake_or_with_dash_t_is_not() {
    let store = StoreDir::new(Path::new("/nix/store")).unwrap();
    assert_eq!(
        cmake_e_copy_dirs("cp /build/a /build/b", Path::new("/build"), &store),
        None
    );
    assert_eq!(
        cmake_e_copy_dirs(
            "/nix/store/c-cmake/bin/cmake -E copy -t /build/dst /build/a /build/b",
            Path::new("/build"),
            &store
        ),
        None
    );
}

#[test]
fn copy_dirs_refuse_store_and_host_roots() {
    let store = StoreDir::new(Path::new("/nix/store")).unwrap();
    let build = Path::new("/build/x/build");
    // A store tree needs no upload (/nix/store itself is the
    // existing-dir case, so only the store gate can refuse it); a host
    // tree must never be walked. Both spellings reach the reader (the
    // command names them), and both must contribute nothing.
    assert_eq!(
            cmake_e_copy_dirs(
                "cd /build/x && /nix/store/c-cmake/bin/cmake -E copy_directory /nix/store /build/x/build/out",
                build,
                &store
            ),
            None
        );
    assert_eq!(
        cmake_e_copy_dirs(
            "cd /build/x && /nix/store/c-cmake/bin/cmake -E copy_directory /etc /build/x/build/out",
            build,
            &store
        ),
        None
    );
}

/// qtwebengine 6.11.2's gn configure, verbatim from task
/// `6q476jql51mcyw4r9w7mybmcbh6q130v-ninja-build.drv`, and the stamp
/// sibling's content verbatim from the store.
const GN_CONFIGURE: &str = "cd /build/qtwebengine-everywhere-src-6.11.2/build/src/gn && /nix/store/7yy1d055r9sdx22r02bqbpb0x66ms3m4-cmake-4.4.3/bin/cmake -DCMAKE_BUILD_TYPE=Release -GNinja -S /build/qtwebengine-everywhere-src-6.11.2/src/gn -B /build/qtwebengine-everywhere-src-6.11.2/build/src/gn && /nix/store/7yy1d055r9sdx22r02bqbpb0x66ms3m4-cmake-4.4.3/bin/cmake -E touch /build/qtwebengine-everywhere-src-6.11.2/build/src/gn/src/gn-stamp/gn-configure";

const GN_SOURCE_DIRINFO: &str = "# generated\nmethod=source_dir\ncommand=\nsource_dir=/build/qtwebengine-everywhere-src-6.11.2/src/gn\nwork_dir=\n";

#[test]
fn source_dirinfo_declares_the_gn_tree() {
    let root = Scratch::new(format!("nn-ep-sourcedir-{}", std::process::id()));
    let stamp = root.join("build/src/gn/src/gn-stamp");
    std::fs::create_dir_all(&stamp).unwrap();
    std::fs::create_dir_all(root.join("build/src/gn")).unwrap();
    std::fs::create_dir_all(root.join("src/gn")).unwrap();
    std::fs::write(stamp.join("gn-source_dirinfo.txt"), GN_SOURCE_DIRINFO).unwrap();
    let build = root.join("build");
    // The fixture mirrors the production layout above `src/`: the real
    // tree is `/build`, so the source_dirinfo text is rewritten to the
    // scratch root before the drive.
    let text = GN_SOURCE_DIRINFO.replace(
        "/build/qtwebengine-everywhere-src-6.11.2",
        root.to_str().unwrap(),
    );
    std::fs::write(stamp.join("gn-source_dirinfo.txt"), text).unwrap();
    let cmd = GN_CONFIGURE.replace(
        "/build/qtwebengine-everywhere-src-6.11.2",
        root.to_str().unwrap(),
    );
    let got = ep_source_dir_trees(
        &build,
        Some(&cmd),
        ["src/gn/src/gn-stamp/gn-configure"].into_iter(),
    );
    assert_eq!(got, vec![PathBuf::from("../src/gn")]);
}

/// The build and install steps' real commands (build.ninja of the
/// configured qtwebengine 6.11.2 tree): `cmake --build` re-checks the
/// configure inputs, so both carry the source tree too.
const GN_BUILD: &str = "cd /build/qtwebengine-everywhere-src-6.11.2/build/src/gn && /nix/store/7yy1d055r9sdx22r02bqbpb0x66ms3m4-cmake-4.4.3/bin/cmake --build . && /nix/store/7yy1d055r9sdx22r02bqbpb0x66ms3m4-cmake-4.4.3/bin/cmake -E touch /build/qtwebengine-everywhere-src-6.11.2/build/src/gn/src/gn-stamp/gn-build";
const GN_INSTALL: &str = "cd /build/qtwebengine-everywhere-src-6.11.2/build/src/gn && /nix/store/7yy1d055r9sdx22r02bqbpb0x66ms3m4-cmake-4.4.3/bin/cmake --build . --target install && /nix/store/7yy1d055r9sdx22r02bqbpb0x66ms3m4-cmake-4.4.3/bin/cmake -E touch /build/qtwebengine-everywhere-src-6.11.2/build/src/gn/src/gn-stamp/gn-install";

#[test]
fn the_gn_build_and_install_steps_carry_the_tree_and_install_declares_its_dir() {
    let root = Scratch::new(format!("nn-ep-buildstep-{}", std::process::id()));
    let stamp = root.join("build/src/gn/src/gn-stamp");
    std::fs::create_dir_all(&stamp).unwrap();
    std::fs::create_dir_all(root.join("build/src/gn/tmp")).unwrap();
    std::fs::create_dir_all(root.join("src/gn")).unwrap();
    let r = root.to_str().unwrap();
    let fix = |s: &str| s.replace("/build/qtwebengine-everywhere-src-6.11.2", r);
    std::fs::write(stamp.join("gn-source_dirinfo.txt"), fix(GN_SOURCE_DIRINFO)).unwrap();
    std::fs::write(
            root.join("build/src/gn/tmp/gn-mkdirs.cmake"),
            fix("file(MAKE_DIRECTORY\n  \"/build/qtwebengine-everywhere-src-6.11.2/build/src/gn\"\n  \"/build/qtwebengine-everywhere-src-6.11.2/build/install\"\n  \"/build/qtwebengine-everywhere-src-6.11.2/build/src/gn/tmp\"\n)\n"),
        )
        .unwrap();
    let build = root.join("build");
    for (cmd, out) in [(GN_BUILD, "gn-build"), (GN_INSTALL, "gn-install")] {
        let decl = format!("src/gn/src/gn-stamp/{out}");
        let got = ep_source_dir_trees(&build, Some(&fix(cmd)), [decl.as_str()].into_iter());
        assert_eq!(got, vec![PathBuf::from("../src/gn")], "{out}");
    }
    let trees = undeclared_outputs(
        &[PathBuf::from("src/gn/src/gn-stamp/gn-install")],
        Some(&fix(GN_INSTALL)),
        &build,
    );
    assert!(trees.contains(&PathBuf::from("install")), "{trees:?}");
    let build_trees = undeclared_outputs(
        &[PathBuf::from("src/gn/src/gn-stamp/gn-build")],
        Some(&fix(GN_BUILD)),
        &build,
    );
    assert!(
        !build_trees.contains(&PathBuf::from("install")),
        "{build_trees:?}"
    );
}

#[test]
fn source_dirinfo_gates_hold() {
    let build = Path::new("/build/x/build");
    // Not a stamp edge: no tree whatever the command names.
    assert!(ep_source_dir_trees(
        build,
        Some(GN_CONFIGURE),
        ["src/gn/CMakeFiles/x"].into_iter(),
    )
    .is_empty());
    // Not a cmake configure: a touch-only step carries no source.
    assert!(ep_source_dir_trees(
        build,
        Some("cd /build/x && /bin/sh -c true"),
        ["src/gn/src/gn-stamp/gn-configure"].into_iter(),
    )
    .is_empty());
    // A downloaded tree rides its extract step, never this reader: the
    // method gate is what keeps the two from double-declaring it. The
    // source_dir below is real and in-tree, so only the gate refuses it.
    let root = Scratch::new(format!("nn-ep-method-{}", std::process::id()));
    let stamp = root.join("build/src/gn/src/gn-stamp");
    std::fs::create_dir_all(&stamp).unwrap();
    std::fs::create_dir_all(root.join("build/src/gn")).unwrap();
    std::fs::create_dir_all(root.join("src/gn")).unwrap();
    std::fs::write(
        stamp.join("gn-source_dirinfo.txt"),
        format!(
            "method=download\nsource_dir={}/src/gn\n",
            root.to_str().unwrap()
        ),
    )
    .unwrap();
    assert!(ep_source_dir_trees(
        &root.join("build"),
        Some(&GN_CONFIGURE.replace(
            "/build/qtwebengine-everywhere-src-6.11.2",
            root.to_str().unwrap()
        )),
        ["src/gn/src/gn-stamp/gn-configure"].into_iter(),
    )
    .is_empty());
}
