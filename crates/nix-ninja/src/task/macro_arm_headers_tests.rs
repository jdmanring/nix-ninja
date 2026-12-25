use super::macro_arm_headers;
use super::Scratch;
use super::CHDIR_LOCK;
use std::fs;
use std::path::PathBuf;

fn scratch(tag: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("nn-armhdr-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).expect("scratch");
    p
}

/// MESA 25.x, THE REAL FILE. `glapi_priv.h` defines
/// `_GLAPI_ENTRY_ARCH_TLS_H` once per `#if DETECT_ARCH_*` arm, and the
/// compiler takes the FIRST while the walk kept the LAST. The two arms
/// that are on disk must both come back.
#[test]
fn every_arm_of_mesa_macro_is_returned() {
    let d = scratch("mesa");
    let glapi = d.join("glapi");
    fs::create_dir_all(&glapi).unwrap();
    fs::write(
        glapi.join("glapi_priv.h"),
        "#if DETECT_ARCH_X86\n\
             #define _GLAPI_ENTRY_ARCH_TLS_H \"glapi/entry_x86_tls.h\"\n\
             #elif DETECT_ARCH_X86_64\n\
             #define _GLAPI_ENTRY_ARCH_TLS_H \"glapi/entry_x86-64_tls.h\"\n\
             #elif DETECT_ARCH_PPC_64\n\
             #define _GLAPI_ENTRY_ARCH_TLS_H \"glapi/entry_ppc64le_tls.h\"\n\
             #endif\n",
    )
    .unwrap();
    // The arm gcc takes, and the last arm: both present on disk.
    fs::write(glapi.join("entry_x86_tls.h"), "\n").unwrap();
    fs::write(glapi.join("entry_ppc64le_tls.h"), "\n").unwrap();

    let got = macro_arm_headers(
        &d,
        &[d.clone(), d.join("..")],
        &[glapi.join("glapi_priv.h")],
    );
    let names: Vec<String> = got
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert!(
        names.contains(&"entry_x86_tls.h".to_string()),
        "the arm the compiler takes must be returned; got {names:?}"
    );
    assert!(
        names.contains(&"entry_ppc64le_tls.h".to_string()),
        "every resolving arm is returned, not only the taken one: {names:?}"
    );
}

/// THE CONTROL. A macro defined ONCE is the ordinary case and the walk
/// already resolved it; the reader must add nothing, or every TU in
/// every package pays for a class it is not in.
#[test]
fn a_single_arm_macro_adds_nothing() {
    let d = scratch("single");
    fs::write(d.join("one.h"), "#define SIMD_HEADER \"simd-sse2.h\"\n").unwrap();
    fs::write(d.join("simd-sse2.h"), "\n").unwrap();
    let got = macro_arm_headers(&d, std::slice::from_ref(&d), &[d.join("one.h")]);
    assert!(
        got.is_empty(),
        "a one-arm macro is the walk's own answer: {got:?}"
    );
}

/// An arm that does not resolve is NOT invented. The reader carries a
/// file that exists and leaves a missing one to the walk, so a wrong
/// spelling cannot become an input.
#[test]
fn an_arm_that_does_not_exist_is_not_returned() {
    let d = scratch("absent");
    fs::write(
        d.join("two.h"),
        "#define A_H \"present.h\"\n#define A_H \"absent.h\"\n",
    )
    .unwrap();
    fs::write(d.join("present.h"), "\n").unwrap();
    let got = macro_arm_headers(&d, std::slice::from_ref(&d), &[d.join("two.h")]);
    let names: Vec<String> = got
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert!(names.contains(&"present.h".to_string()), "{names:?}");
    assert!(
        !names.contains(&"absent.h".to_string()),
        "a missing arm is not an input: {names:?}"
    );
}

/// AN ARM THAT NAMES A DIRECTORY IS NOT A HEADER. which 2.25's sys.h
/// defines `SLASHES` and `DEFAULT_HOMEDIR` once per platform, and the
/// non-Windows arm of each is `"/"`. That arm is absolute and `/` exists,
/// so it came back as an include, and the upload added the root as a tree
/// and died on the recursive-nix socket under /build. A directory arm in
/// the build tree is the same defect without the socket.
#[test]
fn an_arm_naming_a_directory_is_not_returned() {
    let d = scratch("dir-arm");
    fs::create_dir_all(d.join("sub")).unwrap();
    fs::write(
        d.join("sys.h"),
        "#ifdef WIN32\n#define SLASHES \"\\\\/\"\n#define HOME \"sub\"\n\
             #else\n#define SLASHES \"/\"\n#define HOME \"real.h\"\n#endif\n",
    )
    .unwrap();
    fs::write(d.join("real.h"), "\n").unwrap();
    let got = macro_arm_headers(&d, std::slice::from_ref(&d), &[d.join("sys.h")]);
    assert!(
        !got.iter().any(|p| p.as_os_str() == "/"),
        "the root is never a header: {got:?}"
    );
    assert!(
        !got.iter().any(|p| p.is_dir()),
        "a directory arm is never a header: {got:?}"
    );
    assert!(
        got.iter().any(|p| p.ends_with("real.h")),
        "a file arm beside a directory arm still comes back: {got:?}"
    );
}

/// MESA-LIBCLC 22.1.8.3, THE REAL SHAPE. `__CLC_BODY` is defined once per
/// `clc_*.h` with an ANGLE-bracket body, and `gentype.inc` includes it by
/// name. The reader matched the quoted spelling only, so every angle arm
/// was dropped in silence, the header was declared nowhere, and the task
/// died `'clc/shared/binary_decl_with_int_second_arg.inc' file not found`
/// on the `<scratch space>` expansion of `#include __CLC_BODY`.
#[test]
fn an_angle_bracket_macro_arm_is_returned() {
    let d = scratch("angle");
    let clc = d.join("clc/shared");
    fs::create_dir_all(&clc).unwrap();
    // One definition site per arm, as libclc has: each `clc_*.h` names a
    // different `.inc`, so the reader sees two arms and not one value.
    fs::write(
        d.join("a.h"),
        "#define __CLC_BODY <clc/shared/binary_decl_with_int_second_arg.inc>\n",
    )
    .unwrap();
    fs::write(
        d.join("b.h"),
        "#define __CLC_BODY <clc/shared/binary_decl_with_int_third_arg.inc>\n",
    )
    .unwrap();
    fs::write(clc.join("binary_decl_with_int_second_arg.inc"), "\n").unwrap();
    fs::write(clc.join("binary_decl_with_int_third_arg.inc"), "\n").unwrap();

    let got = macro_arm_headers(
        &d,
        std::slice::from_ref(&d),
        &[d.join("a.h"), d.join("b.h")],
    );
    let names: Vec<String> = got
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert!(
        names.contains(&"binary_decl_with_int_second_arg.inc".to_string()),
        "an angle-bracket arm names a file and must be returned; got {names:?}"
    );
    assert!(
        names.contains(&"binary_decl_with_int_third_arg.inc".to_string()),
        "every angle arm is returned, not only one; got {names:?}"
    );
}

/// THE NEGATIVE CONTROL for the arm above, so it cannot be satisfied by
/// accepting any bracketed token. An angle arm resolves exactly as a
/// quoted one does: a file that exists is carried, one that does not is
/// left to the walk, and an arm naming a DIRECTORY is not a header.
#[test]
fn an_angle_arm_is_resolved_and_an_absent_one_is_not_invented() {
    let d = scratch("angle-control");
    fs::create_dir_all(d.join("clc/shared")).unwrap();
    fs::write(d.join("clc/shared/present.inc"), "\n").unwrap();
    fs::create_dir_all(d.join("adir")).unwrap();
    fs::write(
        d.join("a.h"),
        "#define __CLC_BODY <clc/shared/present.inc>\n",
    )
    .unwrap();
    fs::write(
        d.join("b.h"),
        "#define __CLC_BODY <clc/shared/absent.inc>\n#define DIR_ARM <adir>\n",
    )
    .unwrap();

    let got = macro_arm_headers(
        &d,
        std::slice::from_ref(&d),
        &[d.join("a.h"), d.join("b.h")],
    );
    let names: Vec<String> = got
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert!(
        names.contains(&"present.inc".to_string()),
        "an existing angle arm is carried: {names:?}"
    );
    assert!(
        !names.contains(&"absent.inc".to_string()),
        "a missing angle arm is not invented: {names:?}"
    );
    assert!(
        !got.iter().any(|p| p.is_dir()),
        "an angle arm naming a directory is never a header: {got:?}"
    );
}

/// A macro with ONE define site still names a file, and that is the shape
/// production actually has.
///
/// THE TWO TESTS ABOVE BOTH BUILD TWO ARMS, and the reader skips a macro
/// with fewer than two (`paths.len() < 2`) on the reasoning that one arm is
/// the ordinary case the walk already resolved. THAT REASONING IS FALSE
/// FOR AN ANGLE-BRACKET ARM NO EDGE DECLARES: `clc_fabs.h:12` is
/// `#define __CLC_BODY <clc/math/unary_decl.inc>` and it is the ONLY define
/// site, so the arm count is one, the reader skipped it, and mesa-libclc
/// died exactly as the quoted-arm case did before `8622e7a`:
///
///     gentype.inc:89:10: fatal error: 'clc/math/unary_decl.inc' file not found
///
/// A fixture written with two arms cannot see this - it is the same class as
/// `a_negative_control_must_carry_the_pair`, one level up: the test was
/// written to the shape that passes rather than the shape that fails.
#[test]
fn a_macro_with_one_define_site_still_names_its_arm() {
    let d = scratch("angle-single");
    fs::create_dir_all(d.join("clc/math")).unwrap();
    fs::write(d.join("clc/math/unary_decl.inc"), "\n").unwrap();
    // ONE site, as production has, and the file it names exists.
    fs::write(
        d.join("clc_fabs.h"),
        "#define __CLC_BODY <clc/math/unary_decl.inc>\n",
    )
    .unwrap();

    let got = macro_arm_headers(&d, std::slice::from_ref(&d), &[d.join("clc_fabs.h")]);
    let names: Vec<String> = got
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert!(
        names.contains(&"unary_decl.inc".to_string()),
        "a single define site still names a file the task must carry; got {names:?}"
    );
}

/// THE PRE-FIX READING, and the name says so: this test asserts the
/// DEFECT, so it goes RED when the fix lands and must be flipped in the
/// same commit that flips the behavior. That is the corpus convention
/// (`run-all.sh`: "each was written to REPRODUCE a defect, so its
/// headline verdict is the PRE-FIX one").
///
/// MEASURED 2026-10-14 on mesa-libclc 22.1.8.3's own failing task
/// (`00s871wf4mwnsyf9m1q15ywiwpsl65px-ninja-build.drv`, parent
/// `fzsash3cjn2vjb4addvnshlhjrhw2dcp-mesa-libclc-22.1.8.3.drv`), read from
/// the derivation's `args`, not from a round summary:
///
///     cd /build/source/build && clang ... -I/build/source/clc/include
///       -I/build/source/clc/lib/generic/math ...
///
/// The build dir is `/build/source/build` and BOTH `-I` directories sit
/// ABOVE it. `include_dirs_named` DROPS every absolute entry it cannot
/// `strip_prefix(build_dir)` (its own `Err(_) => continue`), so the arm
/// resolver is handed an EMPTY list, falls to `build_dir.join(<arm>)` =
/// `/build/source/build/clc/shared/unary_decl.inc`, finds no file, and
/// silently drops the arm. The task's own input set corroborates it: the
/// drv declares `../clc/include/clc/integer/clc_clz.h` and
/// `../clc/include/clc/integer/gentype.inc` (literal includes, which the
/// SCANNER resolves through its own flag reader) and NOT
/// `clc/shared/unary_decl.inc` (a macro operand, resolved by this reader
/// through the other one). TWO READERS OF ONE FLAG SET, diverging: this is
/// exactly what `include_dirs_as_given`'s doc comment warns about, and it
/// already exists and is already used by the forced-include reader.
///
/// THE FIX IS LANDED, and this test names the whole mechanism so a
/// regression points at the step that broke. The reader is handed the
/// command's OWN include directories, with an absolute entry kept as a
/// CLIMB (`../clc/include`) rather than either dropped (the defect) or
/// passed through absolute (which the wiring filters then drop in
/// silence - the trap this file records at length).
#[test]
fn an_arm_above_the_build_dir_resolves_through_the_include_chain() {
    use super::include_dirs_as_given;
    use super::relative_from;
    let root = Scratch::new(format!("nn-arm-above-{}", std::process::id()));
    let build = root.join("build");
    fs::create_dir_all(root.join("clc/include/clc/integer")).unwrap();
    fs::create_dir_all(root.join("clc/include/clc/shared")).unwrap();
    fs::create_dir_all(&build).unwrap();
    fs::write(root.join("clc/include/clc/shared/unary_decl.inc"), "\n").unwrap();
    let header = root.join("clc/include/clc/integer/clc_clz.h");
    fs::write(&header, "#define __CLC_BODY <clc/shared/unary_decl.inc>\n").unwrap();

    // THE COMMAND AS PRODUCTION SPELLS IT: absolute `-I`s above the
    // build dir. Read from mesa-libclc's failing task
    // `00s871wf4mwnsyf9m1q15ywiwpsl65px-ninja-build.drv`.
    let cmdline = format!(
        "clang -I{0}/clc/include -I{0}/clc/lib/generic/math -c a.cl -o a.bc",
        root.display()
    );

    // THE PROCESS RUNS IN THE BUILD DIR, as `cli::run` makes it
    // (`set_current_dir(build_dir)`), and the reader resolves a
    // RELATIVE include dir against that cwd. A test that does not chdir
    // resolves every relative entry against the repo root and reads a
    // fix as broken - so chdir here is part of the fixture, not
    // convenience. The lock is taken because the cwd is PROCESS-GLOBAL
    // and cargo runs tests on threads: without it this test and the
    // other chdir tests in this file interleave and fail at random.
    let _cwd = CHDIR_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let prev = std::env::current_dir().unwrap();
    std::env::set_current_dir(&build).unwrap();
    let named: Vec<PathBuf> = super::include_dirs_named(&cmdline, &build)
        .into_iter()
        .map(PathBuf::from)
        .collect();
    let dirs: Vec<PathBuf> = include_dirs_as_given(&cmdline)
        .into_iter()
        .filter_map(|dir| {
            let p = PathBuf::from(&dir);
            if p.is_absolute() {
                relative_from(&p, &build)
            } else {
                Some(p)
            }
        })
        .collect();
    let from_named = macro_arm_headers(&build, &named, std::slice::from_ref(&header));
    let got = macro_arm_headers(&build, &dirs, std::slice::from_ref(&header));
    std::env::set_current_dir(prev).unwrap();

    // THE NEGATIVE CONTROL, FIRST, because it is the defect: the
    // task-creation reader drops both entries, and a reader handed THAT
    // list finds nothing. Without this arm the test would pass on a
    // build_dir.join() that happened to work, which is what made the
    // class invisible for as long as it was.
    assert!(
        named.is_empty(),
        "include_dirs_named drops an absolute -I above the build dir; got {named:?}"
    );
    assert!(
        from_named.is_empty(),
        "control: the task-creation list resolves nothing; got {from_named:?}"
    );

    let names: Vec<String> = got
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert!(
        names.contains(&"unary_decl.inc".to_string()),
        "the arm resolves above the build dir and must be carried; got {names:?}"
    );
    // AND THE SPELLING SURVIVES THE WIRING FILTERS: relative, and inside
    // the project tree. An absolute result here would be dropped
    // downstream and read as a fix that changed nothing.
    for p in &got {
        assert!(
            p.is_relative(),
            "a reader must emit a relative spelling or the wiring drops it; got {p:?}"
        );
    }
}

/// SHAPE B, THE DEFINE SITE IN THE TRANSLATION UNIT'S OWN BODY.
///
/// THE FIXTURE IS PRODUCTION'S GEOMETRY, read from mesa-libclc's source:
/// `clc/lib/generic/math/clc_native_log.cl:14` carries
/// `#define __CLC_BODY <clc/shared/unary_def.inc>` in its OWN TEXT, its
/// includes (`clc/internal/clc.h`, `clc/math/gentype.inc`) define
/// nothing, and `clc/shared/unary_def.inc` is named by NO header anywhere
/// in the tree (99 define sites, all `.cl`, zero `.h`). 27 of that
/// package's `clc/lib/generic` units do exactly this, so fixing shape A
/// alone unmasks this one rather than closing the package.
///
/// WHAT MAKES IT PASS: the unit is in the DECLARED INPUT SET, which is
/// what `files` holds at the call site, and the caller now adds those to
/// the set the reader scans for defines. Handing the reader ONLY the
/// includes reproduces the defect, and that is the negative control.
#[test]
fn a_define_in_the_translation_units_own_body_names_its_arm() {
    use super::relative_from;
    let root = Scratch::new(format!("nn-arm-body-{}", std::process::id()));
    let build = root.join("build");
    fs::create_dir_all(root.join("clc/include/clc/shared")).unwrap();
    fs::create_dir_all(root.join("clc/math")).unwrap();
    fs::create_dir_all(&build).unwrap();
    fs::write(root.join("clc/include/clc/shared/unary_def.inc"), "\n").unwrap();
    // The unit itself: the define lives HERE and nowhere else.
    let unit = root.join("clc/math/clc_native_log.cl");
    fs::write(
            &unit,
            "#include <clc/internal/clc.h>\n#define __CLC_BODY <clc/shared/unary_def.inc>\n#include <clc/math/gentype.inc>\n",
        )
        .unwrap();
    // The only other file the scan reaches, and it defines nothing.
    let inc = root.join("clc/math/gentype.inc");
    fs::write(&inc, "#include __CLC_BODY\n").unwrap();

    // Same global-cwd contract as the arm above, so the same lock.
    let _cwd = CHDIR_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let prev = std::env::current_dir().unwrap();
    std::env::set_current_dir(&build).unwrap();
    let dirs: Vec<PathBuf> = vec![
        relative_from(&root.join("clc/include"), &build).unwrap(),
        relative_from(&root.join("clc/math"), &build).unwrap(),
    ];
    // NEGATIVE CONTROL: the includes alone, which is what `declaring` was
    // drawn from. The unit's define is invisible and the arm is dropped.
    let without_unit = macro_arm_headers(&build, &dirs, std::slice::from_ref(&inc));
    // SUBJECT: includes PLUS the unit, which is what the caller passes.
    let with_unit = macro_arm_headers(&build, &dirs, &[inc.clone(), unit.clone()]);
    std::env::set_current_dir(prev).unwrap();

    let name_of = |v: &[PathBuf]| -> Vec<String> {
        v.iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect()
    };
    assert!(
        name_of(&without_unit).is_empty(),
        "control: the arm is invisible when only includes are scanned; got {:?}",
        name_of(&without_unit)
    );
    assert!(
        name_of(&with_unit).contains(&"unary_def.inc".to_string()),
        "the unit's own define names an arm and must be carried; got {:?}",
        name_of(&with_unit)
    );
}

#[test]
fn an_edited_header_is_read_again() {
    // The parse is remembered per process, and a configure step or an earlier
    // step can rewrite a header while the driver runs.
    let d = std::env::temp_dir().join(format!("nn-macro-edit-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    for f in ["old.h", "newer.h"] {
        std::fs::write(d.join(f), "").unwrap();
    }
    let dirs = std::slice::from_ref(&d);
    let header = d.join("config.h");
    std::fs::write(&header, "#define BODY <old.h>\n").unwrap();
    let before = macro_arm_headers(&d, dirs, std::slice::from_ref(&header));
    std::fs::write(&header, "#define BODY <newer.h>\n").unwrap();
    let after = macro_arm_headers(&d, dirs, std::slice::from_ref(&header));
    std::fs::remove_dir_all(&d).unwrap();
    assert_eq!(before, [d.join("old.h")]);
    assert_eq!(after, [d.join("newer.h")]);
}
