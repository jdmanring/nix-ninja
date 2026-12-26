//! COMPILE-INPUT NARROWING (`NIX_NINJA_NARROW_COMPILE_INPUTS`), through the
//! walk the driver runs. A compile keeps every non-header input and only
//! the headers a walk rooted at its translation unit reaches; a producer
//! leaves `drv.inputs` only when no kept entry still names it; every doubt
//! keeps the derivation whole.

use harmonia_store_derivation::derivation::Derivation;
use harmonia_store_derivation::derived_path::SingleDerivedPath;
use harmonia_store_path::StoreDir;
use nix_ninja::narrow::{
    compile_unit, include_dirs_in, include_spellings, narrow_compile, unmodelled_directive, Held,
    DROPPED_INPUTS, KEPT_WHOLE, NARROWED_TASKS, SAME_NAME_KEPT, WRAPPER_COPIES,
};
use nix_ninja_task::derived_file::DerivedFile;
use rustc_hash::FxHashMap as HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

/// The walk resolves relative spellings against the process cwd, as the
/// driver's does from the build dir; every test here changes it.
static CWD_LOCK: Mutex<()> = Mutex::new(());

#[test]
fn the_unit_is_the_one_source_operand() {
    let gn =
        "../../buildtools/clang++ -MMD -MF obj/x.o.d -Igen -I../.. -c ../../base/x.cc -o obj/x.o";
    assert_eq!(compile_unit(gn), Some(PathBuf::from("../../base/x.cc")));
    assert_eq!(
        compile_unit("gcc -o x.o -c x.c -MT x.o"),
        Some(PathBuf::from("x.c"))
    );
    // A separated `-include` is a root of the walk, not a refusal.
    assert_eq!(
        compile_unit("gcc -include pre.h -Winvalid-pch -c x.c -o x.o"),
        Some(PathBuf::from("x.c"))
    );
    // `-c` read by the walk that skips flag values: a `-c` that is a value
    // is neither the compile flag nor proof of a compile.
    assert_eq!(
        compile_unit("clang -Xclang -c -c x.c -o x.o"),
        Some(PathBuf::from("x.c"))
    );
    for whole in [
        "clang -Xclang -c x.c -o x",                       // only -c is a value
        "gcc -I. x.c -o x",                                // a link: no -c
        "gcc -include-pch p.pch -c x.c -o x.o",            // precompiled header
        "gcc -c a.c b.c",                                  // two units
        "gcc @args.rsp -c x.c -o x.o",                     // operands hidden in a file
        "gcc -imacros m.h -c x.c -o x.o",                  // macros forced, separated
        "cd sub && gcc -c x.c -o x.o",                     // a chained command
        "gcc -x c -c conftest -o conftest.o",              // no recognized unit
        "gcc -c x.c -o x.o;rm x.o",                        // operator glued to a word
        "gcc -c x.c -o x.o 2>log",                         // a redirection
        "gcc -Wp,-include,pre.h -c x.c -o x.o",            // forced through -Wp
        "gcc --include=pre.h -c x.c -o x.o",               // the long spelling
        "clang -Xclang -include-pch -Xclang p.pch -c x.c", // behind -Xclang
        "gcc -dumpbase u.c -x c -c conftest -o c.o",       // a source-shaped flag value
        "g++ -fmodules-ts -c m.cc -o m.o",                 // a module compile
        "clang++ -fmodule-file=m.pcm -c u.cc",             // a prebuilt module
        "clang++ -fimplicit-modules -c u.cc -o u.o",       // implicit modules
        "clang++ -fcxx-modules -c u.cc -o u.o",            // Objective-C++ modules
        "g++ -x c++-module -c u.cc -o u.o",                // a module unit by -x
        "clang++ --precompile -c u.cc -o u.o",             // an interface build
        "gcc -c x.m -o x.o",                               // Objective-C
        "gcc -wrapper w.c -c - -o x.o",                    // stdin unit, unknown value flag
    ] {
        assert_eq!(compile_unit(whole), None, "{whole}");
    }
}

struct Fixture {
    root: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn write(p: &Path, body: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, body).unwrap();
}

fn opaque(store_dir: &StoreDir, path: &str, bp: &str) -> DerivedFile {
    DerivedFile {
        derived_path: SingleDerivedPath::Opaque(store_dir.parse(path).unwrap()),
        build_path: PathBuf::from(bp),
        rel_path: None,
    }
}

fn built(store_dir: &StoreDir, drv: &str, bp: &str, rel: &str) -> DerivedFile {
    DerivedFile {
        derived_path: SingleDerivedPath::Built {
            drv_path: Arc::new(SingleDerivedPath::Opaque(store_dir.parse(drv).unwrap())),
            output: "out".parse().unwrap(),
        },
        build_path: PathBuf::from(bp),
        rel_path: Some(PathBuf::from(rel)),
    }
}

/// The outer derivation's own output, in the fixture's store.
const OUTER: &str = "0000000000000000000000000000000a-outer";

/// `unit.cc` includes `a.h` (on disk) and `gen/g.h` (a Built input, read
/// through the realised view). Carried but unread: `unread.h` on disk,
/// `gen/unread_gen.h` from the SAME producer output as `gen/g.h`, and
/// `gen/q.h` from a producer nothing kept names. `data.pak` is unread and
/// not a header. Every build path sits under `n/`: the scanner's memos are
/// process-global and keyed by spelling, so two fixtures sharing a relative
/// name (`unit.cc`) would read each other's files across a cwd change.
/// Returns the derivation, the view and the inputs.
fn setup(
    root: &Path,
    n: &str,
    unit_body: &str,
) -> (Derivation, HashMap<PathBuf, PathBuf>, Vec<DerivedFile>) {
    let bd = root.join("build").join(n);
    let real = root.join("real");
    write(&bd.join("unit.cc"), unit_body);
    write(&bd.join("a.h"), "int a;\n");
    write(&bd.join("unread.h"), "int u;\n");
    write(&bd.join("data.pak"), "pak\n");
    write(&real.join("g.h"), "int g;\n");
    write(&real.join("unread_gen.h"), "int ug;\n");
    write(&real.join("q.h"), "int q;\n");
    let view: HashMap<PathBuf, PathBuf> = [
        ("gen/g.h", "g.h"),
        ("gen/unread_gen.h", "unread_gen.h"),
        ("gen/q.h", "q.h"),
    ]
    .into_iter()
    .map(|(k, v)| (Path::new(n).join(k), real.join(v)))
    .collect();

    let sd = store_dir(root);
    let st = sd.to_path().display().to_string();
    let p = &format!("{st}/00000000000000000000000000000001-gen.drv");
    let q = &format!("{st}/00000000000000000000000000000002-q.drv");
    let inputs = vec![
        opaque(
            &sd,
            &format!("{st}/00000000000000000000000000000003-unit.cc"),
            &format!("{n}/unit.cc"),
        ),
        opaque(
            &sd,
            &format!("{st}/00000000000000000000000000000004-a.h"),
            &format!("{n}/a.h"),
        ),
        opaque(
            &sd,
            &format!("{st}/00000000000000000000000000000005-unread.h"),
            &format!("{n}/unread.h"),
        ),
        opaque(
            &sd,
            &format!("{st}/00000000000000000000000000000006-data.pak"),
            &format!("{n}/data.pak"),
        ),
        built(&sd, p, &format!("{n}/gen/g.h"), "g.h"),
        built(&sd, p, &format!("{n}/gen/unread_gen.h"), "unread_gen.h"),
        built(&sd, q, &format!("{n}/gen/q.h"), "q.h"),
        // Uploaded from the outer derivation's own output and staged.
        opaque(
            &sd,
            &format!("{st}/00000000000000000000000000000007-s.h"),
            ".nn-outer/inc/s.h",
        ),
        opaque(
            &sd,
            &format!("{st}/00000000000000000000000000000008-t.h"),
            ".nn-outer/inc/t.h",
        ),
    ];
    let mut drv = Derivation::new(
        "ninja-build".parse().unwrap(),
        b"x86_64-linux"[..].into(),
        b"/nn-task/bin/nix-ninja-task"[..].into(),
    );
    let mut enc: Vec<String> = inputs.iter().map(|i| i.to_encoded(&sd)).collect();
    enc.sort();
    drv.env.insert(
        b"NIX_NINJA_INPUTS"[..].into(),
        enc.join("\n").into_bytes().into(),
    );
    for i in &inputs {
        drv.inputs.insert(i.derived_path.clone());
    }
    (drv, view, inputs)
}

