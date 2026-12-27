use super::*;

/// opencv 4.13.0's core kernel edge, verbatim from the kept build.ninja.
const CL2CPP: &str = "cd /build/source/build/modules/core && /nix/store/7yy1d055r9sdx22r02bqbpb0x66ms3m4-cmake-4.4.3/bin/cmake -DMODULE_NAME=core -DCL_DIR=/build/source/modules/core/src/opencl -DOUTPUT=/build/source/build/modules/core/opencl_kernels_core.cpp -P /build/source/cmake/cl2cpp.cmake";

#[test]
fn opencvs_kernel_generator_declares_its_header() {
    let bd = Path::new("/build/source/build");
    let hpp = PathBuf::from("modules/core/opencl_kernels_core.hpp");
    assert_eq!(cl2cpp_header(CL2CPP, bd), Some(hpp.clone()));
    let declared = [PathBuf::from("modules/core/opencl_kernels_core.cpp")];
    assert_eq!(undeclared_outputs(&declared, Some(CL2CPP), bd), vec![hpp]);
    // Another -P script with the same -DOUTPUT declares nothing.
    let other = CL2CPP.replace("cl2cpp.cmake", "cl2cpp_other.cmake");
    assert!(cl2cpp_header(&other, bd).is_none());
    assert!(undeclared_outputs(&declared, Some(&other), bd).is_empty());
    // An OUTPUT outside the build dir is not this task's to declare.
    let outside = CL2CPP.replace("-DOUTPUT=/build/source/build/", "-DOUTPUT=/build/source/");
    assert!(cl2cpp_header(&outside, bd).is_none());
    // The A spelling: the same edge as rewrite_cmdline respells it.
    let rewritten = rewrite_cmdline(CL2CPP, bd);
    assert!(rewritten.contains("-DOUTPUT=../../"), "{rewritten}");
    assert_eq!(
        cl2cpp_header(&rewritten, bd),
        Some(PathBuf::from("modules/core/opencl_kernels_core.hpp"))
    );
}

#[test]
fn create_symlink_link_is_an_output_with_and_without_cd() {
    let bd = Path::new("/build/source/build-dist");
    // lz4's literal shape: cd into the build dir first.
    let v = undeclared_outputs(
            &[],
            Some("cd /build/source/build-dist && /nix/store/x-cmake/bin/cmake -E create_symlink lz4 lz4cat"),
            bd,
        );
    assert_eq!(v, vec![PathBuf::from("lz4cat")]);
    // No cd prefix: link resolves against the build dir.
    let v = undeclared_outputs(&[], Some("cmake -E create_symlink hello hellocat"), bd);
    assert_eq!(v, vec![PathBuf::from("hellocat")]);
    // A cd elsewhere: link comes back build-dir-relative.
    let v = undeclared_outputs(
        &[],
        Some("cd /build/source/build-dist/sub && cmake -E create_symlink a b"),
        bd,
    );
    assert_eq!(v, vec![PathBuf::from("sub/b")]);
    // Negative control: an unrelated -E command adds nothing.
    let v = undeclared_outputs(&[], Some("cmake -E copy a b"), bd);
    assert!(v.is_empty());
}

#[test]
fn a_post_build_symlink_resolves_against_its_own_cd_and_not_the_build_dir() {
    // glslang 16.2.0: an `add_custom_command(TARGET ... POST_BUILD)` is
    // appended to the target's own link rule, so the `cd` sits in the
    // MIDDLE of the command and the link is written one directory below
    // the build root. Declared at the root it is an output no command
    // wrote.
    let bd = Path::new("/build/source/build");
    let v = undeclared_outputs(
            &[],
            Some(
                ": && /nix/store/x-gcc/bin/g++ -o StandAlone/glslang StandAlone/x.o                  && cd /build/source/build/StandAlone                  && /nix/store/y-cmake/bin/cmake -E create_symlink glslang glslangValidator",
            ),
            bd,
        );
    assert_eq!(v, vec![PathBuf::from("StandAlone/glslangValidator")]);

    // A relative cd composes against the base in effect, and a second
    // cd replaces the first rather than stacking on the build root.
    let v = undeclared_outputs(
        &[],
        Some("cd sub && cd deeper && cmake -E create_symlink a b"),
        bd,
    );
    assert_eq!(v, vec![PathBuf::from("sub/deeper/b")]);
}

