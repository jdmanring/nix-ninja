use super::{
    fallback_skip_reason, fallback_tu_is_generated_absent, generated_not_yet_written, FallbackSkip,
};
use rustc_hash::FxHashMap as HashMap;
use std::path::PathBuf;

/// The example-nix shape: declared virtual, not on disk. Skipped,
/// because the producing edge supplies it as an order-only input.
#[test]
fn a_declared_virtual_file_that_is_absent_is_skipped() {
    let bd = std::env::temp_dir();
    let g = PathBuf::from("src/nix/nix.p/unpack-channel.nix.gen.hh");
    let mut vp = HashMap::default();
    vp.insert(g.clone(), g.clone());
    assert!(generated_not_yet_written(&bd, &g, Some(&vp)));
}

/// NEGATIVE CONTROL ONE: absent but never declared virtual. This is a
/// real missing input and must still reach the upload, where it fails
/// loudly rather than vanishing from the task's inputs.
#[test]
fn an_absent_file_nobody_declared_is_not_skipped() {
    let bd = std::env::temp_dir();
    let vp: HashMap<PathBuf, PathBuf> = HashMap::default();
    let missing = PathBuf::from("no-such-header-anywhere.h");
    assert!(!generated_not_yet_written(&bd, &missing, Some(&vp)));
    assert!(!generated_not_yet_written(&bd, &missing, None));
}

/// NEGATIVE CONTROL TWO, and it is the one that would silently corrupt
/// a build: a file that IS declared virtual but exists on disk is a
/// real file and must still be uploaded. Skipping it would drop its
/// bytes from the task.
#[test]
fn a_declared_virtual_file_that_exists_is_still_uploaded() {
    let bd = std::env::temp_dir().join(format!("nngen{}", std::process::id()));
    std::fs::create_dir_all(&bd).unwrap();
    let rel = PathBuf::from("real.h");
    std::fs::write(bd.join(&rel), b"#pragma once\n").unwrap();
    let mut vp = HashMap::default();
    vp.insert(rel.clone(), rel.clone());
    assert!(!generated_not_yet_written(&bd, &rel, Some(&vp)));
    std::fs::remove_dir_all(&bd).ok();
}

/// The qtwebengine 6.11.2 jumbo shape (leaf 2026-11-05): the compile
/// names a generated TU that is declared on the edge but unwritten at
/// resolve time. The fallback gcc would die on the TU itself, so it is
/// skipped and the scan's answer stands.
/// THE LINE THIS GUARD REPLACES SAID THE TASK WOULD FAIL, and it did not:
/// 172 generation edges in the 2026-11-13 qtwebengine round kept a
/// complete scan answer and built.
///
/// Pinned on every row, because each one is a different way this goes
/// silently wrong. The first version of this guard had two outcomes and
/// a mutant on the compile row, which caught the case its author thought
/// of and missed the two that mattered: an `@`-path whose flags the
/// classifier cannot see, and a command whose scan the fallback could
/// still have rescued.
#[test]
fn a_non_compile_skips_the_fallback_and_nothing_else_does() {
    // A python generation step, as the round logged it.
    assert_eq!(
        fallback_skip_reason(
            "/nix/store/x-python3/bin/python3.14 tool.py --out gen/a.cc",
            false
        ),
        FallbackSkip::Skip("the command is not a compile")
    );
    // A shell-wrapped generation step carries no compiler either.
    assert_eq!(
        fallback_skip_reason("/bin/sh -c \"python3 tool.py --out gen/a.cc\"", false),
        FallbackSkip::Skip("the command is not a compile")
    );
    // NEGATIVE CONTROL ON THE SUBJECT: a real compile must NOT be
    // skipped. Delete the `command_is_compile` arm and this fails.
    assert_eq!(
        fallback_skip_reason("gcc -c a.c -o a.o -I.", false),
        FallbackSkip::Run
    );
    // THE ROW THE FIRST VERSION GOT WRONG. `respell_rsp_args` appends
    // `.nn-rsp`, so the split argv shows no `-c` even when the rspfile
    // carries it; `create_deps_command` has no rsp expansion. The test
    // cannot answer, so the fallback RUNS.
    assert_eq!(
        fallback_skip_reason("gcc @args.nn-rsp", false),
        FallbackSkip::Run,
        "an @-path may carry the -c: ambiguous must keep the fallback"
    );
    assert_eq!(
        fallback_skip_reason("gcc @args.rsp -o a.o", false),
        FallbackSkip::Run
    );
    // An unparseable command is not evidence of anything.
    assert_eq!(
        fallback_skip_reason("gcc -c 'unterminated", false),
        FallbackSkip::Run
    );
    // The older reason still fires, and outranks the command test: gcc
    // dies on an absent TU before reaching any include.
    assert_eq!(
        fallback_skip_reason("gcc -c gen/a.cc -o a.o", true),
        FallbackSkip::Skip("generated TU not yet written")
    );
    assert_eq!(
        fallback_skip_reason("/nix/store/x-python3/bin/python3.14 tool.py", true),
        FallbackSkip::Skip("generated TU not yet written")
    );
    // THE LINK ROW. `gcc -shared` IS provably not a compile, so this
    // predicate says Skip - and the row is asserted because that answer
    // is correct HERE and would be dangerous if this function were the
    // only guard. It is not: `wants_dependency_discovery` refuses such an
    // edge discovery entirely (link-shaped output AND no visible `-c`),
    // so this row cannot be reached in production. Both facts belong
    // together, or a later change to either one reads as safe.
    assert_eq!(
        fallback_skip_reason("gcc -shared -o lib.so a.o", false),
        FallbackSkip::Skip("the command is not a compile")
    );
    // THE ROW THAT KEEPS THE ABOVE SAFE: a compile that NAMES its output
    // like a library reaches discovery (`command_is_compile` is true), so
    // it must run the fallback. The row below it is a DIFFERENT branch:
    // an `@`-path short-circuits the compile test entirely, so that edge
    // arrives as Ambiguous rather than Yes and runs for that reason.
    assert_eq!(
        fallback_skip_reason("gcc -c a.c -o a.so", false),
        FallbackSkip::Run,
        "krb5's .so-named object is a compile and reaches discovery"
    );
    assert_eq!(
        fallback_skip_reason("gcc -c a.c -o a.so @more.nn-rsp", false),
        FallbackSkip::Run,
        "the @ test fires first: Ambiguous, not Yes, and never No"
    );
}

