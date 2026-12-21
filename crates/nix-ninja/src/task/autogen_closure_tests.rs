//! An autogen edge the cap refused carries what its plan reaches through
//! every over-cap include directory; any other edge keeps its old route.
use super::{autogen_closure_dirs, autogen_reached_under, Scratch, DATA_DIR_CAP, DIR_UPLOAD_CAP};
use std::fs;
use std::path::{Path, PathBuf};

fn tree(tag: &str) -> Scratch {
    let d = Scratch::new(format!("nn-autogen-reach-{tag}-{}", std::process::id()));
    for sub in ["src", "build/gen/base"] {
        fs::create_dir_all(d.join(sub)).unwrap();
    }
    d
}

fn list(d: &Scratch) -> Vec<String> {
    vec![
        d.join("src").display().to_string(),
        d.join("build/gen").display().to_string(),
    ]
}

#[test]
fn carries_what_the_plan_reaches_through_a_source_header_and_no_more() {
    let d = tree("reach");
    // a.h -> mid.h (own dir) -> <base/flags.h> (gen) -> "base/inner.h" (gen)
    fs::write(d.join("src/a.h"), "#include \"mid.h\"\n").unwrap();
    fs::write(d.join("src/mid.h"), "#include <base/flags.h>\n").unwrap();
    fs::write(
        d.join("build/gen/base/flags.h"),
        "#include \"base/inner.h\"\n",
    )
    .unwrap();
    fs::write(d.join("build/gen/base/inner.h"), "#define INNER 1\n").unwrap();
    fs::write(d.join("build/gen/other.h"), "#define OTHER 1\n").unwrap();
    let plan = vec![d.join("src/a.h").display().to_string()];
    let got = autogen_reached_under(&plan, &list(&d), &[d.join("build/gen")]).unwrap();
    assert_eq!(
        got,
        vec![
            d.join("build/gen/base/flags.h"),
            d.join("build/gen/base/inner.h")
        ],
        "exactly the two gen headers on the include chain"
    );
    // Both directories asked for: the source headers on the chain come too.
    let both =
        autogen_reached_under(&plan, &list(&d), &[d.join("src"), d.join("build/gen")]).unwrap();
    assert!(both.contains(&d.join("src/mid.h")), "{both:?}");
    assert!(!both.contains(&d.join("build/gen/other.h")), "{both:?}");
}

#[test]
fn a_quoted_include_found_beside_its_includer_is_not_taken_from_gen() {
    let d = tree("own-dir");
    fs::write(d.join("src/a.h"), "#include \"local.h\"\n").unwrap();
    fs::write(d.join("src/local.h"), "#define LOCAL 1\n").unwrap();
    fs::write(d.join("build/gen/local.h"), "#define SHADOW 1\n").unwrap();
    let plan = vec![d.join("src/a.h").display().to_string()];
    let got = autogen_reached_under(&plan, &list(&d), &[d.join("build/gen")]).unwrap();
    assert!(got.is_empty(), "own-directory resolution wins: {got:?}");
}

// The sizes the decision sees, without writing thousands of files.
fn sizes<'a>(big: &'a [(&'a str, usize)]) -> impl Fn(&Path, usize) -> bool + 'a {
    move |d: &Path, cap: usize| big.iter().any(|(name, n)| d.ends_with(name) && *n > cap)
}

#[test]
fn a_plan_with_no_refusing_build_dir_keeps_every_directory_on_its_old_route() {
    let build = PathBuf::from("/b/source/build");
    let dirs = vec![
        PathBuf::from("/b/source/src/3rdparty/chromium"),
        build.join("gen"),
    ];
    // Source dir over the package cap, gen under the data cap: this plan
    // emitted before, so nothing changes.
    let big = [("chromium", 9_028), ("gen", DATA_DIR_CAP)];
    assert!(autogen_closure_dirs(&dirs, &build, sizes(&big)).is_empty());
    // Over the data cap but OUTSIDE the build dir never refused this way.
    let outside = vec![PathBuf::from("/b/source/src/huge")];
    let big = [("huge", DATA_DIR_CAP + 1)];
    assert!(autogen_closure_dirs(&outside, &build, sizes(&big)).is_empty());
}

#[test]
fn a_refusing_plan_takes_every_directory_over_the_package_cap() {
    let build = PathBuf::from("/b/source/build");
    let chromium = PathBuf::from("/b/source/src/3rdparty/chromium");
    let small = PathBuf::from("/b/source/src/core");
    let gen = build.join("gen");
    let dirs = vec![chromium.clone(), small, gen.clone()];
    let big = [
        ("chromium", 9_028),
        ("core", DIR_UPLOAD_CAP),
        ("gen", 65_226),
    ];
    assert_eq!(
        autogen_closure_dirs(&dirs, &build, sizes(&big)),
        vec![chromium, gen]
    );
}

#[test]
fn a_directive_that_needs_expansion_refuses_rather_than_dropping_a_header() {
    let d = tree("incomplete");
    // FLAGS_HEADER is defined in no file the walk reads.
    fs::write(d.join("src/a.h"), "#include FLAGS_HEADER\n").unwrap();
    let plan = vec![d.join("src/a.h").display().to_string()];
    let err = autogen_reached_under(&plan, &list(&d), &[d.join("build/gen")])
        .expect_err("an unexpandable directive refuses");
    assert!(err.to_string().contains("incomplete"), "{err:#}");
}

#[test]
fn a_plan_file_absent_from_disk_refuses_rather_than_shrinking_the_walk() {
    let d = tree("ungenerated");
    fs::write(d.join("src/a.h"), "#include <base/flags.h>\n").unwrap();
    fs::write(d.join("build/gen/base/flags.h"), "#define F 1\n").unwrap();
    let plan = vec![
        d.join("src/a.h").display().to_string(),
        d.join("build/gen/base/not_yet.h").display().to_string(),
    ];
    let err = autogen_reached_under(&plan, &list(&d), &[d.join("build/gen")])
        .expect_err("a missing plan file refuses");
    assert!(err.to_string().contains("not_yet.h"), "{err:#}");
}
