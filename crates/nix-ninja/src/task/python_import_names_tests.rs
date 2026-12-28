use super::python_import_names;

#[test]
fn finds_import_and_from_first_segment() {
    let d = std::env::temp_dir().join(format!("nn-imports-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(
        d.join("__init__.py"),
        "import os\nfrom markupsafe import Markup\nfrom .environment import E\nimport sys, re\n",
    )
    .unwrap();
    let names = python_import_names(&d).unwrap();
    assert!(names.contains(&"markupsafe".to_string()));
    assert!(names.contains(&"os".to_string()));
    // relative import's first segment is empty and must not appear
    assert!(!names.contains(&"".to_string()));
    std::fs::remove_dir_all(&d).unwrap();
}

// The protoc-gen-ts_proto.py shape: an executable env-shebang
// script exec'd directly inside a sandbox with no /usr/bin/env.
// The negative half matters as much: a non-executable file and an
// exotic shebang must both pass through unpatched.
#[test]
fn env_shebang_patched_only_when_exec_and_simple() {
    use std::os::unix::fs::PermissionsExt;
    let d = std::env::temp_dir().join(format!("nn-shebang-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let exec = d.join("plugin.py");
    std::fs::write(&exec, "#!/usr/bin/env sh\nbody\n").unwrap();
    std::fs::set_permissions(&exec, std::fs::Permissions::from_mode(0o755)).unwrap();
    let patched = super::patched_env_shebang(&exec, &std::fs::metadata(&exec).unwrap())
        .unwrap()
        .expect("patched");
    let out = std::fs::read_to_string(&patched).unwrap();
    assert!(out.starts_with("#!/") && !out.contains("/usr/bin/env"));
    assert!(out.ends_with("body\n"));
    assert_ne!(
        std::fs::metadata(&patched).unwrap().permissions().mode() & 0o111,
        0
    );
    let plain = d.join("data.py");
    std::fs::write(&plain, "#!/usr/bin/env sh\nbody\n").unwrap();
    std::fs::set_permissions(&plain, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(
        super::patched_env_shebang(&plain, &std::fs::metadata(&plain).unwrap())
            .unwrap()
            .is_none()
    );
    let exotic = d.join("exotic.py");
    std::fs::write(&exotic, "#!/usr/bin/env -S sh -e\nbody\n").unwrap();
    std::fs::set_permissions(&exotic, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(
        super::patched_env_shebang(&exotic, &std::fs::metadata(&exotic).unwrap())
            .unwrap()
            .is_none()
    );
    // The copy lives only until its upload; the caller removes it.
    super::upload_temp_done(Some(patched.clone()));
    assert!(!patched.exists(), "shebang copy left in the temp dir");
    std::fs::remove_dir_all(&d).unwrap();
}

// The json_parse.py shape: a MANDATORY import indented inside a
// try/finally whose only job is restoring sys.path around it. The
// column-0-only scanner missed it (65 task failures, round 66).
#[test]
fn finds_indented_import_in_try_block() {
    let d = std::env::temp_dir().join(format!("nn-imports-ind-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(
            d.join("json_parse.py"),
            "import sys\ntry:\n  sys.path.insert(0, p)\n  import json_comment_eater\nfinally:\n  sys.path = s\n",
        )
        .unwrap();
    let names = python_import_names(&d).unwrap();
    assert!(names.contains(&"json_comment_eater".to_string()));
    std::fs::remove_dir_all(&d).unwrap();
}

// The syncqt shape (round 74): a command that cd's into a subdir and
// reads an @-file whose content carries absolute host paths. The
// rewrite must compensate every emitted ../ chain by the cd depth,
// and the in-build-dir prefix (ups=0 uncompensated) must gain
// exactly the compensation - that arithmetic is the fix.
/// The build directory itself, which is not the same question as a
/// path under it. `-I<build_dir>` carries no trailing separator, so the
/// pattern that rewrites children could not match it and it fell through
/// to the parent rule as `-I../<basename>` - the same directory on the
/// host, and a directory that does not exist inside the sandbox, where
/// only the build tree's own subtree is mirrored.
#[test]
fn the_build_directory_itself_becomes_dot() {
    let bd = std::path::Path::new("/tmp/x/build/CMakeFiles/Verify");
    assert_eq!(
        super::rewrite_ancestor_paths("cc -I/tmp/x/build/CMakeFiles/Verify -c a.c", bd),
        "cc -I. -c a.c"
    );
}

/// And a child still resolves to the child, which is the case that
/// already worked and must not move.
#[test]
fn a_path_under_the_build_directory_is_unchanged_by_the_new_rule() {
    let bd = std::path::Path::new("/tmp/x/build/CMakeFiles/Verify");
    assert_eq!(
        super::rewrite_ancestor_paths("cc -I/tmp/x/build/CMakeFiles/Verify/sub -c a.c", bd),
        "cc -Isub -c a.c"
    );
}

/// A sibling whose name EXTENDS the build directory's must not be
/// rewritten. A plain string replace would turn `VerifyFoo` into `.Foo`,
/// inventing a path that was never on the command line.
#[test]
fn a_longer_sibling_name_is_not_a_match() {
    let bd = std::path::Path::new("/tmp/x/build/CMakeFiles/Verify");
    assert_eq!(
        super::rewrite_ancestor_paths("cc -I/tmp/x/build/CMakeFiles/VerifyFoo -c a.c", bd),
        "cc -I../VerifyFoo -c a.c"
    );
}

/// With a `cd <subdir> &&` prologue the bare form takes the same
/// compensation the children get: one level down means the build
/// directory is `..`, not `.`.
#[test]
fn the_bare_form_takes_the_cd_compensation_too() {
    let bd = std::path::Path::new("/tmp/x/build/CMakeFiles/Verify");
    assert_eq!(
        super::rewrite_ancestor_paths_ups("cc -I/tmp/x/build/CMakeFiles/Verify -c a.c", bd, 1),
        "cc -I.. -c a.c"
    );
}

/// The walk stops above a shallow ancestor, and nothing ran that stop.
/// Both arms above terminate before it changes any output, so deleting
/// the `components().count() < 3` break leaves them green. A path under
/// a shallow ancestor is what it protects: `/work` is not mirrored into
/// the sandbox, so rewriting a token under it produces a climb to a
/// directory that does not exist - the same failure the bare-form
/// comment above records, one level further up.
#[test]
fn a_path_under_a_shallow_ancestor_is_left_alone() {
    let bd = std::path::Path::new("/work/qt/build");
    let raw = "cc -I/work/tools/gen -c /work/qt/build/a.c";
    assert_eq!(
        super::rewrite_ancestor_paths_ups(raw, bd, 3),
        "cc -I/work/tools/gen -c ../../../a.c",
        "only the build directory's own subtree may be rewritten"
    );
}

#[test]
fn ancestor_rewrite_compensates_for_cd_depth() {
    use super::{rewrite_ancestor_paths, rewrite_ancestor_paths_ups};
    use std::path::Path;
    let bd = Path::new("/work/qt/build");
    let raw = "/work/qt/build/src/core/api/x\n/work/qt/src/core/api\n";
    assert_eq!(
        rewrite_ancestor_paths_ups(raw, bd, 3),
        "../../../src/core/api/x\n../../../../src/core/api\n"
    );
    // ups=0 delegation unchanged: in-build paths lose the prefix
    // entirely, the source sibling climbs one.
    assert_eq!(
        rewrite_ancestor_paths(raw, bd),
        "src/core/api/x\n../src/core/api\n"
    );
    // The whole-command form: cd target root-relative, everything
    // after the && compensated by its depth (the syncqt-then-touch
    // chain that cost round 74 two re-launches).
    use super::rewrite_cmdline;
    assert_eq!(
            rewrite_cmdline(
                "cd /work/qt/build/src/core/api && tool @/work/qt/build/src/core/api/a && touch /work/qt/build/src/core/api/ts",
                bd
            ),
            "cd src/core/api && tool @../../../src/core/api/a && touch ../../../src/core/api/ts"
        );
    // The syncqt include root, taken from the outputs the rule already
    // declares. Two agreeing outputs name it; one does not, because a
    // single output would make its own parent the "common" root.
    use super::common_include_root;
    use std::path::PathBuf as PB;
    assert_eq!(
        common_include_root(&[
            PB::from("include/QtSvg/QtSvgDepends"),
            PB::from("include/QtSvg/qtsvgversion.h"),
            PB::from("src/svg/Svg_syncqt_timestamp"),
        ]),
        Some(PB::from("include/QtSvg"))
    );
    // Negative controls. A rule with no include outputs declares no tree;
    // two different module trees are not one root and guessing between
    // them would declare a directory the rule does not own.
    assert_eq!(
        common_include_root(&[PB::from("src/svg/Svg_syncqt_timestamp")]),
        None
    );
    assert_eq!(
        common_include_root(&[PB::from("include/QtSvg/a.h"), PB::from("include/QtGui/b.h"),]),
        None
    );
    // One include output is enough - syncqt's own edge declares exactly
    // one, and requiring two rejected the only rule that matters.
    assert_eq!(
        common_include_root(&[
            PB::from("include/QtSvg/only.h"),
            PB::from("src/svg/Svg_syncqt_timestamp"),
        ]),
        Some(PB::from("include/QtSvg"))
    );
    // A repeated output is dropped, order preserved. The positional
    // encoding on the other side makes order load-bearing, so a
    // dedupe that reorders would be a different defect.
    use super::dedup_paths;
    use std::path::PathBuf;
    assert_eq!(
        dedup_paths(&[
            PathBuf::from("src/svg/Svg.version"),
            PathBuf::from("include/QtSvg/QtSvg"),
            PathBuf::from("src/svg/Svg.version"),
        ]),
        vec![
            PathBuf::from("src/svg/Svg.version"),
            PathBuf::from("include/QtSvg/QtSvg"),
        ]
    );
    // Negative control: a list with no repeat must come back untouched,
    // or the helper is deleting outputs rather than duplicates.
    let distinct = vec![PathBuf::from("a"), PathBuf::from("b"), PathBuf::from("c")];
    assert_eq!(dedup_paths(&distinct), distinct);
    // No cd prologue: plain rewrite.
    assert_eq!(rewrite_cmdline("tool /work/qt/build/x", bd), "tool x");
    // A cd target above the build dir - qtsvg's version-script rule.
    // The tail names a file generated into the build dir, so from the
    // source subdir it has to climb out and back down. Before this
    // case existed the command fell through to the plain rewrite and
    // the tail came out build-dir-relative under a different cwd.
    // A cd target above the build dir: the prologue is dropped and the
    // tail is left exactly as the plain rewrite spells it, so the
    // command runs in the build dir where those paths resolve.
    assert_eq!(
            rewrite_cmdline(
                "cd /work/qt/src/svg && cmake -DIN_FILE=/work/qt/build/src/svg/Svg.version.in -P /nix/store/x/G.cmake",
                bd
            ),
            "cmake -DIN_FILE=src/svg/Svg.version.in -P /nix/store/x/G.cmake"
        );
    // Negative control: a store path must survive untouched, because the
    // rewrite stops above three components and a task's tools are all
    // under /nix/store.
    assert_eq!(
        rewrite_cmdline("cd /work/qt/src/svg && /nix/store/t/bin/tool", bd),
        "/nix/store/t/bin/tool"
    );
    // The build dir's own parent, shaderc's check-copyright: the cd
    // target rewrites to a bare `..`, which is an ancestor too.
    assert_eq!(
        rewrite_cmdline(
            "cd /work/qt && /nix/store/p/bin/python3 /work/qt/utils/add_copyright.py --check",
            bd
        ),
        "/nix/store/p/bin/python3 ../utils/add_copyright.py --check"
    );
    // And the descent case is untouched, which is what bounds this
    // change: its prologue stays and its tail keeps the depth
    // compensation every downstream pass reads.
    assert!(rewrite_cmdline(
        "cd /work/qt/build/src/core/api && tool @/work/qt/build/src/core/api/a",
        bd
    )
    .starts_with("cd src/core/api && "));
}

// The idl_parser shape: sys.path.insert into the importer's own
// subtree, path carried through a variable (json_schema_compiler ->
// ppapi/generators/idl_parser.py, 64 task failures, round 72). The
// probe must find a bare module two levels down, and a negative
// control must stay empty.
#[test]
fn finds_module_in_own_subtree() {
    let d = std::env::temp_dir().join(format!("nn-below-{}", std::process::id()));
    std::fs::create_dir_all(d.join("ppapi/generators")).unwrap();
    std::fs::write(d.join("ppapi/generators/idl_parser.py"), "x = 1\n").unwrap();
    let hit = super::find_module_below(&d, "idl_parser", 3).unwrap();
    assert_eq!(hit, d.join("ppapi/generators"));
    assert!(super::find_module_below(&d, "no_such_module", 3).is_none());
    std::fs::remove_dir_all(&d).unwrap();
}

/// A directory that cannot be read skips itself, not the search. `?` on
/// the read returned from the whole function, so one unreadable
/// directory made the module unresolvable and nothing was uploaded for
/// it.
///
/// The blocked directory has to sit where the search actually reads it.
/// Putting it beside the holder proves nothing: the holder is found at
/// the first level and the blocked directory is never opened, so the
/// test passes against the form it is meant to reject. It has to be on
/// the frontier for a level the search must get past.
#[test]
fn an_unreadable_directory_does_not_abort_the_search() {
    use std::os::unix::fs::PermissionsExt;
    let d = std::env::temp_dir().join(format!("nn-below-perm-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let blocked = d.join("aaa-blocked");
    std::fs::create_dir_all(&blocked).unwrap();
    // The holder is one level below the blocked directory's level, so
    // the search must read the blocked directory to descend past it.
    std::fs::create_dir_all(d.join("zzz/holder")).unwrap();
    std::fs::write(d.join("zzz/holder/wanted.py"), "x = 1\n").unwrap();
    std::fs::set_permissions(&blocked, std::fs::Permissions::from_mode(0o000)).unwrap();
    // The fixture must block, or the arm exercises nothing: root reads a
    // 0000 directory, the search never meets an error, and the test
    // passes with the error handling deleted. Fail loudly instead.
    assert!(
        std::fs::read_dir(&blocked).is_err(),
        "fixture does not block this uid (root?), the arm cannot discriminate"
    );

    let got = super::find_module_below(&d, "wanted", 3);

    std::fs::set_permissions(&blocked, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(got, Some(d.join("zzz/holder")));
    std::fs::remove_dir_all(&d).unwrap();
}

/// A listing says what each entry is; a link is what it leads to.
#[test]
fn a_listed_entry_is_a_directory_or_leads_to_one() {
    let d = std::env::temp_dir().join(format!("nn-listed-dir-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("dir")).unwrap();
    std::fs::write(d.join("file"), "").unwrap();
    for (name, to) in [("to-dir", "dir"), ("to-file", "file"), ("to-none", "none")] {
        std::os::unix::fs::symlink(to, d.join(name)).unwrap();
    }
    let mut dirs: Vec<_> = std::fs::read_dir(&d)
        .unwrap()
        .flatten()
        .filter(super::listed_dir)
        .map(|e| e.file_name())
        .collect();
    dirs.sort();
    assert_eq!(dirs, ["dir", "to-dir"]);
    std::fs::remove_dir_all(&d).unwrap();
}

/// A bracket left open joins the lines it spans, trimmed, and a comment ends
/// its line.
#[test]
fn a_logical_line_runs_to_the_bracket_that_closes_it() {
    let text = "a = 1 # (\nb = f(x, # y\n    [z,\n  w])\n  c = '#'\n)\nd[\n e";
    let lines = super::py_logical_lines(text);
    assert_eq!(
        lines,
        ["a = 1", "b = f(x, [z, w])", "  c = '#'", ")", "d[ e"]
    );
    assert!(super::py_logical_lines("").is_empty());
}

/// A path expression begins with a call or with a name bound to a path; a
/// line holding neither is not read.
#[test]
fn a_path_expression_begins_with_a_call_or_a_bound_name() {
    let none = Default::default();
    let bound = std::iter::once(("HERE".to_string(), std::path::PathBuf::from("/s"))).collect();
    let of = |line| super::py_path_expressions(line, &none);
    assert_eq!(of("x = os.path.join(A, 'b')"), ["os.path.join(A, 'b')"]);
    assert_eq!(of("x = pathlib.Path(A)"), ["pathlib.Path(A)"]);
    assert_eq!(of("x = PurePath(A)"), ["PurePath(A)"]);
    assert!(of("x = HERE.parent").is_empty());
    assert_eq!(
        super::py_path_expressions("x = HERE.parent", &bound),
        ["HERE.parent"]
    );
}

/// Asking first whether a directory is named at all changes no rewriting:
/// every command of up to three words out of these, at two depths, against
/// one pass for each ancestor.
#[test]
fn ancestors_are_rewritten_as_one_pass_for_each_did() {
    use super::{replace_path_token, rewrite_ancestor_paths_ups};
    let bd = std::path::Path::new("/w/pkg/sub/build");
    let words = [
        "/w/pkg/sub/build",
        "/w/pkg/sub/build/a.c",
        "-I/w/pkg/sub/build2/x",
        "-I/w/pkg/sub",
        "/w/pkg/sub/",
        "-L/w/pkg:/w/pkg/lib",
        "/w/pkg.txt",
        "/w",
        "/w/other",
        "/x/w/pkg/a",
        "a.c",
    ];
    for at in 0..words.len().pow(3) {
        let pick = |n: u32| words[at / words.len().pow(n) % words.len()];
        let c = format!("{} {} {}", pick(0), pick(1), pick(2));
        for extra in [0, 2] {
            let mut want = c.clone();
            for (n, dir) in ["/w/pkg/sub/build", "/w/pkg/sub", "/w/pkg"]
                .iter()
                .enumerate()
            {
                let up = "../".repeat(n + extra);
                want = want.replace(&format!("{dir}/"), &up);
                let bare = up.strip_suffix('/').unwrap_or(".");
                want = replace_path_token(&want, dir, bare);
            }
            assert_eq!(rewrite_ancestor_paths_ups(&c, bd, extra), want, "{c}");
        }
    }
}
