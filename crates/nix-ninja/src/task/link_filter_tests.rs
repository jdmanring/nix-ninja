use super::{is_pure_link, link_filter_drops, SearchedText};
use std::path::Path;

const GN_LINK: &str = "python3 \"../../build/toolchain/gcc_link_wrapper.py\" \
         --output=\"./v8_context_snapshot_generator\" -- clang++ -pie \
         -o \"./v8_context_snapshot_generator\" @\"./v8_context_snapshot_generator.rsp\"";
const GN_ALINK: &str =
    "rm -f obj/hid/libhid.a && \"ar\" -T -r -c -s -D obj/hid/libhid.a @\"obj/hid/libhid.a.rsp\"";

fn pure(cmd: &str, out: &str, ins: &[&str]) -> bool {
    is_pure_link(Some(cmd), [out].into_iter(), ins.iter().copied())
}

#[test]
fn a_versioned_or_prefixed_linker_is_recognised_and_only_in_program_position() {
    for cmd in [
        "gcc-16 a.o -o app",
        "clang-22.1.8 a.o -o app",
        "x86_64-unknown-linux-gnu-gcc-16 a.o -o app",
        "/nix/store/x-gcc-wrapper/bin/x86_64-unknown-linux-musl-gcc -O2 a.o -o app",
        "env CC=gcc gcc-16 a.o -o app",
        "ccache g++-16 a.o -o app",
        "ld.lld -o app a.o",
        "ar-16 rcs libx.a a.o",
    ] {
        assert!(pure(cmd, "app", &["a.o"]), "{cmd}");
    }
    // a file or operand that merely carries a tool's name is not the tool
    assert!(!pure("python3 gen.py --out app gen/cc", "app", &["gen.py"]));
    assert!(!pure("python3 build/ar -o app a.o", "app", &["a.o"]));
    // a tool after a wrapper's `--` is the linker the wrapper runs,
    // only as a bare or absolute name; a relative operand there is a file
    assert!(pure(
            "python3 ../../build/toolchain/gcc_link_wrapper.py --output=./x -- clang++-22 -pie -o ./x @./x.rsp",
            "x",
            &["obj/a.o"]
        ));
    assert!(!pure(
        "python3 ../../build/toolchain/gcc_link_wrapper.py --output=./x -- gen/cc -o ./x",
        "x",
        &["obj/a.o"]
    ));
    // a wrapper that names no tool: its inputs stay (safe side)
    assert!(!pure(
        "python3 build/wrapper.py --output=./x a.o",
        "x",
        &["a.o"]
    ));
    assert!(!pure("sh -c 'gcc -o x a.o'", "x", &["a.o"]));
    // a language forced on stdin, or a bare `-`, can include a header
    assert!(!pure("gcc -x c - a.o -o app", "app", &["a.o"]));
    assert!(!pure("gcc -xc - a.o -o app", "app", &["a.o"]));
    assert!(!pure("gcc -x c a.o -o app", "app", &["a.o"]));
    assert!(!pure("gcc - -o app", "app", &["a.o"]));
    // the glued `-x` form without a bare `-` (stdin named a path)
    assert!(!pure("gcc -xc /dev/stdin -o app", "app", &[]));
    // a tool name as an argument of another program is not the program
    assert!(!pure("cp gcc app", "app", &[]));
    assert!(!pure("install -m 755 cc app", "app", &[]));
}

#[test]
fn gn_and_cmake_links_and_archives_are_pure_links() {
    assert!(pure(GN_LINK, "v8_context_snapshot_generator", &["obj/a.o"]));
    assert!(pure(GN_ALINK, "obj/hid/libhid.a", &["obj/hid/hid.o"]));
    assert!(pure(
        ": && /nix/store/x-gcc-wrapper/bin/g++ -O2 CMakeFiles/x.dir/a.o -o x -lz && :",
        "x",
        &["CMakeFiles/x.dir/a.o"]
    ));
    assert!(pure("gcc -shared -o libx.so.1 a.o", "libx.so.1", &["a.o"]));
    // CMake's link depfile is not a source
    assert!(pure(
        "g++ a.o -o x -Wl,--dependency-file=CMakeFiles/x.dir/link.d",
        "x",
        &["a.o"]
    ));
}