/// A store of the fixture's own, so a test can put a header in it.
fn store_dir(root: &Path) -> StoreDir {
    StoreDir::new(root.join("store")).unwrap()
}

fn carried(drv: &Derivation) -> Vec<String> {
    let raw = std::str::from_utf8(drv.env.get(&b"NIX_NINJA_INPUTS"[..]).unwrap()).unwrap();
    let mut bps: Vec<String> = raw
        .lines()
        .map(|e| {
            let bp = e.split(':').nth(1).unwrap();
            bp.split_once('/').map_or(bp, |(_, rest)| rest).to_string()
        })
        .collect();
    bps.sort();
    bps
}

fn run(name: &str, unit_body: &str, cmd: &str) -> (Derivation, Derivation, Vec<DerivedFile>) {
    run_with(name, unit_body, cmd, |_| {}, &[])
}

/// `prep` edits the fixture (its root) before the walk; `also_keep` is what
/// discovery added in the same call.
fn run_with(
    name: &str,
    unit_body: &str,
    cmd: &str,
    prep: impl Fn(&Path),
    also_keep: &[&str],
) -> (Derivation, Derivation, Vec<DerivedFile>) {
    let _ = std::fs::remove_dir_all(fixture_root(name));
    run_at(name, unit_body, cmd, prep, also_keep, false)
}

/// `run_with` over the tree a call with `keep` left, so a file neither
/// `setup` nor `prep` writes is the same file in both compiles.
fn run_again(
    name: &str,
    unit_body: &str,
    cmd: &str,
    prep: impl Fn(&Path),
    also_keep: &[&str],
) -> (Derivation, Derivation, Vec<DerivedFile>) {
    run_at(name, unit_body, cmd, prep, also_keep, false)
}

fn fixture_root(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("nn-narrow-{name}-{}", std::process::id()))
}

/// One compile in the tree of `name`, which is left on disk where `keep`.
fn run_at(
    name: &str,
    unit_body: &str,
    cmd: &str,
    prep: impl Fn(&Path),
    also_keep: &[&str],
    keep: bool,
) -> (Derivation, Derivation, Vec<DerivedFile>) {
    let _cwd = CWD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // The compiler wrapper's flags are read once for the process, so they
    // are set before every compile here; one test reads their effect.
    std::env::set_var(
        "NIX_CFLAGS_COMPILE_nn_narrow_test",
        format!(
            "-DWRAPPED_HAS=WRAPPED_GTH -isystem {} -isystem {}",
            wrapper_dirs()[0].display(),
            wrapper_dirs()[1].display()
        ),
    );
    let root = fixture_root(name);
    let fx = Fixture { root: root.clone() };
    let (drv, view, inputs) = setup(&fx.root, name, unit_body);
    prep(&fx.root);
    let also: Vec<PathBuf> = also_keep.iter().map(|b| Path::new(name).join(b)).collect();
    let before = drv.clone();
    let mut after = drv;
    let bd = fx.root.join("build");
    let back = std::env::current_dir().unwrap();
    std::env::set_current_dir(&bd).unwrap();
    let sd = store_dir(&fx.root);
    narrow_compile(
        &mut after,
        &cmd.replace("{n}", name)
            .replace("{bd}", &bd.display().to_string())
            .replace("{st}", &sd.to_path().display().to_string()),
        &bd,
        &sd,
        view,
        &also,
        &[format!("{}/{OUTER}", sd.to_path().display())],
    );
    std::env::set_current_dir(back).unwrap();
    if keep {
        std::mem::forget(fx);
    }
    (before, after, inputs)
}

/// The subject, with every clause of the rule exercised in one call.
#[test]
fn a_compile_keeps_only_the_headers_its_unit_reaches() {
    let narrowed = NARROWED_TASKS.load(Ordering::Relaxed);
    let dropped = DROPPED_INPUTS.load(Ordering::Relaxed);
    let (_, drv, inputs) = run(
        "subject",
        "#include \"a.h\"\n#include <gen/g.h>\nint main(){return a+g;}\n",
        "g++ -I{n} -c {n}/unit.cc -o {n}/unit.o",
    );
    assert_eq!(
        carried(&drv),
        vec!["a.h", "data.pak", "gen/g.h", "unit.cc"],
        "reached headers, the unit and the non-header input stay; nothing unread that is header shaped"
    );
    let named = |bp: &str| {
        let i = inputs
            .iter()
            .find(|i| i.build_path == Path::new("subject").join(bp))
            .unwrap();
        drv.inputs.contains(&i.derived_path)
    };
    assert!(named("a.h") && named("data.pak") && named("unit.cc"));
    assert!(
        named("gen/g.h"),
        "the producer output g.h comes from stays though its sibling unread_gen.h was dropped"
    );
    assert!(
        !named("unread.h"),
        "an upload only a dropped entry named leaves drv.inputs"
    );
    assert!(
        !named("gen/q.h"),
        "a producer only a dropped entry named leaves drv.inputs"
    );
    assert!(NARROWED_TASKS.load(Ordering::Relaxed) > narrowed);
    assert!(
        DROPPED_INPUTS.load(Ordering::Relaxed) >= dropped + 3,
        "three header entries dropped: unread.h, gen/unread_gen.h, gen/q.h"
    );
}

