//! What scripts read beside themselves, and how text is read at all.
//! `gates/reader-tool-conformance.sh` holds the same rules to the real tools.

use super::{
    assembler_file_names, assembler_referenced_paths, cmake_file_reads, compile_search_roots,
    in_build_dir, own_output_spellings, py_computed_paths, py_path_expressions,
    python_computed_carries, python_cwd_files, read_text, shell_script_paths, Scratch,
};
use rustc_hash::FxHashMap as HashMap;
use std::path::{Path, PathBuf};

fn tree(name: &str, files: &[(&str, &str)]) -> Scratch {
    let s = Scratch::new(format!("nn-script-rel-{name}-{}", std::process::id()));
    std::fs::create_dir_all(s.join("b")).unwrap();
    for (p, text) in files {
        std::fs::create_dir_all(s.join(p).parent().unwrap()).unwrap();
        std::fs::write(s.join(p), text).unwrap();
    }
    s
}

#[test]
fn text_in_any_encoding_is_read_and_a_binary_is_not() {
    let s = tree("text", &[]);
    let at = |bytes: &[u8]| {
        std::fs::write(s.join("f"), bytes).unwrap();
        read_text(s.join("f")).ok()
    };
    assert_eq!(at("caf\u{e9} x".as_bytes()).as_deref(), Some("caf\u{e9} x"));
    // Latin-1: the name after the byte is still there to be found.
    assert_eq!(at(b"\xe9 import").as_deref(), Some("\u{fffd} import"));
    assert_eq!(at(b"\x7fELF\0\xff"), None);
}

#[test]
fn a_shell_script_names_files_beside_itself() {
    let s = tree(
        "shell",
        &[
            (
                "s/g.sh",
                "#!/bin/sh\n\
                 # . \"$(dirname \"$0\")/no.txt\"\n\
                 here=$(cd \"$(dirname \"$0\")\" >/dev/null && pwd -P) || exit 1\n\
                 . \"$here/lib.sh\"\n\
                 cat ${here}/a.txt `dirname $0`/b.txt \\\n  \"${0%/*}/c.txt\" \"$here/absent\"\n\
                 tool --in=\"$here/d.txt\" $herefore/no.txt \"$(basename $0)/no.txt\"\n\
                 cat $(dirname $(readlink -f $0))/i.txt $(cd $here && ls)/no.txt\n\
                 in_dir=$here/sub\n\
                 cat $in_dir/j.txt\n\
                 two=$here/$here\n\
                 cat $two/../../no.txt\n\
                 here=/elsewhere\n\
                 cat $here/no.txt\n",
            ),
            // Sourced: it sees the caller's variables, and `$0` is the caller.
            (
                "s/lib.sh",
                "cat $here/e.txt\n. ${BASH_SOURCE[0]%/*}/sub/more.sh\n",
            ),
            (
                "s/sub/more.sh",
                "cat $(dirname $BASH_SOURCE)/f.txt $(dirname $0)/g.txt\nsh $here/run.sh\n",
            ),
            // Run: a shell of its own, without them. It runs its caller back.
            (
                "s/run.sh",
                "cat $here/no.txt ${0%/*}/h.txt\nsh ${0%/*}/run.sh\n",
            ),
            ("s/no.txt", ""),
            ("s/a.txt", ""),
            ("s/b.txt", ""),
            ("s/c.txt", ""),
            ("s/d.txt", ""),
            ("s/e.txt", ""),
            ("s/sub/f.txt", ""),
            ("s/sub/j.txt", ""),
            ("s/g.txt", ""),
            ("s/h.txt", ""),
            ("s/i.txt", ""),
        ],
    );
    let names = |cmd: &str, build: &Path| {
        let mut got = shell_script_paths(cmd, build);
        got.sort();
        got
    };
    let want = [
        "a.txt",
        "b.txt",
        "c.txt",
        "d.txt",
        "e.txt",
        "g.txt",
        "h.txt",
        "i.txt",
        "lib.sh",
        "run.sh",
        "sub/f.txt",
        "sub/j.txt",
        "sub/more.sh",
    ];
    let want = want.map(|f| s.join("s").join(f)).to_vec();
    let b = s.join("b");
    assert_eq!(names("sh ../s/g.sh out", &b), want);
    assert_eq!(names("cd ../s && ./g.sh out", &b), want);
    let abs = s.join("s/g.sh").display().to_string();
    assert_eq!(names(&format!("bash {abs}"), &b), want);
    assert!(names("cat ../s/g.sh", &b).is_empty());
}