#[test]
fn a_builder_path_is_the_store_one_unless_a_stable_one_is_configured() {
    // Unconfigured, both binaries keep the spelling every emitted
    // derivation has always carried, and the ABI is irrelevant there:
    // the store path is already the generation. This is the arm that
    // says the knob costs nothing while it is off, and it is taken with
    // the ABI BOTH ways so a guard written on the wrong condition, one
    // refusing whenever the ABI is unset, fails here rather than passing
    // as a stricter rule.
    assert_eq!(
        builder_path(
            None,
            None,
            "/nix/store/aaa-nix-ninja-task-0.1.0",
            "nix-ninja-task"
        )
        .unwrap(),
        "/nix/store/aaa-nix-ninja-task-0.1.0/bin/nix-ninja-task"
    );
    assert_eq!(
        builder_path(
            None,
            Some("1"),
            "/nix/store/bbb-nix-ninja-0.1.0",
            "nix-ninja"
        )
        .unwrap(),
        "/nix/store/bbb-nix-ninja-0.1.0/bin/nix-ninja"
    );
    // Configured, the store path is out of the string entirely, which is
    // the whole point: two binaries must give one answer.
    let stable = Some("/nn/bin/nix-ninja-task");
    let abi = Some("1");
    assert_eq!(
        builder_path(
            stable,
            abi,
            "/nix/store/aaa-nix-ninja-task-0.1.0",
            "nix-ninja-task"
        )
        .unwrap(),
        builder_path(
            stable,
            abi,
            "/nix/store/ccc-nix-ninja-task-0.1.0",
            "nix-ninja-task"
        )
        .unwrap(),
    );
    assert_eq!(
        builder_path(
            stable,
            abi,
            "/nix/store/aaa-nix-ninja-task-0.1.0",
            "nix-ninja-task"
        )
        .unwrap(),
        "/nn/bin/nix-ninja-task"
    );
}

/// THE MISCONFIGURATION THE KNOB MAKES REACHABLE, and it is the one
/// failure this design adds rather than removes. A stable builder with no
/// generation keys every task derivation on nothing, so a later change to
/// what a task writes reuses banked outputs silently and forever. The
/// three arms above are the control this one needs: an unconditional
/// error satisfies the refusal and fails them, which is what a guard
/// written as "no ABI, no emission" would be.
/// THE BINARY IS NOT REQUIRED ON PATH WHERE IT IS NOT KEYED. A consumer
/// that reads the driver through the sandbox mount drops it from its
/// inputs, so it is absent from PATH; resolving it anyway failed every
/// task. The control arm proves the unset case still resolves, so the
/// stable arm passes for the knob and not because nothing ever resolves.
#[test]
fn a_stable_builder_needs_no_binary_on_path() {
    let store_dir = StoreDir::default();
    let on_path = |exe: &str| in_store(&store_dir, exe, which_store_path_opt(&store_dir, exe)?);
    assert!(unless_stable(
        Some("/nn-task/bin/nix-ninja-task".into()),
        "nn-no-such-binary-anywhere",
        on_path
    )
    .unwrap()
    .is_none());
    assert!(
        unless_stable(None, "nn-no-such-binary-anywhere", on_path).is_err(),
        "unset, an absent binary must still fail"
    );
    assert!(keyed(&None).is_err());
    assert_eq!(keyed_store_path(&store_dir, &None), "");
}

/// TWO TOOL RULES A ROUND FAILED ON, pinned through `Tools::resolved_by`
/// with a fixture lookup, so no PATH is touched. hicolor-icon-theme has no
/// compile edge and no `cc` on PATH, so building `Tools` must not need
/// one (`7fb756e`), while a task that does is still refused. colord's and
/// libgweather's `g-ir-scanner` runs `ldd` by bare name, so a resolving
/// `ldd` must reach `script_tools`, which every task's PATH and inputs
/// carry (`ab1de1f`). Reverting either fix fails this; the host suite
/// could not see either, since host `cc` is not a store path and nothing
/// read `SCRIPT_TOOLS`'s members.
#[test]
fn tools_need_no_cc_and_carry_ldd_when_it_resolves() {
    let store_dir = StoreDir::default();
    let sp = |name: &str| -> StorePath {
        format!("00000000000000000000000000000000-{name}")
            .parse()
            .unwrap()
    };
    let glibc_bin = sp("glibc-2.42-bin");
    let lookup = |name: &str| -> Result<Option<StorePath>> {
        match name {
            "bash" | "coreutils" | "nix" | "nix-ninja" | "nix-ninja-task" | "patchelf" => {
                Ok(Some(sp(name)))
            }
            "ldd" => Ok(Some(glibc_bin.clone())),
            _ => Err(anyhow!("{name}: not on PATH")),
        }
    };
    let tools =
        Tools::resolved_by(&store_dir, lookup).expect("no cc on PATH must not stop building Tools");
    assert!(tools.cc.is_none());
    assert!(
        tools.require_cc().is_err(),
        "a task that needs cc is still refused"
    );
    assert_eq!(
        tools.script_tools,
        vec![glibc_bin.clone()],
        "the resolving ldd is carried; the absent script tools are not"
    );
}

