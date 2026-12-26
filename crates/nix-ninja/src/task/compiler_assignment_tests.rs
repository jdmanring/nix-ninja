use super::compiler_assignment_bare_programs;

#[test]
fn a_bare_compiler_handed_by_assignment_is_a_program_and_a_path_is_not() {
    // meson's g-ir-scanner wrapper, as NetworkManager's NM-1.0 gir edge runs it.
    assert_eq!(
            compiler_assignment_bare_programs(
                "env PKG_CONFIG=/nix/store/x-pkg-config/bin/pkg-config CC=gcc CFLAGS= /nix/store/y/bin/g-ir-scanner --quiet"
            ),
            vec!["gcc".to_string()]
        );
    assert_eq!(
        compiler_assignment_bare_programs("env CC=\"clang\" CXX=clang++ tool"),
        vec!["clang".to_string(), "clang++".to_string()]
    );
    // Controls: an absolute compiler asks PATH for nothing; other
    // assignments and a `CC` operand are not compiler assignments.
    assert!(compiler_assignment_bare_programs("env CC=/nix/store/z/bin/gcc tool").is_empty());
    assert!(compiler_assignment_bare_programs("env CFLAGS= LD=ld tool CC").is_empty());
}

/// The program that lets a `-c` with no depfile stand as a compile.
#[test]
fn a_c_compiler_driver_is_named_by_its_file_name_only() {
    use super::is_c_compiler_driver as cc;
    for yes in [
        "/nix/store/x-clang-wrapper/bin/clang",
        "gcc",
        "g++",
        "cc",
        "c++",
        "clang++",
        "clang-22",
        "gcc-14.2",
        "x86_64-unknown-linux-musl-gcc",
        "aarch64-linux-gnu-g++",
    ] {
        assert!(cc(yes), "{yes}");
    }
    // Controls: `-c` means something else to these.
    for no in [
        "tar",
        "python3",
        "grep",
        "/bin/sh",
        "gcc-ar",
        "clang-format",
        "ccache",
        "ld",
    ] {
        assert!(!cc(no), "{no}");
    }
}

/// What a command names is looked for before its words are taken apart. Every
/// command of up to three words out of these answers as when every word was
/// read.
#[test]
fn a_command_that_names_nothing_is_answered_as_one_read_whole() {
    use crate::task::{
        gcc_toolchain_tools_named, leading_parent_components, lto_needs_make, runs_shell_c,
        shell_c_strings, token_program, tool_flag_bare_programs, words_starting,
    };
    use std::path::Path;
    let words = [
        "",
        "..",
        "../a",
        "../../b",
        "x../c",
        "...",
        "-I../d",
        "gperf",
        "x/gperf.py",
        "--gperf",
        "--bison=bison",
        "\"--flex\"",
        "--flex='flex'",
        "CC=gcc",
        "CXX=\"g++\"",
        "XCC=a",
        "CC=/b/cc",
        "gcc-ar",
        "'gcc-nm'",
        "gcc-ranlib2",
        "-flto",
        "\"-flto=8\"",
        "-fltox",
        "sh",
        "/b/bash",
        "-c",
        "'cp",
        "x'",
        "\u{a0}..",
    ];
    let unquoted = |t: &str| t.trim_matches(|c| c == '"' || c == '\'').to_string();
    let push = |out: &mut Vec<String>, v: &str| {
        let v = unquoted(v);
        if !v.is_empty() && !v.contains('/') && !out.contains(&v) {
            out.push(v);
        }
    };
    let mut answered = [0; 6];
    for at in 0..words.len().pow(3) {
        let pick = |n: u32| words[at / words.len().pow(n) % words.len()];
        let c = format!("{} {}\t{}", pick(0), pick(1), pick(2));
        let c = c.as_str();
        let toks: Vec<&str> = c.split_whitespace().collect();

        let climb = |w: &str| leading_parent_components(Path::new(w));
        let want = toks.iter().map(|w| climb(w)).max().unwrap_or(0);
        let got = words_starting(c, "..").map(climb).max().unwrap_or(0);
        assert_eq!(got, want, "{c:?}");
        answered[0] += usize::from(want > 0);

        let mut want = Vec::new();
        for (i, w) in toks.iter().enumerate() {
            let next = toks.get(i + 1).copied();
            for tool in ["gperf", "bison", "flex"] {
                let flag = format!("--{tool}");
                if token_program(w) == Some(&format!("{tool}.py")) && next == Some(tool) {
                    push(&mut want, tool);
                } else if *w == flag {
                    push(&mut want, next.unwrap_or_default());
                } else if let Some(v) = w.strip_prefix(&format!("{flag}=")) {
                    push(&mut want, v);
                }
            }
        }
        assert_eq!(tool_flag_bare_programs(c), want, "{c:?}");
        answered[1] += want.len();

        let mut want = Vec::new();
        for w in &toks {
            if let Some(v) = w.strip_prefix("CC=").or_else(|| w.strip_prefix("CXX=")) {
                push(&mut want, v);
            }
        }
        assert_eq!(compiler_assignment_bare_programs(c), want, "{c:?}");
        answered[2] += want.len();

        let split = |ch: char| ch.is_whitespace() || ch == '"' || ch == '\'';
        let want: Vec<&str> = ["gcc-ar", "gcc-nm", "gcc-ranlib"]
            .into_iter()
            .filter(|tool| c.split(split).any(|w| w == *tool))
            .collect();
        assert_eq!(gcc_toolchain_tools_named(c), want, "{c:?}");
        answered[3] += want.len();

        let want = toks
            .iter()
            .map(|w| unquoted(w))
            .any(|w| w == "-flto" || w.starts_with("-flto="));
        assert_eq!(lto_needs_make(c, None), want, "{c:?}");
        answered[4] += usize::from(want);

        let want = shell_c_strings(&toks);
        assert!(want.is_empty() || runs_shell_c(c), "{c:?}");
        answered[5] += want.len();
    }
    assert!(answered.iter().all(|n| *n > 50), "{answered:?}");
}

/// A documentation generator is found under each spelling that ran one.
#[test]
fn a_documentation_generator_is_named_by_program_or_module() {
    use crate::task::doc_generator_programs;
    for runs in [
        "/b/doxygen Doxyfile",
        "cd d && sphinx-build -b html . o",
        "python3 -m sphinx . o",
        "\"gi-docgen\" generate x.toml",
    ] {
        assert!(!doc_generator_programs(runs).is_empty(), "{runs}");
    }
    for other in [
        "cc -Ddoxygen -c a.c",
        "sphinx-quickstart x",
        "python3 -m sphinxy",
        "cp a b",
    ] {
        assert!(doc_generator_programs(other).is_empty(), "{other}");
    }
}
