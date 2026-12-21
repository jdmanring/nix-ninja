use super::{
    licenses_check_options, licenses_emit_spellings, licenses_invocation, licenses_py_hash,
    licenses_resolve, licenses_resolved_paths, referenced_file_rel, script_path_source_root,
};
use std::fs;
use std::path::{Path, PathBuf};

fn args(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "nn-licenses-{}-{}-{}",
        name,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&d).unwrap();
    d
}

fn write(root: &Path, rel: &str, body: &str) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, body).unwrap();
}

fn basic_root(root: &Path) {
    // A directory named `third_party` is scanned by Python's walk and
    // every child is then required to carry metadata. A synthetic root
    // must satisfy that rule at every level it creates.
    for p in [
        "chrome/test/chromeos/autotest",
        "chrome/test/data",
        "native_client",
        "third_party/android_deps/autorolled",
        "third_party/boringssl/src/third_party/fiat",
        "third_party/devtools-frontend/src/front_end/third_party",
        "tools/page_cycler/acid3",
        "url/third_party/mozilla",
    ] {
        write(root, &format!("{p}/LICENSE"), "additional\n");
        write(
            root,
            &format!("{p}/README.chromium"),
            "Name: additional\nLicense File: LICENSE\n",
        );
    }
    for p in [
        "third_party/android_deps",
        "third_party/boringssl",
        "third_party/boringssl/src",
        "third_party/devtools-frontend",
        "third_party/devtools-frontend/src",
        "third_party/devtools-frontend/src/front_end",
        "third_party/openscreen",
        "third_party/openscreen/src",
        "third_party/openscreen/src/third_party",
        "url/third_party",
    ] {
        write(root, &format!("{p}/LICENSE"), "parent\n");
        write(
            root,
            &format!("{p}/README.chromium"),
            "Name: parent\nLicense File: LICENSE\n",
        );
    }
    write(root, "LICENSE", "root license\n");
    for t in [
        "about_credits.tmpl",
        "about_credits_entry.tmpl",
        "about_credits_reciprocal.tmpl",
    ] {
        write(
            root,
            &format!("components/webui/about/resources/{t}"),
            "template\n",
        );
    }
    // The hashed script and the modules it imports ride every declared
    // set, so every synthetic root carries them.
    for m in [
        "tools/licenses/licenses.py",
        "tools/licenses/spdx_writer.py",
        "build/action_helpers.py",
        "build/gn_helpers.py",
    ] {
        write(root, m, "# synthetic\n");
    }
}

/// The production argv, byte for byte: the qtwebengine edge in
/// `src/core/Release/x86_64` spells `--depfile` apart from its path.
#[test]
fn production_argv_triggers_only_the_credits_walk() {
    let real = args(&[
        "python3.14",
        "../../../../../src/3rdparty/chromium/tools/licenses/licenses.py",
        "--target-os=linux",
        "--depfile",
        "gen/components/resources/about_credits.d",
        "credits",
        "gen/components/resources/about_credits.html",
    ]);
    assert_eq!(
        licenses_invocation(&real),
        Some("../../../../../src/3rdparty/chromium/tools/licenses/licenses.py".into())
    );
    let line = args(&[
        "python3.14",
        "tools/licenses/licenses.py",
        "license_file",
        "gen/LICENSE",
    ]);
    assert_eq!(licenses_invocation(&line), None);
    let gn = args(&[
        "python3.14",
        "tools/licenses/licenses.py",
        "--gn-target=:QtWebEngineCore",
        "credits",
        "out.html",
    ]);
    assert_eq!(licenses_invocation(&gn), None);
    let other = args(&["python3.14", "tools/check.py", "credits", "out.html"]);
    assert_eq!(licenses_invocation(&other), None);
    // `credits` is the SUBCOMMAND, the first positional after the options
    // and their values: a `license_file` edge whose output is named
    // `credits` must not trigger. The old any-token test said yes here,
    // and a license_file run would have been read as the credits walk.
    let named_credits = args(&[
        "python3.14",
        "tools/licenses/licenses.py",
        "license_file",
        "credits",
    ]);
    assert_eq!(licenses_invocation(&named_credits), None);
    let separated = args(&[
        "python3.14",
        "tools/licenses/licenses.py",
        "--target-os",
        "linux",
        "credits",
        "out.html",
    ]);
    assert!(licenses_invocation(&separated).is_some());
}

