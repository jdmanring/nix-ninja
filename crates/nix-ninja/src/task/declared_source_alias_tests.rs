use super::*;
use std::os::unix::fs::symlink;

/// breeze-icons 6.30.0's shape: the build dir sits inside the source
/// tree, the qrc edge declares icons by absolute path, and a link names
/// a sibling, a sibling link, or a file one size directory over.
fn icons(tag: &str) -> (Scratch, PathBuf, PathBuf) {
    let root = Scratch::new(format!("nn-declared-alias-{tag}-{}", std::process::id()));
    let src = root.join("breeze-icons-6.30.0");
    let build = src.join("build");
    let a16 = src.join("icons/actions/16");
    let a22 = src.join("icons/actions/22");
    for d in [&build, &a16, &a22] {
        fs::create_dir_all(d).unwrap();
    }
    fs::write(a16.join("accept_signal.svg"), "<svg/>\n").unwrap();
    symlink("accept_signal.svg", a16.join("accept_signal-symbolic.svg")).unwrap();
    fs::write(a22.join("system-run.svg"), "<svg run/>\n").unwrap();
    symlink("../22/system-run.svg", a16.join("open-link.svg")).unwrap();
    symlink("open-link.svg", a16.join("open-link-symbolic.svg")).unwrap();
    (root, src, build)
}

fn pairs(v: &[(&str, &str)]) -> Vec<(String, String)> {
    v.iter()
        .map(|(l, t)| (l.to_string(), t.to_string()))
        .collect()
}

#[test]
fn a_declared_link_is_carried_as_its_text_and_the_file_it_names_as_content() {
    let (_root, src, build) = icons("subject");
    let name = |rel: &str| src.join(rel).to_string_lossy().into_owned();

    assert_eq!(
        declared_source_alias(
            &build,
            &name("icons/actions/16/accept_signal-symbolic.svg"),
            true,
            false
        ),
        Some((
            pairs(&[(
                "../icons/actions/16/accept_signal-symbolic.svg",
                "accept_signal.svg"
            )]),
            PathBuf::from("../icons/actions/16/accept_signal.svg"),
        ))
    );
    // Every hop of a chain is carried, a climbing target included, and
    // the content is the file the last hop names.
    assert_eq!(
        declared_source_alias(
            &build,
            &name("icons/actions/16/open-link-symbolic.svg"),
            true,
            false
        ),
        Some((
            pairs(&[
                (
                    "../icons/actions/16/open-link-symbolic.svg",
                    "open-link.svg"
                ),
                ("../icons/actions/16/open-link.svg", "../22/system-run.svg"),
            ]),
            PathBuf::from("../icons/actions/22/system-run.svg"),
        ))
    );
    // A build-dir-relative spelling answers the same.
    assert_eq!(
        declared_source_alias(
            &build,
            "../icons/actions/16/accept_signal-symbolic.svg",
            true,
            false
        )
        .map(|(_, t)| t),
        Some(PathBuf::from("../icons/actions/16/accept_signal.svg"))
    );
}

/// Each case differs from a carried link in one property, so only the
/// guard for that property can refuse it.
#[test]
fn an_undeclared_compiled_absolute_escaping_or_dangling_link_stays_content() {
    let (_root, src, build) = icons("control");
    let a16 = src.join("icons/actions/16");
    let at = |n: &str| a16.join(n).to_string_lossy().into_owned();
    let link = at("accept_signal-symbolic.svg");
    assert!(
        declared_source_alias(&build, &link, true, false).is_some(),
        "control: carried"
    );
    assert_eq!(
        declared_source_alias(&build, &link, false, false),
        None,
        "undeclared"
    );
    assert_eq!(
        declared_source_alias(&build, &link, true, true),
        None,
        "a compile"
    );
    let file = at("accept_signal.svg");
    assert_eq!(
        declared_source_alias(&build, &file, true, false),
        None,
        "a regular file"
    );

    symlink(a16.join("accept_signal.svg"), a16.join("abs.svg")).unwrap();
    assert_eq!(
        declared_source_alias(&build, &at("abs.svg"), true, false),
        None,
        "absolute text"
    );

    // Relative text that climbs out of the project to a host file.
    let depth = a16.components().count();
    symlink(
        format!("{}etc/passwd", "../".repeat(depth)),
        a16.join("host.svg"),
    )
    .unwrap();
    assert!(a16.join("host.svg").is_file(), "premise: the climb lands");
    assert_eq!(
        declared_source_alias(&build, &at("host.svg"), true, false),
        None,
        "outside the project"
    );

    symlink("missing.svg", a16.join("gone.svg")).unwrap();
    assert_eq!(
        declared_source_alias(&build, &at("gone.svg"), true, false),
        None,
        "dangling"
    );

    symlink("../22", a16.join("dir.svg")).unwrap();
    assert_eq!(
        declared_source_alias(&build, &at("dir.svg"), true, false),
        None,
        "a directory"
    );

    // A directory link on the way: `sub/../x` is `16/x` in the text and
    // `actions/x` on disk, and the task would resolve the text.
    symlink("../22", a16.join("sub")).unwrap();
    fs::write(a16.join("only16.svg"), "<svg 16/>\n").unwrap();
    fs::write(src.join("icons/actions/only16.svg"), "<svg up/>\n").unwrap();
    symlink("sub/../only16.svg", a16.join("through.svg")).unwrap();
    assert_eq!(
        declared_source_alias(&build, &at("through.svg"), true, false),
        None,
        "lexical miss"
    );

    symlink("cycle.svg", a16.join("cycle.svg")).unwrap();
    assert_eq!(
        declared_source_alias(&build, &at("cycle.svg"), true, false),
        None,
        "a cycle"
    );
}
