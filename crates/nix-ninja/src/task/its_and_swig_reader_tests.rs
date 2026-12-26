use super::{
    cwd_named_referenced_paths, flatc_invocation, flatc_referenced_paths, gir_filter_cmd_operands,
    gir_filter_cmd_referenced_paths, gir_positional_sources_invocation, glib_mkenums_invocation,
    its_rule_targets, msgfmt_invocation, msgfmt_its_referenced_paths, proto_imports,
    protoc_invocation, protoc_referenced_paths, protoc_wrapper_roots, swig_invocation,
    swig_referenced_paths, valac_invocation, valac_referenced_paths,
};
use super::{gir_filelist_referenced_paths, node_script_requires};
use super::{referenced_file_rel, rewritten_cd_dir, StoreDir};
use std::path::{Path, PathBuf};

/// The shebangs a python script is run by: env, a store interpreter, a
/// versioned name. Controls: a perl shebang, a file with none, a
/// missing file.
#[test]
fn a_python_shebang_is_recognised_and_nothing_else_is() {
    let root = std::env::temp_dir().join(format!("nn-shebang-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let cases = [
        ("env", "#!/usr/bin/env python3\nimport Client\n", true),
        (
            "store",
            "#!/nix/store/x-python3-3.14/bin/python3.14 -u\n",
            true,
        ),
        ("perl", "#!/usr/bin/perl\n", false),
        ("none", "import Client\n", false),
    ];
    for (name, body, want) in cases {
        std::fs::write(root.join(name), body).unwrap();
        assert_eq!(super::has_python_shebang(&root.join(name)), want, "{name}");
    }
    assert!(!super::has_python_shebang(&root.join("absent")));
    let _ = std::fs::remove_dir_all(&root);
}

/// qemu 11.1.2's capture edge (B, task `3xfs9zfr`), its program and
/// first line as the task carried them: the venv's meson script names
/// the venv's python. Controls: an existing interpreter outside the
/// tree, a venv python that does not exist, and a relative program name
/// nothing.
#[test]
fn a_build_tree_scripts_build_tree_interpreter_is_carried() {
    let root = std::env::temp_dir().join(format!("nn-venv-{}", std::process::id()));
    let build = root.join("qemu-11.1.2/build");
    let bin = build.join("pyvenv/bin");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&bin).unwrap();
    let py = bin.join("python3");
    std::fs::write(&py, "").unwrap();
    let script = |name: &str, interp: &str| {
        std::fs::write(
            bin.join(name),
            format!("#!{interp}\n# -*- coding: utf-8 -*-\nimport re\n"),
        )
        .unwrap();
        format!(
            "{} --internal exe --capture hmp-commands.h -- x",
            bin.join(name).display()
        )
    };
    let real = script("meson", &py.display().to_string());
    let store = script("host", "/bin/sh");
    let gone = script("gone", &bin.join("python9").display().to_string());
    let got = |c: &str| super::in_tree_shebang_interpreter(c, &build, Path::new(""));
    // What new_task hands the reader: the command as `rewrite_cmdline`
    // respells it, the program build-dir relative.
    let spelled = super::rewrite_cmdline(&real, &build);
    assert!(spelled.starts_with("pyvenv/bin/meson "), "{spelled}");
    let (r, sp, s, g, bare) = (
        got(&real),
        got(&spelled),
        got(&store),
        got(&gone),
        got("meson --internal exe"),
    );
    let from_cd = super::in_tree_shebang_interpreter(
        "cd pyvenv && bin/meson --internal exe",
        &build,
        Path::new("pyvenv"),
    );
    // qemu's docs edge (B at `ad9c4b4`): the script behind meson's
    // absolute `env` and an assignment. Control: a program merely
    // NAMED like env is the program.
    std::fs::write(
        bin.join("sphinx-build"),
        format!("#!{}\nimport sys\n", py.display()),
    )
    .unwrap();
    let docs = format!(
        "/nix/store/x-coreutils-9.12/bin/env CONFDIR=/etc/qemu {} -q -b html",
        bin.join("sphinx-build").display()
    );
    let behind_env = got(&docs);
    let envy = got(&docs.replacen("/bin/env ", "/bin/envy ", 1));
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(r, Some(py.display().to_string()));
    assert_eq!(sp, Some(py.display().to_string()));
    assert_eq!(from_cd, Some(py.display().to_string()));
    assert_eq!(behind_env, Some(py.display().to_string()));
    assert_eq!((s, g, bare, envy), (None, None, None, None));
}

/// libical 3.0.20's generator edge, argv as task drv
/// `yra137j7pxx97mwmnyyg870z04b57p29` spells it: behind a `cd`, perl by
/// store path, the include dir glued. The control is a compiler's glued
/// `-I`, which stays one word.
#[test]
fn a_perl_commands_glued_include_dir_becomes_its_own_word() {
    let cmd = "cd /build/source/build/src/libical && /s/perl-5.42.3/bin/perl \
                   -I/build/source/scripts/ /build/source/scripts//mkderivedproperties.pl \
                   -i x.c.in -c p.csv";
    let got =
        super::split_glued_perl_include(shell_words::split(cmd).unwrap().into(), cmd).to_vec();
    let i = got.iter().position(|a| a == "-I").unwrap();
    assert_eq!(got[i + 1], "/build/source/scripts/");
    let sep = "perl -I /d/ g.pl";
    assert_eq!(
        super::split_glued_perl_include(shell_words::split(sep).unwrap().into(), sep).to_vec(),
        vec!["perl", "-I", "/d/", "g.pl"]
    );
    let cc = "gcc -I/build/source/include -c a.c";
    assert_eq!(
        super::split_glued_perl_include(shell_words::split(cc).unwrap().into(), cc).to_vec(),
        vec!["gcc", "-I/build/source/include", "-c", "a.c"]
    );
}

/// graphene 1.10.8's gir edge, the filter flag as task drv
/// `7jsrmzs70p3k0jm1qmbq029bn8qz7gfv` spells it: one argv token holding
/// a whole command. Both flags, both spellings; nothing without a flag.
#[test]
fn a_gir_filter_command_yields_every_word_of_its_value() {
    let cmd = "env CC=gcc /s/gi-dev/bin/g-ir-scanner --quiet --namespace=Graphene \
                   '--identifier-filter-cmd=/s/py/bin/python3 /build/source/src/identfilter.py' \
                   --output src/Graphene-1.0.gir";
    let argv = shell_words::split(cmd).unwrap();
    assert_eq!(
        gir_filter_cmd_operands(&argv).unwrap(),
        vec!["/s/py/bin/python3", "/build/source/src/identfilter.py"]
    );
    let sep: Vec<String> = ["g-ir-scanner", "--symbol-filter-cmd", "sh ../f.sh", "x.h"]
        .map(String::from)
        .to_vec();
    assert_eq!(
        gir_filter_cmd_operands(&sep).unwrap(),
        vec!["sh", "../f.sh"]
    );
    let none: Vec<String> = ["g-ir-scanner", "--filelist=fl", "--output", "o.gir"]
        .map(String::from)
        .to_vec();
    assert_eq!(gir_filter_cmd_operands(&none), None);
    let other: Vec<String> = ["python3", "--identifier-filter-cmd=sh f.sh"]
        .map(String::from)
        .to_vec();
    assert_eq!(gir_filter_cmd_operands(&other), None);
}