#[test]
fn a_shell_script_names_sources_from_the_directory_it_runs_in() {
    let s = tree(
        "shell-cwd",
        &[
            (
                "b/g.sh",
                "#!/bin/sh\n\
                 # cp -r no out\n\
                 for d in no gtk; do echo no/x.txt.in; done\n\
                 cat one.txt sub/two.txt ../b/made.txt > \"$1\"\n\
                 cp -R gtk/* \"$1/gtk\"\n\
                 cp -r assets/ ./plain \"$1\"\n\
                 cp one.txt . && /bin/cp one.txt ../s\n\
                 cat pages/*.txt *.txt ../b/gen/*.txt /etc/*\n\
                 cat $x/no.txt $(pwd)/no.txt ${0%/*}/../s/three.txt\n\
                 cp -r ${0%/*}/../s/known absent \"$1\"\n\
                 sh tools/run.sh\n",
            ),
            ("b/made.txt", ""),
            ("b/gen/x.txt", ""),
            ("s/tools/run.sh", "cat four.txt no.sh\ncp -r tools $1\n"),
            ("s/one.txt", ""),
            ("s/sub/two.txt", ""),
            ("s/three.txt", ""),
            ("s/four.txt", ""),
            ("s/no.txt", ""),
            ("s/no/x.txt", ""),
            ("s/gtk/widgets/w", ""),
            ("s/assets/a.svg", ""),
            ("s/plain/p", ""),
            ("s/pages/p.txt", ""),
            ("s/known/k", ""),
        ],
    );
    let b = s.join("b");
    let mut got = shell_script_paths("cd ../s && ../b/g.sh out", &b);
    got.sort();
    let want = [
        "assets",
        "four.txt",
        "gtk",
        "known",
        "no.txt",
        "one.txt",
        "pages",
        "plain",
        "sub/two.txt",
        "three.txt",
        "tools/run.sh",
    ];
    assert_eq!(got, want.map(|f| s.join("s").join(f)));
    // Run in the build directory it names nothing but what it spells out.
    let mut got = shell_script_paths("sh ./g.sh out", &b);
    got.sort();
    assert_eq!(got, ["known", "three.txt"].map(|f| s.join("s").join(f)));
}

#[test]
fn a_python_script_composes_a_path_where_it_opens_it() {
    let body = "import os\nfrom pathlib import Path\n\
        HERE = Path(__file__).resolve().parent\nD = os.path.dirname(__file__)\n\
        def f(name):\n\
        \x20   open(os.path.join(os.path.dirname(__file__), 'a'))\n\
        \x20   (HERE / \"sub\" / 'b').read_text()\n\
        \x20   open(D + '/c')\n\
        \x20   Path(__file__).with_name(\"d\").open()\n\
        \x20   HERE.parents[1].joinpath('e', 'f')\n\
        \x20   open(HERE.parents[0] / 'g/h')\n\
        \x20   open(Path(HERE) / \"i/j\")\n\
        \x20   open(Path(HERE / 'k'))\n\
        \x20   x('l', D + '/m', '; D + \"/no\"')\n\
        \x20   y = [HERE.parents, D + '/n']\n\
        \x20   # open(D + '/no')\n\
        \x20   print('D + \"/no\"', ','.join(['no']), HERE / name, D)\n";
    let got = &py_computed_paths(Path::new("p/q/r/g.py"), body).0;
    for want in [
        "p/q/r/a",
        "p/q/r/sub/b",
        "p/q/r/c",
        "p/q/r/d",
        "p/e/f",
        "p/q/g/h",
        "p/q/r/i/j",
        "p/q/r/k",
        "p/q/r/m",
        "p/q/r/n",
    ] {
        assert!(got.contains(&PathBuf::from(want)), "{want}: {got:?}");
    }
    assert!(!got.iter().any(|p| p.ends_with("no")), "{got:?}");
    // A script in the directory the command runs in.
    let got = py_computed_paths(
        Path::new("g.py"),
        "D = os.path.dirname(__file__)\nx(D + '/c')\n",
    );
    assert!(got.0.contains(&PathBuf::from("c")), "{got:?}");
    let names = HashMap::from_iter([("D".to_string(), PathBuf::from("d"))]);
    assert_eq!(py_path_expressions("f(D, D + '/a')", &names), ["D + '/a'"]);
}

