use super::tells_links_apart;
use super::{command_program, is_of_the_shell, script_bare_programs, tar_compressors};

/// packagekit 1.4.0's `docs/api/dbus/spec-to-docbook.sh`, verbatim, run
/// the way its meson edge runs it. `xsltproc` is what the task lacked;
/// assignments and the `echo` builtin are not programs.
#[test]
fn a_script_edge_names_the_tools_its_script_runs() {
    let dir = std::env::temp_dir().join(format!("nn-s2d-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let script = dir.join("spec-to-docbook.sh");
    std::fs::write(
        &script,
        "#!/bin/sh\nspec_to_docbook_xsl=\"$1\"\ninput_file=\"$2\"\noutput_file=\"$3\"\n\n\
             echo \"<?xml version=\\\"1.0\\\"?>\"\"<!DOCTYPE refentry>\" > ${output_file}\n\
             xsltproc ${spec_to_docbook_xsl} ${input_file} | tail -n +2 >> ${output_file}\n",
    )
    .unwrap();
    let cmd = format!(
        "/bin/sh {} ../docs/api/dbus/spec-to-docbook.xsl /build/source/src/x.xml out.ref.xml",
        script.display()
    );
    let got = script_bare_programs(&cmd);
    let unrun = script_bare_programs(&format!("cat {}", script.display()));
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(got, vec!["xsltproc".to_string(), "tail".to_string()]);
    assert!(
        unrun.is_empty(),
        "a script that is only an argument runs nothing: {unrun:?}"
    );
}

/// kde-gtk-config 6.7.5's decorations edge: the script is spelled
/// relative to the command's `cd`, and `sass` is what its task lacked.
#[test]
fn a_script_beside_the_cd_target_is_read_there() {
    let dir = std::env::temp_dir().join(format!("nn-scss-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("build_decorations_css.sh"),
        "#!/bin/sh\nbuild_sass() {\n  if command -v sassc >/dev/null 2>&1; then\n      \
             sassc -I \"$3\" \"$1\" \"$2\"\n  else\n      sass -I \"$3\" \"$1\" \"$2\"\n  fi\n}\n",
    )
    .unwrap();
    let got = script_bare_programs(&format!(
        "cd {} && ./build_decorations_css.sh /build/k/build/kded/scss",
        dir.display()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(got.iter().any(|w| w == "sass"), "{got:?}");
}

/// zziplib 0.13.80's `docs/manpages.tar` edge, argv verbatim from its task
/// drv (`yivaki6k`, B): `tar` sits inside a `bash -c` string, after
/// python steps. A `-c` that follows no shell is not shell text.
#[test]
fn an_inline_shell_string_names_the_tools_it_runs() {
    let cmd = r#"cd /build/source/build/docs && /nix/store/hc49zakwkkyp9zlyl80b71jhxkpn4hsx-bash-5.3p9/bin/bash -c "test -d man3 && rm -rf man3; mkdir man3" && /nix/store/kp6p38x6zb21n7gdlnp9nsm2aagq7sg2-python3-3.13.17/bin/python3 /build/source/docs/zzipdoctool/dbk2man.py -o man3 man zziplib.xml -vv && /nix/store/hc49zakwkkyp9zlyl80b71jhxkpn4hsx-bash-5.3p9/bin/bash -c "test -d man3/man3 && mv man3 man3_; test -d man3_/man3 && mv man3_/man3 .; rm -rf man3_" && /nix/store/hc49zakwkkyp9zlyl80b71jhxkpn4hsx-bash-5.3p9/bin/bash -c "chmod 664 man3/*.3" && /nix/store/hc49zakwkkyp9zlyl80b71jhxkpn4hsx-bash-5.3p9/bin/bash -c "tar cf manpages.tar man3" && /nix/store/hc49zakwkkyp9zlyl80b71jhxkpn4hsx-bash-5.3p9/bin/bash -c "ls -l \`pwd\`/manpages.tar >&2 || true""#;
    assert_eq!(
        script_bare_programs(cmd),
        ["rm", "mkdir", "mv", "chmod", "tar", "ls", "pwd"].map(String::from)
    );
    assert!(script_bare_programs(r#"/nix/store/x-python3/bin/python3 -c "tar""#).is_empty());
}

/// A quoted shell or script runner is the same program (`token_program`),
/// in either quote.
#[test]
fn a_quoted_shell_or_runner_still_names_its_tools() {
    for sh in [
        r#""/nix/store/x-bash-5.3/bin/bash""#,
        "'/nix/store/x-bash-5.3/bin/bash'",
    ] {
        let cmd = format!(r#"{sh} -c "tar cf manpages.tar man3""#);
        assert_eq!(
            script_bare_programs(&cmd),
            ["tar"].map(String::from),
            "{cmd}"
        );
    }
    let dir = std::env::temp_dir().join(format!("nn-quoted-runner-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("gen.sh"), "#!/bin/sh\nsassc a.scss a.css\n").unwrap();
    let got = script_bare_programs(&format!(
        "\"/nix/store/x-bash-5.3/bin/bash\" {}/gen.sh",
        dir.display()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(got.iter().any(|w| w == "sassc"), "{got:?}");
}

/// wayland 1.25.0's `gen-doxygen.py` (its lines around the call), run as
/// the program the way its task `04dzfyik` ran it, and as a python
/// operand. A commented call and `subprocess.PIPE` name nothing; a
/// script that is only an argument runs nothing.
#[test]
fn a_python_script_names_the_program_its_subprocess_list_runs() {
    let dir = std::env::temp_dir().join(format!("nn-gendox-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let script = dir.join("gen-doxygen.py");
    std::fs::write(
        &script,
        "#!/usr/bin/env python3\nimport subprocess\n\
             # subprocess.run(['commented'])\n\
             # Run Doxygen with the generated doxyfile\n\
             cmd = subprocess.Popen(['doxygen', '-'], stdin=subprocess.PIPE)\n\
             cmd.stdin.write(''.join(conf).encode('utf-8'))\n",
    )
    .unwrap();
    let args = "--builddir=doc/doxygen/xml/Server --section=Server --output-format=xml \
                    doc/doxygen/wayland.doxygen ../doc/doxygen/../../src/wayland-util.h";
    let s = script.display();
    let direct = script_bare_programs(&format!("{s} {args}"));
    let operand = script_bare_programs(&format!("/nix/store/x-python3/bin/python3 {s} {args}"));
    let unrun = script_bare_programs(&format!("cat {s}"));
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(direct, vec!["doxygen".to_string()]);
    assert_eq!(operand, vec!["doxygen".to_string()]);
    assert!(unrun.is_empty(), "{unrun:?}");
}

/// glibmm 2.90.0's `compile-schemas.py`: the argv is a list assigned to a
/// name over several lines, and the call is handed the name. Controls: a
/// name never assigned a list, and a same-prefixed name, run nothing.
#[test]
fn a_python_script_names_the_program_its_subprocess_variable_holds() {
    let mut got = Vec::new();
    super::python_subprocess_programs(
            "import subprocess\ncmdx = ['wrong']\ncmd = [\n  'glib-compile-schemas',\n  '--strict',\n]\n\
             result = subprocess.run(cmd)\n",
            &mut got,
        );
    assert_eq!(got, vec!["glib-compile-schemas".to_string()]);
    let mut none = Vec::new();
    super::python_subprocess_programs(
        "import subprocess\nargs = sys.argv[1:]\nsubprocess.run(args)\nsubprocess.run(cmd)\n",
        &mut none,
    );
    assert!(none.is_empty(), "{none:?}");
}

/// nss 3.125.1's `certdata.py`, its call verbatim from the task's
/// traceback: the program is an environment lookup with a default, and
/// the default is what runs when the variable is unset. Control: a
/// lookup without a default names nothing.
#[test]
fn a_python_script_names_the_default_of_an_overridable_program() {
    let mut got = Vec::new();
    super::python_subprocess_programs(
            "import os, subprocess\n    subprocess.check_call([os.environ.get('PERL', 'perl'), script] + args,\n                          env=os.environ)\n\
             subprocess.run([os.getenv(\"TOOL\", \"xsltproc\"), x])\n",
            &mut got,
        );
    assert_eq!(got, vec!["perl".to_string(), "xsltproc".to_string()]);
    let mut none = Vec::new();
    super::python_subprocess_programs(
        "subprocess.run([os.environ.get('PERL'), script])\n",
        &mut none,
    );
    assert!(none.is_empty(), "{none:?}");
}

/// The same script reached the way production runs it: gyp's action is
/// `cd <dir>; <cmd>` relative to the build dir (argv verbatim from nss
/// 3.125.1's task `p215lpa8`, B), and the driver runs in the build dir.
/// The `cd <dir> ; <cmd>` spelling reads the same. Control: with no cd
/// the relative script is not found and nothing is named.
#[test]
fn a_script_behind_a_gyp_cd_is_read_where_it_runs() {
    let _g = super::CHDIR_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let root = super::Scratch::new(format!("nn-gyp-cd-{}", std::process::id()));
    let build = root.join("out/Release");
    std::fs::create_dir_all(&build).unwrap();
    std::fs::create_dir_all(root.join("lib/ckfw/builtins")).unwrap();
    std::fs::write(
            root.join("lib/ckfw/builtins/certdata.py"),
            "import os, subprocess, sys\ndef main():\n    subprocess.check_call([os.environ.get('PERL', 'perl'), script] + args,\n                          env=os.environ)\n",
        )
        .unwrap();
    let prev = std::env::current_dir().unwrap();
    std::env::set_current_dir(&build).unwrap();
    let joined = script_bare_programs("cd ../../lib/ckfw/builtins; python3 certdata.py certdata.txt ../../../out/Release/obj/lib/ckfw/builtins/nssckbi.gen/certdata.c");
    let spaced =
        script_bare_programs("cd ../../lib/ckfw/builtins ; python3 certdata.py certdata.txt x.c");
    let no_cd = script_bare_programs("python3 certdata.py certdata.txt x.c");
    std::env::set_current_dir(prev).unwrap();
    assert_eq!(joined, ["perl"]);
    assert_eq!(spaced, ["python3", "perl"]);
    assert!(no_cd.is_empty(), "{no_cd:?}");
}

/// NetworkManager 1.58.1's `create-exports-NetworkManager.sh`, the lines
/// naming `./` paths verbatim, run as its edge runs it (task `4qb8av2j`,
/// B). The archive the script tests is the candidate the edge lacked.
/// Controls: globs, a directory and a commented line name nothing, and a
/// script that is only an argument is not read.
#[test]
fn a_shell_script_names_the_build_tree_files_it_tests() {
    let root = super::Scratch::new(format!("nn-nm-exports-{}", std::process::id()));
    let build = root.join("build");
    std::fs::create_dir_all(root.join("tools")).unwrap();
    std::fs::create_dir_all(&build).unwrap();
    let script = root.join("tools/create-exports-NetworkManager.sh");
    std::fs::write(
            &script,
            "#!/bin/bash\n\
             get_symbols_nm () {\n    base=./src/core/NetworkManager-all-sym\n    call_nm \"$base\" |\n}\n\
             \x20   (for f in $(find ./src/core/settings/plugins/*/ \\\n                     ./src/core/devices/*/ \\\n                     ./src/core/ppp/ -name '*.so' 2>/dev/null); do\n\
             # ./src/core/commented.a\n\
             do_update() {\n    do_generate > ./src/core/NetworkManager.ver\n}\n\
             test -f ./src/core/libNetworkManager.a || die \"must be called from NetworkManager top build dir after building the tree\"\n",
        )
        .unwrap();
    let got = super::shell_script_dot_paths(
        &format!(
            "{} --called-from-build {}",
            script.display(),
            root.display()
        ),
        &build,
    );
    let unrun = super::shell_script_dot_paths(&format!("cat {}", script.display()), &build);
    assert_eq!(
        got,
        [
            "src/core/NetworkManager-all-sym",
            "src/core/NetworkManager.ver",
            "src/core/libNetworkManager.a"
        ]
        .map(std::path::PathBuf::from)
    );
    assert!(unrun.is_empty(), "{unrun:?}");
}

/// mesa 26.3.2's `hwdb.h.py` (its import and call lines verbatim), run
/// as a python operand the way task `14gzdbzd` ran it: `cpp` is what the
/// task lacked. Controls: the same call without `use_cpp=True` runs no
/// preprocessor, a literal `cpp_path` names its program, and a variable
/// one names nothing.
#[test]
fn a_pycparser_script_names_the_preprocessor_it_runs() {
    let dir = std::env::temp_dir().join(format!("nn-hwdb-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let script = dir.join("hwdb.h.py");
    let call = "from pycparser import parse_file, c_ast\n\
                    ast = parse_file(self.filename, use_cpp=True, cpp_args=['-E', r'-I./utils/fake_libc_include', '-DgctUINT32=unsigned int', '-DgctINT=int'])\n";
    std::fs::write(&script, call).unwrap();
    let got = script_bare_programs(&format!(
            "/nix/store/x-python3-3.14/bin/python3.14 {} --output src/etnaviv/hwdb/hwdb.h ../src/etnaviv/hwdb/amlogic/gc_feature_database.h",
            script.display()
        ));
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(got, vec!["cpp".to_string()]);
    let read = |text: &str| {
        let mut out = Vec::new();
        super::pycparser_cpp_program(text, &mut out);
        out
    };
    assert!(read(&call.replace("use_cpp=True, ", "")).is_empty());
    assert_eq!(
        read(&call.replace("use_cpp=True", "use_cpp=True, cpp_path='gcc'")),
        vec!["gcc".to_string()]
    );
    assert!(read(&call.replace("use_cpp=True", "use_cpp=True, cpp_path=CPP")).is_empty());
}

/// The guards that keep these readers off a line that names nothing for them
/// decide as the readers do, over every short line of these words.
#[test]
fn a_line_passed_over_early_named_nothing() {
    use super::{command_words, runs_shell_c, shell_c_strings};
    const WORDS: [&str; 14] = [
        "sh",
        "'/b/bash'",
        "-c",
        "-cx",
        "x-c",
        "\"a",
        "b\"",
        "gcc",
        "CC=gcc",
        "CXX=g++",
        "--gperf=g",
        "--bison",
        "gperf.py",
        "gperf",
    ];
    let mut shells = 0;
    for mut n in 0..WORDS.len().pow(4) {
        let mut words = Vec::new();
        while n > 0 {
            words.push(WORDS[n % WORDS.len()]);
            n /= WORDS.len();
        }
        for line in [words.join(" "), format!(" {}\n", words.join("\t"))] {
            let toks: Vec<&str> = line.split_whitespace().collect();
            let found = !shell_c_strings(&toks).is_empty();
            assert!(runs_shell_c(&line) || !found, "{line:?}");
            shells += usize::from(found);
            let assigned = toks
                .iter()
                .any(|t| t.starts_with("CC=") || t.starts_with("CXX="));
            let got = super::compiler_assignment_bare_programs(&line);
            assert_eq!(!got.is_empty(), assigned, "{line:?}");
            let flagged = toks.contains(&"--gperf=g")
                || toks.windows(2).any(|w| {
                    w[0] == "--bison" && !w[1].contains('/')
                        || w[0] == "gperf.py" && w[1] == "gperf"
                });
            let got = super::tool_flag_bare_programs(&line);
            assert_eq!(!got.is_empty(), flagged, "{line:?}");
        }
    }
    assert!(shells > 0);
    // The shell joins what a line quotes in parts.
    assert_eq!(command_words("cap'np' -oc++").unwrap()[0], "capnp");
    for line in ["cap'np' -oc++ x.capnp", "cap\\np -oc++ x.capn'p'"] {
        assert_eq!(super::capnp_plugin_programs(line), ["capnpc-c++"]);
    }
}

/// A script is read once while it stands, and again after an edit; what two
/// readers of one line both name is named once, in the line's order.
#[test]
fn an_edited_script_is_read_again() {
    let dir = super::Scratch::new(format!("nn-script-edit-{}", std::process::id()));
    let (sh, py) = (dir.join("a.sh"), dir.join("b.py"));
    std::fs::write(&sh, "xsltproc a | sassc b\n").unwrap();
    std::fs::write(&py, "subprocess.run(['sassc'])\nsubprocess.run(['dot'])\n").unwrap();
    let cmd = format!(
        "sh {} && sh -c 'tar x' && python3 {}",
        sh.display(),
        py.display()
    );
    for _ in 0..2 {
        assert_eq!(
            script_bare_programs(&cmd),
            ["python3", "xsltproc", "sassc", "tar", "dot"]
        );
    }
    std::fs::write(&sh, "gperf\n").unwrap();
    assert_eq!(
        script_bare_programs(&cmd),
        ["python3", "gperf", "tar", "sassc", "dot"]
    );
}

/// kirigami 6.33.0's template archive, its arguments as the step had them.
#[test]
fn tar_names_its_compressor_by_a_flag_or_the_archive() {
    let kirigami = r#"cd /build/kirigami-6.33.0/templates/kirigami6 && /nix/store/g19cd27vf7sznmddvsj05gvgjbf0z9ma-cmake-4.5.0/bin/cmake -E make_directory /build/kirigami-6.33.0/build/templates && /nix/store/bwfdibxkr2rih365jnzdy1r425jjc0s7-gnutar-1.35/bin/tar --exclude .kdev_ignore --exclude .svn --sort=name --mode=go=rX,u+rw,a-s --numeric-owner --owner=0 --group=0 --mtime="@1796388999" --pax-option=exthdr.name=%d/PaxHeaders/%f,delete=atime,delete=ctime -c -j -f /build/kirigami-6.33.0/build/templates/kirigami6.tar.bz2 ."#;
    assert_eq!(tar_compressors(kirigami), ["bzip2"]);
    for (cmd, want) in [
        ("tar czf out docs", "gzip"),
        ("tar -cJf out docs", "xz"),
        ("tar -xf \"src.tar.zst\"", "zstd"),
        ("cat a | tar --gzip -c b > c", "gzip"),
    ] {
        assert_eq!(tar_compressors(cmd), [want], "{cmd}");
    }
    for cmd in [
        "tar cf out.tar docs",
        "cp a.tar.gz b",
        "tar -cf o d; touch o.gz",
    ] {
        assert!(tar_compressors(cmd).is_empty(), "{cmd}");
    }
}

/// What the command runs after its first program, which is found apart.
#[test]
fn a_command_names_programs_past_its_first() {
    let cmd = "head -n 9 $(find pages -type f | sort) > out && /s/bin/gperf x; LC_ALL=C flex y";
    assert_eq!(script_bare_programs(cmd), ["find", "sort", "flex"]);
    let quoted = ": && /s/bin/g++ -o app a.o -Wl,-z,now && :";
    assert!(script_bare_programs(quoted).is_empty());
    for (cmd, links) in [
        (cmd, true),
        ("cmake -E tar cf x.tar docs", true),
        ("cp -r docs out", false),
        ("gen --find-all target.txt", false),
    ] {
        assert_eq!(tells_links_apart(cmd), links, "{cmd}");
    }
}

/// A command can begin with a word of the shell or with its signs. That names
/// no program to look for, and the program after it is found all the same.
#[test]
fn a_command_that_begins_with_the_shell_names_its_programs() {
    for (cmd, runs) in [
        ("! grep -q x in && sed 1q in", "grep sed"),
        ("{ sed 1q in; }", "sed"),
        ("(sed 1q in | awk 1)", "sed awk"),
        ("( sed 1q in )", "sed"),
        ("for i in a b; do sed 1q $i; done", "sed"),
        ("while read l; do awk 1; done < in", "awk"),
        ("set -e; sed 1q in", "sed"),
        ("exec sed 1q in", "sed"),
        ("eval sed 1q in", "sed"),
        ("command sed 1q in", "sed"),
        ("[ -e in ] && sed 1q in", "sed"),
        ("f() { sed 1q in; }; f", "sed f"),
        ("\\sed 1q in", "sed"),
        ("{ 'sed' 1q in; \"awk\" 1; }", "sed awk"),
    ] {
        assert!(command_program(cmd).is_some_and(is_of_the_shell), "{cmd}");
        assert_eq!(script_bare_programs(cmd).join(" "), runs, "{cmd}");
    }
    assert!(!is_of_the_shell("sed"));
    let mut found = Vec::new();
    super::shell_programs("f() { sed 1q; }\necho $(date) awk\n", &mut found);
    assert_eq!(found, ["sed"], "an argument after a substitution is none");
    // Here the program is the one after `then`, and the test's comes beside it.
    let cond = "if ! grep -q x in; then sed 1q in; fi";
    assert_eq!(command_program(cond), Some("sed"));
    assert_eq!(script_bare_programs(cond), ["grep"]);
}