#[test]
fn hash_guard_names_the_unknown_hash() {
    let d = scratch("hash");
    write(&d, "licenses.py", "print('unknown')\n");
    let got = licenses_py_hash(&d.join("licenses.py")).unwrap();
    assert_eq!(
        got,
        "67e2cc8d1413fd15985c2ddd7e6b4e45ef0aa91b26f5c6a3e0949692be25ca17"
    );
    let root = d.join("root");
    basic_root(&root);
    let err = licenses_resolve(
        &root,
        &d,
        &d.join("build"),
        Path::new(""),
        "licenses.py",
        &args(&["python3.14", "licenses.py", "credits", "out.html"]),
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains(&got), "{err}");
    assert!(err.contains("unknown licenses.py sha256"), "{err}");
}

/// patchShebangs rewrites line 1 to the build's python; the key must not
/// move with it. A file with no `#!` line hashes whole, so the three agree.
#[test]
fn the_interpreter_line_is_not_part_of_the_hash() {
    let d = scratch("shebang");
    write(&d, "upstream.py", "#!/usr/bin/env python3\nprint('x')\n");
    write(
            &d,
            "patched.py",
            "#!/nix/store/x57zgq7xmy32xdb662fh7hs5rd0rrkvw-python3-3.14.10-env/bin/python3\nprint('x')\n",
        );
    write(&d, "bare.py", "print('x')\n");
    let up = licenses_py_hash(&d.join("upstream.py")).unwrap();
    assert_eq!(up, licenses_py_hash(&d.join("patched.py")).unwrap());
    assert_eq!(up, licenses_py_hash(&d.join("bare.py")).unwrap());
}