/// THE CONTROLS: a forced header spelled glued (only the separated form is
/// a walk root) and an incomplete walk (an include the scanner cannot
/// expand) both keep the derivation byte for byte.
#[test]
fn every_doubt_keeps_the_derivation_whole() {
    for (name, body, cmd) in [
        (
            "forced",
            "#include \"a.h\"\nint main(){return a;}\n",
            "g++ -I{n} -include{n}/a.h -c {n}/unit.cc -o {n}/unit.o",
        ),
        (
            "incomplete",
            "#include \"a.h\"\n#include HIDDEN\nint main(){return a;}\n",
            "g++ -I{n} -c {n}/unit.cc -o {n}/unit.o",
        ),
    ] {
        let whole = KEPT_WHOLE.load(Ordering::Relaxed);
        let (before, after, _) = run(name, body, cmd);
        assert_eq!(before, after, "{name}: the derivation must be untouched");
        assert!(
            KEPT_WHOLE.load(Ordering::Relaxed) > whole,
            "{name}: counted as kept whole"
        );
    }
}

/// WHAT DISCOVERY ADDED STAYS, though the walk cannot reach it: its uploads
/// include headers staged where the walk does not look.
#[test]
fn a_header_discovery_added_is_never_dropped() {
    let (_, drv, _) = run_with(
        "alsokeep",
        "#include \"a.h\"\nint main(){return a;}\n",
        "g++ -I{n} -c {n}/unit.cc -o {n}/unit.o",
        |_| {},
        &["unread.h"],
    );
    assert_eq!(
        carried(&drv),
        vec!["a.h", "data.pak", "unit.cc", "unread.h"]
    );
}

/// A GENERATED HEADER WHOSE FIRST LINE OPENS WITH A BYTE ORDER MARK. The
/// core walk does not read that line; the driver's second pass does, and it
/// reads a generated file only through the view passed as `declared`.
/// Without it `gen/q.h`, named only on that line, would be dropped.
#[test]
fn an_include_on_a_marked_first_line_of_a_generated_header_is_kept() {
    let (_, drv, _) = run_with(
        "bom",
        "#include <gen/g.h>\nint main(){return g;}\n",
        "g++ -I{n} -c {n}/unit.cc -o {n}/unit.o",
        |root| {
            let mut body = b"\xEF\xBB\xBF#include \"q.h\"\n".to_vec();
            body.extend_from_slice(b"int g;\n");
            std::fs::write(root.join("real/g.h"), body).unwrap();
        },
        &[],
    );
    assert_eq!(
        carried(&drv),
        vec!["data.pak", "gen/g.h", "gen/q.h", "unit.cc"]
    );
}

/// ONE FILE, TWO SPELLINGS. A header outside the build dir is carried under
/// a relative build path (`../../src/s.h`), while a walk through an
/// ABSOLUTE `-I` (CMake's form for source include dirs) reports it
/// absolute. Both must name one file, or a header the compile reads is
/// dropped.
#[test]
fn a_header_outside_the_build_dir_matches_in_either_spelling() {
    use nix_ninja::narrow::narrow_to_reached;
    let sd = StoreDir::new(Path::new("/nix/store")).unwrap();
    let bd = Path::new("/build/source/build/sub");
    let mut drv = Derivation::new(
        "ninja-build".parse().unwrap(),
        b"x86_64-linux"[..].into(),
        b"/nn-task/bin/nix-ninja-task"[..].into(),
    );
    let s = opaque(
        &sd,
        "/nix/store/00000000000000000000000000000007-s.h",
        "../../src/s.h",
    );
    let t = opaque(
        &sd,
        "/nix/store/00000000000000000000000000000008-t.h",
        "../../src/t.h",
    );
    drv.env.insert(
        b"NIX_NINJA_INPUTS"[..].into(),
        format!("{}\n{}", s.to_encoded(&sd), t.to_encoded(&sd))
            .into_bytes()
            .into(),
    );
    drv.inputs.insert(s.derived_path.clone());
    drv.inputs.insert(t.derived_path.clone());
    let reached = vec![PathBuf::from("/build/source/src/s.h")];
    let n = narrow_to_reached(&mut drv, &sd, bd, &reached, &[]);
    let raw = std::str::from_utf8(drv.env.get(&b"NIX_NINJA_INPUTS"[..]).unwrap()).unwrap();
    assert!(
        raw.contains(":../../src/s.h:"),
        "the read header stays: {raw}"
    );
    assert!(
        !raw.contains(":../../src/t.h:"),
        "the unread one goes: {raw}"
    );
    assert_eq!(n, Ok(1));
    assert!(
        drv.inputs.contains(&s.derived_path),
        "the read header's upload stays an input"
    );
    assert!(
        !drv.inputs.contains(&t.derived_path),
        "the dropped one's upload leaves"
    );
}

/// THE DIRECTIVES THE WALK DOES NOT MODEL, and the plain forms it does.
#[test]
fn unmodelled_directives_are_recognised() {
    for yes in [
        &b"#include_next <foo.h>\n"[..],
        b"  #  include_next \"foo.h\"\n",
        b"#import \"used.h\"\n",
        b"#include HEADER\n",
        b"#define H \"a.h\"\n#include H\n",
        b"#embed DATA\n",
        b"#if __has_include(GEN_FEATURE_H)\n#endif\n",
        b"#if my__has_include(<x.h>)\n#endif\n",
        b"#if __has_include(<x.h\n#endif\n",
        b"const char *w = \"__has_include\";\n",
        b"g(\"a\\\"//b\"); int v = __has_include(Z);\n",
        b"const char *u = \"http://x\"; /* __has_include */\n",
        b"char q = '/'; // __has_include\n",
        b"/* a // b */ int v = __has_include(V);\n",
        b"#if __has_include(\"sub/../x.h\")\n#endif\n",
        b"#if __has_include(\"/abs/x.h\")\n#endif\n",
        b"int x; /* __has_include\n",
        b"#include <a/*b.h>\n#if __has_include(X)\n#endif /* c */\n",
        b"export module m;\n",
        b"import std;\n",
        b"module;\n",
        b"module m.sub;\n",
        b"module :private;\n",
        b"module /* c */ m;\n",
        b"module ;\n",
        b"import<vector>;\n",
        b"import \"h.h\";\n",
        b"\xEF\xBB\xBF#include_next <foo.h>\n",
        b"#\\\ninclude \"a.h\"\n",
        b"#inc\\\nlude \"a.h\"\n",
        b"\xEF\xBB\xBF#inc\\\nlude \"a.h\"\n",
        b"#include \\\n \"a.h\"\n",
        b"#include \\\r\n \"a.h\"\n",
        b"#if __has_\\\ninclude(X_H)\n#endif\n",
        b"/* c */ #include \"a.h\"\n",
        b"#/* c */include \"a.h\"\n",
        b"/* a\n */ #include \"a.h\"\n",
        b"%:include_next <foo.h>\n",
        b"%:include MACRO\n",
        b"/* c */ %:include \"a.h\"\n",
        b"%:include \\\n \"a.h\"\n",
        b"??=include \"a.h\"\n",
        b"#include ??/\n \"a.h\"\n",
    ] {
        assert!(
            unmodelled_directive(yes),
            "{}",
            String::from_utf8_lossy(yes)
        );
    }
    for no in [
        &b"#include \"a.h\"\n#include <b.h>\n"[..],
        b"# include <c.h>\n#embed \"blob.bin\"\n",
        b"int imported = 1; /* import later */\n",
        b"#define H \"a.h\"\n",
        b"/* Copyright line */\n#include \"a.h\"\n",
        b"#define LONG(x) \\\n  ((x) + 1)\n#if A && \\\n B\n#endif\n",
        b"int important; // import is a word\n",
        b"%:include \"a.h\"\n%: include <b.h>\n",
        b"int r = a % b; // %: in a comment\n",
        b"    module = SECMOD_LoadModule(spec, NULL, PR_TRUE);\n",
        b"module\n  = next;\nmodule ->x = 1;\n",
        b"#if __has_include(\"gen_feature.h\")\n#endif\n",
        b"#if __has_\\\ninclude(<x.h>)\n#endif\n",
        b"#if __has_include_next( <x.h> )\n#endif\n",
        b"#ifndef __has_include\n#define __has_include(x) 0\n#endif\n",
        b"#if defined(__has_include) && __has_include(<sys/auxv.h>)\n#endif\n",
        b"#if defined __has_include\n#endif\n#ifdef __has_include\n#endif\n",
        b"int x; // probes with __has_include where it can\n",
        b"#endif  // __has_include\n#endif /* __has_include(<any>) && x */\n",
        b"auto r = R\"(x)\"; // __has_include\n",
        b"f(\"a\", \"b\"); // __has_include in a comment after strings\n",
        b"f(\"a\\\"b\"); // __has_include after a string with a quote in it\n",
        // A definition asks nothing where it stands; its uses do, and they
        // are read across files (`a_macro_that_asks_in_its_own_way...`).
        b"#define HAS(x) __has_include(x)\n#define HAS2 also __has_include\n",
        b"#ifdef __has_include\n#define GT_HAS __has_include  // as gtest\n#else\n\
#define GT_HAS(...) 0\n#endif\n#if GT_HAS(<version>)\n#endif\n",
    ] {
        assert!(!unmodelled_directive(no), "{}", String::from_utf8_lossy(no));
    }
}

