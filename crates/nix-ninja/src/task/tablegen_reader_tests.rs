use super::{tablegen_include_closure, tablegen_invocation};

/// THE CLOSURE IS THE DELIVERABLE, NOT THE SEED'S DIRECT INCLUDES.
/// TableGen aborts at the first include it cannot open, so a round's log
/// names one missing file however many are missing - llvm's second one
/// appears zero times in 208M of log because nothing got past the first.
/// A one-level reader therefore moves the failure one file along and
/// looks like a fix. This fixture is two levels deep and the second
/// level is named by no command line, which is the only arrangement
/// that can tell the two apart.
#[test]
fn the_tablegen_closure_is_transitive() {
    let d = std::env::temp_dir().join(format!(
        "nn-tdclose-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(d.join("inc/llvm/CodeGen")).unwrap();
    std::fs::create_dir_all(d.join("inc/llvm/IR")).unwrap();
    std::fs::write(
        d.join("inc/llvm/IR/Intrinsics.td"),
        "include \"llvm/CodeGen/ValueTypes.td\"\n",
    )
    .unwrap();
    std::fs::write(
        d.join("inc/llvm/CodeGen/ValueTypes.td"),
        "// a comment\ninclude \"llvm/CodeGen/SDNodeProperties.td\"\n",
    )
    .unwrap();
    std::fs::write(d.join("inc/llvm/CodeGen/SDNodeProperties.td"), "class P;\n").unwrap();

    let got = tablegen_include_closure(&d, "llvm/IR/Intrinsics.td", &["inc".to_string()], 8192);
    let names: Vec<String> = got
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert!(
        names.iter().any(|n| n == "ValueTypes.td"),
        "the direct include is missing: {names:?}"
    );
    assert!(
        names.iter().any(|n| n == "SDNodeProperties.td"),
        "the TRANSITIVE include is missing, which is the whole defect: {names:?}"
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// ONE ENTRY PER FILE, NOT PER OCCURRENCE, and the fixture is a diamond
/// because that is the shape llvm has: two files including one third.
/// Every entry becomes its own upload, and a re-add of one path takes a
/// fresh bind mount in the task's namespace - failure class 18's
/// multiplier, which exhausted `fs/mount-max` once already. A set at
/// the caller dedupes the RESULT and not the add.
#[test]
fn a_file_included_twice_is_declared_once() {
    let d = std::env::temp_dir().join(format!(
        "nn-tddiamond-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(d.join("inc")).unwrap();
    std::fs::write(
        d.join("inc/seed.td"),
        "include \"a.td\"\ninclude \"b.td\"\n",
    )
    .unwrap();
    std::fs::write(d.join("inc/a.td"), "include \"common.td\"\n").unwrap();
    std::fs::write(d.join("inc/b.td"), "include \"common.td\"\n").unwrap();
    std::fs::write(d.join("inc/common.td"), "class C;\n").unwrap();

    let got = tablegen_include_closure(&d, "seed.td", &["inc".to_string()], 8192);
    let commons = got
        .iter()
        .filter(|p| p.file_name().unwrap() == "common.td")
        .count();
    assert_eq!(commons, 1, "common.td declared {commons} times: {got:?}");
    assert_eq!(
        got.len(),
        3,
        "expected a.td, b.td, common.td once each: {got:?}"
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// THE RESOLUTION ORDER IS TABLEGEN'S AND IT IS NOT THE PREPROCESSOR'S.
/// `SourceMgr::OpenIncludeFile` tries the name verbatim against the
/// working directory, then each `-I` directory. The INCLUDING FILE'S OWN
/// DIRECTORY IS NEVER SEARCHED, so a sibling named without its directory
/// must NOT resolve - reading it as a C quoted include would declare a
/// file the tool cannot open and hide the real absence.
#[test]
fn a_sibling_named_bare_does_not_resolve() {
    let d = std::env::temp_dir().join(format!(
        "nn-tdsib-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(d.join("inc/pkg")).unwrap();
    std::fs::write(d.join("inc/pkg/seed.td"), "include \"sibling.td\"\n").unwrap();
    std::fs::write(d.join("inc/pkg/sibling.td"), "class S;\n").unwrap();

    let got = tablegen_include_closure(&d, "pkg/seed.td", &["inc".to_string()], 8192);
    assert!(
        got.is_empty(),
        "the includer's own directory was searched, which TableGen does not do: {got:?}"
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// THE TOOL IS NOT THE FIRST TOKEN, and reading it there made the
/// reader decline every real invocation. CMake emits custom commands as
/// `cd <subdir> && <tool> ...` and llvm's tblgen edges are custom
/// commands, so a positional read answers `cd`. The fixture that
/// shipped with the reader had no prefix and could not see it.
#[test]
fn a_cd_prefixed_custom_command_is_still_recognised() {
    let args = shell_words::split(
            "cd /build/llvm/lib/Target/X86 && /nix/store/x/bin/llvm-tblgen              -I/build/llvm-src/llvm/include /build/llvm-src/llvm/lib/Target/X86/X86.td              -o X86GenInstrInfo.inc -d X86GenInstrInfo.inc.d",
        )
        .unwrap();
    let got = tablegen_invocation(&args).expect("a cd-prefixed tblgen run must be recognized");
    assert_eq!(got.0, "/build/llvm-src/llvm/lib/Target/X86/X86.td");
    assert_eq!(got.1, vec!["/build/llvm-src/llvm/include".to_string()]);
}

/// The key is the TOOL. A command carrying a `.td` argument that is not
/// a tblgen run reads nothing, because a broad key would have every edge
/// in a graph opening files.
#[test]
fn only_a_tblgen_command_is_read() {
    let mk = |s: &str| shell_words::split(s).unwrap();
    assert!(tablegen_invocation(&mk("cp a.td b.td")).is_none());
    assert!(tablegen_invocation(&mk("gcc -c x.c -o x.o")).is_none());
    let got = tablegen_invocation(&mk(
        "/nix/store/x/bin/llvm-min-tblgen -I /b/llvm/include -Ifoo \
             /b/llvm/include/llvm/IR/Intrinsics.td -o out.inc -d out.inc.d",
    ))
    .expect("a tblgen run must be recognized");
    assert_eq!(got.0, "/b/llvm/include/llvm/IR/Intrinsics.td");
    assert_eq!(
        got.1,
        vec!["/b/llvm/include".to_string(), "foo".to_string()]
    );
}
