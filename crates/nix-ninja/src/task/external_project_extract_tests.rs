use super::*;

/// A Qt step2 edge declares its preliminary `.prl` and writes the final
/// one undeclared; every spelling of the final path must come back as
/// an output, and an edge that names none must be an error.
#[test]
fn the_final_prl_a_qt_step2_edge_writes_is_an_output() {
    let d = Scratch::new(format!("nn-qt-prl-{}", std::process::id()));
    let bd = d.join("build");
    std::fs::create_dir_all(bd.join("src/corelib")).unwrap();
    let want = PathBuf::from("lib/libQt6Core.prl");
    // Qt 6.12 as CMake's Ninja generator emits it: the final path is an
    // unquoted argument, list-valued arguments are quoted whole.
    let qt612 = format!(
            "cd {b}/src/corelib && /x/bin/cmake -DIN_FILE={b}/src/corelib/preliminary_prl_for_Core_step1_Release.prl -DOUT_FILE={b}/src/corelib/preliminary_prl_for_Core_step2_Release.prl -DFINAL_PRL_FILE_PATH={b}/lib/libQt6Core.prl \"-DLIBRARY_PREFIXES=lib;lib\" \"-DLIBRARY_SUFFIXES=.so;.a\" -DLINK_LIBRARY_FLAG=-l -P /src/cmake/QtFinishPrlFile.cmake",
            b = bd.display()
        );
    let v = undeclared_outputs(&[], Some(&qt612), &bd);
    assert!(v.contains(&want), "6.12 command-line spelling: {v:?}");
    let quoted = qt612.replace(
        &format!("-DFINAL_PRL_FILE_PATH={}/lib/libQt6Core.prl", bd.display()),
        &format!(
            "\"-DFINAL_PRL_FILE_PATH={}/lib/libQt6Core.prl\"",
            bd.display()
        ),
    );
    assert!(
        undeclared_outputs(&[], Some(&quoted), &bd).contains(&want),
        "a token quoted whole"
    );
    // Earlier Qt: the path is a line of the meta file the edge names.
    std::fs::write(
        bd.join("src/corelib/Core.meta"),
        format!(
            "FINAL_PRL_FILE_PATH = {}/lib/libQt6Core.prl\n",
            bd.display()
        ),
    )
    .unwrap();
    let meta = "cd src/corelib && cmake -DIN_FILE=a.prl -DIN_META_FILE=src/corelib/Core.meta -DOUT_FILE=b.prl -P /src/cmake/QtFinishPrlFile.cmake";
    assert!(
        undeclared_outputs(&[], Some(meta), &bd).contains(&want),
        "meta-file spelling"
    );
    // The script with neither spelling is the next interface change: an
    // error naming what is missing, never an empty answer.
    let neither = "cmake -DIN_FILE=a.prl -DOUT_FILE=b.prl -P /src/cmake/QtFinishPrlFile.cmake";
    let err = qt_final_prl_paths(neither, &bd).unwrap_err().to_string();
    assert!(err.contains("-DFINAL_PRL_FILE_PATH="), "{err}");
    // A meta file that is named and absent, or names no path, is the same.
    assert!(qt_final_prl_paths(&meta.replace("Core.meta", "Gone.meta"), &bd).is_err());
    std::fs::write(bd.join("src/corelib/Empty.meta"), "OTHER = x\n").unwrap();
    assert!(qt_final_prl_paths(&meta.replace("Core.meta", "Empty.meta"), &bd).is_err());
    // A command that names the script without running it refuses nothing.
    assert_eq!(
        qt_final_prl_paths(
            "install -m644 /src/cmake/QtFinishPrlFile.cmake lib/cmake/",
            &bd
        )
        .unwrap(),
        Vec::<PathBuf>::new()
    );
    // Any other command is not a prl edge and refuses nothing.
    assert_eq!(
        qt_final_prl_paths("cmake -P /src/cmake/QtGenerateLibPri.cmake", &bd).unwrap(),
        Vec::<PathBuf>::new()
    );
    assert_eq!(
        qt_final_prl_paths(&qt612, &bd).unwrap(),
        vec![want.clone()],
        "the shared answer"
    );
}

