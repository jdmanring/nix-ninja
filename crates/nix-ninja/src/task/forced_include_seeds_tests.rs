use super::{forced_include_seeds, Scratch};
use std::fs;

/// GCC'S CHAIN ORDER, not argv order: the same name in an `-iquote` and an
/// `-I` directory resolves to the `-iquote` one whichever comes first, and
/// an `-I` directory beats an `-isystem` or `-idirafter` one named before
/// it (each measured with `gcc -E`, gcc 16.2.1).
#[test]
fn a_forced_name_resolves_in_gccs_chain_order() {
    let d = Scratch::new(format!("nn-fi-gccorder-{}", std::process::id()));
    let build = d.join("build");
    for dir in ["inc", "quote", "sys", "after"] {
        fs::create_dir_all(d.join(dir)).unwrap();
        fs::write(d.join(dir).join("pre.h"), "\n").unwrap();
    }
    fs::create_dir_all(&build).unwrap();
    let at = |flags: &str| {
        forced_include_seeds(&format!("gcc {flags} -include pre.h -c a.c -o a.o"), &build)
    };
    let (inc, quote, sys, after) = (
        d.join("inc").display().to_string(),
        d.join("quote").display().to_string(),
        d.join("sys").display().to_string(),
        d.join("after").display().to_string(),
    );
    assert_eq!(
        at(&format!("-I {inc} -iquote {quote}")),
        vec![d.join("quote/pre.h")]
    );
    assert_eq!(
        at(&format!("-isystem {sys} -I {inc}")),
        vec![d.join("inc/pre.h")]
    );
    assert_eq!(
        at(&format!("-idirafter {after} -I {inc}")),
        vec![d.join("inc/pre.h")]
    );
}

/// tinysparql's own shape: the header is a SOURCE file in a directory the
/// command names with -I, and the flag spells it bare.
#[test]
fn a_bare_name_resolves_through_the_include_chain() {
    let d = Scratch::new(format!("nn-fi-chain-{}", std::process::id()));
    let src = d.join("src");
    let build = d.join("build");
    fs::create_dir_all(&src).unwrap();
    fs::create_dir_all(&build).unwrap();
    fs::write(src.join("tracker-private.h"), "#define P 1\n").unwrap();
    let cmd = format!(
        "gcc -I{} -include tracker-private.h -c a.c -o a.o",
        src.display()
    );
    assert_eq!(
        forced_include_seeds(&cmd, &build),
        vec![src.join("tracker-private.h")]
    );
}

/// GCC LOOKS IN THE WORKING DIRECTORY FIRST, which for a task is the
/// build directory, so a build-tree copy wins over a source-tree one of
/// the same name. Both exist here, and the assertion is WHICH.
#[test]
fn the_build_directory_wins_over_the_include_chain() {
    let d = Scratch::new(format!("nn-fi-order-{}", std::process::id()));
    let src = d.join("src");
    let build = d.join("build");
    fs::create_dir_all(&src).unwrap();
    fs::create_dir_all(&build).unwrap();
    fs::write(src.join("cfg.h"), "1\n").unwrap();
    fs::write(build.join("cfg.h"), "2\n").unwrap();
    let cmd = format!("gcc -I{} -include cfg.h -c a.c", src.display());
    assert_eq!(
        forced_include_seeds(&cmd, &build),
        vec![build.join("cfg.h")]
    );
}

/// -imacros reaches the same preprocessor state through the same flag
/// shape, and a class with one member recorded is how the second one
/// arrives a month later.
#[test]
fn imacros_is_read_the_same_way() {
    let d = Scratch::new(format!("nn-fi-imacros-{}", std::process::id()));
    let build = d.join("build");
    fs::create_dir_all(&build).unwrap();
    fs::write(build.join("m.h"), "#define M 1\n").unwrap();
    let cmd = "gcc -imacros m.h -c a.c";
    assert_eq!(forced_include_seeds(cmd, &build), vec![build.join("m.h")]);
}

/// THE ZERO CASE WITH ITS CONTROL. A name that resolves nowhere yields
/// nothing rather than a composed path, because inventing one turns a
/// typo into a silently missing input instead of the compiler's own
/// error. The control is the same command over a fixture where the file
/// exists, so an empty answer cannot come from the reader being inert.
#[test]
fn a_name_that_resolves_nowhere_yields_nothing() {
    let d = Scratch::new(format!("nn-fi-zero-{}", std::process::id()));
    let build = d.join("build");
    fs::create_dir_all(&build).unwrap();
    let cmd = "gcc -include absent.h -c a.c";
    assert!(forced_include_seeds(cmd, &build).is_empty());
    fs::write(build.join("absent.h"), "1\n").unwrap();
    assert_eq!(
        forced_include_seeds(cmd, &build),
        vec![build.join("absent.h")]
    );
}

/// A SUBSTRING IS NOT A FLAG, the same trap the PCH predicate records:
/// -includedir= and a source file whose name ends in -include must read
/// as neither.
#[test]
fn a_flag_that_merely_starts_with_include_is_not_one() {
    let d = Scratch::new(format!("nn-fi-substr-{}", std::process::id()));
    let build = d.join("build");
    fs::create_dir_all(&build).unwrap();
    fs::write(build.join("x.h"), "1\n").unwrap();
    assert!(forced_include_seeds("gcc --includedir=x.h -c a.c", &build).is_empty());
    assert!(forced_include_seeds("gcc -c a.c -o a.o", &build).is_empty());
}

/// Both compilers also take the name attached to the flag, and a quoted name
/// is one word. clang's `-include-pch` names no header, and CMake puts
/// `-Xclang` before each word of the clang form.
#[test]
fn an_attached_or_quoted_forced_name_is_a_seed() {
    let d = Scratch::new(format!("nn-fi-attached-{}", std::process::id()));
    fs::create_dir_all(&*d).unwrap();
    for f in ["a.h", "b.h", "c d.h", "e.h", "-pch"] {
        fs::write(d.join(f), "\n").unwrap();
    }
    let cmd = "clang -includea.h -imacrosb.h -include 'c d.h' -Xclang -include-pch \
               -Xclang x.pch -Xclang -include -Xclang e.h -c a.c -o a.o";
    assert_eq!(
        forced_include_seeds(cmd, &d),
        ["a.h", "b.h", "c d.h", "e.h"].map(|f| d.join(f))
    );
}