#[test]
fn a_stable_builder_without_a_generation_is_refused() {
    let e = builder_path(
        Some("/nn/bin/nix-ninja-task"),
        None,
        "/nix/store/aaa-nix-ninja-task-0.1.0",
        "nix-ninja-task",
    )
    .expect_err("a stable builder with no ABI must not emit");
    let msg = e.to_string();
    // The message has to name the variable an operator sets, not merely
    // report that something is wrong: this fires inside a build log
    // thousands of lines long.
    assert!(
        msg.contains("NIX_NINJA_TASK_ABI"),
        "the refusal must name the variable: {msg}"
    );
    assert!(
        msg.contains("/nn/bin/nix-ninja-task"),
        "the refusal must name the configured path: {msg}"
    );
}

/// A NON-ABSOLUTE VALUE USED TO BE DISCARDED IN SILENCE, which is the
/// same end state as the refusal above reached by a typo: the reader
/// filtered on a leading slash, so the builder stayed the store path, the
/// keying report stayed quiet because no builder read as configured, and
/// a generation set alongside it re-keyed the bank for nothing. The
/// absolute requirement is real, so it is refused where it can be named.
#[test]
fn a_non_absolute_stable_builder_is_refused_rather_than_discarded() {
    let e = builder_path(
        Some("nn/bin/nix-ninja-task"),
        Some("1"),
        "/nix/store/aaa-nix-ninja-task-0.1.0",
        "nix-ninja-task",
    )
    .expect_err("a relative stable builder must not emit");
    let msg = e.to_string();
    assert!(
        msg.contains("nn/bin/nix-ninja-task"),
        "the refusal must name the configured path: {msg}"
    );
    // The control: the same path made absolute is accepted, so the arm
    // above fails for the spelling and not because every value errors.
    assert_eq!(
        builder_path(
            Some("/nn/bin/nix-ninja-task"),
            Some("1"),
            "/nix/store/aaa-nix-ninja-task-0.1.0",
            "nix-ninja-task",
        )
        .expect("an absolute stable builder with a generation must emit"),
        "/nn/bin/nix-ninja-task"
    );
}

/// THE GENERATION IS NOT A KEY ON ITS OWN. With both binaries still keyed
/// on their store paths a generation distinguishes nothing, so emitting
/// it is a global re-key with no benefit, and `report_keying_once` is
/// silent about it because neither builder is configured.
#[test]
fn a_generation_alone_does_not_reach_the_key() {
    assert_eq!(abi_in_key(false, Some("1".into())), None);
    // Both controls: a generation with a stable builder reaches the key,
    // and a stable builder with no generation has none to carry. Without
    // these, a function returning None unconditionally passes the arm.
    assert_eq!(abi_in_key(true, Some("1".into())), Some("1".into()));
    assert_eq!(abi_in_key(true, None), None);
}

/// A SET BUT UNPARSEABLE LIMIT USED TO READ AS AN UNSET ONE, which is the
/// silent-discard class the builder path readers had: a configured value
/// dropped for being unreadable, with the default supplying a verdict.
/// Gates set this to 0 so that a discovery mechanism is tested rather than
/// the blanket, so the fallback makes a gate pass for the wrong reason.
#[test]
fn an_unparseable_implicit_limit_is_refused_rather_than_defaulted() {
    let e = implicit_inputs_limit(Some("1O".into()), 512)
        .expect_err("a set but unparseable limit must not fall back");
    assert!(e.contains("1O"), "the refusal must name the value: {e}");
    // Both controls, because a function returning Err unconditionally
    // satisfies the arm above: absent falls back to the default, and the
    // zero a gate actually sets is read as zero rather than as absent.
    assert_eq!(implicit_inputs_limit(None, 512), Ok(512));
    assert_eq!(implicit_inputs_limit(Some("0".into()), 512), Ok(0));
}