#[test]
fn a_recognised_writer_with_an_unreadable_shape_is_refused() {
    let d = Scratch::new(format!("nn-checked-readers-{}", std::process::id()));
    let bd = d.join("build");
    std::fs::create_dir_all(&bd).unwrap();
    let ok = |c: &str| undeclared_output_refusal(c, &bd).is_ok();

    // No recognized writer: nothing to refuse.
    assert!(ok("cc -c a.c -o a.o"));

    // kdoctools POST_BUILD, as its CMakeLists writes it: three paths.
    let doc = format!(
            "cd {b}/src && /x/bin/docbookl10nhelper /s/docbook /s/src/customization/xsl {b}/src/customization/xsl",
            b = bd.display()
        );
    assert_eq!(
        docbookl10nhelper_writes_checked(&doc, &bd).unwrap(),
        vec![PathBuf::from("src/customization/xsl/all-l10n.xml")]
    );
    assert!(ok(&doc));
    assert!(
        !ok(&format!("{doc} extra")),
        "a fourth argument is a new interface"
    );

    // syntax-highlighting: <index> <xsd> <qrc> <dir>.
    let kate = format!(
            "/x/bin/katehighlightingindexer {b}/index.katesyntax /s/language.xsd {b}/syntax-data.qrc {b}/syntax",
            b = bd.display()
        );
    assert_eq!(
        katehighlightingindexer_trees_checked(&kate, &bd).unwrap(),
        vec![PathBuf::from("syntax")]
    );
    assert!(!ok("/x/bin/katehighlightingindexer a.katesyntax s.xsd"));

    // devtools: <ts> <debug> <target> <srcDir> <targetGenDir> <files>.
    let css = "/x/python3 ../src/third_party/node/node.py ../src/devtools/scripts/build/generate_css_js_files.js 1757221200 false css_files ../src/devtools/front_end/ui/input gen/fe/ui/input checkbox.css";
    assert!(!css_js_tsconfig_writes_checked(css, &bd).unwrap().is_empty());
    let shifted = css.replace(" false ", " --new-flag false ");
    assert!(
        !ok(&shifted),
        "a shifted argv is refused, not read one place off"
    );

    // cl2cpp: joined and separated -DOUTPUT, then neither.
    let cl = "cmake -DMODULE_NAME=core -DCL_DIR=/s/opencl -DOUTPUT=/b/x/opencl_kernels_core.cpp -P /s/cmake/cl2cpp.cmake";
    let cl = cl.replace("/b", &bd.display().to_string());
    assert!(cl2cpp_header_checked(&cl, &bd).unwrap().is_some());
    let sep = cl.replace("-DOUTPUT=", "-D OUTPUT=");
    assert_eq!(
        cl2cpp_header_checked(&sep, &bd).unwrap(),
        cl2cpp_header_checked(&cl, &bd).unwrap(),
        "the separated -D spelling names the same header"
    );
    assert!(!ok("cmake -DMODULE_NAME=core -P /s/cmake/cl2cpp.cmake"));
    let single = cl.replace("-P /s/cmake/cl2cpp.cmake", "-P '/s/cmake/cl2cpp.cmake'");
    assert!(
        cl2cpp_header_checked(&single, &bd).unwrap().is_some(),
        "a single-quoted script"
    );

    // ExternalProject: a generated extract script with and without its
    // destination line, and one that is not there at all.
    let stamp = bd.join("dep-prefix/src/dep-stamp");
    std::fs::create_dir_all(&stamp).unwrap();
    std::fs::write(
            stamp.join("extract-dep.cmake"),
            format!(
                "get_filename_component(filename \"{s}/x.zip\" ABSOLUTE)\nget_filename_component(directory \"{b}/deps/src/dep\" ABSOLUTE)\n",
                s = stamp.display(),
                b = bd.display()
            ),
        )
        .unwrap();
    let ep = format!("cmake -P {}/extract-dep.cmake", stamp.display());
    assert_eq!(
        external_project_extract_dirs_checked(&ep, &bd).unwrap(),
        vec![PathBuf::from("deps/src/dep")]
    );
    std::fs::write(stamp.join("extract-bad.cmake"), "message(STATUS hi)\n").unwrap();
    assert!(!ok(&format!(
        "cmake -P {}/extract-bad.cmake",
        stamp.display()
    )));
    assert!(!ok(&format!(
        "cmake -P {}/extract-gone.cmake",
        stamp.display()
    )));
    // A bad sibling refuses the edge, and on the unchecked path does not
    // discard the good script's tree.
    let both = format!(
        "cmake -P {s}/extract-bad.cmake && cmake -P {s}/extract-dep.cmake",
        s = stamp.display()
    );
    assert!(!ok(&both));
    assert_eq!(
        external_project_extract_dirs(&both, &bd),
        vec![PathBuf::from("deps/src/dep")]
    );
    // A project's own script of the same name, outside a stamp dir and
    // not from the template, is not ExternalProject's: read or absent,
    // it refuses nothing.
    let own = bd.join("cmake");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(own.join("extract-version.cmake"), "file(READ v.txt V)\n").unwrap();
    assert!(ok(&format!(
        "cmake -P {}/extract-version.cmake",
        own.display()
    )));
    assert!(ok(&format!(
        "cmake -P {}/extract-gone.cmake",
        own.display()
    )));
    // The template's statement outside a stamp dir still marks it.
    std::fs::write(
        own.join("extract-moved.cmake"),
        "get_filename_component(filename \"/s/x.zip\" ABSOLUTE)\n",
    )
    .unwrap();
    assert!(!ok(&format!(
        "cmake -P {}/extract-moved.cmake",
        own.display()
    )));
}