/// `#include_next` THROUGH THE REAL CALL: a tree header that uses it keeps
/// the derivation whole.
#[test]
fn a_compile_reaching_include_next_is_kept_whole() {
    let whole = KEPT_WHOLE.load(Ordering::Relaxed);
    let (before, after, _) = run_with(
        "next",
        "#include \"a.h\"\nint main(){return a;}\n",
        "g++ -I{n} -c {n}/unit.cc -o {n}/unit.o",
        |root| {
            std::fs::write(root.join("build/next/a.h"), "#include_next <a.h>\n").unwrap();
        },
        &[],
    );
    assert_eq!(before, after);
    assert!(KEPT_WHOLE.load(Ordering::Relaxed) > whole);
}

/// A MACRO INCLUDE THE WALK HAS AN ANSWER FOR does not keep a compile whole.
/// qemu's `osdep.h` has `#include CONFIG_TARGET` in a branch only a
/// per-target compile takes, and every compile reaches it: 705 of 705 were
/// kept whole. Resolved through the command line the file it names stays;
/// in a branch not taken nothing is added.
#[test]
fn a_macro_include_the_walk_settled_still_narrows() {
    let unit = "#include \"a.h\"\nint main(){return a;}\n";
    let header = |body: &'static str| {
        move |root: &Path, n: &str| write(&root.join("build").join(n).join("a.h"), body)
    };
    let guarded = "#ifdef PER_TARGET\n#include CFG_H /* generated */\n#endif\nint a;\n";
    let (_, drv, _) = run_with(
        "macrodef",
        unit,
        "g++ -I{n} -DPER_TARGET -DCFG_H='\"gen/g.h\"' -c {n}/unit.cc -o {n}/unit.o",
        |root| header(guarded)(root, "macrodef"),
        &[],
    );
    assert_eq!(
        carried(&drv),
        vec!["a.h", "data.pak", "gen/g.h", "unit.cc"],
        "the header the command line's define names is reached and stays"
    );
    let (_, drv, _) = run_with(
        "macrodead",
        unit,
        "g++ -I{n} -c {n}/unit.cc -o {n}/unit.o",
        |root| header(guarded)(root, "macrodead"),
        &[],
    );
    assert_eq!(carried(&drv), vec!["a.h", "data.pak", "unit.cc"]);

    // A value naming a carried header the walk did not reach: that header
    // is kept, whichever way the compiler finds it.
    let (_, drv, _) = run_with(
        "macroelsewhere",
        unit,
        "g++ -I{n} -DCFG_H='\"unread_gen.h\"' -c {n}/unit.cc -o {n}/unit.o",
        |root| header("#include CFG_H\nint a;\n")(root, "macroelsewhere"),
        &[],
    );
    assert_eq!(
        carried(&drv),
        vec!["a.h", "data.pak", "gen/unread_gen.h", "unit.cc"]
    );

    // THE CONTROLS, each kept whole: an arm that is not a quoted path and
    // the macro named by a flag the walk does not read.
    for (name, body, flags) in [
        (
            "macroangle",
            "#ifdef X\n#define CFG_H \"gen/g.h\"\n#else\n#define CFG_H <gen/q.h>\n#endif\n#include CFG_H\nint a;\n",
            "",
        ),
        (
            "macroundef",
            "#include CFG_H\nint a;\n",
            "-DCFG_H='\"gen/g.h\"' -UCFG_H",
        ),
    ] {
        let whole = KEPT_WHOLE.load(Ordering::Relaxed);
        let (before, after, _) = run_with(
            name,
            unit,
            &format!("g++ -I{{n}} {flags} -c {{n}}/unit.cc -o {{n}}/unit.o"),
            |root| header(body)(root, name),
            &[],
        );
        assert_eq!(before, after, "{name}: the derivation must be untouched");
        assert!(KEPT_WHOLE.load(Ordering::Relaxed) > whole, "{name}");
    }
}

/// AN ABSOLUTE `-I` ONTO THE BUILD DIR, as CMake writes it, with the
/// generated header known to the view by its relative build path: the walk
/// must still read it, or it reports itself complete without it.
#[test]
fn an_absolute_include_dir_reaches_a_generated_header() {
    let (_, drv, _) = run(
        "absinc",
        "#include \"a.h\"\n#include <gen/g.h>\nint main(){return a+g;}\n",
        "g++ -I{bd}/absinc -c absinc/unit.cc -o absinc/unit.o",
    );
    assert_eq!(carried(&drv), vec!["a.h", "data.pak", "gen/g.h", "unit.cc"]);
}

/// THE SPELLINGS A REACHED FILE WRITES: every include form, continued lines
/// joined, leading `.` and `..` dropped.
#[test]
fn include_spellings_reads_every_include_form() {
    let text = b"#include \"../gen/a.h\"\n#include_next <b.h>\n#import \"c.h\"\n\
#embed <d.bin>\n#  include \\\n \"./e.h\"\n#define F \"f.h\"\n\
#if __has_include(<../g/h.h>) || __has_include_next(\"i.h\")\n#endif\n\
#if '//' == 12079 && __has_include(\"k.h\")\n#endif\n\
/* a // b */ int v = __has_include(\"m.h\");\n\
#if __has_include(<o//n.h>) && __has_include(\"n.h\")\n#endif\n\
%:include \"p.h\"\n";
    let mut got = include_spellings(text);
    got.sort();
    let want: Vec<PathBuf> = [
        "b.h", "c.h", "d.bin", "e.h", "g/h.h", "gen/a.h", "i.h", "k.h", "m.h", "n.h", "o/n.h",
        "p.h",
    ]
    .iter()
    .map(PathBuf::from)
    .collect();
    assert_eq!(got, want);
}