/// The script resolves in the source tree, a sibling of the build dir, and
/// comes back as the relative climb the wiring keeps; the interpreter
/// outside the project tree and a word that names no file are dropped.
/// Control: the same words with the script absent carry nothing.
#[test]
fn a_gir_filter_script_in_the_tree_is_carried_and_nothing_else_is() {
    let root = std::env::temp_dir().join(format!("nn-girfilter-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let build = root.join("source/build");
    std::fs::create_dir_all(&build).unwrap();
    std::fs::create_dir_all(root.join("source/src")).unwrap();
    let script = root.join("source/src/identfilter.py");
    let words = vec![
        "/nix/store/x-python3/bin/python3".to_string(),
        script.to_string_lossy().into_owned(),
        "--strip".to_string(),
    ];
    assert!(gir_filter_cmd_referenced_paths(&build, Path::new(""), &words).is_empty());
    std::fs::write(&script, "import sys\n").unwrap();
    assert_eq!(
        gir_filter_cmd_referenced_paths(&build, Path::new(""), &words),
        vec!["../src/identfilter.py"]
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// THE PRODUCTION-SHAPE ARM: the argv read VERBATIM from the failing
/// derivation `85mh8cgmszj3295m0q9vsh978ji03kbv-ninja-build.drv`, program
/// behind a `cd` prologue at index 3, sources positional right after it.
#[test]
fn a_gir_edge_names_its_sources_positionally() {
    let real: Vec<String> = [
            "cd",
            "/build/source/src",
            "&&",
            "/nix/store/grr3rr630dr0ksl2d92dzcwc7p77vb4b-gobject-introspection-1.86.0-dev/bin/g-ir-scanner",
            "app-indicator.c",
            "app-indicator.h",
            "--add-include-path=/build/source/build/src",
            "--c-include=libayatana-appindicator/app-indicator.h",
            "--symbol-prefix=app",
            "--output",
            "/build/source/build/src/AyatanaAppIndicator3-0.1.gir",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let got =
        gir_positional_sources_invocation(&real).expect("the program is named under a cd prologue");
    assert_eq!(got, vec!["app-indicator.c", "app-indicator.h"]);
    assert!(
        !got.iter()
            .any(|a| a == "&&" || a == "cd" || a.starts_with("--output")),
        "the prologue and the output target are not inputs: {got:?}"
    );
}

/// THE NEGATIVE CONTROL: a `--filelist` edge has NO positional sources,
/// so this trigger must stay silent and leave that arm to its own reader.
/// A trigger that fires on both spellings would double-declare and a test
/// that only drives one spelling cannot see it.
#[test]
fn a_gir_filelist_edge_has_no_positional_sources() {
    let filelist: Vec<String> = [
            "cd",
            "/build/source/build",
            "&&",
            "/nix/store/grr3rr630dr0ksl2d92dzcwc7p77vb4b-gobject-introspection-1.86.0-dev/bin/g-ir-scanner",
            "--filelist=/build/source/build/lib/colord/Colord_1_0_gir_filelist",
            "--output",
            "lib/colord/Colord-1.0.gir",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert_eq!(gir_positional_sources_invocation(&filelist), None);
    // And a command that is not g-ir-scanner is not an invocation.
    let other: Vec<String> = ["gcc", "-c", "a.c", "-o", "a.o"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert_eq!(gir_positional_sources_invocation(&other), None);
}

/// NetworkManager 1.58.1's nmcli property-info edge, its argv shape from
/// task `wzx77ipa` (B, sources cut to three): the public header beside
/// each setting source is read, spelled as the build dir reaches it. The
/// base class `nm-setting-ip-config` opens none; a header absent from the
/// tree is not carried; another command names nothing.
#[test]
fn nm_property_infos_reads_the_header_beside_each_setting_source() {
    let root = std::env::temp_dir().join(format!("nn-nmprop-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (imp, public, build) = (
        root.join("src/libnm-core-impl"),
        root.join("src/libnm-core-public"),
        root.join("build"),
    );
    for d in [&imp, &public, &build] {
        std::fs::create_dir_all(d).unwrap();
    }
    for f in [
        "nm-setting-bond.c",
        "nm-setting-ip-config.c",
        "nm-setting-vpn.c",
    ] {
        std::fs::write(imp.join(f), b"int x;\n").unwrap();
    }
    for f in ["nm-setting-bond.h", "nm-setting-ip-config.h"] {
        std::fs::write(
            public.join(f),
            b"#define NM_SETTING_BOND_SETTING_NAME \"bond\"\n",
        )
        .unwrap();
    }
    let args: Vec<String> = [
        "/nix/store/fhavcc5rlfkg3b96nnyz06xzf0q6wniq-python3-3.14.10-env/bin/python3",
        "/build/NetworkManager-1.58.1/tools/generate-docs-nm-property-infos.py",
        "nmcli",
        "src/libnm-client-impl/nm-property-infos-nmcli.xml",
        "src/libnm-client-impl/NM-1.0.gir",
        "../src/libnm-core-impl/nm-setting-bond.c",
        "../src/libnm-core-impl/nm-setting-ip-config.c",
        "../src/libnm-core-impl/nm-setting-vpn.c",
    ]
    .map(String::from)
    .to_vec();
    let names = super::nm_property_infos_headers(&args).unwrap();
    assert_eq!(
        names,
        vec![
            "../src/libnm-core-public/nm-setting-bond.h",
            "../src/libnm-core-public/nm-setting-vpn.h"
        ]
    );
    let got = cwd_named_referenced_paths(&build, Path::new(""), &build, &names);
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(got, vec!["../src/libnm-core-public/nm-setting-bond.h"]);
    let mut other = args.clone();
    other[1] = "/build/NetworkManager-1.58.1/tools/generate-docs-nm-settings-docs-gir.py".into();
    assert_eq!(super::nm_property_infos_headers(&other), None);
}

/// The positional names resolve against the command's own directory, not
/// the build dir: the edge runs `cd /build/source/src` while the build
/// dir is `/build/source/build`. Same geometry as the glib-mkenums reader.
#[test]
fn a_gir_positional_name_resolves_against_the_commands_own_directory() {
    let root = std::env::temp_dir().join(format!("nn-girpos-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let src = root.join("src");
    let build = root.join("build");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::create_dir_all(&build).unwrap();
    std::fs::write(src.join("app-indicator.c"), b"int x;\n").unwrap();
    std::fs::write(src.join("app-indicator.h"), b"int x;\n").unwrap();
    let files = vec!["app-indicator.c".to_string(), "app-indicator.h".to_string()];
    let got = cwd_named_referenced_paths(&build, Path::new(""), &src, &files);
    assert_eq!(
        got,
        vec!["../src/app-indicator.c", "../src/app-indicator.h"]
    );
    // The same names against the BUILD dir carry nothing: that is the
    // geometry the old code read, and the control that proves the cwd
    // is what resolves them.
    let empty = cwd_named_referenced_paths(&build, Path::new(""), &build, &files);
    assert!(
        empty.is_empty(),
        "resolved against the build dir: {empty:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// The locating rule is the ONLY place the `.its` name appears, so the
/// reader has to take it from there rather than assume a name.
#[test]
fn a_locating_rule_names_its_target() {
    let loc = "<?xml version=\"1.0\"?>\n<locatingRules>\n  <locatingRule name=\"Icp\" pattern=\"*.iccprofile.xml\">\n    <documentRule localName=\"profile\" target=\"colord.its\"/>\n  </locatingRule>\n</locatingRules>\n";
    assert_eq!(its_rule_targets(loc), vec!["colord.its".to_string()]);
}

/// A rule with no `target`, and a document with none at all, contribute
/// nothing rather than a guessed name.
#[test]
fn a_rule_without_a_target_contributes_nothing() {
    assert!(its_rule_targets("<locatingRules/>").is_empty());
    assert!(its_rule_targets("<locatingRule pattern=\"x\"/>").is_empty());
}

/// BOTH spellings of the flag, because meson emits the joined one and a
/// hand-written edge emits the separated one.
#[test]
fn msgfmt_datadirs_is_read_in_both_spellings() {
    let joined = vec!["msgfmthelper".into(), "--datadirs=/d/p".into()];
    assert_eq!(msgfmt_invocation(&joined), Some(vec!["/d/p".to_string()]));
    let sep = vec!["msgfmthelper".into(), "--datadirs".into(), "/d/p".into()];
    assert_eq!(msgfmt_invocation(&sep), Some(vec!["/d/p".to_string()]));
    let two = Some(vec!["/d/p".to_string(), "/d/q".to_string()]);
    let joined = vec!["msgfmthelper".into(), "--datadirs=/d/p:/d/q".into()];
    assert_eq!(msgfmt_invocation(&joined), two);
    let sep = vec![
        "msgfmthelper".into(),
        "--datadirs".into(),
        "/d/p:/d/q".into(),
    ];
    assert_eq!(msgfmt_invocation(&sep), two);
}

/// THE TRIGGER IS THE PROGRAM, not a coincidental flag: a command that
/// merely mentions `--datadirs` without running the helper is not one.
#[test]
fn a_command_that_is_not_msgfmthelper_is_not_an_invocation() {
    assert_eq!(
        msgfmt_invocation(&["gcc".into(), "--datadirs=/d".into()]),
        None
    );
    assert_eq!(swig_invocation(&["gcc".into(), "x.i".into()]), None);
}

/// The `.i` is named by a POSITIONAL argument, and a flag value that
/// happens to end in `.i` is not one.
#[test]
fn swig_names_its_input_file_positionally() {
    let a = vec![
        "swig".into(),
        "-python".into(),
        "-o".into(),
        "w.c".into(),
        "../libnvme/nvme.i".into(),
    ];
    assert_eq!(
        swig_invocation(&a),
        Some((vec!["../libnvme/nvme.i".to_string()], vec![]))
    );
    let b = vec!["swig".into(), "--out=x.i".into()];
    assert_eq!(swig_invocation(&b), Some((vec![], vec![])));
}

/// The joined `-I` roots in argv order. A bare `-I` is an empty root, so
/// the `.i` after it is still a file, as swig reads it. `-I-` is a
/// switch, not a root.
#[test]
fn swig_takes_every_include_spelling_in_order() {
    let a: Vec<String> = [
        "swig", "-python", "-I/s/a", "-I", "rel.i", "-I-", "-Ib", "-o", "w.c", "x.i",
    ]
    .map(String::from)
    .to_vec();
    assert_eq!(
        swig_invocation(&a),
        Some((
            vec!["rel.i".to_string(), "x.i".to_string()],
            vec!["/s/a".to_string(), "b".to_string()]
        ))
    );
}

/// THE EMITTED SPELLING, which the trigger tests above cannot see. A reader
/// that emits an ABSOLUTE path is dropped by the two filters downstream of
/// `referenced` and its fix lands in silence, which is a control whose arms
/// cannot differ. So the spelling is part of the contract and is pinned
/// here: libnvme's real geometry, an `.i` under `../libnvme/` naming
/// `../src/nvme/types.h`, which the working directory resolves first.
#[test]
fn a_swig_include_is_emitted_relative_to_the_build_dir() {
    use super::Scratch;
    use std::path::Path;
    let d = Scratch::new(format!("nn-swig-emit-{}", std::process::id()));
    let bd = d.join("build");
    std::fs::create_dir_all(&bd).unwrap();
    std::fs::create_dir_all(d.join("libnvme")).unwrap();
    std::fs::create_dir_all(d.join("src/nvme")).unwrap();
    std::fs::write(d.join("src/nvme/types.h"), "int x;\n").unwrap();
    // The `.i` is carried at `../libnvme/nvme.i`, so it sits beside the
    // build dir; the include it names climbs back out of the `.i`'s own
    // directory and into `src/nvme/`, exactly as libnvme writes it.
    std::fs::write(
        d.join("libnvme/nvme.i"),
        "%module nvme\n%include \"../src/nvme/types.h\"\n",
    )
    .unwrap();
    let got = swig_referenced_paths(&bd, Path::new(""), &["../libnvme/nvme.i".into()], &[]);
    assert_eq!(
        got,
        vec!["../src/nvme/types.h".to_string()],
        "the reader must emit a RELATIVE spelling or the wiring drops it"
    );
    assert!(
        !got.iter().any(|p| Path::new(p).is_absolute()),
        "an absolute candidate is dropped silently by starts_with(store_dir)"
    );
}

/// swig's search order, read off `swig 4.5.1 -MM` over this tree: every
/// directory holds `z.h`, the include stack and the root hold `y.h`, the
/// outermost includer and the root hold `x.h`, the root alone holds `w.h`.
/// The names sit two includes deep.
#[test]
fn swig_names_are_searched_in_swigs_order_through_nested_includes() {
    use super::Scratch;
    let d = Scratch::new(format!("nn-swig-order-{}", std::process::id()));
    let bd = d.join("build");
    for dir in ["build", "src/sub/deep", "root"] {
        std::fs::create_dir_all(d.join(dir)).unwrap();
    }
    for f in [
        "build/z.h",
        "src/z.h",
        "src/sub/z.h",
        "src/sub/deep/z.h",
        "root/z.h",
        "src/y.h",
        "src/sub/y.h",
        "root/y.h",
        "src/x.h",
        "root/x.h",
        "root/w.h",
    ] {
        std::fs::write(d.join(f), "int i;\n").unwrap();
    }
    std::fs::write(d.join("src/m.i"), "%module m\n%include \"sub/one.i\"\n").unwrap();
    std::fs::write(d.join("src/sub/one.i"), "%import \"deep/two.i\"\n").unwrap();
    let read = |names: &str| {
        std::fs::write(d.join("src/sub/deep/two.i"), names).unwrap();
        let mut got = swig_referenced_paths(
            &bd,
            Path::new(""),
            &["../src/m.i".into()],
            &["../root".into()],
        );
        assert_eq!(got[..2], ["../src/sub/one.i", "../src/sub/deep/two.i"]);
        got.split_off(2)
    };
    assert_eq!(
        read("%include \"z.h\"\n%include \"y.h\"\n%include \"x.h\"\n%include \"w.h\"\n"),
        ["z.h", "../src/sub/y.h", "../src/x.h", "../root/w.h"]
    );
    assert_eq!(
        read("%include <z.h>\n%include <y.h>\n%include <x.h>\n%include <w.h>\n"),
        ["z.h", "../root/y.h", "../root/x.h", "../root/w.h"]
    );
    // The bare name, the option list, and a directive that is not the first
    // word of its line. `%includes` is another word.
    assert_eq!(
        read("%include y.h // c\n%include(maininput=\"q\") \"x.h\"\nint k; %import \"w.h\"\n%includes \"z.h\"\n"),
        ["../src/sub/y.h", "../src/x.h", "../root/w.h"]
    );
    // A file that includes itself is read once.
    assert!(read("%include \"two.i\"\n").is_empty());
}

/// An angle name with no root holding it is found beside the including file.
#[test]
fn a_swig_angle_name_falls_back_to_the_including_files_directory() {
    use super::Scratch;
    let d = Scratch::new(format!("nn-swig-angle-{}", std::process::id()));
    let bd = d.join("build");
    std::fs::create_dir_all(&bd).unwrap();
    std::fs::create_dir_all(d.join("src")).unwrap();
    std::fs::write(d.join("src/ang.h"), "int a;\n").unwrap();
    std::fs::write(d.join("src/a.i"), "%module a\n%include <ang.h>\n").unwrap();
    assert_eq!(
        swig_referenced_paths(&bd, Path::new(""), &["../src/a.i".into()], &[]),
        ["../src/ang.h"]
    );
}

/// A `%include` naming a file that is NOT there contributes nothing. The
/// guard is what keeps the worst case at "an input nobody needed" rather
/// than a path that fails a read. The `.i` itself is placed where the
/// reader looks, so this exercises the include guard and not the
/// absent-`.i` early return above it.
#[test]
fn a_swig_include_that_does_not_exist_is_dropped() {
    use super::Scratch;
    use std::path::Path;
    let d = Scratch::new(format!("nn-swig-absent-{}", std::process::id()));
    let bd = d.join("build");
    std::fs::create_dir_all(&bd).unwrap();
    std::fs::write(bd.join("x.i"), "%include \"nowhere/nope.h\"\n").unwrap();
    let got = swig_referenced_paths(&bd, Path::new(""), &["x.i".into()], &[]);
    assert!(got.is_empty(), "carried {got:?}");
}

/// THE TRIGGER IS THE PROGRAM, behind whatever wrapper the generator
/// emits: chromium's GN runs `gn_run_binary.py host/flatc`, so the
/// token `host/flatc` must match by basename. A separated `-I` takes the
/// next token as its root whatever it looks like, as flatc does.
#[test]
fn flatc_names_its_schema_and_roots() {
    let a: Vec<String> = [
        "python3.14",
        "../../chromium/build/gn_run_binary.py",
        "host/flatc",
        "-c",
        "--keep-prefix",
        "-o",
        "gen/components/x",
        "-I",
        "../../chromium/",
        "../../chromium/components/x/indexed_ruleset.fbs",
    ]
    .map(String::from)
    .to_vec();
    assert_eq!(
        flatc_invocation(&a),
        Some((
            vec!["../../chromium/".to_string()],
            vec!["../../chromium/components/x/indexed_ruleset.fbs".to_string()]
        ))
    );
    let b: Vec<String> = ["flatc", "-Iroot", "x.fbs"].map(String::from).to_vec();
    assert_eq!(
        flatc_invocation(&b),
        Some((vec!["root".to_string()], vec!["x.fbs".to_string()]))
    );
    assert_eq!(flatc_invocation(&["gcc".into(), "x.fbs".into()]), None);
}

/// THE EMITTED SPELLING, which the trigger test above cannot see. The
/// qtwebengine geometry: the top schema sits deep under the source
/// tree, the `-I` root climbs out of the build dir, and the include
/// must come back as the RELATIVE join of the two or the wiring drops
/// it in silence.
#[test]
fn a_flatc_include_is_emitted_as_the_cwd_resolves_it() {
    use super::Scratch;
    use std::path::Path;
    let d = Scratch::new(format!("nn-flatc-emit-{}", std::process::id()));
    let bd = d.join("build");
    std::fs::create_dir_all(&bd).unwrap();
    std::fs::create_dir_all(d.join("chromium/components/subresource_filter/core/common/flat"))
        .unwrap();
    std::fs::create_dir_all(d.join("chromium/components/url_pattern_index/flat")).unwrap();
    std::fs::write(
        d.join("chromium/components/url_pattern_index/flat/url_pattern_index.fbs"),
        "namespace url_pattern_index.flat;\n",
    )
    .unwrap();
    std::fs::write(
        d.join("chromium/components/subresource_filter/core/common/flat/indexed_ruleset.fbs"),
        "include \"components/url_pattern_index/flat/url_pattern_index.fbs\";\n",
    )
    .unwrap();
    let got = flatc_referenced_paths(
        &bd,
        Path::new(""),
        &["../chromium/".into()],
        &["../chromium/components/subresource_filter/core/common/flat/indexed_ruleset.fbs".into()],
    );
    assert_eq!(
        got,
        vec!["../chromium/components/url_pattern_index/flat/url_pattern_index.fbs".to_string()],
        "the reader must emit a RELATIVE spelling or the wiring drops it"
    );
    assert!(
        !got.iter().any(|p| Path::new(p).is_absolute()),
        "an absolute candidate is dropped silently by starts_with(store_dir)"
    );
}

/// An `include` naming a file that is NOT there contributes nothing.
/// The top schema itself is placed where the reader looks, so this
/// exercises the include guard and not the absent-schema early return.
#[test]
fn a_flatc_include_that_does_not_exist_is_dropped() {
    use super::Scratch;
    use std::path::Path;
    let d = Scratch::new(format!("nn-flatc-absent-{}", std::process::id()));
    let bd = d.join("build");
    std::fs::create_dir_all(&bd).unwrap();
    std::fs::write(bd.join("x.fbs"), "include \"nowhere/nope.fbs\";\n").unwrap();
    let got = flatc_referenced_paths(&bd, Path::new(""), &[], &["x.fbs".into()]);
    assert!(got.is_empty(), "carried {got:?}");
}

/// AN INCLUDE OF AN INCLUDE: flatc parses each included schema as a
/// source of its own, so the second level is opened as surely as the
/// first. A cycle (`b` includes `a` back) must terminate.
#[test]
fn a_flatc_include_closure_is_followed_and_terminates() {
    use super::Scratch;
    use std::path::Path;
    let d = Scratch::new(format!("nn-flatc-closure-{}", std::process::id()));
    let bd = d.join("build");
    std::fs::create_dir_all(&bd).unwrap();
    std::fs::create_dir_all(d.join("src/a")).unwrap();
    std::fs::create_dir_all(d.join("src/b")).unwrap();
    std::fs::write(d.join("src/top.fbs"), "include \"a/a.fbs\";\n").unwrap();
    std::fs::write(d.join("src/a/a.fbs"), "include \"b/b.fbs\";\n").unwrap();
    std::fs::write(d.join("src/b/b.fbs"), "include \"a/a.fbs\";\n").unwrap();
    // ON A THREAD WITH A DEADLINE: without the `seen` guard the walk
    // cycles a, b, a forever, and a hang is not a failing outcome.
    let (tx, rx) = std::sync::mpsc::channel();
    let bd2 = bd.clone();
    std::thread::spawn(move || {
        let _ = tx.send(flatc_referenced_paths(
            &bd2,
            Path::new(""),
            &["../src".into()],
            &["../src/top.fbs".into()],
        ));
    });
    let got = rx
        .recv_timeout(std::time::Duration::from_secs(10))
        .expect("the include walk did not terminate on a cycle");
    assert_eq!(
        got,
        vec!["../src/a/a.fbs".to_string(), "../src/b/b.fbs".to_string()]
    );
}

/// LIX'S CAPNP EDGE, AS PRODUCTION PASSES IT: `capnpc_wrapper ... -I..
/// ../lix/libstore/build/hook-instance.capnp`, whose schema imports
/// `/lix/libutil/logging.capnp`, which imports `/lix/libutil/types.capnp`.
/// Both levels are carried through the root; `/capnp/c++.capnp` is
/// capnp's own and found nowhere here, so it is not. A relative import
/// resolves beside its importer and never in a root, an absolute one in
/// a root and never beside its importer; an `embed` is carried but not
/// walked, and a commented import names nothing.
#[test]
fn a_capnp_import_closure_follows_capnp_resolution() {
    use super::Scratch;
    use std::path::Path;
    let d = Scratch::new(format!("nn-capnp-closure-{}", std::process::id()));
    let bd = d.join("build");
    for dir in ["build", "lix/libstore/build", "lix/libutil", "lix/libstore"] {
        std::fs::create_dir_all(d.join(dir)).unwrap();
    }
    let w = |p: &str, s: &str| std::fs::write(d.join(p), s).unwrap();
    w(
        "lix/libstore/build/hook-instance.capnp",
        "using Cxx = import \"/capnp/c++.capnp\";\n\
             using Log = import \"/lix/libutil/logging.capnp\"; # import \"/lix/nope.capnp\"\n\
             using S = import \"/lix/libstore/types.capnp\";\n\
             using R = import \"sibling.capnp\";\n\
             const blob :Data = embed \"blob.bin\";\n\
             const t :Text = \"import \\\"/lix/nope.capnp\\\"\"; reimport \"/lix/nope.capnp\"\n",
    );
    w(
        "lix/libstore/build/sibling.capnp",
        "using X = import \"/types.capnp\";\n",
    );
    w(
        "lix/libstore/build/blob.bin",
        "import \"/lix/nope.capnp\"\n",
    );
    w(
        "lix/libutil/logging.capnp",
        "using Types = import \"/lix/libutil/types.capnp\";\n",
    );
    w(
        "lix/libutil/types.capnp",
        "using T = import \"logging.capnp\";\n",
    );
    w("lix/libstore/types.capnp", "");
    w("lix/nope.capnp", "");
    // Beside the importer for an absolute import, at the root for a
    // relative one: present so a wrong resolution order finds them.
    w("lix/libstore/build/types.capnp", "");
    w("sibling.capnp", "");
    let args: Vec<String> = [
        "/build/source/build/capnpc_wrapper",
        "--language=c++",
        "--src-prefix=../lix/libstore/build",
        "--outdir=lix/libstore/build",
        "--depfile=lix/libstore/build/hook-instance.capnp.d",
        "-I..",
        "../lix/libstore/build/hook-instance.capnp",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let (incs, files) = super::capnp_invocation(&args).expect("a capnp run");
    let mut got = super::capnp_referenced_paths(&bd, Path::new(""), &incs, &files);
    got.sort();
    assert_eq!(
        got,
        vec![
            "../lix/libstore/build/blob.bin",
            "../lix/libstore/build/sibling.capnp",
            "../lix/libstore/types.capnp",
            "../lix/libutil/logging.capnp",
            "../lix/libutil/types.capnp",
        ]
    );
}

/// An import cycle spelled through a climb (`x/b` importing `../x/a`)
/// names each file once: the walk keys a file by its resolved path, so
/// the second spelling of the seed is seen, not walked again.
#[test]
fn a_climbing_import_cycle_is_walked_once() {
    use super::Scratch;
    use std::path::Path;
    let d = Scratch::new(format!("nn-include-cycle-{}", std::process::id()));
    let bd = d.join("build");
    std::fs::create_dir_all(d.join("x")).unwrap();
    std::fs::create_dir_all(&bd).unwrap();
    let w = |p: &str, s: &str| std::fs::write(d.join(p), s).unwrap();
    w("x/a.capnp", "using B = import \"b.capnp\";\n");
    w("x/b.capnp", "using A = import \"../x/a.capnp\";\n");
    let got = super::capnp_referenced_paths(&bd, Path::new(""), &[], &["../x/a.capnp".into()]);
    assert_eq!(got, vec!["../x/b.capnp".to_string()], "capnp");
    w("x/c.fbs", "include \"d.fbs\";\n");
    w("x/d.fbs", "include \"../x/c.fbs\";\n");
    let got = super::flatc_referenced_paths(&bd, Path::new(""), &[], &["../x/c.fbs".into()]);
    assert_eq!(got, vec!["../x/d.fbs".to_string()], "flatc");
}

/// A cycle spelled through a climb is walked once by the xinclude, rst
/// and sassc walks, never until the cap: the first two key a visited
/// file lexically, and sassc's resolver already joins lexically.
#[test]
fn a_climbing_cycle_is_walked_once_by_every_spelling_keyed_walk() {
    use super::Scratch;
    use std::path::{Path, PathBuf};
    let d = Scratch::new(format!("nn-walk-cycle-{}", std::process::id()));
    let bd = d.join("build");
    std::fs::create_dir_all(d.join("x")).unwrap();
    std::fs::create_dir_all(&bd).unwrap();
    let w = |p: &str, s: &str| std::fs::write(d.join(p), s).unwrap();
    w(
        "x/a.xml",
        "<x xmlns:xi=\"http://www.w3.org/2001/XInclude\"><xi:include href=\"b.xml\"/></x>\n",
    );
    w(
        "x/b.xml",
        "<x xmlns:xi=\"http://www.w3.org/2001/XInclude\"><xi:include href=\"../x/a.xml\"/></x>\n",
    );
    let run = super::XmlRun {
        docs: vec!["x/a.xml".into()],
        xinclude: true,
        ..Default::default()
    };
    let xi = super::xml_closure(&d, &run, 100);
    assert_eq!(xi, vec![d.join("x/b.xml")], "xinclude");
    w("x/a.rst", ".. include:: b.rst\n");
    w("x/b.rst", ".. include:: ../x/a.rst\n");
    let rst = super::rst_include_closure(&d, &[PathBuf::from("x/a.rst")], 100);
    assert_eq!(rst.len(), 2, "rst: {rst:?}");
    w("x/a.scss", "@import \"b\";\n");
    w("x/b.scss", "@import \"../x/a\";\n");
    let sass = super::sassc_referenced_paths(&bd, Path::new(""), &[], &["../x/a.scss".into()]);
    assert_eq!(sass, vec!["../x/b.scss".to_string()], "sassc");
    // Past the root: an absolute seed whose import climbs above `/` and
    // back down to itself joins to `/../<dir>/c.scss`, a new spelling at
    // every turn; only the key's clamp makes it the seed again.
    let up = "../".repeat(d.components().count() + 1);
    let down = d.join("x/c");
    let down = down.strip_prefix("/").unwrap().display();
    w("x/c.scss", &format!("@import \"{up}{down}\";\n"));
    let seed = d.join("x/c.scss").display().to_string();
    let past_root = super::sassc_referenced_paths(&bd, Path::new(""), &[], &[seed]);
    assert!(
        past_root.is_empty(),
        "sassc past the root: {} entries",
        past_root.len()
    );
}

/// The plugin a capnp run execs from PATH: from Lix's wrapper argv as
/// production passes it, and from capnp's own `-o` in every spelling. A
/// plugin named by path, capnp's `-` output and a run that is not capnp
/// name none.
#[test]
fn a_capnp_run_names_its_language_plugin() {
    assert_eq!(
            super::capnp_plugin_programs(
                "/build/source/build/capnpc_wrapper --language=c++ --src-prefix=../lix/libutil \
                 --outdir=lix/libutil --depfile=lix/libutil/types.capnp.d -I.. ../lix/libutil/types.capnp"
            ),
            vec!["capnpc-c++"]
        );
    assert_eq!(
        super::capnp_plugin_programs(
            "capnp compile -oc++:gen --output=rust -o java -I. -o- \
                 -o/x/capnpc_wrapper:out --output /y/plugin a.capnp"
        ),
        vec!["capnpc-c++", "capnpc-rust", "capnpc-java"]
    );
    assert_eq!(
        super::capnp_plugin_programs("\"/x/bin/capnp\" compile -oc++:gen -I. a.capnp"),
        vec!["capnpc-c++"],
        "quoted program"
    );
    assert!(super::capnp_plugin_programs("gcc -oc++ x.capnp").is_empty());
    assert!(super::capnp_plugin_programs("capnp id -ofoo").is_empty());
}

/// Every root spelling capnp takes; a run naming no schema, or a program
/// that is not capnp, is not a capnp run.
#[test]
fn capnp_invocation_takes_every_root_spelling() {
    let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(
        super::capnp_invocation(&a(&[
            "capnp",
            "compile",
            "-oc++",
            "-Ia",
            "-I",
            "b",
            "--import-path=c",
            "--import-path",
            "d",
            "x.capnp"
        ])),
        Some((a(&["a", "b", "c", "d"]), a(&["x.capnp"])))
    );
    assert_eq!(super::capnp_invocation(&a(&["capnp", "id"])), None);
    assert_eq!(
        super::capnp_invocation(&a(&["gcc", "-I.", "x.capnp"])),
        None
    );
}

/// THE DIRECTIVE IS A TOKEN, NOT A WORD FOLLOWED BY A SPACE: flatc lexes
/// `include"x"` as two tokens, while `includes` and `include_x` are
/// identifiers. A comment line names nothing.
#[test]
fn a_flatc_include_directive_is_read_as_flatc_lexes_it() {
    assert_eq!(
        super::flatc_include_names(
            "include \"a.fbs\";\ninclude\"b.fbs\";\ninclude 'c.fbs';\nincludes \"no1\";\n\
                 include_x \"no2\";\n// include \"no3\";\nnative_include \"no4\";\n"
        ),
        vec!["a.fbs", "b.fbs", "c.fbs"]
    );
}

/// TWO BUILD-TREE SPELLINGS, ONE STORE FILE: in local mode both are
/// symlinks to one content-addressed path, and both are inputs the
/// command reads. Keying `seen` on the canonical file carried one.
#[cfg(unix)]
#[test]
fn two_flatc_includes_linked_to_one_file_are_both_carried() {
    use super::Scratch;
    use std::path::Path;
    let d = Scratch::new(format!("nn-flatc-links-{}", std::process::id()));
    let bd = d.join("build");
    std::fs::create_dir_all(bd.join("x")).unwrap();
    std::fs::create_dir_all(d.join("store")).unwrap();
    std::fs::write(d.join("store/same.fbs"), "table S {}\n").unwrap();
    std::os::unix::fs::symlink(d.join("store/same.fbs"), bd.join("x/one.fbs")).unwrap();
    std::os::unix::fs::symlink(d.join("store/same.fbs"), bd.join("x/two.fbs")).unwrap();
    std::fs::write(
        bd.join("x/top.fbs"),
        "include \"one.fbs\";\ninclude \"two.fbs\";\n",
    )
    .unwrap();
    let got = flatc_referenced_paths(&bd, Path::new(""), &[], &["x/top.fbs".into()]);
    assert_eq!(got, vec!["x/one.fbs".to_string(), "x/two.fbs".to_string()]);
}

/// flatc RESOLVES BESIDE THE INCLUDER FIRST, then through the roots. With
/// one name in both places the reader must carry the one flatc opens.
#[test]
fn a_flatc_include_beside_its_includer_wins_over_a_root() {
    use super::Scratch;
    use std::path::Path;
    let d = Scratch::new(format!("nn-flatc-order-{}", std::process::id()));
    let bd = d.join("build");
    std::fs::create_dir_all(bd.join("s")).unwrap();
    std::fs::create_dir_all(bd.join("r")).unwrap();
    std::fs::write(bd.join("s/top.fbs"), "include \"dup.fbs\";\n").unwrap();
    std::fs::write(bd.join("s/dup.fbs"), "table Beside {}\n").unwrap();
    std::fs::write(bd.join("r/dup.fbs"), "table Root {}\n").unwrap();
    let got = flatc_referenced_paths(&bd, Path::new(""), &["r".into()], &["s/top.fbs".into()]);
    assert_eq!(got, vec!["s/dup.fbs".to_string()]);
}

/// A LEADING `cd`: the spellings stay as the post-`cd` cwd sees them,
/// and `referenced_file_rel` rebases them once. Existence is asked of
/// that cwd, not the build dir.
#[test]
fn a_flatc_include_under_a_cd_is_resolved_from_the_cwd() {
    use super::Scratch;
    use std::path::Path;
    let d = Scratch::new(format!("nn-flatc-cd-{}", std::process::id()));
    let bd = d.join("build");
    std::fs::create_dir_all(bd.join("sub")).unwrap();
    std::fs::create_dir_all(d.join("src/inc")).unwrap();
    std::fs::write(d.join("src/top.fbs"), "include \"inc/i.fbs\";\n").unwrap();
    std::fs::write(d.join("src/inc/i.fbs"), "table I {}\n").unwrap();
    let got = flatc_referenced_paths(
        &bd,
        Path::new("sub"),
        &["../../src".into()],
        &["../../src/top.fbs".into()],
    );
    assert_eq!(got, vec!["../../src/inc/i.fbs".to_string()]);
    assert_eq!(
        super::rebase_post_cd(Path::new("sub"), &got[0]),
        std::path::PathBuf::from("../src/inc/i.fbs"),
        "one rebase lands the include in the tree the top schema sits in"
    );
}

fn sorted(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v
}

/// THE PRODUCTION ARGV, read from gtk 3.24.52's failing theme edge, plus
/// the separated, attached and `--load-path=` root spellings, a `:`
/// list split, and a value-taking flag whose
/// value looks like a source.
#[test]
fn a_sassc_invocation_reads_its_sources_and_load_roots() {
    let v = |s: &[&str]| s.iter().map(|a| a.to_string()).collect::<Vec<_>>();
    assert_eq!(
        super::sassc_invocation(&v(&[
            "/nix/store/x-sassc-3.6.2/bin/sassc",
            "-a",
            "-M",
            "-t",
            "compact",
            "../gtk/theme/HighContrast/gtk-contained.scss",
            "gtk/theme/HighContrast/gtk-contained.css",
        ])),
        Some((vec![], v(&["../gtk/theme/HighContrast/gtk-contained.scss"])))
    );
    assert_eq!(
        super::sassc_invocation(&v(&[
            "sassc",
            "-I",
            "a:b",
            "--load-path=c",
            "-Id",
            "--load-path",
            "e",
            "-t",
            "x.scss",
            "top.sass",
            "out.css",
        ])),
        Some((v(&["a", "b", "c", "d", "e"]), v(&["top.sass"])))
    );
    assert_eq!(super::sassc_invocation(&v(&["sass", "top.scss"])), None);
    // The INPUT is the first positional whatever its extension; a token
    // of a command chained before `sassc` is neither source nor root.
    assert_eq!(
        super::sassc_invocation(&v(&[
            "cp", "x.scss", "-Ino", "y", "&&", "sassc", "-I", "r", "in.css", "out.css",
        ])),
        Some((v(&["r"]), v(&["in.css"])))
    );
}

/// THE DIRECTIVE AS LIBSASS PARSES IT: several names per directive and
/// across lines, both quotes, comments removed, the indented syntax's
/// unquoted name, and every plain-CSS form skipped.
#[test]
fn a_sassc_import_directive_is_read_as_libsass_parses_it() {
    assert_eq!(
        super::sassc_import_names(
            "@import 'a', \"b\";\n@import\n  'c',\n  'd';\n\
                 // @import 'no1';\n/* @import 'no2'; */\n@import 'e'; // tail\n\
                 @import url(foo.css);\n@import 'x.css';\n@import 'http://h/y';\n\
                 @import '//h/z';\n@import 'print' screen;\n@importer 'no3';\n\
                 a { b: 'see // not a comment'; }\n@import f\n\
                 @import \"g\"\n  , \"h\";\n@import \"#{$n}\";\n"
        ),
        vec!["a", "b", "c", "d", "e", "f", "g", "h"]
    );
    // A protocol-relative `url(//...)` is not a comment: sassc 3.6.2
    // imports r1, x, r2, r3 and r4 from this text (measured).
    assert_eq!(
        super::sassc_import_names(
            "@import url(//h/x.css), \"r1\";\n\
                 @import \"x\"; @import url(//h/y.css); @import \"r2\";\n\
                 .a{background:url(//h/x.png)} @import \"r3\";\n\
                 .c{d:url( \"q//w)e\" )} .f{g:h}\n\
                 .c{d:url(\"a)//b\")} @import \"r4\";\n"
        ),
        vec!["r1", "x", "r2", "r3", "r4"]
    );
}

/// THE WIRING, not just the reader: a production-shaped command with a
/// leading `cd`, rewritten and split as the driver does, its candidates
/// passed through `referenced_file_rel`. Each must survive as the
/// build-dir-relative path of the partial, the `../` climb included.
#[test]
fn a_sassc_import_survives_the_cd_rebase_into_build_relative_inputs() {
    use super::{referenced_file_rel, rewrite_cmdline, rewritten_cd_dir, Scratch, StoreDir};
    let d = Scratch::new(format!("nn-sassc-wired-{}", std::process::id()));
    let src = d.join("source");
    let bd = src.join("build");
    let hc = src.join("gtk/theme/HighContrast");
    std::fs::create_dir_all(bd.join("gtk/theme")).unwrap();
    std::fs::create_dir_all(&hc).unwrap();
    std::fs::create_dir_all(src.join("gtk/theme/Adwaita")).unwrap();
    std::fs::write(
        hc.join("gtk-contained.scss"),
        "@import 'colors-hc';\n@import '../Adwaita/drawing';\n",
    )
    .unwrap();
    std::fs::write(hc.join("_colors-hc.scss"), "").unwrap();
    std::fs::write(src.join("gtk/theme/Adwaita/_drawing.scss"), "").unwrap();
    let cmd = format!(
        "cd {}/gtk/theme && /nix/store/x-sassc-3.6.2/bin/sassc -a -M -t compact \
             ../../../gtk/theme/HighContrast/gtk-contained.scss HighContrast/gtk-contained.css",
        bd.display()
    );
    let args = shell_words::split(&rewrite_cmdline(&cmd, &bd)).unwrap();
    let cd_dir = rewritten_cd_dir(&args);
    assert_eq!(cd_dir, Path::new("gtk/theme"));
    let (incs, files) = super::sassc_invocation(&args).unwrap();
    let store = StoreDir::new(Path::new("/nix/store")).unwrap();
    let mut wired: Vec<String> = super::sassc_referenced_paths(&bd, &cd_dir, &incs, &files)
        .iter()
        .filter_map(|c| referenced_file_rel(&bd, &store, &cd_dir, c))
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    wired.sort();
    assert_eq!(
        wired,
        vec![
            "../gtk/theme/Adwaita/_drawing.scss",
            "../gtk/theme/HighContrast/_colors-hc.scss",
        ]
    );
}

/// gtk 3.24.52's geometry: the top stylesheet imports a partial beside it
/// and one in `../Adwaita/`, and that one imports `colors`, which libsass
/// resolves beside IT (Adwaita), not beside the top file. Spellings stay
/// relative and lexically clean, or the wiring drops them in silence.
#[test]
fn a_sassc_import_closure_resolves_each_partial_beside_its_importer() {
    use super::Scratch;
    let d = Scratch::new(format!("nn-sassc-gtk-{}", std::process::id()));
    let bd = d.join("build");
    let hc = d.join("gtk/theme/HighContrast");
    let ad = d.join("gtk/theme/Adwaita");
    for p in [&bd, &hc, &ad] {
        std::fs::create_dir_all(p).unwrap();
    }
    std::fs::write(
        hc.join("gtk-contained.scss"),
        "@import 'colors-hc';\n@import '../Adwaita/drawing';\n",
    )
    .unwrap();
    std::fs::write(hc.join("_colors-hc.scss"), "$a: 1;\n").unwrap();
    std::fs::write(hc.join("_colors.scss"), "$wrong: 1;\n").unwrap();
    std::fs::write(ad.join("_drawing.scss"), "@import 'colors';\n").unwrap();
    std::fs::write(ad.join("_colors.scss"), "$b: 2;\n").unwrap();
    let got = super::sassc_referenced_paths(
        &bd,
        Path::new(""),
        &[],
        &["../gtk/theme/HighContrast/gtk-contained.scss".into()],
    );
    assert_eq!(
        sorted(got),
        vec![
            "../gtk/theme/Adwaita/_colors.scss",
            "../gtk/theme/Adwaita/_drawing.scss",
            "../gtk/theme/HighContrast/_colors-hc.scss",
        ]
    );
}

/// libsass's ROOT ORDER: beside the importer first, then the load roots
/// in the order given, stopping at the first root with a match; every
/// match within that root is kept. The `index` form applies only when no
/// other form exists.
#[test]
fn a_sassc_import_resolves_in_libsass_root_order() {
    use super::Scratch;
    let d = Scratch::new(format!("nn-sassc-order-{}", std::process::id()));
    let bd = d.join("build");
    for p in ["build/s", "build/r1", "build/r2/pkg", "build/r2/mod"] {
        std::fs::create_dir_all(d.join(p)).unwrap();
    }
    std::fs::write(
        bd.join("s/top.scss"),
        "@import 'dup', 'deep', 'pkg', 'mod';\n",
    )
    .unwrap();
    std::fs::write(bd.join("s/_dup.scss"), "").unwrap();
    std::fs::write(bd.join("r1/dup.scss"), "").unwrap();
    std::fs::write(bd.join("r2/_deep.scss"), "").unwrap();
    std::fs::write(bd.join("r2/deep.sass"), "").unwrap();
    std::fs::write(bd.join("r2/pkg/_index.scss"), "").unwrap();
    std::fs::write(bd.join("r2/_mod.scss"), "").unwrap();
    std::fs::write(bd.join("r2/mod/_index.scss"), "").unwrap();
    let got = super::sassc_referenced_paths(
        &bd,
        Path::new(""),
        &["r1".into(), "r2".into()],
        &["s/top.scss".into()],
    );
    assert_eq!(
        sorted(got),
        vec![
            "r2/_deep.scss",
            "r2/_mod.scss",
            "r2/deep.sass",
            "r2/pkg/_index.scss",
            "s/_dup.scss",
        ]
    );
}

/// A cycle terminates, and under a leading `cd` existence is asked of the
/// directory the command runs in, the spelling staying as that cwd sees it.
#[test]
fn a_sassc_import_cycle_under_a_cd_terminates() {
    use super::Scratch;
    let d = Scratch::new(format!("nn-sassc-cycle-{}", std::process::id()));
    let bd = d.join("build");
    std::fs::create_dir_all(bd.join("sub")).unwrap();
    std::fs::create_dir_all(d.join("src")).unwrap();
    std::fs::write(d.join("src/top.scss"), "@import 'a';\n").unwrap();
    std::fs::write(d.join("src/_a.scss"), "@import 'b';\n").unwrap();
    std::fs::write(d.join("src/_b.scss"), "@import 'a';\n").unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let bd2 = bd.clone();
    std::thread::spawn(move || {
        let _ = tx.send(super::sassc_referenced_paths(
            &bd2,
            Path::new("sub"),
            &[],
            &["../../src/top.scss".into()],
        ));
    });
    let got = rx
        .recv_timeout(std::time::Duration::from_secs(10))
        .expect("the import walk did not terminate on a cycle");
    assert_eq!(sorted(got), vec!["../../src/_a.scss", "../../src/_b.scss"]);
}

/// obs-studio's wrapper edge, driven through the production path: the
/// build.ninja command (absolute `cd` prologue, absolute `-I` roots, an
/// absolute `.i`) goes through `rewrite_cmdline`, the trigger, the reader
/// and `referenced_file_rel`, so the assertion is on the build path the
/// task receives. `graphics/graphics.h` exists only under the libobs root;
/// `local.h` sits beside the `.i` and keeps its old spelling.
#[test]
fn a_swig_include_only_a_root_holds_is_carried_through_the_cd() {
    use super::{referenced_file_rel, rewrite_cmdline, rewritten_cd_dir, Scratch, StoreDir};
    let d = Scratch::new(format!("nn-swig-roots-{}", std::process::id()));
    let src = d.join("source");
    let bd = src.join("build");
    let i_dir = src.join("shared/obs-scripting/obspython");
    std::fs::create_dir_all(bd.join("shared/obs-scripting/obspython")).unwrap();
    std::fs::create_dir_all(src.join("libobs/graphics")).unwrap();
    std::fs::create_dir_all(&i_dir).unwrap();
    std::fs::write(src.join("libobs/graphics/graphics.h"), "int g;\n").unwrap();
    std::fs::write(src.join("libobs/angle.h"), "int a;\n").unwrap();
    std::fs::write(i_dir.join("local.h"), "int l;\n").unwrap();
    std::fs::write(
        i_dir.join("obspython.i"),
        "%module obspython\n%include \"graphics/graphics.h\"\n\
             %include \"local.h\"\n%include <angle.h>\n%include <std_string.i>\n",
    )
    .unwrap();
    let (s, b) = (src.display(), bd.display());
    let cmd = format!(
        "cd {b}/shared/obs-scripting/obspython && /store/bin/swig -python \
             -I{s}/shared/obs-scripting -I{b}/config -I{s}/libobs -I/nix/store/x-simde/include \
             -outdir {b}/shared/obs-scripting/obspython -o {b}/w.c \
             {s}/shared/obs-scripting/obspython/obspython.i"
    );
    let args = shell_words::split(&rewrite_cmdline(&cmd, &bd)).unwrap();
    let cd_dir = rewritten_cd_dir(&args);
    assert_eq!(cd_dir, Path::new("shared/obs-scripting/obspython"));
    let (files, incs) = swig_invocation(&args).unwrap();
    let store = StoreDir::new(Path::new("/nix/store")).unwrap();
    let wired = |incs: &[String]| -> Vec<String> {
        swig_referenced_paths(&bd, &cd_dir, &files, incs)
            .iter()
            .filter_map(|c| referenced_file_rel(&bd, &store, &cd_dir, c))
            .map(|p| p.to_string_lossy().into_owned())
            .collect()
    };
    assert_eq!(
        wired(&incs),
        vec![
            "../libobs/graphics/graphics.h".to_string(),
            "../shared/obs-scripting/obspython/local.h".to_string(),
            "../libobs/angle.h".to_string(),
        ]
    );
    // The control: without the roots only the `.i`-dir target is carried,
    // the reading this edge had before the roots were parsed.
    assert_eq!(
        wired(&[]),
        vec!["../shared/obs-scripting/obspython/local.h".to_string()]
    );

    // An ABSOLUTE in-tree root under a `cd` must not be spelled from the
    // build dir: the wiring would rebase that under the `cd` again.
    let abs_root = vec![src.join("libobs").to_string_lossy().into_owned()];
    let got: Vec<_> = swig_referenced_paths(&bd, &cd_dir, &files, &abs_root)
        .iter()
        .filter_map(|c| referenced_file_rel(&bd, &store, &cd_dir, c))
        .collect();
    assert!(
        got.contains(&Path::new("../libobs/graphics/graphics.h").to_path_buf()),
        "got {got:?}"
    );
}

/// A target the `.i`'s directory or the cwd already resolves is emitted
/// the same whatever the roots hold: libnvme's geometry
/// with a root that also carries the same relative name.
#[test]
fn a_swig_include_that_resolves_today_ignores_the_roots() {
    use super::Scratch;
    let d = Scratch::new(format!("nn-swig-ctl-{}", std::process::id()));
    let bd = d.join("build");
    std::fs::create_dir_all(&bd).unwrap();
    std::fs::create_dir_all(d.join("libnvme")).unwrap();
    std::fs::create_dir_all(d.join("src/nvme")).unwrap();
    std::fs::create_dir_all(d.join("other/x")).unwrap();
    std::fs::create_dir_all(d.join("other/src/nvme")).unwrap();
    std::fs::write(d.join("src/nvme/types.h"), "int x;\n").unwrap();
    std::fs::write(d.join("other/src/nvme/types.h"), "int y;\n").unwrap();
    std::fs::write(
        d.join("libnvme/nvme.i"),
        "%module nvme\n%include \"../src/nvme/types.h\"\n",
    )
    .unwrap();
    let files = vec!["../libnvme/nvme.i".to_string()];
    let before = swig_referenced_paths(&bd, Path::new(""), &files, &[]);
    // `../other/x/../src/nvme/types.h` is a real file, so a reader that
    // asked the roots first would spell the target differently.
    let roots = vec!["../other/x".to_string()];
    assert_eq!(
        swig_referenced_paths(&bd, Path::new(""), &files, &roots),
        before
    );
    assert_eq!(before, vec!["../src/nvme/types.h".to_string()]);
}

/// The `.loc` and the `.its` it names, both relative to the build dir and
/// both RELATIVE spellings for the same reason as the swig arm. colord's
/// data dir is named by `--datadirs`; the `.its` name appears ONLY inside
/// the locating rule, which is why the reader has to open the `.loc`.
#[test]
fn msgfmt_emits_the_loc_and_the_its_it_names() {
    use super::Scratch;
    use std::path::Path;
    let d = Scratch::new(format!("nn-msgfmt-emit-{}", std::process::id()));
    let bd = d.join("build");
    std::fs::create_dir_all(bd.join("data/profiles/its")).unwrap();
    std::fs::write(
        bd.join("data/profiles/its/colord.loc"),
        "<locatingRules>\n  <locatingRule pattern=\"*.iccprofile.xml\">\n    \
             <documentRule localName=\"profile\" target=\"colord.its\"/>\n  </locatingRule>\n\
             </locatingRules>\n",
    )
    .unwrap();
    // Both files are checked in and neither is declared; the `.its` guard
    // is an existence test, so it must be present for the target to carry.
    std::fs::write(bd.join("data/profiles/its/colord.its"), "<its/>\n").unwrap();
    let got = msgfmt_its_referenced_paths(&bd, Path::new(""), &["data/profiles".into()]);
    assert!(
        got.contains(&"data/profiles/its/colord.loc".to_string()),
        "the .loc itself is read by the command: {got:?}"
    );
    assert!(
        got.contains(&"data/profiles/its/colord.its".to_string()),
        "the target named in the locating rule is read too: {got:?}"
    );
    assert!(
        !got.iter().any(|p| Path::new(p).is_absolute()),
        "an absolute candidate is dropped silently"
    );
}

/// EVERY import qualifier, and the list is the point: this test named
/// two of the three in use and the third (`import option`, the
/// `edition = "2024"` spelling, 33 occurrences in protobuf 36.2's own
/// tree) was dropped in silence, which is the 162-task KDE failure at
/// pin `16a3e01`. `imports` is not an import.
#[test]
fn proto_imports_reads_every_qualifier() {
    let text = "import public \"a/b.proto\";\nimport \"c.proto\";\nimport weak \"d.proto\";\nimport option \"upb/test/custom_options.proto\";\nimports x = 1;\noption x = 1;\n";
    assert_eq!(
        proto_imports(text),
        vec![
            "a/b.proto".to_string(),
            "c.proto".to_string(),
            "d.proto".to_string(),
            "upb/test/custom_options.proto".to_string()
        ]
    );
}

/// Measured with protoc by `reader-tool-conformance.sh`: a statement need not
/// start its line, an import may span two, either quote opens a name, and a
/// comment or a string is not an import.
#[test]
fn proto_imports_reads_statements_not_lines() {
    let text = "syntax = \"proto3\"; import \"a.proto\"; import\n  'b.proto';\n\
                // import \"no.proto\";\n/* import \"no.proto\"; */ message M { string import = 1; }\n\
                option x = \"import\"; import \"\"; import \"c.proto\"; import \"no";
    assert_eq!(proto_imports(text), ["a.proto", "b.proto", "c.proto"]);
}

/// Only a protoc run triggers, and every include spelling is a root
/// (joined `-Isrc`, separated `-I .`, `--proto_path .` and `--proto_path=.`); the first
/// version handled only the joined one and the wiring gate caught it,
/// because upb's real edges carry the separated form.
#[test]
fn protoc_invocation_takes_every_include_spelling() {
    let args: Vec<String> = [
        "protoc",
        "--upbdefs_out",
        ":.",
        "--plugin=protoc-gen-upbdefs=/b/protoc-gen-upbdefs",
        "-Isrc",
        "-I",
        ".",
        "--proto_path",
        ".",
        "--proto_path=third_party",
        "upb/util/def_to_proto_test.proto",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let (incs, protos) = protoc_invocation(&args).expect("a protoc run");
    assert_eq!(
        incs,
        vec![
            "src".to_string(),
            ".".to_string(),
            ".".to_string(),
            "third_party".to_string()
        ]
    );
    assert_eq!(protos, vec!["upb/util/def_to_proto_test.proto".to_string()]);
    let not: Vec<String> = ["gcc".into(), "x.proto".into()].to_vec();
    assert!(protoc_invocation(&not).is_none());
}

/// inspector_protocol's compatibility check reads `<stem>-<maj>.<min>.json`
/// beside each `.pdl` (qtwebengine 6.11.2's argv shape, behind no `cd`);
/// other siblings and other commands carry nothing.
#[test]
fn a_protocol_check_carries_each_pdl_baseline() {
    use super::Scratch;
    let d = Scratch::new(format!("nn-pdl-{}", std::process::id()));
    let bd = d.join("out");
    std::fs::create_dir_all(d.join("v8/include")).unwrap();
    std::fs::create_dir_all(&bd).unwrap();
    for f in [
        "js_protocol.pdl",
        "js_protocol-1.2.json",
        "js_protocol-1.3.json",
        "js_protocol-x.json",
        "other-1.3.json",
    ] {
        std::fs::write(d.join("v8/include").join(f), b"").unwrap();
    }
    let args: Vec<String> = [
        "python3",
        "../third_party/inspector_protocol/check_protocol_compatibility.py",
        "--stamp",
        "gen/x.stamp",
        "../v8/include/js_protocol.pdl",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    assert_eq!(
        super::pdl_baselines(&bd, Path::new(""), &args),
        vec![
            "../v8/include/js_protocol-1.2.json".to_string(),
            "../v8/include/js_protocol-1.3.json".to_string()
        ]
    );
    let mut not = args.clone();
    not[1] = "../tools/other.py".into();
    assert!(super::pdl_baselines(&bd, Path::new(""), &not).is_empty());
}

/// A registration bundle carries each namespace's implementation header
/// that exists under `--root`: the default `<impl>/<ns>/<ns>_api.h`, an
/// `implemented_in` header from json or idl, never one that is absent.
/// Another generator, or another tool, carries nothing. The argv is the
/// qtwebengine core graph's shape (`=` spellings, a five-level root).
#[test]
fn a_registration_bundle_carries_its_implementation_headers() {
    use super::Scratch;
    let d = Scratch::new(format!("nn-schema-bundle-{}", std::process::id()));
    let bd = d.join("build/src/core/Release/x86_64");
    let c = d.join("src/chromium");
    let api = c.join("extensions/common/api");
    let imp = c.join("extensions/browser/api");
    for dir in [&bd, &api, &imp.join("alarms"), &imp.join("declarative")] {
        std::fs::create_dir_all(dir).unwrap();
    }
    std::fs::write(api.join("alarms.webidl"), b"").unwrap();
    std::fs::write(api.join("dns.idl"), b"namespace dns {};").unwrap();
    std::fs::write(
            api.join("events.json"),
            br#"[{"namespace": "events", "compiler_options": {"implemented_in": "extensions/browser/api/declarative/declarative_api.h"}}]"#,
        )
        .unwrap();
    std::fs::write(
            api.join("printer_provider_internal.idl"),
            br#"[implemented_in="extensions/browser/api/printer_provider/printer_provider_internal_api.h"] namespace printerProviderInternal {};"#,
        )
        .unwrap();
    std::fs::write(imp.join("alarms/alarms_api.h"), b"").unwrap();
    std::fs::write(imp.join("declarative/declarative_api.h"), b"").unwrap();
    let args: Vec<String> = [
        "python3",
        "../../../../../src/chromium/tools/json_schema_compiler/compiler.py",
        "--root=../../../../../src/chromium/",
        "--destdir=gen",
        "--generator=cpp-bundle-registration",
        "--impl-dir=extensions/browser/api",
        "../../../../../src/chromium/extensions/common/api/alarms.webidl",
        "../../../../../src/chromium/extensions/common/api/dns.idl",
        "../../../../../src/chromium/extensions/common/api/events.json",
        "../../../../../src/chromium/extensions/common/api/printer_provider_internal.idl",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let got = super::schema_bundle_impl_headers(&bd, Path::new(""), &args);
    // Neither absent header is carried: dns's default (the generator
    // drops its include in silence) and printer_provider_internal's
    // implemented_in (the generator raises on it).
    assert_eq!(
        got,
        vec![
            "../../../../../src/chromium/extensions/browser/api/alarms/alarms_api.h".to_string(),
            "../../../../../src/chromium/extensions/browser/api/declarative/declarative_api.h"
                .to_string(),
        ]
    );
    std::fs::create_dir_all(imp.join("printer_provider")).unwrap();
    std::fs::write(
        imp.join("printer_provider/printer_provider_internal_api.h"),
        b"",
    )
    .unwrap();
    assert!(
            super::schema_bundle_impl_headers(&bd, Path::new(""), &args).contains(
                &"../../../../../src/chromium/extensions/browser/api/printer_provider/printer_provider_internal_api.h".to_string()
            )
        );
    let mut schema = args.clone();
    schema[4] = "--generator=cpp-bundle-schema".into();
    assert!(super::schema_bundle_impl_headers(&bd, Path::new(""), &schema).is_empty());
    let mut other = args.clone();
    other[1] = "../../../../../src/chromium/tools/other.py".into();
    assert!(super::schema_bundle_impl_headers(&bd, Path::new(""), &other).is_empty());
}

/// The store paths a carried tree's files name, existing ones only. The
/// positive arm needs a real store path, taken from cargo's own (a store
/// path in the dev shell and in CI), never a scan of the store.
#[test]
fn a_carried_tree_yields_the_store_paths_its_files_name() {
    use super::Scratch;
    let d = Scratch::new(format!("nn-tree-store-{}", std::process::id()));
    let store = super::StoreDir::new(Path::new("/nix/store")).unwrap();
    let re = super::store_path_regex(&store).unwrap();
    std::fs::create_dir_all(d.join("dtd")).unwrap();
    std::fs::write(
        d.join("dtd/x.dtd"),
        "<!ENTITY % d SYSTEM \"/nix/store/00000000000000000000000000000000-absent/x.dtd\">",
    )
    .unwrap();
    assert!(super::store_paths_named_below(&store, &re, &d)
        .unwrap()
        .is_empty());
    let cargo = std::fs::canonicalize(env!("CARGO")).unwrap();
    let Some(root) = cargo
        .strip_prefix("/nix/store")
        .ok()
        .and_then(|r| r.components().next())
    else {
        eprintln!("NO ANSWER: cargo is not a store path here; positive arm not run");
        return;
    };
    let real = Path::new("/nix/store").join(root.as_os_str());
    let e = Scratch::new(format!("nn-tree-store2-{}", std::process::id()));
    std::fs::create_dir_all(e.join("dtd")).unwrap();
    std::fs::write(
        e.join("dtd/y.dtd"),
        format!("<!ENTITY % d SYSTEM \"{}/x\">", real.display()),
    )
    .unwrap();
    let got = super::store_paths_named_below(&store, &re, &e).unwrap();
    assert_eq!(got.len(), 1, "{got:?}");
}

/// Chromium's protoc_wrapper.py, argv as qtwebengine 6.11.2's
/// toolchain.ninja passes it: `--proto-in-dir` and `--import-dir` are
/// roots, and each positional proto is relative to the proto-in-dir.
#[test]
fn protoc_wrapper_roots_are_include_roots_and_rebase_the_protos() {
    let args: Vec<String> = [
        "python3",
        "../../tools/protoc_wrapper/protoc_wrapper.py",
        "protos/perfetto/config/perfetto_config.proto",
        "--protoc",
        "./host/protoc",
        "--proto-in-dir",
        "../../third_party/perfetto/",
        "--import-dir=../../third_party/protobuf/src",
        "--ts-out-dir",
        "gen/tsproto/third_party/perfetto/",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let (incs, protos) = protoc_invocation(&args).expect("a protoc_wrapper run");
    assert_eq!(
        incs,
        vec![
            "../../third_party/perfetto/".to_string(),
            "../../third_party/protobuf/src".to_string()
        ]
    );
    assert_eq!(
        protos,
        vec!["../../third_party/perfetto/protos/perfetto/config/perfetto_config.proto".to_string()]
    );
    assert_eq!(
        protoc_wrapper_roots(&args).1,
        incs,
        "the directory arm skips exactly these"
    );
}

/// THE DEFECT ITSELF: a sibling import resolves through `-I` and is
/// carried at a RELATIVE spelling; the import closure recurses; an
/// unresolvable import drops. Fixture is upb's shape: the positional
/// proto sits under the same root an `-I` names.
#[test]
fn protoc_imports_are_resolved_through_the_include_roots() {
    use super::Scratch;
    use std::path::Path;
    let d = Scratch::new(format!("nn-proto-emit-{}", std::process::id()));
    let bd = d.join("build");
    std::fs::create_dir_all(bd.join("upb/util")).unwrap();
    std::fs::write(
            bd.join("upb/util/def_to_proto_test.proto"),
            "import public \"upb/util/def_to_proto_public_import_test.proto\";\nimport \"upb/util/def_to_proto_regular_import_test.proto\";\n",
        )
        .unwrap();
    std::fs::write(
        bd.join("upb/util/def_to_proto_public_import_test.proto"),
        "import \"upb/util/nested.proto\";\n",
    )
    .unwrap();
    std::fs::write(
        bd.join("upb/util/def_to_proto_regular_import_test.proto"),
        "syntax = \"proto2\";\n",
    )
    .unwrap();
    std::fs::write(
        bd.join("upb/util/nested.proto"),
        "import \"upb/util/absent.proto\";\n",
    )
    .unwrap();
    let got = protoc_referenced_paths(
        &bd,
        Path::new(""),
        &[".".to_string()],
        &["upb/util/def_to_proto_test.proto".to_string()],
    );
    for want in [
        "upb/util/def_to_proto_public_import_test.proto",
        "upb/util/def_to_proto_regular_import_test.proto",
        "upb/util/nested.proto",
    ] {
        assert!(
            got.contains(&want.to_string()),
            "the sandbox must carry {want}: {got:?}"
        );
    }
    assert!(
        !got.iter().any(|p| p.contains("absent.proto")),
        "an unresolvable import drops rather than failing a read: {got:?}"
    );
    assert!(
        !got.iter().any(|p| Path::new(p).is_absolute()),
        "an absolute candidate is dropped silently by starts_with(store_dir)"
    );
    assert_eq!(
        got.len(),
        3,
        "each import appears once, deduped against re-roots: {got:?}"
    );
}

/// A `valac` run that resolves `--pkg` against `--vapidir`, the way
/// umockdev does. The vapi is in the package's own source tree and reaches
/// no command line, so nothing else declares it.
#[test]
fn a_valac_package_is_resolved_against_its_vapidir() {
    use super::Scratch;
    let d = Scratch::new(format!("nn-valac-pkg-{}", std::process::id()));
    let bd = d.join("build");
    std::fs::create_dir_all(d.join("umockdev-0.19.3/src")).unwrap();
    std::fs::create_dir_all(&bd).unwrap();
    // The file the command asks for, in the tree it points --vapidir at.
    std::fs::write(
        d.join("umockdev-0.19.3/src/libpcap.vapi"),
        "extern int x;\n",
    )
    .unwrap();
    let args: Vec<String> = [
        "valac",
        "--vapidir=/x/umockdev-0.19.3/src",
        "--pkg",
        "libpcap",
        "--pkg",
        "gio-2.0",
        "-o",
        "out",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let (dirs, pkgs) = valac_invocation(&args).expect("a valac run");
    assert_eq!(pkgs, vec!["libpcap".to_string(), "gio-2.0".to_string()]);
    assert_eq!(dirs, vec!["/x/umockdev-0.19.3/src".to_string()]);
}

/// The reader emits the RELATIVE spelling the wiring keeps, and drops a
/// package that resolves to nothing rather than inventing a path.
///
/// THE GEOMETRY IS THE PRODUCTION ONE, and getting it wrong is what this
/// test would otherwise do: umockdev builds in `/build/umockdev-0.19.3/build`
/// and its source sits at `/build/umockdev-0.19.3/src`, so the `--vapidir`
/// the command carries is `../src`, ONE level up, not a path that names the
/// package directory. A fixture that put the build dir outside the package
/// would pass while modelling a spelling no real edge emits.
///
/// THE NEGATIVE CONTROL IS THE SECOND HALF, and it carries the PAIR the
/// guard needs: the same argv with `--vapidir` and `--pkg` pointing at a
/// directory that holds no such vapi. Without it the first assertion could
/// be satisfied by a reader that carried any name it was handed.
#[test]
fn a_valac_package_that_resolves_is_carried_and_one_that_does_not_is_dropped() {
    use super::Scratch;
    use std::path::Path;
    let d = Scratch::new(format!("nn-valac-read-{}", std::process::id()));
    let bd = d.join("umockdev-0.19.3/build");
    std::fs::create_dir_all(&bd).unwrap();
    std::fs::create_dir_all(d.join("umockdev-0.19.3/src")).unwrap();
    std::fs::write(
        d.join("umockdev-0.19.3/src/libpcap.vapi"),
        "extern int x;\n",
    )
    .unwrap();
    std::fs::write(d.join("umockdev-0.19.3/src/absent.vapi"), "nope\n").unwrap();

    // `../src`, the spelling the real edge carries once the ancestor
    // rewrite has turned `/build/umockdev-0.19.3/src` into the climb
    // that reaches it from the build dir.
    let got = valac_referenced_paths(
        &bd,
        Path::new(""),
        &["../src".to_string()],
        &["libpcap".to_string(), "nothere".to_string()],
    );
    assert_eq!(
        got,
        vec!["../src/libpcap.vapi".to_string()],
        "the resolved package is carried, spelled relative to the build dir, \
             and the unresolvable one contributes nothing"
    );
    assert!(
        !got.iter().any(|p| Path::new(p).is_absolute()),
        "an absolute candidate is dropped silently by starts_with(store_dir)"
    );

    // The negative control: the SAME call with the vapidir pointing
    // somewhere the file is not. A reader that carried the name anyway
    // would pass the arm above and fail here.
    let none = valac_referenced_paths(
        &bd,
        Path::new(""),
        &["../elsewhere/src".to_string()],
        &["libpcap".to_string()],
    );
    assert!(
        none.is_empty(),
        "a package that resolves to no file must carry nothing, got {none:?}"
    );
}

/// BOTH SPELLINGS of `--template`, because CMake emits the separated one
/// and a hand-written edge emits the joined one. The positional arguments
/// are the headers and are carried as spelled.
#[test]
fn glib_mkenums_names_its_template_in_both_spellings() {
    let sep = vec![
        "glib-mkenums".to_string(),
        "--template".to_string(),
        "t.h.template".to_string(),
        "a.h".to_string(),
        "b.h".to_string(),
    ];
    assert_eq!(
        glib_mkenums_invocation(&sep),
        Some(vec![
            "t.h.template".to_string(),
            "a.h".to_string(),
            "b.h".to_string()
        ])
    );
    let joined = vec![
        "glib-mkenums".to_string(),
        "--template=t.h.template".to_string(),
        "a.h".to_string(),
    ];
    assert_eq!(
        glib_mkenums_invocation(&joined),
        Some(vec!["t.h.template".to_string(), "a.h".to_string()])
    );
}

/// THE ARGV SHAPE PRODUCTION ACTUALLY PASSES, which is NOT the bare one the
/// arms above build. Every CMake custom command arrives with a `cd` prologue
/// (`task.rs` reads `cd <dir> &&` to rebase the rest), so the program token
/// sits at index 3, not index 0, and a reader that skipped a fixed index
/// would carry `&&` as a header. Read verbatim from the failing derivation
/// `6p8jp3i7ikv9m4bdrzdv1pgpr041vlkc-ninja-build.drv`.
#[test]
fn the_argv_shape_production_passes_names_the_template() {
    let real = vec![
        "cd".to_string(),
        "/build/source/src".to_string(),
        "&&".to_string(),
        "/nix/store/7y3yxnzk3yy1x8njrsa3m8804b1h1hz7-glib-2.88.3-dev/bin/glib-mkenums".to_string(),
        "--template".to_string(),
        "idotypebuiltins.h.template".to_string(),
        "idorange.h".to_string(),
        "libayatana-ido.h".to_string(),
        "--output=/build/source/build/src/idotypebuiltins.h".to_string(),
    ];
    let got = glib_mkenums_invocation(&real).expect("the program is named under a cd prologue");
    assert_eq!(
        got,
        vec![
            "idotypebuiltins.h.template".to_string(),
            "idorange.h".to_string(),
            "libayatana-ido.h".to_string()
        ],
        "the template and the positional headers, and NOT the cd prologue"
    );
    assert!(
        !got.iter()
            .any(|a| a == "&&" || a == "cd" || a.starts_with("--output")),
        "the prologue and the output flag are not inputs: {got:?}"
    );
}

/// THE SECOND PROGRAM IN THE FAMILY, from the round's own command line.
/// `glib-genmarshal` takes the `.list` it reads POSITIONALLY after
/// `--header`, not as a `--template` value, so a reader keyed on the flag
/// alone carries nothing here. Measured 2026-10-14: 10 task drvs, the
/// round's largest single cause at that point.
#[test]
fn a_glib_genmarshal_run_names_its_list_positionally() {
    let real = vec![
        "cd".to_string(),
        "/build/source/src".to_string(),
        "&&".to_string(),
        "/nix/store/7y3yxnzk3yy1x8njrsa3m8804b1h1hz7-glib-2.88.3-dev/bin/glib-genmarshal"
            .to_string(),
        "--prefix=_indicator_object_marshal".to_string(),
        "--header".to_string(),
        "indicator-object-marshal.list".to_string(),
        "--quiet".to_string(),
        "--output=/build/source/build/src/indicator-object-marshal.h".to_string(),
    ];
    let got = glib_mkenums_invocation(&real).expect("the program is named under a cd prologue");
    assert_eq!(
        got,
        vec!["indicator-object-marshal.list".to_string()],
        "the positional .list, and neither the prefix value nor the output"
    );
    assert!(
        !got.iter()
            .any(|a| a == "cd" || a == "&&" || a.starts_with("--")),
        "the prologue, the flags and their values are not inputs: {got:?}"
    );
}

/// THE TRIGGER IS THE PROGRAM, not a coincidental flag: a command that
/// merely mentions `--template` without running `glib-mkenums` is not one.
#[test]
fn a_command_that_is_not_glib_mkenums_is_not_an_invocation() {
    assert_eq!(
        glib_mkenums_invocation(&["gcc".to_string(), "--template=x".to_string()]),
        None
    );
}

/// THE EMITTED SPELLING IS THE CONTRACT, and this is the reader's real
/// geometry rather than a convenient one: ayatana-ido's edge runs
/// `cd /build/source/src && glib-mkenums --template idotypebuiltins.h.template
/// idorange.h ...` while the BUILD DIR is `/build/source/build`. The names
/// resolve against the CWD, one directory up from the build dir, so the
/// spelling that comes back is the `../src/...` climb. A reader that
/// resolved against the build dir instead would find nothing and carry
/// nothing, which is the state the round was in.
#[test]
fn a_glib_mkenums_name_resolves_against_the_commands_own_directory() {
    let tmp = std::env::temp_dir().join(format!(
        "nn-mkenums-{}-{:?}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let bd = tmp.join("source/build");
    let cwd = tmp.join("source/src");
    // BOTH directories exist and are known to be different, so a name can
    // only resolve under the one that actually holds it. The build dir is
    // created EMPTY: if it ever held these names the arms below could not
    // tell which directory the reader used, which is the whole question.
    std::fs::create_dir_all(&bd).unwrap();
    std::fs::create_dir_all(&cwd).unwrap();
    std::fs::write(cwd.join("idotypebuiltins.h.template"), "template").unwrap();
    std::fs::write(cwd.join("idorange.h"), "header").unwrap();
    assert!(
        !bd.join("idotypebuiltins.h.template").exists() && !bd.join("idorange.h").exists(),
        "the fixture is only meaningful while the files are NOT in the build dir"
    );

    let got = cwd_named_referenced_paths(
        &bd,
        Path::new(""),
        &cwd,
        &[
            "idotypebuiltins.h.template".to_string(),
            "idorange.h".to_string(),
        ],
    );
    assert_eq!(
        got,
        vec![
            "../src/idotypebuiltins.h.template".to_string(),
            "../src/idorange.h".to_string()
        ],
        "resolved against the command's own directory, spelled as the climb \
             back to the build dir"
    );
    assert!(
        !got.iter().any(|p| Path::new(p).is_absolute()),
        "an absolute candidate is dropped silently by starts_with(store_dir)"
    );

    // The negative control: the SAME names resolved against the BUILD DIR
    // resolve to nothing, which is exactly the reading that made this the
    // dominant failure of the round. A reader that ignored its `cwd`
    // argument would pass the arm above and fail here.
    let wrong = cwd_named_referenced_paths(
        &bd,
        Path::new(""),
        &bd,
        &[
            "idotypebuiltins.h.template".to_string(),
            "idorange.h".to_string(),
        ],
    );
    assert!(
        wrong.is_empty(),
        "a name that is not in the directory the command runs in must carry \
             nothing, got {wrong:?}"
    );

    // And a name that resolves to no file at all contributes nothing,
    // rather than a guessed path.
    let absent = cwd_named_referenced_paths(
        &bd,
        Path::new(""),
        &cwd,
        &["nothere.h.template".to_string()],
    );
    assert!(absent.is_empty(), "got {absent:?}");

    let _ = std::fs::remove_dir_all(&tmp);
}

/// A `cd` INTO the build dir (CMake's default working directory) keeps its
/// prologue through the rewrite, so `referenced_file_rel` rebases every
/// relative candidate under it. Both production shapes, read through their
/// own invocation parsers and handed to the real consumer: each file must
/// come back as itself. A candidate spelled relative to the build dir
/// (`src/foo.c`) is rebased to `src/src/foo.c` there and dropped with the
/// file present.
#[test]
fn a_cwd_named_candidate_survives_a_cd_into_the_build_dir() {
    let root = std::env::temp_dir().join(format!("nn-cwdin-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let build = root.join("build");
    let cwd = build.join("src");
    std::fs::create_dir_all(&cwd).unwrap();
    for f in ["foo.c", "foo.h", "foo.h.template"] {
        std::fs::write(cwd.join(f), b"x\n").unwrap();
    }
    let store = StoreDir::new(Path::new("/nix/store")).unwrap();
    // The REWRITTEN argv: `rewrite_cmdline` makes an in-tree `cd` target
    // relative, which is what `rewritten_cd_dir` reads.
    let argv = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<String>>();
    let gir = argv(&[
            "cd",
            "src",
            "&&",
            "/nix/store/grr3rr630dr0ksl2d92dzcwc7p77vb4b-gobject-introspection-1.86.0-dev/bin/g-ir-scanner",
            "foo.c",
            "foo.h",
            "--output",
            "/build/out.gir",
        ]);
    let mkenums = argv(&[
        "cd",
        "src",
        "&&",
        "/nix/store/00000000000000000000000000000000-glib-2.88.3-dev/bin/glib-mkenums",
        "--template",
        "foo.h.template",
        "foo.h",
    ]);
    let cd_dir = rewritten_cd_dir(&gir);
    assert_eq!(
        cd_dir,
        Path::new("src"),
        "the in-tree prologue survives the rewrite"
    );
    for (label, names) in [
        (
            "gir positional",
            gir_positional_sources_invocation(&gir).unwrap(),
        ),
        ("glib-mkenums", glib_mkenums_invocation(&mkenums).unwrap()),
    ] {
        let cands = cwd_named_referenced_paths(&build, &cd_dir, &cwd, &names);
        assert_eq!(
            cands.len(),
            names.len(),
            "{label}: one candidate per name: {cands:?}"
        );
        for (c, name) in cands.iter().zip(&names) {
            assert_eq!(
                referenced_file_rel(&build, &store, &cd_dir, c),
                Some(PathBuf::from("src").join(name)),
                "{label}: candidate {c:?} must resolve to the file the command reads"
            );
        }
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// The same channel, the same trap, two more readers: protoc's import
/// closure and valac's absolute `--vapidir` branch spelled their
/// candidates relative to the build dir, and under a `cd` into a build
/// subdir `referenced_file_rel` rebased them under the `cd` a second time
/// and dropped them with the file present.
///
/// Production reaches valac's absolute branch with a SIBLING tree under
/// the same top-level dir (`/build/b` beside `/build/a/build`), which the
/// ancestor rewrite leaves absolute; an in-tree one two or more levels
/// below `/` arrives relative. That is checked on those literal paths,
/// since the rewrite reads only the strings: a fixture under
/// `temp_dir()` cannot model it, because a deep `TMPDIR` is itself an
/// ancestor the rewrite relativizes.
#[test]
fn protoc_and_valac_candidates_survive_a_cd_into_the_build_dir() {
    let root = std::env::temp_dir().join(format!("nn-cwdin2-{}", std::process::id()));
    let sib_name = format!("nn-cwdin2-{}-vapi", std::process::id());
    let sib = std::env::temp_dir().join(&sib_name);
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&sib);
    let build = root.join("build");
    let src = build.join("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::create_dir_all(sib.join("vapi")).unwrap();
    std::fs::write(src.join("a.proto"), "import \"b.proto\";\n").unwrap();
    std::fs::write(src.join("b.proto"), "syntax = \"proto2\";\n").unwrap();
    std::fs::write(sib.join("vapi/foo.vapi"), "x\n").unwrap();
    let store = StoreDir::new(Path::new("/nix/store")).unwrap();
    let argv = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<String>>();
    let cd_dir = PathBuf::from("src");

    let (incs, protos) = protoc_invocation(&argv(&[
        "cd",
        "src",
        "&&",
        "protoc",
        "-I",
        ".",
        "--cpp_out=.",
        "a.proto",
    ]))
    .unwrap();
    let got = protoc_referenced_paths(&build, &cd_dir, &incs, &protos);
    assert_eq!(got.len(), 1, "one import: {got:?}");
    assert_eq!(
        referenced_file_rel(&build, &store, &cd_dir, &got[0]),
        Some(PathBuf::from("src/b.proto")),
        "protoc import candidate {:?} must resolve to the file",
        got[0]
    );

    // The rewrite new_task applies, on the production geometry: the `cd`
    // is relativized and the sibling vapidir is left absolute.
    let line = super::rewrite_cmdline(
        "cd /build/a/build/src && valac --vapidir /build/b/vapi --pkg foo x.vala",
        Path::new("/build/a/build"),
    );
    assert_eq!(
        line, "cd src && valac --vapidir /build/b/vapi --pkg foo x.vala",
        "the rewrite of a sibling vapidir"
    );
    // The reader on that argv shape, with the vapidir pointing at a real
    // sibling tree so the file exists.
    let vapidir = sib.join("vapi").to_string_lossy().into_owned();
    let args = argv(&[
        "cd",
        "src",
        "&&",
        "valac",
        "--vapidir",
        &vapidir,
        "--pkg",
        "foo",
        "x.vala",
    ]);
    assert_eq!(rewritten_cd_dir(&args), cd_dir);
    let (dirs, pkgs) = valac_invocation(&args).unwrap();
    let got = valac_referenced_paths(&build, &cd_dir, &dirs, &pkgs);
    assert_eq!(got.len(), 1, "one package: {got:?}");
    assert_eq!(
        referenced_file_rel(&build, &store, &cd_dir, &got[0]),
        Some(PathBuf::from(format!("../../{sib_name}/vapi/foo.vapi"))),
        "valac candidate {:?} must resolve to the file",
        got[0]
    );
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&sib);
}

/// Two more readers on the same channel spelled from the build dir: a
/// g-ir-scanner filelist entry generated in the build dir but outside the
/// `cd` target, and the files a node script requires. Under a `cd` into a
/// build subdir each was rebased under the `cd` a second time and dropped
/// with the file present.
#[test]
fn filelist_and_node_candidates_survive_a_cd_into_the_build_dir() {
    let root = std::env::temp_dir().join(format!("nn-cwdin3-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let build = root.join("build");
    let src = build.join("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::create_dir_all(build.join("gen")).unwrap();
    std::fs::write(build.join("gen/enums.c"), "x\n").unwrap();
    std::fs::write(src.join("own.c"), "x\n").unwrap();
    // meson writes each entry absolute; a relative one keeps the climb
    // through the unnormalized join and never reached the fallback.
    let gen = build.join("gen/enums.c").to_string_lossy().into_owned();
    std::fs::write(src.join("files.txt"), format!("{gen}\nown.c\n")).unwrap();
    std::fs::write(src.join("main.js"), "require('./lib');\n").unwrap();
    std::fs::write(src.join("lib.js"), "x\n").unwrap();
    let store = StoreDir::new(Path::new("/nix/store")).unwrap();
    let cd_dir = PathBuf::from("src");

    let got = gir_filelist_referenced_paths(&build, &cd_dir, &["files.txt".to_string()]);
    let kept: Vec<_> = got
        .iter()
        .filter_map(|c| referenced_file_rel(&build, &store, &cd_dir, c))
        .collect();
    assert_eq!(
        kept,
        vec![PathBuf::from("gen/enums.c"), PathBuf::from("src/own.c")],
        "filelist candidates {got:?}"
    );

    let argv: Vec<String> = ["python3", "node.py", "main.js"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let (files, _) = node_script_requires(&build, &cd_dir, &argv);
    let kept: Vec<_> = files
        .iter()
        .filter_map(|c| referenced_file_rel(&build, &store, &cd_dir, c))
        .collect();
    assert_eq!(
        kept,
        vec![PathBuf::from("src/lib.js")],
        "node candidates {files:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// A reader that spells a STORE hit relative to its cwd hands
/// `referenced_file_rel` a climb out of the tree, which the absolute
/// arm's store filter never sees: protoc under `-I <store>/include` and
/// valac under `--vapidir <store>/vapi` both did. The climb is judged by
/// where it lands, so the store hit is dropped while an in-tree climb to
/// the source dir above the build dir is kept.
#[test]
fn a_relative_climb_into_the_store_is_dropped() {
    let root = std::env::temp_dir().join(format!("nn-storeclimb-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let build = root.join("proj/build");
    let sdir = root.join("store");
    let pkg = sdir.join("abc-dep");
    std::fs::create_dir_all(pkg.join("include")).unwrap();
    std::fs::create_dir_all(pkg.join("vapi")).unwrap();
    std::fs::create_dir_all(root.join("proj/protos")).unwrap();
    std::fs::create_dir_all(&build).unwrap();
    std::fs::write(
        build.join("a.proto"),
        "import \"b.proto\";\nimport \"c.proto\";\n",
    )
    .unwrap();
    std::fs::write(pkg.join("include/b.proto"), "syntax = \"proto2\";\n").unwrap();
    std::fs::write(root.join("proj/protos/c.proto"), "syntax = \"proto2\";\n").unwrap();
    std::fs::write(pkg.join("vapi/foo.vapi"), "x\n").unwrap();
    // The store sits beside the project, as /nix does beside /build, so
    // `same_project_tree` alone cannot drop it: the store filter must.
    let store = StoreDir::new(&sdir).unwrap();
    let none = PathBuf::new();
    let incs = [
        pkg.join("include").to_string_lossy().into_owned(),
        "../protos".to_string(),
    ];
    let got = protoc_referenced_paths(&build, &none, &incs, &["a.proto".to_string()]);
    let kept: Vec<_> = got
        .iter()
        .filter_map(|c| referenced_file_rel(&build, &store, &none, c))
        .collect();
    assert_eq!(got.len(), 2, "both imports resolve: {got:?}");
    assert_eq!(
        kept,
        vec![PathBuf::from("../protos/c.proto")],
        "from {got:?}"
    );

    let vd = pkg.join("vapi").to_string_lossy().into_owned();
    let got = valac_referenced_paths(
        &build,
        &none,
        std::slice::from_ref(&vd),
        &["foo".to_string()],
    );
    assert_eq!(got.len(), 1, "the store vapi resolves: {got:?}");
    assert_eq!(
        referenced_file_rel(&build, &store, &none, &got[0]),
        None,
        "store vapi candidate {:?} must be dropped",
        got[0]
    );

    // The same two judgements after a `cd sub`: the candidates are
    // spelled from the cwd, so the in-tree climb is one level deeper and
    // must come back rebased, and the store hit must still be dropped.
    std::fs::create_dir_all(build.join("sub")).unwrap();
    std::fs::write(
        build.join("sub/a.proto"),
        "import \"b.proto\";\nimport \"c.proto\";\n",
    )
    .unwrap();
    let sub = PathBuf::from("sub");
    let incs = [
        pkg.join("include").to_string_lossy().into_owned(),
        "../../protos".to_string(),
    ];
    let got = protoc_referenced_paths(&build, &sub, &incs, &["a.proto".to_string()]);
    let kept: Vec<_> = got
        .iter()
        .filter_map(|c| referenced_file_rel(&build, &store, &sub, c))
        .collect();
    assert_eq!(got.len(), 2, "both imports resolve under the cd: {got:?}");
    assert_eq!(
        kept,
        vec![PathBuf::from("../protos/c.proto")],
        "under the cd, from {got:?}"
    );
    let got = valac_referenced_paths(&build, &sub, &[vd], &["foo".to_string()]);
    assert_eq!(
        got.len(),
        1,
        "the store vapi resolves under the cd: {got:?}"
    );
    assert_eq!(
        referenced_file_rel(&build, &store, &sub, &got[0]),
        None,
        "store vapi candidate {:?} under the cd must be dropped",
        got[0]
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// An absolute candidate is judged by where it lands, as a relative one
/// is: a climb spelled under the build dir that resolves into the store
/// (or out of the project tree) is dropped, while a climb that stays in
/// the project keeps its spelling.
#[test]
fn an_absolute_climb_is_judged_where_it_lands() {
    let root = std::env::temp_dir().join(format!("nn-absclimb-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let build = root.join("proj/build");
    let sdir = root.join("store");
    std::fs::create_dir_all(sdir.join("abc-dep")).unwrap();
    std::fs::create_dir_all(root.join("proj/protos")).unwrap();
    std::fs::create_dir_all(&build).unwrap();
    std::fs::write(sdir.join("abc-dep/b.capnp"), "@0x1;\n").unwrap();
    std::fs::write(root.join("proj/protos/c.capnp"), "@0x2;\n").unwrap();
    let store = StoreDir::new(&sdir).unwrap();
    let none = PathBuf::new();
    let into_store = format!("{}/../../store/abc-dep/b.capnp", build.display());
    assert!(Path::new(&into_store).is_file(), "fixture: {into_store}");
    assert_eq!(
        referenced_file_rel(&build, &store, &none, &into_store),
        None,
        "{into_store} lands in the store"
    );
    let in_tree = format!("{}/../protos/c.capnp", build.display());
    assert_eq!(
        referenced_file_rel(&build, &store, &none, &in_tree),
        Some(PathBuf::from("../protos/c.capnp")),
        "{in_tree} stays in the project"
    );
    let _ = std::fs::remove_dir_all(&root);
}