#[test]
fn a_generated_tu_absent_from_disk_skips_the_fallback() {
    let bd = std::env::temp_dir();
    let g = PathBuf::from("gen/ui/gfx/memory_buffer_sources_jumbo_1.cc");
    let mut vp = HashMap::default();
    vp.insert(g.clone(), g.clone());
    let cmd = format!("cc -c {g} -o out.o -Igen", g = g.display());
    assert!(fallback_tu_is_generated_absent(&cmd, &bd, Some(&vp)));
}

/// NEGATIVE CONTROL ONE: the TU exists, so the fallback must still run
/// (a computed include in a present TU is what it exists for).
#[test]
fn a_present_tu_still_runs_the_fallback() {
    let bd = std::env::temp_dir().join(format!("nntu{}", std::process::id()));
    std::fs::create_dir_all(&bd).unwrap();
    let rel = PathBuf::from("tu.c");
    std::fs::write(bd.join(&rel), b"int x;\n").unwrap();
    let mut vp = HashMap::default();
    vp.insert(rel.clone(), rel.clone());
    let cmd = "cc -c tu.c -o tu.o";
    assert!(!fallback_tu_is_generated_absent(cmd, &bd, Some(&vp)));
    std::fs::remove_dir_all(&bd).ok();
}

/// NEGATIVE CONTROL TWO: the TU is absent but nobody declared it. That
/// is a broken edge, not a generated one, and the fallback must still
/// run loud rather than vanish into a skip.
#[test]
fn an_undeclared_absent_tu_still_runs_the_fallback() {
    let bd = std::env::temp_dir();
    let vp: HashMap<PathBuf, PathBuf> = HashMap::default();
    assert!(!fallback_tu_is_generated_absent(
        "cc -c no-such-tu.cc -o tu.o",
        &bd,
        Some(&vp)
    ));
    assert!(!fallback_tu_is_generated_absent(
        "cc -c no-such-tu.cc -o tu.o",
        &bd,
        None,
    ));
}

/// NEGATIVE CONTROL THREE: the output must not read as the TU. The
/// fallback's own rule takes the last non-flag dotted word skipping
/// the values of `-o` and the other flags that take a file; this pins the
/// same rule, so a TU followed by `-o out.o` still resolves to the TU.
#[test]
fn the_output_is_not_mistaken_for_the_tu() {
    let bd = std::env::temp_dir();
    let g = PathBuf::from("gen/jumbo_1.cc");
    let mut vp = HashMap::default();
    vp.insert(g.clone(), g.clone());
    // TU before -o: must skip.
    assert!(fallback_tu_is_generated_absent(
        "cc -I. -c gen/jumbo_1.cc -o jumbo_1.o",
        &bd,
        Some(&vp)
    ));
    // A forced header after the TU is not the TU either.
    assert!(fallback_tu_is_generated_absent(
        "cc -c gen/jumbo_1.cc -include cfg.h",
        &bd,
        Some(&vp)
    ));
    // Nor is what CMake forces into a clang compile, or an include directory
    // with a dot in its name.
    assert!(fallback_tu_is_generated_absent(
        "clang++ -c gen/jumbo_1.cc -Xclang -include-pch -Xclang p.hxx.pch \
         -Xclang -include -Xclang p.hxx -I inc.d",
        &bd,
        Some(&vp)
    ));
    // No TU at all: must not skip.
    assert!(!fallback_tu_is_generated_absent(
        "cc -o jumbo_1.o -MF jumbo_1.o.d",
        &bd,
        Some(&vp)
    ));
}

/// CMake names a generated source by its absolute path, or with a `./`; the
/// inputs name it from the build dir (mbedtls: 140 dead gcc runs).
#[test]
fn a_generated_tu_is_recognised_however_it_is_spelled() {
    let bd = std::env::temp_dir();
    let g = PathBuf::from("tests/suite_nn_absent.c");
    let vp = HashMap::from_iter([(g.clone(), g.clone())]);
    for tu in [
        bd.join(&g).display().to_string(),
        format!("./{}", g.display()),
    ] {
        let cmd = format!("cc -c {tu} -o out.o");
        assert!(
            fallback_tu_is_generated_absent(&cmd, &bd, Some(&vp)),
            "{tu}"
        );
    }
    let cmd = format!("cc -c {} -o out.o", bd.join("tests/other.c").display());
    assert!(!fallback_tu_is_generated_absent(&cmd, &bd, Some(&vp)));
}