/// A STORE HEADER'S `#include_next` INTO THE TREE. The unit names only
/// `<w.h>`; the store's `w.h` names `<a.h>`, which the walk resolves to the
/// store copy first and stops at, complete; the compiler then opens the
/// tree's `a.h` through that copy's `#include_next` of a macro, which the
/// scanner does not read. Only a store header spells `a.h`, so only reading
/// store headers for spellings finds the tree's header of that name: it is
/// kept and walked, and the rest is narrowed.
#[test]
fn a_tree_header_a_store_header_names_is_kept() {
    let same = SAME_NAME_KEPT.load(Ordering::Relaxed);
    let (_, drv, _) = run_with(
        "storenext",
        "#include <w.h>\nint main(){return a;}\n",
        "g++ -I{st}/00000000000000000000000000000009-inc/include -I{n} -c {n}/unit.cc -o {n}/unit.o",
        |root| {
            let inc = store_dir(root)
                .to_path()
                .join("00000000000000000000000000000009-inc/include");
            write(&inc.join("w.h"), "#include <a.h>\n");
            write(
                &inc.join("a.h"),
                "#define NEXT <a.h>\n#include_next NEXT\n",
            );
        },
        &[],
    );
    assert_eq!(carried(&drv), vec!["a.h", "data.pak", "unit.cc"]);
    assert!(SAME_NAME_KEPT.load(Ordering::Relaxed) > same);
}

/// A HEADER THAT EXISTS TWICE UNDER ONE NAME. The walk takes the copy
/// beside the includer; the compiler may take the other. Both stay, and so
/// does what the other copy alone includes or asks about; a header neither
/// reaches still goes.
#[test]
fn both_copies_of_a_header_are_kept_with_what_each_includes() {
    let (_, drv, _) = run_with(
        "twice",
        "#include \"a.h\"\nint main(){return a;}\n",
        "g++ -I{n} -c {n}/unit.cc -o {n}/unit.o",
        |root| {
            let bd = root.join("build/twice");
            write(&bd.join("a.h"), "#include \"q.h\"\nint a;\n");
            // Beside the includer, and not an input: the walk's answer.
            write(&bd.join("q.h"), "int q0;\n");
            // The carried `gen/q.h`, read through the view.
            write(
                &root.join("real/q.h"),
                "#include \"unread_gen.h\"\n#if __has_include(\"unread.h\")\n#endif\nint q;\n",
            );
        },
        &[],
    );
    assert_eq!(
        carried(&drv),
        vec![
            "a.h",
            "data.pak",
            "gen/q.h",
            "gen/unread_gen.h",
            "unit.cc",
            "unread.h"
        ],
        "gen/q.h for its name, gen/unread_gen.h because gen/q.h includes it, unread.h because it asks; gen/g.h goes"
    );
}

/// A HEADER A REACHED FILE ONLY ASKS ABOUT STAYS. `unread.h` is included by
/// nothing; with it dropped, `__has_include("unread.h")` would turn false and
/// the compile would take the other branch with no error. The subject test
/// is the control: the same inputs with no question, and `unread.h` goes.
#[test]
fn a_header_has_include_asks_about_is_kept() {
    let (_, drv, _) = run_with(
        "asked",
        "#include \"a.h\"\nint main(){return a;}\n",
        "g++ -I{n} -c {n}/unit.cc -o {n}/unit.o",
        |root| {
            write(
                &root.join("build/asked/a.h"),
                "#if defined(__has_include) && __has_include(\"unread.h\")\n#define HAVE 1\n#endif\nint a;\n",
            )
        },
        &[],
    );
    assert_eq!(
        carried(&drv),
        vec!["a.h", "data.pak", "unit.cc", "unread.h"]
    );
}

/// Writes the two headers the outer output holds: `s.h`, which includes its
/// sibling `t.h` after `first`, and `t.h`.
fn outer_headers(root: &Path, first: &str) {
    let inc = store_dir(root).to_path().join(OUTER).join("inc");
    write(
        &inc.join("s.h"),
        &format!("{first}#include \"t.h\"\nint s;\n"),
    );
    write(&inc.join("t.h"), "int t;\n");
}

/// A HEADER THE WALK READS IN THE OUTER OUTPUT is carried under its staged
/// name, and stays with the sibling it includes. nss installs its headers
/// into `$out` during the build and names them by `-I$out/...`: 580 of its
/// 852 compiles were kept whole because no reached path equalled a staged
/// one.
#[test]
fn a_header_read_in_the_outer_output_is_kept_under_its_staged_name() {
    let (_, drv, _) = run_with(
        "outer",
        "#include \"a.h\"\n#include <s.h>\nint main(){return a+s;}\n",
        &format!("g++ -I{{n}} -I{{st}}/{OUTER}/inc -c {{n}}/unit.cc -o {{n}}/unit.o"),
        |root| outer_headers(root, ""),
        &[],
    );
    assert_eq!(
        carried(&drv),
        vec!["a.h", "data.pak", "inc/s.h", "inc/t.h", "unit.cc"]
    );
}

/// A DIRECTIVE THE WALK DOES NOT MODEL, IN THE OUTER OUTPUT, keeps the
/// compile whole though the file is in the store: these headers are dropped
/// one by one like tree headers, so what one reaches has to be known. The
/// test above is the control, the same header without the directive.
#[test]
fn an_unmodelled_directive_in_the_outer_output_keeps_the_compile_whole() {
    let (before, after, _) = run_with(
        "outernext",
        "#include \"a.h\"\n#include <s.h>\nint main(){return a+s;}\n",
        &format!("g++ -I{{n}} -I{{st}}/{OUTER}/inc -c {{n}}/unit.cc -o {{n}}/unit.o"),
        |root| outer_headers(root, "#include_next <limits.h>\n"),
        &[],
    );
    assert_eq!(before, after);
}

/// A STAGED HEADER OF A SPELLED NAME IS WALKED WHERE IT WAS UPLOADED FROM.
/// The walk takes the tree's `s.h` beside the unit; the carried one is the
/// outer output's, which exists under its staged name only in a sandbox.
#[test]
fn a_staged_header_of_a_spelled_name_is_read_in_the_outer_output() {
    let (_, drv, _) = run_with(
        "outersame",
        "#include \"s.h\"\nint main(){return 0;}\n",
        "g++ -I{n} -c {n}/unit.cc -o {n}/unit.o",
        |root| {
            outer_headers(root, "");
            write(&root.join("build/outersame/s.h"), "int s0;\n");
        },
        &[],
    );
    assert_eq!(
        carried(&drv),
        vec!["data.pak", "inc/s.h", "inc/t.h", "unit.cc"]
    );
}