#[test]
fn an_edge_that_compiles_or_names_no_linker_is_not_a_pure_link() {
    // compile and link in one step: reads headers
    assert!(!pure(
        "cc ../src/tool.c -o tool",
        "tool",
        &["../src/tool.c"]
    ));
    // the source rides the command line only (written into the rule)
    assert!(!pure("cc ../src/tool.c -o tool", "tool", &[]));
    // the source rides the explicit inputs only (`$in` in an rspfile)
    assert!(!pure("cc @tool.rsp -o tool", "tool", &["../src/tool.c"]));
    assert!(!pure("gfortran prog.f90 -o prog", "prog", &["prog.f90"]));
    // a generator with an extensionless output
    assert!(!pure(
        "python3 gen.py --out gen/foo",
        "gen/foo",
        &["gen.py"]
    ));
    // a preprocessor run whose output has no dot
    assert!(!pure("gcc -E -P -o defs.out x", "defs.out", &[]));
    assert!(!pure("gcc -E -P -o defs x", "defs", &[]));
    // a compile
    assert!(!pure("gcc -c a.c -o a.o", "a.o", &["a.c"]));
    // unparseable, and no command at all
    assert!(!pure("gcc -o x 'a.o", "x", &[]));
    assert!(!is_pure_link(None, ["x"].into_iter(), std::iter::empty()));
}

/// Whether `line` holds a name, asked as the driver asks it.
fn on(line: &str) -> impl FnOnce(&str) -> bool + '_ {
    |name| SearchedText::new(line).holds(name)
}

/// The runs only spare a search: what a line holds is what `contains` says,
/// for every piece of it, short ones included, and for names it lacks.
#[test]
fn a_searched_text_holds_what_it_contains() {
    let line = "g++ -o app obj/a.o ../gen/a.hpp @app.rsp -Wl,--map=é.h";
    let text = SearchedText::new(line);
    let ends: Vec<usize> = (0..=line.len())
        .filter(|&i| line.is_char_boundary(i))
        .collect();
    for (n, &from) in ends.iter().enumerate() {
        for &to in &ends[n..] {
            assert!(text.holds(&line[from..to]), "{:?}", &line[from..to]);
        }
    }
    // The second is made of runs the line has.
    for name in ["b.hpp", "obj/a.obj/a.o", "a.h ", "zz", "é.hpp"] {
        assert_eq!(text.holds(name), line.contains(name), "{name}");
        assert!(!text.holds(name), "{name}");
    }
    assert!(!SearchedText::new("").holds("a.h"));
}

#[test]
fn a_link_drops_phony_headers_and_sources_and_keeps_what_a_linker_opens() {
    let d = |p: &str| link_filter_drops(true, false, Path::new(p), on(GN_LINK));
    assert!(d("gen/v8/builtins.h"));
    assert!(d("gen/v8/torque-generated/x.cc"));
    assert!(d("gen/x.hpp"));
    for kept in [
        "obj/v8/a.o",
        "obj/libv8_base.a",
        "libz.so",
        "libz.so.1",
        "gen/x.map",
        "gen/x.lds",
        "gen/x.ver",
        "gen/x.def",
        "gen/x.inc",
        "CMakeFiles/x.dir/link.d",
        "gen/blob.bin",
        "gen/noext",
    ] {
        assert!(!d(kept), "{kept} must stay");
    }
}

#[test]
fn a_declared_named_or_unexpanded_header_stays() {
    let h = Path::new("gen/x.h");
    assert!(!link_filter_drops(true, true, h, on(GN_LINK)), "declared");
    assert!(
        !link_filter_drops(false, false, h, on(GN_LINK)),
        "not via a phony"
    );
    assert!(
        !link_filter_drops(
            true,
            false,
            h,
            on("gcc -o app a.o -Wl,--version-script=gen/x.h")
        ),
        "named on the line"
    );
}