/// An ExternalProject step declares only its stamp; the consumer must
/// walk the chain to reach the tree, or the build step names only the
/// configure stamp and the source tree is absent.
#[test]
fn external_project_steps_are_stamps() {
    assert!(external_project_step(
        ["dep-prefix/src/dep-stamp/dep-download"].into_iter()
    ));
    assert!(external_project_step(
        ["dep-prefix/src/dep-stamp/dep-patch"].into_iter()
    ));
    // A plain compile stamp is not an ExternalProject step.
    assert!(!external_project_step(["CMakeFiles/foo.stamp"].into_iter()));
    // A stamp directory with no name prefix is not one either.
    assert!(!external_project_step(
        ["foo-prefix/src/foo-stamp/stamp"].into_iter()
    ));
}

/// curl-impersonate's download edge, in the shape CMake 4.4 generates:
/// the `cd` target is `deps/src`, three `-P` scripts run, and only the
/// stamp is declared. The extract script names `SOURCE_DIR` on its first
/// line, and that tree must come back as an output or the patch step
/// sees an empty directory.
#[test]
fn the_extract_scripts_source_dir_is_an_output() {
    let d = Scratch::new(format!("nn-ep-extract-{}", std::process::id()));
    let bd = d.join("b");
    let stamp = bd.join("boringssl-prefix/src/boringssl-stamp");
    std::fs::create_dir_all(&stamp).unwrap();
    let src = bd.join("deps/src/boringssl");
    // The mkdir step creates `deps/src` before download runs, and the
    // kernel resolves `..` through it, so it must exist here too.
    std::fs::create_dir_all(bd.join("deps/src")).unwrap();
    std::fs::write(
            stamp.join("extract-boringssl.cmake"),
            format!(
                "# Distributed under the OSI-approved BSD 3-Clause License.\n\nget_filename_component(filename \"{}/x.zip\" ABSOLUTE)\nget_filename_component(directory \"{}\" ABSOLUTE)\n",
                stamp.display(),
                src.display()
            ),
        )
        .unwrap();
    let cmd = format!(
            "cd {b}/deps/src && cmake -P {s}/download-boringssl.cmake && cmake -P {s}/verify-boringssl.cmake && cmake -P {s}/extract-boringssl.cmake && cmake -E touch {s}/boringssl-download",
            b = bd.display(),
            s = stamp.display()
        );
    let v = undeclared_outputs(&[], Some(&cmd), &bd);
    assert!(
        v.contains(&PathBuf::from("deps/src/boringssl")),
        "SOURCE_DIR must be an output: {v:?}"
    );
    // THE SHAPE CMAKE ACTUALLY EMITS: a RELATIVE `cd` and script paths
    // relative to it. The first version joined the script onto the
    // build dir, read nothing, and passed the absolute-path case above.
    let rel = "cd deps/src && cmake -P ../../boringssl-prefix/src/boringssl-stamp/verify-boringssl.cmake && cmake -P ../../boringssl-prefix/src/boringssl-stamp/extract-boringssl.cmake && cmake -E touch ../../boringssl-prefix/src/boringssl-stamp/boringssl-download";
    let v = undeclared_outputs(&[], Some(rel), &bd);
    assert!(
        v.contains(&PathBuf::from("deps/src/boringssl")),
        "a cd-relative script must resolve: {v:?}"
    );
    // `filename` is the archive, not the destination; it must not leak.
    assert!(!v.iter().any(|p| p.ends_with("x.zip")), "{v:?}");
    // THE PATCH STEP MUTATES SOURCE_DIR IN PLACE, so it must also carry
    // the tree out: real ninja leaves the patched files for configure
    // and build, a sandboxed task discards them. Measured on B: with
    // only the download step declaring the tree, patch then built the
    // build step against the UNPATCHED copy. curl-impersonate's literal
    // shape: absolute cd into SOURCE_DIR, stamp touch in the stamp dir.
    let patch = format!(
        "cd {src} && patch -p1 -i /x/boringssl.patch && cmake -E touch {s}/boringssl-patch",
        src = src.display(),
        s = stamp.display()
    );
    let v = undeclared_outputs(&[], Some(&patch), &bd);
    assert!(
        v.contains(&PathBuf::from("deps/src/boringssl")),
        "the patch step's tree must be an output: {v:?}"
    );
    // NEGATIVE CONTROL: the build step cd's to BINARY_DIR and touches a
    // stamp in the same stamp dir. It reads the source tree, it does not
    // write it, and declaring it there would make two outputs claim it.
    let build = format!(
        "cd {b}/deps/build/boringssl && cmake --build . && cmake -E touch {s}/boringssl-build",
        b = bd.display(),
        s = stamp.display()
    );
    let v = undeclared_outputs(&[], Some(&build), &bd);
    assert!(!v.contains(&PathBuf::from("deps/src/boringssl")), "{v:?}");
}