/// A MACRO THAT STANDS FOR `__has_include` ASKS WHERE IT IS USED, which is
/// another file than the one defining it: googletest's port header defines
/// `GTEST_INTERNAL_HAS_INCLUDE` so, and 164 nss compiles were kept whole on
/// it. The header asked about stays. The control uses the macro on a name
/// that is not written out, and the compile stays whole.
#[test]
fn a_macro_standing_for_has_include_is_read_where_it_is_used() {
    let header = |n: &'static str| {
        move |root: &Path| {
            write(
                &root.join("build").join(n).join("a.h"),
                "#ifdef __has_include\n#define HAS __has_include // the compiler has it\n#else\n#define HAS(...) 0\n#endif\nint a;\n",
            )
        }
    };
    let (_, drv, _) = run_with(
        "alias",
        "#include \"a.h\"\n#if HAS(\"unread.h\")\n#endif\nint main(){return a;}\n",
        "g++ -I{n} -c {n}/unit.cc -o {n}/unit.o",
        header("alias"),
        &[],
    );
    assert_eq!(
        carried(&drv),
        vec!["a.h", "data.pak", "unit.cc", "unread.h"]
    );
    let (before, after, _) = run_with(
        "aliasmacro",
        "#include \"a.h\"\n#if HAS(WHICH)\n#endif\nint main(){return a;}\n",
        "g++ -I{n} -c {n}/unit.cc -o {n}/unit.o",
        header("aliasmacro"),
        &[],
    );
    assert_eq!(before, after);
}

/// A MACRO THAT ASKS IN ANY OTHER WAY THAN AS THE WORD ALONE keeps a compile
/// whole where a file of the tree uses it, wherever it is defined: in the
/// tree, in a store header (which vetoes nothing by itself), through a
/// second macro, or on the command line. `unread.h` is included by nothing,
/// so narrowing would drop it and the question would turn false. The first
/// case is the control: the same definition with no use narrows.
#[test]
fn a_macro_that_asks_in_its_own_way_keeps_its_users_whole() {
    let dep = "00000000000000000000000000000009-dep/include";
    let store_header = |body: &'static str| {
        move |root: &Path| write(&store_dir(root).to_path().join(dep).join("has.h"), body)
    };
    let cmd = format!("g++ -I{{n}} -I{{st}}/{dep} -c {{n}}/unit.cc -o {{n}}/unit.o");
    let (_, drv, _) = run_with(
        "askunused",
        "#include <has.h>\n#include \"a.h\"\nint main(){return a;}\n",
        &cmd,
        store_header("#define HAS(x) __has_include(x)\n"),
        &[],
    );
    assert_eq!(carried(&drv), vec!["a.h", "data.pak", "unit.cc"]);

    for (name, header, unit, flags) in [
        (
            "askfn",
            "#define HAS(x) __has_include(x)\n",
            "#include <has.h>\n#if HAS(\"unread.h\")\n#endif\n",
            "",
        ),
        (
            "askcomment",
            "#define HAS __has_include /* which headers exist */\n",
            "#include <has.h>\n#if HAS(\"unread.h\")\n#endif\n",
            "",
        ),
        (
            "askchain",
            "#define HAS(x) __has_include(x)\n#define HAVE(x) HAS(x)\n",
            "#include <has.h>\n#if HAVE(\"unread.h\")\n#endif\n",
            "",
        ),
        (
            "asknot",
            "#define HASNT !__has_include\n",
            "#include <has.h>\n#if HASNT(\"unread.h\")\n#endif\n",
            "",
        ),
        (
            "askboth",
            "#ifdef A\n#define HAS __has_include\n#else\n#define HAS(x) __has_include(x)\n#endif\n",
            "#include <has.h>\n#if HAS(\"unread.h\")\n#endif\n",
            "",
        ),
        (
            "askdeep",
            "#define A __has_include\n#define B A\n#define C B\n#define D C\n#define E D\n#define F E\n",
            "#include <has.h>\n#if F(\"unread.h\")\n#endif\n",
            "",
        ),
        // The command line gives a macro that asks another name.
        (
            "askrename",
            "#define GTH __has_include\n",
            "#include <has.h>\n#if HAS(\"unread.h\")\n#endif\n",
            "-DHAS=GTH",
        ),
        // The compiler wrapper's flags do, in a variable `run_at` sets.
        (
            "askwrapped",
            "#define WRAPPED_GTH __has_include\n",
            "#include <has.h>\n#if WRAPPED_HAS(\"unread.h\")\n#endif\n",
            "",
        ),
        (
            "askflag",
            "int unused;\n",
            "#include <has.h>\n#if HAS(\"unread.h\")\n#endif\n",
            "-DHAS=__has_include",
        ),
    ] {
        let (before, after, _) = run_with(
            name,
            &format!("{unit}#include \"a.h\"\nint main(){{return a;}}\n"),
            &format!("g++ {flags} -I{{n}} -I{{st}}/{dep} -c {{n}}/unit.cc -o {{n}}/unit.o"),
            store_header(header),
            &[],
        );
        assert_eq!(before, after, "{name}: the derivation must be untouched");
    }

    use nix_ninja::narrow::is_wrapper_flag_variable;
    assert!(is_wrapper_flag_variable(
        "NIX_CFLAGS_COMPILE_x86_64_unknown_linux_gnu"
    ));
    assert!(is_wrapper_flag_variable("NIX_CFLAGS_COMPILE"));
    assert!(!is_wrapper_flag_variable("NIX_LDFLAGS"));

    // An alias of an alias, both in a store header, is read like the word.
    // The command line names longer identifiers that hold theirs, and no
    // macro that asks.
    let (_, drv, _) = run_with(
        "askalias2",
        "#include <has.h>\n#if HAVE(\"unread.h\")\n#endif\n#include \"a.h\"\nint main(){return a;}\n",
        &format!("g++ -DZ=HAVE_X -DY=XHAS -I{{n}} -I{{st}}/{dep} -c {{n}}/unit.cc -o {{n}}/unit.o"),
        store_header("#define HAS __has_include\n#define HAVE HAS\n"),
        &[],
    );
    assert_eq!(
        carried(&drv),
        vec!["a.h", "data.pak", "unit.cc", "unread.h"]
    );
}

/// WHAT A FILE ASKS WITH A MACRO IS KEPT BY WHAT THE MACRO IS. `user.h` is
/// one unchanged file in two compiles. In the first `HAS` is the word alone
/// and its question is read; in the second `HAS` asks in its own form, and
/// the answer kept from the first must not be the one used.
#[test]
fn a_kept_answer_is_for_the_macro_as_the_compile_defines_it() {
    let dep = "00000000000000000000000000000009-dep/include";
    let has =
        |root: &Path, body: &str| write(&store_dir(root).to_path().join(dep).join("has.h"), body);
    let unit = "#include <has.h>\n#include \"user.h\"\n#include \"a.h\"\nint main(){return a;}\n";
    let cmd = format!("g++ -I{{n}} -I{{st}}/{dep} -c {{n}}/unit.cc -o {{n}}/unit.o");
    let _ = std::fs::remove_dir_all(fixture_root("kinds"));
    let (_, drv, _) = run_at(
        "kinds",
        unit,
        &cmd,
        |root| {
            has(root, "#define HAS __has_include\n");
            write(
                &root.join("build/kinds/user.h"),
                "#if HAS(\"unread.h\")\n#endif\n",
            );
        },
        &[],
        true,
    );
    assert!(fixture_root("kinds").join("build/kinds/user.h").exists());
    assert_eq!(
        carried(&drv),
        vec!["a.h", "data.pak", "unit.cc", "unread.h"]
    );
    let (before, after, _) = run_again(
        "kinds",
        unit,
        &cmd,
        |root| has(root, "#define HAS(x) __has_include(x)\n"),
        &[],
    );
    assert_eq!(before, after, "the first compile's answer was used");
}