/// The other side of the same guard: only line 1 is skipped, so a change
/// anywhere in the body still refuses, and a lone `#!` line is the empty
/// body rather than the whole file.
#[test]
fn a_change_after_the_interpreter_line_moves_the_hash() {
    let d = scratch("body");
    write(&d, "a.py", "#!/usr/bin/env python3\nprint('x')\n");
    write(&d, "b.py", "#!/usr/bin/env python3\nprint('y')\n");
    write(&d, "only.py", "#!/usr/bin/env python3");
    assert_ne!(
        licenses_py_hash(&d.join("a.py")).unwrap(),
        licenses_py_hash(&d.join("b.py")).unwrap()
    );
    assert_eq!(
        licenses_py_hash(&d.join("only.py")).unwrap(),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
}

#[test]
fn unmodelled_options_refuse() {
    // Every `=` spelling of an unmodelled option, plus the space form of
    // each value option: the trigger consumes the value, so the check
    // must see the pair too. The production edge spells `--depfile`
    // apart from its path (toolchain.ninja line 39817 of the kept tree).
    let bad_cases: &[&[&str]] = &[
        &["--extra-third-party-dirs=//x"],
        &["--gn-out-dir=out"],
        &["--file-template=x.tmpl"],
        &["--file-template", "x.tmpl"],
        &["--target-os=ios"],
        &["--target-os", "ios"],
    ];
    for bad in bad_cases {
        let mut v = vec!["python3.14", "licenses.py"];
        v.extend(*bad);
        v.extend(["credits", "out.html"]);
        let err = licenses_check_options(&args(&v)).unwrap_err().to_string();
        assert!(err.contains("unmodelled licenses.py option"), "{err}");
        assert!(err.contains(bad[0]), "{err}");
    }
    let good_cases: &[&[&str]] = &[
        &["--enable-warnings"],
        &["--target-os=linux"],
        &["--target-os", "linux"],
        &["--depfile=gen/x.d"],
        &["--depfile", "gen/x.d"],
    ];
    for good in good_cases {
        let mut v = vec!["python3.14", "licenses.py"];
        v.extend(*good);
        v.extend(["credits", "out.html"]);
        assert!(licenses_check_options(&args(&v)).is_ok(), "{good:?}");
    }
}

#[test]
fn unparseable_readme_refuses() {
    let d = scratch("readme");
    let root = d.join("src");
    basic_root(&root);
    write(&root, "third_party/x/LICENSE", "x\n");
    write(
        &root,
        "third_party/x/README.chromium",
        "Name: X\nName: duplicate\n",
    );
    let mut declared = Vec::new();
    let err = licenses_resolved_paths(&root, &mut declared)
        .unwrap_err()
        .to_string();
    assert!(err.contains("duplicate field"), "{err}");
    assert!(err.contains("README.chromium"), "{err}");
}

/// The option check lives inside `licenses_resolve`: an unmodelled option
/// must refuse there too. Deleting the call resolves unknown options
/// silently and this turns green-to-red.
#[test]
fn resolve_refuses_an_unmodelled_option() {
    let d = scratch("resolve-opts");
    let root = d.join("src");
    basic_root(&root);
    let err = licenses_resolve(
        &root,
        &d,
        &d.join("build"),
        Path::new(""),
        "licenses.py",
        &args(&[
            "python3.14",
            "licenses.py",
            "--target-os=ios",
            "credits",
            "out.html",
        ]),
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("unmodelled licenses.py option"), "{err}");
}

/// The emitted spellings must survive the real wiring: every one fed
/// through `referenced_file_rel` has to resolve, both with an empty
/// `cd_dir` and with a `cd` prologue. Emitting build-dir-relative
/// spellings while the edge runs behind a `cd` rebases every file one
/// level too deep and the inputs vanish. Uses the wiring function
/// itself, not a copy of its logic.
#[test]
fn emitted_spellings_survive_the_wiring_with_and_without_a_cd() {
    let d = scratch("wiring");
    let root = d.join("src");
    basic_root(&root);
    write(&root, "third_party/w/LICENSE", "w\n");
    write(
        &root,
        "third_party/w/README.chromium",
        "Name: W\nLicense File: LICENSE\n",
    );
    let store = super::StoreDir::new(Path::new("/nix/store")).unwrap();
    for cd in [PathBuf::new(), PathBuf::from("sub/dir")] {
        let build_dir = root.join("build");
        let cmd_cwd = build_dir.join(&cd);
        fs::create_dir_all(&cmd_cwd).unwrap();
        // Through the resolver's own emit step, not a copy of it: the
        // option and hash guards live in `licenses_resolve` and are
        // pinned by their own tests, since a synthetic script cannot
        // carry the production hash.
        let mut declared = Vec::new();
        licenses_resolved_paths(&root, &mut declared).unwrap();
        let got = licenses_emit_spellings(&declared, &build_dir, &cd);
        assert!(!got.is_empty());
        for p in &got {
            let s = p.to_string_lossy().into_owned();
            assert!(
                referenced_file_rel(&build_dir, &store, &cd, &s).is_some(),
                "cd={cd:?} dropped {s}"
            );
        }
    }
}

#[test]
fn arbitrary_license_name_double_slash_and_copying_fallback() {
    let d = scratch("names");
    let root = d.join("src");
    write(&root, "third_party/a/LICENSE.custom", "a\n");
    write(
        &root,
        "third_party/a/README.chromium",
        "Name: A\nLicense File: LICENSE.custom\n",
    );
    write(&root, "third_party/b/COPYING", "b\n");
    write(
        &root,
        "third_party/b/README.chromium",
        "Name: B\nLicense File: //third_party/shared/LICENSE\n",
    );
    write(&root, "third_party/shared/LICENSE", "shared\n");
    write(
        &root,
        "third_party/shared/README.chromium",
        "Name: shared\nLicense File: LICENSE\n",
    );
    write(&root, "third_party/c/COPYING", "c\n");
    write(
        &root,
        "third_party/c/README.chromium",
        "Name: C\nLicense File: absent\n",
    );
    basic_root(&root);
    let mut got = Vec::new();
    licenses_resolved_paths(&root, &mut got).unwrap();
    assert!(
        got.contains(&root.join("third_party/a/LICENSE.custom")),
        "{got:?}"
    );
    assert!(
        got.contains(&root.join("third_party/shared/LICENSE")),
        "{got:?}"
    );
    assert!(got.contains(&root.join("third_party/c/COPYING")), "{got:?}");
}

/// AbsolutePath strips EVERY leading slash before joining under the root:
/// a License File of `/third_party/foo/LICENSE` (single slash) is
/// root-relative, not host-absolute. Handling only `//` leaves a host path
/// the wiring drops, and the page comes out short with exit 0.
#[test]
fn special_case_without_its_license_falls_back_to_copying() {
    // pdfium's table entry names no License File, so the default LICENSE
    // is asked for; absent, the script falls back to COPYING, and a
    // skeleton without it prints an empty license body with exit 0.
    let d = scratch("special-copying");
    let root = d.join("src");
    basic_root(&root);
    write(&root, "third_party/pdfium/BUILD.gn", "gn\n");
    write(&root, "third_party/pdfium/COPYING", "copying\n");
    let mut got = Vec::new();
    licenses_resolved_paths(&root, &mut got).unwrap();
    assert!(
        got.contains(&root.join("third_party/pdfium/COPYING")),
        "{got:?}"
    );
}

#[test]
fn special_case_readme_is_never_parsed() {
    // ParseDir answers a SPECIAL_CASES dir from the table and never opens
    // its README, so a README the reader would refuse (a duplicate field)
    // must not refuse the edge.
    let d = scratch("special-readme");
    let root = d.join("src");
    basic_root(&root);
    write(&root, "third_party/angle/LICENSE", "angle\n");
    write(
        &root,
        "third_party/angle/README.chromium",
        "Name: A\nName: B\nLicense File: LICENSE\n",
    );
    let mut got = Vec::new();
    licenses_resolved_paths(&root, &mut got).unwrap();
    assert!(
        got.contains(&root.join("third_party/angle/LICENSE")),
        "{got:?}"
    );
}

#[test]
fn single_slash_license_file_is_root_relative() {
    let d = scratch("slash");
    let root = d.join("src");
    // Outside every third_party dir, so the walk never keeps it: only
    // the root-relative `License File` can declare it.
    write(&root, "licensed/elsewhere/LICENSE", "elsewhere\n");
    write(&root, "third_party/s/LOCAL", "local\n");
    write(
        &root,
        "third_party/s/README.chromium",
        "Name: S\nLicense File: /licensed/elsewhere/LICENSE\n",
    );
    basic_root(&root);
    let mut got = Vec::new();
    licenses_resolved_paths(&root, &mut got).unwrap();
    assert!(
        got.contains(&root.join("licensed/elsewhere/LICENSE")),
        "{got:?}"
    );
}

/// A 21-dash run is NOT a divider: the script anchors both sides at
/// exactly twenty. Folding it would merge two dependencies into one,
/// reading the wrong License File for the first.
#[test]
fn twenty_one_dashes_is_not_a_divider() {
    let d = scratch("divider");
    let root = d.join("src");
    basic_root(&root);
    write(&root, "third_party/d/LICENSE.first", "first\n");
    write(&root, "third_party/d/LICENSE.second", "second\n");
    write(
            &root,
            "third_party/d/README.chromium",
            "Name: first\nLicense File: LICENSE.first\n--------------------- DEPENDENCY DIVIDER ----------------------\nName: second\nLicense File: LICENSE.second\n",
        );
    let mut got = Vec::new();
    let err = licenses_resolved_paths(&root, &mut got)
        .unwrap_err()
        .to_string();
    assert!(err.contains("duplicate field"), "{err}");
}

/// The matching positive: exactly twenty dashes split two dependencies,
/// and both License Files land in the declared set.
#[test]
fn twenty_dashes_split_two_dependencies() {
    let d = scratch("divider-ok");
    let root = d.join("src");
    basic_root(&root);
    write(&root, "third_party/d/LICENSE.first", "first\n");
    write(&root, "third_party/d/LICENSE.second", "second\n");
    write(
            &root,
            "third_party/d/README.chromium",
            "Name: first\nLicense File: LICENSE.first\n-------------------- DEPENDENCY DIVIDER --------------------\nName: second\nLicense File: LICENSE.second\n",
        );
    let mut got = Vec::new();
    licenses_resolved_paths(&root, &mut got).unwrap();
    assert!(
        got.contains(&root.join("third_party/d/LICENSE.first")),
        "{got:?}"
    );
    assert!(
        got.contains(&root.join("third_party/d/LICENSE.second")),
        "{got:?}"
    );
}

#[test]
fn additional_paths_recursion_and_prune_exclusion() {
    let d = scratch("additional");
    let root = d.join("src");
    basic_root(&root);
    write(&root, "third_party/a/LICENSE", "a\n");
    write(
        &root,
        "third_party/a/README.chromium",
        "Name: A\nLicense File: LICENSE\n",
    );
    write(
        &root,
        "third_party/a/additional_readme_paths.json",
        r#"["nested_dep"]"#,
    );
    write(&root, "third_party/a/nested_dep/LICENSE", "nested\n");
    write(
        &root,
        "third_party/a/nested_dep/additional_readme_paths.json",
        "[]\n",
    );
    write(
        &root,
        "third_party/a/nested_dep/README.chromium",
        "Name: nested\nLicense File: LICENSE\n---\n",
    );
    write(&root, "third_party/adobe/LICENSE", "pruned\n");
    write(&root, "third_party/adobe/README.chromium", "Name: adobe\n");
    let mut got = Vec::new();
    licenses_resolved_paths(&root, &mut got).unwrap();
    assert!(
        got.contains(&root.join("third_party/a/additional_readme_paths.json")),
        "{got:?}"
    );
    assert!(
        got.contains(&root.join("third_party/a/nested_dep/README.chromium")),
        "{got:?}"
    );
    assert!(
        !got.iter().any(|p| p
            .strip_prefix(&root)
            .unwrap()
            .starts_with("third_party/adobe")),
        "{got:?}"
    );
}

/// The production shape: `front_end/third_party` is itself an
/// ADDITIONAL_PATHS member, so the walk never descends into it and the
/// nested `puppeteer/third_party/mitt` arrives only through the JSON
/// recursion. Dropping the recursion loses the entry in silence.
#[test]
fn json_reaches_a_dir_below_an_additional_root_the_walk_never_enters() {
    let d = scratch("json-below-additional");
    let root = d.join("src");
    let extra = "third_party/devtools-frontend/src/front_end/third_party";
    basic_root(&root);
    write(
        &root,
        &format!("{extra}/additional_readme_paths.json"),
        r#"["puppeteer/third_party/mitt"]"#,
    );
    write(
        &root,
        &format!("{extra}/puppeteer/third_party/mitt/LICENSE"),
        "mitt\n",
    );
    write(
        &root,
        &format!("{extra}/puppeteer/third_party/mitt/README.chromium"),
        "Name: mitt\nLicense File: LICENSE\n",
    );
    let mut got = Vec::new();
    licenses_resolved_paths(&root, &mut got).unwrap();
    assert!(
        got.contains(&root.join(format!(
            "{extra}/puppeteer/third_party/mitt/README.chromium"
        ))),
        "{got:?}"
    );
    assert!(
        got.contains(&root.join(format!("{extra}/puppeteer/third_party/mitt/LICENSE"))),
        "{got:?}"
    );
}

/// os.walk without followlinks lists a `third_party` child that is a
/// symlink in `dirs` but never descends into it: the entry is kept, and
/// the target's files are declared under the link's spelling, the path
/// licenses.py itself opens. Without the link check the child vanishes
/// from the declaration entirely.
#[test]
#[cfg(unix)]
fn symlinked_third_party_child_is_kept_but_not_entered() {
    use std::os::unix::fs::symlink;
    let d = scratch("symlink");
    let root = d.join("src");
    let target = d.join("elsewhere/foo");
    write(
        &target,
        "README.chromium",
        "Name: foo\nLicense File: LICENSE\n",
    );
    write(&target, "LICENSE", "foo\n");
    write(&target, "sub/inner.txt", "inner\n");
    fs::create_dir_all(root.join("third_party")).unwrap();
    symlink(&target, root.join("third_party/foo")).unwrap();
    write(&root, "third_party/bar/LICENSE", "bar\n");
    write(
        &root,
        "third_party/bar/README.chromium",
        "Name: bar\nLicense File: LICENSE\n",
    );
    basic_root(&root);
    let mut got = Vec::new();
    licenses_resolved_paths(&root, &mut got).unwrap();
    assert!(
        got.contains(&root.join("third_party/foo/README.chromium")),
        "linked child unread: {got:?}"
    );
    assert!(
        got.contains(&root.join("third_party/foo/LICENSE")),
        "{got:?}"
    );
    assert!(
        !got.iter().any(|p| p
            .strip_prefix(&root)
            .unwrap()
            .starts_with("third_party/foo/sub")),
        "walked below the link: {got:?}"
    );
}

/// The script prunes any root-relative path starting with `out`,
/// including `output/` and `out_dir/`, not just `out/`.
#[test]
fn out_prefixed_trees_are_pruned_from_the_walk() {
    let d = scratch("outprefix");
    let root = d.join("src");
    basic_root(&root);
    for t in ["out/x", "output/x", "out_dir/x", "kept/x"] {
        write(&root, &format!("{t}/third_party/z/LICENSE"), "z\n");
        write(
            &root,
            &format!("{t}/third_party/z/README.chromium"),
            "Name: z\nLicense File: LICENSE\n",
        );
    }
    let mut got = Vec::new();
    licenses_resolved_paths(&root, &mut got).unwrap();
    assert!(
        got.contains(&root.join("kept/x/third_party/z/README.chromium")),
        "control: {got:?}"
    );
    assert!(
        !got.iter().any(|p| {
            let r = p
                .strip_prefix(&root)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            r.starts_with("out") && r.contains("third_party/z")
        }),
        "{got:?}"
    );
}

/// The walk's descent prunes `layout_tests` (PRUNE_DIRS), unlike
/// `_ContainsFiles`, so a third_party tree below one is never reached.
/// The same tree elsewhere is the control: it must be found.
#[test]
fn layout_tests_trees_are_pruned_from_the_walk() {
    let d = scratch("layoutprune");
    let root = d.join("src");
    basic_root(&root);
    for t in ["a/layout_tests", "b"] {
        write(&root, &format!("{t}/third_party/z/LICENSE"), "z\n");
        write(
            &root,
            &format!("{t}/third_party/z/README.chromium"),
            "Name: z\nLicense File: LICENSE\n",
        );
    }
    let mut got = Vec::new();
    licenses_resolved_paths(&root, &mut got).unwrap();
    assert!(
        got.contains(&root.join("b/third_party/z/README.chromium")),
        "control: {got:?}"
    );
    assert!(
        !got.iter()
            .any(|p| p.starts_with(root.join("a/layout_tests"))),
        "{got:?}"
    );
}

/// A `License File` value that climbs out of its dir resolves the way
/// AbsolutePath does: normpath keeps the leading `..`, and the join
/// puts it under the parent.
#[test]
fn license_file_climbing_out_of_its_dir_resolves_under_the_parent() {
    let d = scratch("climb");
    let root = d.join("src");
    basic_root(&root);
    write(&root, "third_party/shared/LICENSE", "shared\n");
    write(
        &root,
        "third_party/shared/README.chromium",
        "Name: shared\nLicense File: LICENSE\n",
    );
    write(&root, "third_party/deep/LICENSE", "deep\n");
    write(
        &root,
        "third_party/deep/README.chromium",
        "Name: deep\nLicense File: ../shared/LICENSE\n",
    );
    let mut got = Vec::new();
    licenses_resolved_paths(&root, &mut got).unwrap();
    assert!(
        got.contains(&root.join("third_party/shared/LICENSE")),
        "{got:?}"
    );
}

/// The measured trap: the five entries lost when only the 704 opened
/// files are staged. Their dirs are kept by `_ContainsFiles`, but their
/// License File names a file OUTSIDE the dir.
#[test]
fn special_case_witness_keeps_an_empty_dir_in_the_declaration() {
    let d = scratch("witness");
    let root = d.join("src");
    write(&root, "third_party/pdfium/placeholder.txt", "witness\n");
    basic_root(&root);
    let mut got = Vec::new();
    licenses_resolved_paths(&root, &mut got).unwrap();
    assert!(
        got.contains(&root.join("third_party/pdfium/placeholder.txt")),
        "the witness rule did not fire: {got:?}"
    );
}

#[test]
fn witness_is_the_first_file_in_walk_order_and_skips_vcs_dirs() {
    let d = scratch("witness-order");
    let root = d.join("src");
    write(&root, "third_party/x/.git/HEAD", "git\n");
    write(&root, "third_party/x/a/z.txt", "z\n");
    write(&root, "third_party/x/a.txt", "a\n");
    let got = super::licenses_witness(&root.join("third_party/x")).unwrap();
    assert_eq!(got, root.join("third_party/x/a.txt"));
}

/// `_ContainsFiles` prunes only VCS dirs, so a file under `layout_tests`
/// keeps a dir; the walk's wider prune list must not apply here.
#[test]
fn witness_counts_a_file_under_layout_tests() {
    let d = scratch("witness-layout");
    let root = d.join("src");
    write(&root, "third_party/y/layout_tests/t.html", "t\n");
    let got = super::licenses_witness(&root.join("third_party/y"));
    assert_eq!(got, Some(root.join("third_party/y/layout_tests/t.html")));
}

#[test]
fn source_root_comes_from_the_script_two_levels_up() {
    let got = script_path_source_root(
        Path::new("/build/source/build/src/core/Release/x86_64"),
        "../../../../../src/3rdparty/chromium/tools/licenses/licenses.py",
    );
    assert_eq!(got, Path::new("/build/source/src/3rdparty/chromium"));
}

/// Byte-identity oracle. Read-only against NN_LICENSES_SOURCE; all
/// outputs go under NN_LICENSES_OUT. Run from
/// `local/gates/licenses-credits-identity.sh`, not by the normal suite.
///
/// The build dir is the GN out dir, which is also the command cwd,
/// exactly as production runs it: the task log reads `Setup source
/// directory in /build/source/build/src/core/Release/x86_64`.
#[test]
#[ignore]
fn production_credits_are_byte_identical_in_the_declared_skeleton() {
    let source = PathBuf::from(std::env::var("NN_LICENSES_SOURCE").expect("NN_LICENSES_SOURCE"));
    let out = PathBuf::from(std::env::var("NN_LICENSES_OUT").expect("NN_LICENSES_OUT"));
    let chromium = source.join("src/3rdparty/chromium");
    let script = chromium
        .join("tools/licenses/licenses.py")
        .to_string_lossy()
        .into_owned();
    let cmd_cwd = source.join("build/src/core/Release/x86_64");
    let declared = licenses_resolve(
        &chromium,
        &cmd_cwd,
        &cmd_cwd,
        Path::new(""),
        &script,
        &args(&[
            "python3.14",
            &script,
            "--target-os=linux",
            "--depfile=gen/components/resources/about_credits.d",
            "credits",
            "gen/components/resources/about_credits.html",
        ]),
    )
    .unwrap();
    let bytes: Vec<u8> = declared
        .iter()
        .map(|p| format!("{}\n", p.to_string_lossy()))
        .collect::<String>()
        .into_bytes();
    fs::write(&out, bytes).unwrap();
}