/// The CONFIGURE step writes BINARY_DIR, and nothing declared it. The
/// command below is curl-impersonate 2.1.1's nghttp2 configure verbatim
/// from drv `2jsckba5`, trimmed to the flags that matter: an absolute `cd`
/// into the binary dir it is about to write, `-GNinja`, the separated
/// `-S <src>`, and the separated `-B <bin>` at the end.
#[test]
fn the_configure_steps_binary_dir_is_an_output() {
    let cmd = "cd /build/source/build/deps/build/nghttp2 && /nix/store/x-cmake/bin/cmake -DCMAKE_BUILD_TYPE=Release -GNinja -S /build/source/build/deps/src/nghttp2 -B /build/source/build/deps/build/nghttp2 && /nix/store/x-cmake/bin/cmake -E touch /build/source/build/nghttp2-prefix/src/nghttp2-stamp/nghttp2-configure";
    let bd = Path::new("/build/source/build");
    // THE STEP SHAPE IS AN INPUT NOW (the reader is gated on it), so the
    // declared output is the step's stamp, exactly as the real edge has.
    let step = [PathBuf::from(
        "nghttp2-prefix/src/nghttp2-stamp/nghttp2-configure",
    )];
    let v = undeclared_outputs(&step, Some(cmd), bd);
    assert!(
        v.contains(&PathBuf::from("deps/build/nghttp2")),
        "the configure step's BINARY_DIR must be an output: {v:?}"
    );
    // A RELATIVE -B, and the JOINED spelling, both resolve the same way.
    let v = undeclared_outputs(
        &step,
        Some("cmake -GNinja -S deps/src/x -B deps/build/x"),
        bd,
    );
    assert!(v.contains(&PathBuf::from("deps/build/x")), "{v:?}");
    let v = undeclared_outputs(&step, Some("cmake -GNinja -Sdeps/src/x -Bdeps/build/x"), bd);
    assert!(v.contains(&PathBuf::from("deps/build/x")), "{v:?}");
    // NEGATIVE CONTROL, and it is the one that keeps a linker search path
    // from being declared as a tree: `-B` with no `-S` is not a configure
    // invocation. A link naming `-B/opt/foo` must add nothing.
    let v = undeclared_outputs(
        &[],
        Some("/nix/store/y-gcc/bin/ld -o x.so -B/opt/static x.o"),
        bd,
    );
    assert!(!v.iter().any(|p| p == Path::new("opt/static")), "{v:?}");
    // And a destination outside the build tree is still not this task's.
    let v = undeclared_outputs(&step, Some("cmake -GNinja -S x -B /elsewhere/bin"), bd);
    assert_eq!(v, Vec::<PathBuf>::new(), "{v:?}");
    // THE GATE ITSELF, and it is the control the shipped commit lacked:
    // the SAME command on a task that is NOT an ExternalProject step must
    // declare nothing. CMake emits this pair on the REGENERATE edge of
    // every CMake+Ninja project, so without the gate an ordinary cmake
    // package's regenerate task declares the binary dir as its own output
    // tree. Measured from cmake 4.4.3's own build.ninja:
    //   cmake --regenerate-during-build -S<src> -B<build>
    let regen = "cd /build/source/build && /nix/store/x-cmake/bin/cmake --regenerate-during-build -S/build/source/build/deps/src/x -B/build/source/build/deps/build/x";
    let v = undeclared_outputs(&[PathBuf::from("build.ninja")], Some(regen), bd);
    assert!(
        !v.iter().any(|p| p == Path::new("deps/build/x")),
        "a REGENERATE edge on a non-step task must not declare a tree: {v:?}"
    );
    // And WITH the step shape the same command DOES declare it, so the
    // gate keys on the step and not on the command spelling.
    let v = undeclared_outputs(&step, Some(regen), bd);
    assert!(
        v.iter().any(|p| p == Path::new("deps/build/x")),
        "the same command on a step task must declare the tree: {v:?}"
    );
    // THE NEGATIVE CONTROL ABOVE IS NOT ENOUGH, and that is the lesson this
    // test was written to record: it gives a `-B` with NO `-S`, so it never
    // exercises `-S` ALONGSIDE a non-cmake `-B`. `-S` is also gcc's
    // compile-to-assembly flag and `-B` is also a gcc search prefix, so a
    // real compile can carry both and the reader would declare a junk
    // tree. The first version of this reader did exactly that; the guard
    // is now that the command NAMES CMake.
    for c in [
        "/nix/store/y-gcc/bin/gcc -S -Bstatic a.c -o a.s",
        "/nix/store/y-gcc/bin/gcc -S -Bprefix a.c -o a.s",
        "/nix/store/y-ld/bin/ld -S -Bstatic -o x.so x.o",
    ] {
        let v = undeclared_outputs(&[], Some(c), bd);
        assert!(
            !v.iter()
                .any(|p| matches!(p.to_str(), Some("static" | "prefix"))),
            "a compiler -S with a -B search prefix must declare nothing: {c} -> {v:?}"
        );
    }
}