/// WHAT A FILE HOLDS IS KEPT UNDER ITS SIZE AND TIME, so a file that changed
/// is read again. One tree is narrowed twice at one path: with the fixture's
/// plain header, then with one whose `__has_include` cannot be read.
#[test]
fn a_header_that_changed_is_read_again() {
    let unit = "#include \"a.h\"\nint main(){return a;}\n";
    let cmd = "g++ -I{n} -c {n}/unit.cc -o {n}/unit.o";
    let (_, drv, _) = run_with("reread", unit, cmd, |_| {}, &[]);
    assert_eq!(carried(&drv), vec!["a.h", "data.pak", "unit.cc"]);
    let (before, after, _) = run_with(
        "reread",
        unit,
        cmd,
        |root| {
            write(
                &root.join("build/reread/a.h"),
                "#if __has_include(X_H)\n#endif\nint a;\n",
            )
        },
        &[],
    );
    assert_eq!(
        before, after,
        "the header as it was the first time was used"
    );
}

/// THE STATS LINE NAMES WHY. A compile kept whole for a trigraph is counted
/// under that reason, beside the total.
#[test]
fn the_stats_clause_names_the_reason_a_compile_was_kept_whole() {
    // The counters are the process's. No other test here keeps a compile
    // whole for a trigraph, so the count rises by this one.
    std::env::set_var(nix_ninja::narrow::KNOB, "1");
    let count = || {
        let line = nix_ninja::narrow::stats_clause();
        line.split("trigraph ")
            .nth(1)
            .and_then(|t| t.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok())
            .unwrap_or(0u64)
    };
    let before = count();
    let _ = run_with(
        "why",
        "#include \"a.h\"\nint main(){return a;}\n",
        "g++ -I{n} -c {n}/unit.cc -o {n}/unit.o",
        |root| {
            std::fs::write(root.join("build/why/a.h"), "??=define X 1\nint a;\n").unwrap();
        },
        &[],
    );
    assert_eq!(count(), before + 1, "{}", nix_ninja::narrow::stats_clause());
}

/// A PRECOMPILED HEADER, AS CMAKE WRITES IT: `-include <pch header>` on the
/// compile. The unit names only `a.h`; the forced header names `gen/g.h`,
/// which the compiler reads as text whenever the `.gch` is unusable, so it
/// must stay while the headers neither reaches go.
#[test]
fn a_header_the_forced_include_reaches_is_kept() {
    let (_, drv, _) = run_with(
        "pch",
        "#include \"a.h\"\nint main(){return a;}\n",
        "g++ -I{n} -include {n}/cmake_pch.hxx -Winvalid-pch -c {n}/unit.cc -o {n}/unit.o",
        |root| {
            write(
                &root.join("build/pch/cmake_pch.hxx"),
                "#include <gen/g.h>\n",
            )
        },
        &[],
    );
    assert_eq!(carried(&drv), vec!["a.h", "data.pak", "gen/g.h", "unit.cc"]);
}

/// A forced header the build dir does not hold under its spelling: the
/// compiler's search finds it nowhere either, so the task stays whole.
#[test]
fn a_forced_include_not_in_the_build_dir_keeps_the_task_whole() {
    let whole = KEPT_WHOLE.load(Ordering::Relaxed);
    let (before, after, _) = run(
        "pchmiss",
        "#include \"a.h\"\nint main(){return a;}\n",
        "g++ -I{n} -include nowhere.h -c {n}/unit.cc -o {n}/unit.o",
    );
    assert_eq!(before, after);
    assert!(KEPT_WHOLE.load(Ordering::Relaxed) > whole);
}

/// A BARE FORCED NAME THROUGH `-I`, tinysparql's shape: `pre.h` is not in
/// the working directory but in a directory the command names. Resolved as
/// GCC does, it roots the walk, and the generated header it names stays.
#[test]
fn a_bare_forced_name_resolves_through_the_include_chain() {
    let (_, drv, _) = run_with(
        "pchbare",
        "#include \"a.h\"\nint main(){return a;}\n",
        "g++ -I{n}/inc -I{n} -include pre.h -c {n}/unit.cc -o {n}/unit.o",
        |root| {
            write(
                &root.join("build/pchbare/inc/pre.h"),
                "#include <gen/g.h>\n",
            )
        },
        &[],
    );
    assert_eq!(carried(&drv), vec!["a.h", "data.pak", "gen/g.h", "unit.cc"]);
}

/// A carried header the walk did not reach, whose path ends with a name the
/// reached files spell, is returned and nothing is dropped: the compiler may
/// have taken it where the walk took another of that name. The test above is
/// the control, the same two headers with nothing spelled.
#[test]
fn an_unreached_header_of_a_spelled_name_is_named_and_nothing_dropped() {
    use nix_ninja::narrow::narrow_to_reached;
    let sd = StoreDir::new(Path::new("/nix/store")).unwrap();
    let bd = Path::new("/build/source/build/sub");
    let mut drv = Derivation::new(
        "ninja-build".parse().unwrap(),
        b"x86_64-linux"[..].into(),
        b"/nn-task/bin/nix-ninja-task"[..].into(),
    );
    let s = opaque(
        &sd,
        "/nix/store/00000000000000000000000000000007-s.h",
        "../../src/s.h",
    );
    let t = opaque(
        &sd,
        "/nix/store/00000000000000000000000000000008-t.h",
        "../../dist/t.h",
    );
    let whole = format!("{}\n{}", s.to_encoded(&sd), t.to_encoded(&sd));
    drv.env.insert(
        b"NIX_NINJA_INPUTS"[..].into(),
        whole.clone().into_bytes().into(),
    );
    drv.inputs.insert(s.derived_path.clone());
    drv.inputs.insert(t.derived_path.clone());
    let reached = vec![PathBuf::from("/build/source/src/s.h")];
    // Among other names, by its last component, and by more than one.
    for spelled in [
        vec![PathBuf::from("t.h")],
        vec![PathBuf::from("u.h"), PathBuf::from("dist/t.h")],
        // An empty name, as a macro whose value is `..` leaves, is the end
        // of every path.
        vec![PathBuf::new()],
    ] {
        let n = narrow_to_reached(&mut drv, &sd, bd, &reached, &spelled);
        assert_eq!(n, Err(vec![PathBuf::from("../../dist/t.h")]), "{spelled:?}");
    }
    // The last component alone is not the name.
    let mut other = drv.clone();
    let n = narrow_to_reached(&mut other, &sd, bd, &reached, &[PathBuf::from("src/t.h")]);
    assert_eq!(n, Ok(1));
    assert_eq!(
        drv.env.get(&b"NIX_NINJA_INPUTS"[..]).unwrap().as_ref(),
        whole.as_bytes(),
        "nothing is dropped"
    );
    assert!(drv.inputs.contains(&t.derived_path));
}