#[test]
fn a_directory_of_scripts_carries_the_files_they_compose() {
    let s = tree(
        "carries",
        &[
            (
                "p/g.py",
                "import os\nD = os.path.dirname(__file__)\n\
                 open(D + '/../data/a.json')\nopen(D + '/g.py')\nopen(D + '/absent')\n",
            ),
            (
                "p/h.py",
                "from os import path\nopen(path.join(path.dirname(__file__), '../data/a.json'))\n",
            ),
            (
                "p/notes.txt",
                "open(os.path.join(os.path.dirname(__file__), '../data/no'))\n",
            ),
            ("data/a.json", ""),
            ("data/no", ""),
        ],
    );
    let got = python_computed_carries(&s.join("p")).unwrap();
    assert_eq!(got, [s.join("data/a.json")]);
    assert!(python_computed_carries(&s.join("absent")).is_err());
}

#[test]
fn cmake_file_calls_name_what_they_read() {
    let text = "file(READ \"${D}/a\" X)\nfile(STRINGS b Y REGEX \"z\")\n# file(READ no X)\n\
        file(SHA256 c H)\nfile(COPY \"d\" e DESTINATION no)\nfile(WRITE no \"READ\")\n\
        file(GENERATE OUTPUT no CONTENT x)\nfile(COPY_FILE f no)\n";
    assert_eq!(cmake_file_reads(text), ["${D}/a", "b", "c", "d", "e", "f"]);
}

#[test]
fn only_a_compile_has_include_roots() {
    let roots = |c: &str| compile_search_roots(c);
    assert_eq!(
        roots("gcc -I ../s -isystem ../t -I../u -c a.c -o a.o"),
        ["../s", "../t", "../u"]
    );
    // A link, another program's `-I`, and a shell's `-c`.
    assert!(roots("gcc -I ../s a.o -o a").is_empty());
    assert!(roots("python3 gen.py -I ../s -c conf").is_empty());
    assert!(roots("sh -c 'x' -I ../s").is_empty());
}

/// A file from an earlier run at an output's place is not an input, however
/// the reader that found it spells it: carried, it gave the edge another key
/// on its second run.
#[test]
fn an_output_is_known_by_any_spelling() {
    let outs = ["gen.h", "../s/side.h"]
        .map(PathBuf::from)
        .into_iter()
        .collect();
    let ins = [
        "gen.h",
        "../b/gen.h",
        "../s/../b/gen.h",
        "./gen.h",
        "/w/b/gen.h",
        "../s/side.h",
        "../s/gen.h",
        "other.h",
        "../b/other.h",
    ]
    .map(PathBuf::from);
    assert_eq!(
        own_output_spellings(ins.iter(), &outs, Path::new("/w/b")),
        ins[..6]
    );
}