#[test]
fn a_cd_walk_normalises_dotdot_and_a_leading_relative_cd() {
    let bd = Path::new("/build/source/build");
    // `..` REACHES THIS CODE: the driver rewrites an ancestor cd target
    // to a bare `..` (shaderc). `Path::join` does not collapse it, and a
    // declared output spelled `sub/../b` is a second spelling of a path
    // that already has one, which is the collision the dav1d and dtc rows
    // are about.
    let v = undeclared_outputs(
        &[],
        Some("cd sub && cd .. && cmake -E create_symlink a b"),
        bd,
    );
    assert_eq!(v, vec![PathBuf::from("b")]);
    // A leading RELATIVE cd composes against the build dir rather than
    // being taken as the base outright.
    let v = undeclared_outputs(&[], Some("cd sub && cmake -E create_symlink a b"), bd);
    assert_eq!(v, vec![PathBuf::from("sub/b")]);
}

#[test]
fn preprocessor_fallback_adds_to_the_scan_rather_than_replacing_it() {
    // gnum4-1.4.21, 2026-08-24. quotearg.c trips the computed-include
    // detector, so the driver fell back to `gcc -MM`. That depfile omits
    // every header gcc marks as a system header, and gnulib writes
    // `#pragma GCC system_header` into the wchar.h it GENERATES INTO THE
    // BUILD DIRECTORY - so the fallback dropped a file that had to be
    // materialized, the task compiled against the system wchar.h, and it
    // died on an implicit declaration of mbszero.
    //
    // The second assertion is the negative control: a "fix" that simply
    // kept `scanned` and discarded the depfile satisfies the first one,
    // so the computed include the preprocessor exists to find has to
    // survive as well, or this test passes on a reintroduced kwsys bug.
    let scanned = vec![
        PathBuf::from("quotearg.c"),
        PathBuf::from("wchar.h"),
        PathBuf::from("limits.h"),
    ];
    let preprocessed = vec![
        PathBuf::from("quotearg.c"),
        PathBuf::from("cmsys/Directory.hxx"),
    ];
    let scanned = scanned.into_iter().map(Cow::from).collect();
    let got = merge_scan_and_preprocessor(scanned, preprocessed);
    assert!(
        got.contains(&PathBuf::from("wchar.h").into()),
        "the scan's pragma-marked build-dir header was dropped: {got:?}"
    );
    assert!(
        got.contains(&PathBuf::from("cmsys/Directory.hxx").into()),
        "the preprocessor's computed include was dropped: {got:?}"
    );
    assert_eq!(
        got.iter()
            .filter(|p| ***p == *Path::new("quotearg.c"))
            .count(),
        1,
        "the overlap was declared twice: {got:?}"
    );
}