/// The generator decides which steps the driver runs itself. The first record
/// is corrosion 0.6.1's, but for the store hash and the paths.
#[test]
fn a_step_of_a_ninja_project_is_known_by_its_record() {
    let build = std::env::temp_dir().join(format!("nn-ep-ninja-{}", std::process::id()));
    let tmp = build.join("rust_bin/tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let record = "cmd='/nix/store/x-cmake-4.5.0/bin/cmake;-DCMAKE_INSTALL_PREFIX=/b/rust_bin;\
        -GNinja;-S;<SOURCE_DIR><SOURCE_SUBDIR>;-B;<BINARY_DIR>'\n";
    let is = |text: &str, outs: &[&str]| {
        std::fs::write(tmp.join("rust_bin-cfgcmd.txt"), text).unwrap();
        external_project_on_ninja(outs.iter().copied(), &build)
    };
    let install = "rust_bin/src/rust_bin-stamp/rust_bin-install";
    let absolute = build.join(install);
    let got = [
        is(record, &[install]),
        is(record, &[absolute.to_str().unwrap()]),
        // The last step declares its stamp second.
        is(
            record,
            &[
                "CMakeFiles/rust_bin-complete",
                "rust_bin/src/rust_bin-stamp/rust_bin-done",
            ],
        ),
        is(
            &record.replace("-GNinja", "-GNinja Multi-Config"),
            &[install],
        ),
        is(&record.replace("-GNinja", "-G;Ninja"), &[install]),
        // Not Ninja, or not that project's stamp.
        is(&record.replace("-GNinja", "-GUnix Makefiles"), &[install]),
        is(
            &record.replace("-GNinja", "-GNinja;-GUnix Makefiles"),
            &[install],
        ),
        is("cmd='./configure;--with=-Ninja'", &[install]),
        is(record, &["rust_bin/src/rust_bin-stamp/other"]),
        is(record, &["other/src/other-stamp/other-install"]),
    ];
    std::fs::remove_dir_all(&build).unwrap();
    assert_eq!(
        got,
        [true, true, true, true, true, false, false, false, false, false]
    );
}

/// `ki18n_install` as KF6I18nMacros.cmake writes its two custom targets.
#[test]
fn the_translations_a_ki18n_edge_compiles_are_an_output() {
    let d = Scratch::new(format!("nn-ki18n-{}", std::process::id()));
    let (bd, po) = (d.join("build"), d.join("po"));
    std::fs::create_dir_all(&bd).unwrap();
    std::fs::create_dir_all(po.join("fr")).unwrap();
    std::fs::write(po.join("fr/kcm.po"), "").unwrap();
    let cmd = |kind: &str| {
        format!(
            "cd {b} && /x/bin/cmake -DGETTEXT_MSGFMT_EXECUTABLE=/x/bin/msgfmt -DCOPY_TO={b}/locale -DPO_DIR={po} -P /x/lib/cmake/KF6I18n/build-{kind}files.cmake",
            b = bd.display(),
            po = po.display()
        )
    };
    let stamp = [PathBuf::from("CMakeFiles/pofiles-0a")];
    let tree = PathBuf::from("locale");
    let outs = |c: &str| undeclared_outputs(&stamp, Some(c), &bd);

    assert!(outs(&cmd("po")).contains(&tree));
    assert!(riding_trees(&stamp, &cmd("po"), &bd).contains(&tree));
    assert_eq!(ki18n_run(&cmd("po"), &bd).unwrap().unwrap().po_dir, po);

    // No script to copy: the run writes nothing, and a declared tree would be
    // stood in for by an empty file.
    assert!(!outs(&cmd("ts")).contains(&tree));
    std::fs::create_dir_all(po.join("fr/scripts/kcm")).unwrap();
    assert!(!outs(&cmd("ts")).contains(&tree), "directories alone");
    std::fs::write(po.join("fr/scripts/kcm/kcm.js"), "").unwrap();
    assert!(outs(&cmd("ts")).contains(&tree));

    // Local mode respells both directories against the build dir.
    let rel = "cmake -DCOPY_TO=locale -DPO_DIR=../po -P /x/build-pofiles.cmake";
    assert_eq!(ki18n_tree(rel, &bd), Some(tree));
    // A renamed definition is refused, never read as nothing to keep.
    let renamed = cmd("po").replace("-DCOPY_TO=", "-DDEST=");
    assert!(undeclared_output_refusal(&renamed, &bd).is_err());
    assert!(undeclared_output_refusal(&cmd("po"), &bd).is_ok());
}