/// Measured with gas 2.46 by `reader-tool-conformance.sh`.
#[test]
fn a_compile_carries_what_its_assembler_opens() {
    assert_eq!(
        assembler_file_names(
            "x: .incbin \"a\", 4\n\t.include \"b\"\n# .include \"no\"\n/* .incbin \"no\" */\n\
             __asm__(\".text\\n.incbin \\\"c\\\"\\n\");\nfoo.include \"no\"\n.incbin FILE\n.incbin \"\n"
        ),
        ["a", "b", "c"]
    );
    // A text holding one of the two words only.
    assert_eq!(assembler_file_names(".incbin \"a\"\n"), ["a"]);
    assert_eq!(assembler_file_names(".include \"b\"\n"), ["b"]);
    let s = tree(
        "asm",
        &[
            ("s/x.S", ".include \"m.inc\"\n.incbin \"near\"\n"),
            // Read through -I although a file of the name is beside the source.
            ("s/m.inc", ".include \"wrong\"\n"),
            ("s/wrong", ""),
            ("s/near", ""),
            ("s/inc/m.inc", ".incbin \"blob\"\n.include \"m.inc\"\n"),
            ("s/more/blob", ""),
        ],
    );
    let read = |c: &str| assembler_referenced_paths(c, &s.join("b"));
    assert_eq!(
        read("gcc -I ../s/inc -Wa,-I../s/more -c ../s/x.S -o x.o"),
        ["../s/inc/m.inc", "../s/more/blob"]
    );
    assert!(read("gcc -I ../s/inc x.o -o x").is_empty());
    // gcc hands `as` each word between the commas, and another command may
    // stand on either side.
    assert_eq!(
        read("gcc -Wa,--gdwarf-4,-I,../s/inc,-I,../s/more -c ../s/x.S -o x.o && touch x.stamp"),
        ["../s/inc/m.inc", "../s/more/blob"]
    );
    assert_eq!(
        assembler_referenced_paths(
            "cd ../s && gcc -Iinc -Wa,-Imore -c x.S -o x.o",
            &s.join("s")
        ),
        ["m.inc", "near", "wrong"]
    );
}

/// Passing over an input with no output's name leaves out none that is an
/// output, over every path of up to six characters.
#[test]
fn an_own_output_is_known_under_every_spelling() {
    let mut paths = vec![String::new()];
    let mut from = 0;
    for _ in 0..6 {
        let end = paths.len();
        for i in from..end {
            for c in ["/", ".", "a", "b"] {
                paths.push(format!("{}{c}", paths[i]));
            }
        }
        from = end;
    }
    let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    for build_dir in ["/a", "/a/b"].map(Path::new) {
        for outs in [&["a"][..], &["a/b", "b"], &["../a", "a/.."], &[]] {
            let outs: rustc_hash::FxHashSet<PathBuf> = outs.iter().map(PathBuf::from).collect();
            let is_own = |p: &&PathBuf| {
                outs.contains(*p)
                    || in_build_dir(&build_dir.join(p), build_dir)
                        .is_some_and(|p| outs.contains(&p))
            };
            let all: Vec<PathBuf> = paths.iter().filter(is_own).cloned().collect();
            assert_eq!(all.is_empty(), outs.is_empty());
            assert_eq!(own_output_spellings(paths.iter(), &outs, build_dir), all);
        }
    }
}

/// Only what the script names from the command's directory, and only sources:
/// a file of the build directory has its own rules.
#[test]
fn a_python_script_names_files_from_the_commands_directory() {
    let d = Scratch::new(format!("nn-py-cwd-{}", std::process::id()));
    let (s, b) = (d.join("s"), d.join("b"));
    std::fs::create_dir_all(s.join("data")).unwrap();
    std::fs::create_dir_all(&b).unwrap();
    for name in ["s/data/one.txt", "s/two.txt", "s/no.txt", "b/made.txt"] {
        std::fs::write(d.join(name), "").unwrap();
    }
    let text = "open('data/one.txt')\n# open('no.txt')\nopen(\"./two.txt\")\n\
                open('../b/made.txt'), 'data', 'gone.txt', 'g.py'\n";
    std::fs::write(s.join("g.py"), text).unwrap();
    let cmd = "cd ../s && /nix/store/x/bin/python3.13 g.py ../b/o";
    let want = [s.join("data/one.txt"), s.join("two.txt")];
    assert_eq!(*python_cwd_files(cmd, &b), want);
    assert!(python_cwd_files("python3 ../s/g.py o", &b).is_empty());
    assert!(python_cwd_files("cd ../s && cat g.py", &b).is_empty());
}