/// glib, and the FIFTH member of the empty-parent class. A one-component
/// relative directory has parent `Some("")`, `read_dir("")` is ENOENT,
/// and the error propagates out of the closure walk, so the whole
/// invocation dies naming no file. Twelve dependents stood behind glib.
///
/// CALLS THE LISTING RATHER THAN THE HELPER, because the helper was
/// already correct and already tested while this site did not ask it.
/// The assertion is the fourth site's shape: no input yields a path that
/// cannot be opened.
///
/// The second assertion is the one the obvious repair fails. Resolving
/// the empty parent to `.` respells every entry, so a path comparison
/// stops recognizing the directory as itself and re-queues it.
#[test]
fn a_one_component_relative_dir_lists_siblings_and_excludes_itself() {
    let _g = CHDIR_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // NOT KEYED ON THE PID ALONE: a name that recurs across runs makes a
    // stale directory another run's fixture, which is a live flake in
    // this repository's own suite.
    let uniq = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let d = std::env::temp_dir().join(format!("nn-uncle-{}-{uniq}", std::process::id()));
    std::fs::create_dir_all(d.join("gio")).unwrap();
    std::fs::create_dir_all(d.join("glib")).unwrap();

    let prev = std::env::current_dir().unwrap();
    std::env::set_current_dir(&d).unwrap();
    let got = sibling_dirs_of(Path::new("gio"));
    std::env::set_current_dir(prev).unwrap();
    let got = got.expect("a one-component relative dir must not read as ENOENT");

    let names: Vec<_> = got.iter().filter_map(|p| p.file_name()).collect();
    assert!(
        names.iter().any(|n| *n == "glib"),
        "the sibling beside it must be listed: {names:?}"
    );
    assert!(
        !names.iter().any(|n| *n == "gio"),
        "a directory is not its own sibling, whatever the parent is \
             spelled as: {names:?}"
    );

    // THE SPELLING IS THE SECOND HALF, and it is the residual the first
    // version of this fix shipped. A returned `./glib` is a second name
    // for one directory; the capped walk's memo and the closure's visited
    // set both key on the exact path, so one directory under two
    // spellings is two full walks and two sets of entries at the placer.
    assert_eq!(
        got,
        vec![std::path::PathBuf::from("glib")],
        "a sibling of a bare name must be spelled as a bare name: {got:?}"
    );

    // A DIRECTORY WITH NO NAME HAS NO SIBLINGS. The closure is seeded
    // with `.` for a script named with no directory component, and
    // reading the parent of `.` returns the working directory's own
    // CHILDREN - described as siblings, spelled unlike the walk's own
    // listing of the same directories, and excluded by nothing because
    // there is no name to compare.
    std::env::set_current_dir(&d).unwrap();
    let dot = sibling_dirs_of(Path::new("."));
    std::env::set_current_dir(std::env::temp_dir()).unwrap();
    assert_eq!(
        dot.expect("a nameless directory is not an error"),
        Vec::<std::path::PathBuf>::new(),
        "the children of the working directory are not its siblings"
    );
    std::fs::remove_dir_all(&d).ok();
}

// LIVES IN THIS CRATE ON PURPOSE, NOT IN deps-infer WHERE ITS SUBJECT IS.
// nix-ninja-task's src fileset covers crates/deps-infer, so ANY edit
// there - a test included - re-keys the task binary, and the task binary
// is an input of every per-TU derivation. Measured 2026-08-24: adding
// this test to c_include_parser.rs moved nix-ninja-task's drvPath from
// 2ai4n9fh to da3j2y88 and would have invalidated all 37,704 banked
// outputs of the campaign. crates/nix-ninja is NOT in that fileset, and
// the function under test is pub, so the coverage costs nothing.
#[test]
fn angle_include_resolves_against_dash_i_dot() {
    // m4-1.4.21, 2026-08-24, the first REAL failure of the campaign that
    // was not a daemon disconnect. gnulib GENERATES a replacement
    // `wchar.h` into the build directory and declares `mbszero` in it;
    // quotearg.c reaches it as `#include <wchar.h>`, an ANGLE include
    // resolved through `-I.` alone, since automake's DEFAULT_INCLUDES is
    // exactly `-I.`. If that header is not materialized into the task,
    // the angle include silently finds the SYSTEM wchar.h, which has no
    // mbszero, and the compile dies with an implicit declaration - a
    // wrong-header failure wearing a missing-prototype message.
    //
    // The failure direction is what makes it worth a test: a quoted
    // include that is missing fails as "No such file", loudly and at the
    // right place. An angle include that is missing SUCCEEDS at finding
    // the wrong file.
    // A POISONED LOCK IS RECOVERED FROM, NOT PROPAGATED. One failing test
    // would otherwise turn every other chdir test into a lock error, and
    // the panic it reports names the mutex rather than the assertion that
    // failed - which is the wrong place to send a reader.
    let _g = CHDIR_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = super::Scratch::new(format!("nn-angle-i-{}", std::process::id()));
    std::fs::write(
        dir.join("wchar.h"),
        b"#ifndef GEN_WCHAR\n#define GEN_WCHAR\nstatic void mbszero(void*p){(void)p;}\n#endif\n",
    )
    .unwrap();
    std::fs::write(dir.join("config.h"), b"#define PACKAGE \"m4\"\n").unwrap();
    std::fs::write(
        dir.join("quotearg.h"),
        b"#ifndef QA_H\n#define QA_H\n#endif\n",
    )
    .unwrap();
    let src = dir.join("quotearg.c");
    std::fs::write(
        &src,
        b"#include <config.h>\n#include \"quotearg.h\"\n#include <wchar.h>\n",
    )
    .unwrap();

    // `-I.` is resolved against the process working directory, which is
    // what the compile itself does, so the test stands where the
    // compiler would.
    let prev = std::env::current_dir().unwrap();
    std::env::set_current_dir(&dir).unwrap();
    let got = deps_infer::c_include_parser::retrieve_c_includes(
        "gcc -I. -g -O2 -c -o q.o quotearg.c",
        vec![PathBuf::from("quotearg.c")],
        None,
    );
    std::env::set_current_dir(prev).unwrap();
    let got = got.unwrap();
    let names: Vec<String> = got
        .iter()
        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .collect();
    assert!(
        names.iter().any(|n| n == "wchar.h"),
        "the generated wchar.h reached only through -I. was not collected: {names:?}"
    );
    // The quoted include is the POSITIVE CONTROL. Without it a walk that
    // collected nothing at all would fail the assertion above for a
    // reason that has nothing to do with angle includes.
    assert!(
        names.iter().any(|n| n == "quotearg.h"),
        "the quoted include was not collected either, so this says nothing \
             about angle includes: {names:?}"
    );
}