/// Two directories only the compiler wrapper's flags name, as it names the
/// include directory of every build input. `dep.h` is in the first alone;
/// `twice.h` is in both, and only the second copy includes anything.
fn wrapper_dirs() -> [PathBuf; 2] {
    let d = std::env::temp_dir().join(format!("nn-narrow-wrapper-{}", std::process::id()));
    let dirs = [d.join("one"), d.join("two")];
    static WRITTEN: std::sync::Once = std::sync::Once::new();
    WRITTEN.call_once(|| {
        write(&dirs[0].join("dep.h"), "#include \"unread.h\"\nint dep;\n");
        write(&dirs[0].join("twice.h"), "int t;\n");
        write(&dirs[1].join("twice.h"), "#include <gen/q.h>\nint t;\n");
        // More headers deep than the walk has rounds.
        for i in 1..12 {
            let next = format!("#include <chain{}.h>\n", i + 1);
            write(&dirs[i % 2].join(format!("chain{i}.h")), &next);
        }
        write(&dirs[0].join("chain12.h"), "#include \"unread.h\"\n");
    });
    dirs
}

/// The compiler searches the directories its wrapper adds, so the walk
/// does: a header found only there can include one of the package's own.
/// The control is the unit without the include, which drops the header.
#[test]
fn a_header_found_only_through_the_wrapper_keeps_what_it_includes() {
    let cmd = "g++ -I{n} -c {n}/unit.cc -o {n}/unit.o";
    let (_, with, _) = run(
        "wrapdep",
        "#include \"a.h\"\n#include <dep.h>\nint main(){return a+dep;}\n",
        cmd,
    );
    assert_eq!(
        carried(&with),
        vec!["a.h", "data.pak", "unit.cc", "unread.h"],
        "dep.h is in a directory the wrapper names and includes unread.h"
    );
    let (_, without, _) = run("wrapnone", "#include \"a.h\"\nint main(){return a;}\n", cmd);
    assert_eq!(carried(&without), vec!["a.h", "data.pak", "unit.cc"]);
}

/// Which of two directories the compiler takes a name from depends on their
/// kinds and on which of the wrapper's variables it reads, so every copy is
/// walked: the walk takes `twice.h` from the first directory, and the copy
/// in the second is the one that includes `gen/q.h`.
#[test]
fn every_copy_a_wrapper_directory_holds_of_a_name_is_walked() {
    let before = WRAPPER_COPIES.load(Ordering::Relaxed);
    let (_, drv, _) = run(
        "wraptwice",
        "#include \"a.h\"\n#include <twice.h>\nint main(){return a+t;}\n",
        "g++ -I{n} -c {n}/unit.cc -o {n}/unit.o",
    );
    assert_eq!(
        carried(&drv),
        vec!["a.h", "data.pak", "gen/q.h", "unit.cc"],
        "the second copy of twice.h includes gen/q.h"
    );
    assert!(WRAPPER_COPIES.load(Ordering::Relaxed) > before);
}

/// The directories are searched in the walk itself, so a chain of headers
/// through them is one walk however long it is. Found a copy at a time, a
/// chain longer than the rounds allowed would keep the compile whole.
#[test]
fn a_chain_through_the_wrappers_directories_is_one_walk() {
    let (before, after, _) = run(
        "wrapchain",
        "#include \"a.h\"\n#include <chain1.h>\nint main(){return a;}\n",
        "g++ -I{n} -c {n}/unit.cc -o {n}/unit.o",
    );
    assert_ne!(before, after, "narrowed, not kept whole");
    assert_eq!(
        carried(&after),
        vec!["a.h", "data.pak", "unit.cc", "unread.h"],
        "the twelfth header of the chain includes unread.h"
    );
}

/// The words of the wrapper's flags that name an include directory, glued
/// or apart, each directory once under its first flag.
#[test]
fn the_wrappers_include_directories_are_read_from_its_flags() {
    let d = include_dirs_in(
        "-O2 -isystem /s/a/include -I/s/b -idirafter /s/c -iquote/s/d -I=/sys \
         -DX=-I/no -isystem /s/a/include -I /s/e -frandom-seed=x -isystem",
    );
    let dirs: Vec<&str> = d.dirs.iter().map(|p| p.to_str().unwrap()).collect();
    assert_eq!(dirs, ["/s/a/include", "/s/b", "/s/c", "/s/d", "/s/e"]);
    assert_eq!(
        d.flags,
        " -isystem /s/a/include -I /s/b -idirafter /s/c -iquote /s/d -I /s/e"
    );
}

/// A directory in the store is listed once and its answers kept; any other,
/// and the outer derivation's own output, is asked each time. A copy the
/// walk has read, or was already given, is not named again.
#[test]
fn a_store_directory_is_asked_once_and_any_other_each_time() {
    let root = std::env::temp_dir().join(format!("nn-narrow-held-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let sd = store_dir(&root);
    let st = sd.to_path().to_path_buf();
    let (fixed, own, live) = (
        st.join("1-dep/include"),
        st.join(OUTER).join("include"),
        root.join("live"),
    );
    for d in [&fixed, &own, &live] {
        write(&d.join("sub/x.h"), "int x;\n");
    }
    let held = Held::new(
        &[fixed.clone(), own.clone(), live.clone()],
        &sd,
        &[st.join(OUTER).display().to_string()],
    );
    let ask = |name: &str, reached: &[PathBuf], walked: &[PathBuf]| {
        held.copies(&[PathBuf::from(name)], reached, walked)
    };
    let real = |d: &Path, name: &str| std::fs::canonicalize(d.join(name)).unwrap();
    let all = vec![
        real(&fixed, "sub/x.h"),
        real(&own, "sub/x.h"),
        real(&live, "sub/x.h"),
    ];
    assert_eq!(ask("sub/x.h", &[], &[]), all);
    assert_eq!(ask("sub/x.h", &all[..1], &all[1..2]), all[2..]);
    assert!(ask("sub/none.h", &[], &[]).is_empty());
    // A copy is named with its links resolved, as the walk names it.
    std::os::unix::fs::symlink("x.h", fixed.join("sub/link.h")).unwrap();
    assert_eq!(ask("sub/link.h", &[], &[]), all[..1]);
    assert!(ask("sub/link.h", &all[..1], &[]).is_empty());
    // A file that appears later: seen in the two that are asked each time.
    for d in [&fixed, &own, &live] {
        write(&d.join("sub/none.h"), "int n;\n");
        write(&d.join("late/y.h"), "int y;\n");
    }
    assert_eq!(
        ask("sub/none.h", &[], &[]),
        vec![real(&own, "sub/none.h"), real(&live, "sub/none.h")]
    );
    assert_eq!(
        ask("late/y.h", &[], &[]),
        vec![real(&own, "late/y.h"), real(&live, "late/y.h")],
        "late/ was not among the store directory's entries when it was listed"
    );
    let _ = std::fs::remove_dir_all(&root);
}