/// The step's derivation and the runner's record of it are given one list:
/// what no reader found twice, nothing the edge declares, adopted ones last.
#[test]
fn an_output_written_undeclared_is_listed_once() {
    let bd = Path::new("/b");
    let p = |s: &str| PathBuf::from(s);
    let link = "cmake -E create_symlink hello hellocat";
    let list = |declared: &[PathBuf], cmd, adopted: &[PathBuf]| {
        super::outputs_not_declared(declared, Some(cmd), bd, &[], adopted)
    };
    let adopted = [p("late.txt"), p("hellocat"), p("late.txt"), p("stamp")];
    assert_eq!(
        list(&[p("stamp")], link, &adopted),
        [p("hellocat"), p("late.txt")]
    );
    assert_eq!(
        list(&[p("hellocat")], link, &adopted),
        [p("late.txt"), p("stamp")]
    );
    let copy = "cmake -E copy /src/a.h inc/a.h";
    let stamp = [p("CMakeFiles/copy")];
    assert_eq!(list(&stamp, copy, &[p("inc/a.h")]), [p("inc/a.h")]);
    // A copy onto an input is that input's, not an output.
    let store = harmonia_store_path::StoreDir::default();
    let at = format!("/nix/store/{}-a.h", "0".repeat(32));
    let path = harmonia_store_derivation::derived_path::SingleDerivedPath::Opaque(
        store.parse(&at).unwrap(),
    );
    let input = crate::derived::DerivedFile::new(path, p("inc/a.h"), None);
    assert!(super::outputs_not_declared(&stamp, Some(copy), bd, &[input], &[]).is_empty());
}

/// A program named by its place in the store is looked up once. One named by
/// a link outside the store, as every name off PATH is found, is looked up
/// each time, and so is a program that was not there.
#[test]
fn only_a_program_found_by_its_place_in_the_store_is_kept() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let s = Scratch::new(format!("nn-which-kept-{}", std::process::id()));
    let store = s.join("store");
    let store_dir = StoreDir::new(&store).unwrap();
    let put = |name: &str| {
        let bin = store.join(format!("00000000000000000000000000000000-{name}/bin"));
        std::fs::create_dir_all(&bin).unwrap();
        let tool = bin.join("tool");
        std::fs::write(&tool, "").unwrap();
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        tool
    };
    let ask = |p: &std::path::Path| {
        let found = which_store_path_opt(&store_dir, p.to_str().unwrap()).ok()?;
        found.map(|p| p.name().to_string())
    };

    let link = s.join("tool");
    for name in ["one", "two"] {
        let _ = std::fs::remove_file(&link);
        symlink(put(name), &link).unwrap();
        assert_eq!(ask(&link).as_deref(), Some(name));
    }

    let late = store.join("00000000000000000000000000000000-late/bin/tool");
    assert_eq!(ask(&late), None);
    put("late");
    assert_eq!(ask(&late).as_deref(), Some("late"));
    std::fs::remove_file(&late).unwrap();
    assert_eq!(ask(&late).as_deref(), Some("late"));
}
