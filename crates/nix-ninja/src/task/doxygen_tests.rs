use super::{doxyfile_tag_values, doxygen_invocation, doxygen_referenced_paths};
use std::path::{Path, PathBuf};

/// rapidjson's `doc/Doxyfile.in` (store source `8wyp2jw7`), the
/// tags that name files, with its backslash continuations.
const RAPIDJSON: &str = r#"PROJECT_LOGO           =
LAYOUT_FILE            =
INPUT                  = readme.md \
                         include/rapidjson/rapidjson.h \
                         include/ \
                         doc/faq.md
FILE_PATTERNS          = *.c \
                         *.md
RECURSIVE              = YES
EXCLUDE                = ./include/rapidjson/msinttypes/
IMAGE_PATH             = ./doc
USE_MDFILE_AS_MAINPAGE = readme.md
HTML_HEADER            = ./doc/misc/header.html
HTML_FOOTER            = ./doc/misc/footer.html
HTML_EXTRA_STYLESHEET  = ./doc/misc/doxygenextra.css
HTML_EXTRA_FILES       =
TAGFILES               = "../qt.tag=https://doc.qt.io" other.tag
# INPUT = commented.md
"#;

#[test]
fn the_path_tags_are_read_with_continuations_and_nothing_else_is() {
    assert_eq!(
        doxyfile_tag_values(RAPIDJSON),
        [
            "readme.md",
            "include/rapidjson/rapidjson.h",
            "include/",
            "doc/faq.md",
            "./doc",
            "readme.md",
            "./doc/misc/header.html",
            "./doc/misc/footer.html",
            "./doc/misc/doxygenextra.css",
            "../qt.tag=https://doc.qt.io",
            "other.tag",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect::<Vec<_>>()
    );
}

/// The two real edges: rapidjson (consumer ledger, `cd <src> && doxygen
/// <abs Doxyfile>`) and libjxl (kept tree `nix-7430-161407557`, a
/// `make_directory` step before the tool). `-g` writes a config and
/// names nothing; a bare run reads `Doxyfile`.
#[test]
fn the_doxyfile_is_the_positional_argument() {
    let v = |xs: &[&str]| xs.iter().map(|s| s.to_string()).collect::<Vec<String>>();
    assert_eq!(
        doxygen_invocation(&v(&[
            "cd",
            "/build/source",
            "&&",
            "/nix/store/x-doxygen-1.17.0/bin/doxygen",
            "/build/source/build/doc/Doxyfile",
        ])),
        Some((PathBuf::from("/build/source/build/doc/Doxyfile"), vec![]))
    );
    assert_eq!(
        doxygen_invocation(&v(&[
            "cd",
            "/build/source/build/doc",
            "&&",
            "/nix/store/x-cmake-4.4.3/bin/cmake",
            "-E",
            "make_directory",
            "/build/source/build/doc",
            "&&",
            "/nix/store/x-doxygen-1.17.0/bin/doxygen",
            "/build/source/build/doc/Doxyfile.doc",
        ])),
        Some((
            PathBuf::from("/build/source/build/doc/Doxyfile.doc"),
            vec![]
        ))
    );
    assert_eq!(
        doxygen_invocation(&v(&["doxygen"])),
        Some((PathBuf::from("Doxyfile"), vec![]))
    );
    assert!(doxygen_invocation(&v(&["doxygen", "-g", "Doxyfile"])).is_none());
    assert!(doxygen_invocation(&v(&["cp", "Doxyfile", "x"])).is_none());
}

/// Resolution is against the CWD the command runs in, never the
/// Doxyfile's own directory: the Doxyfile sits in `build/doc`, the
/// header is found from the source root.
#[test]
fn names_resolve_against_the_commands_cwd() {
    let root = std::env::temp_dir().join(format!("nn-doxy-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("build/doc")).expect("mkdir");
    std::fs::write(root.join("build/doc/Doxyfile"), RAPIDJSON).expect("write");
    // The Doxyfile argument as production derives it: from the DISCOVERY
    // argv `rewrite_cmdline` makes of rapidjson's edge, where the `cd`
    // above the build dir is dropped and the path is build-root relative.
    let build_dir = root.join("build");
    let orig = format!(
        "cd {} && doxygen {}/build/doc/Doxyfile",
        root.display(),
        root.display()
    );
    let args = shell_words::split(&super::rewrite_cmdline(&orig, &build_dir)).expect("split");
    let (doxyfile, run_dirs) = doxygen_invocation(&args).expect("a doxygen edge");
    assert!(doxyfile.is_relative(), "{doxyfile:?}");
    assert!(run_dirs.is_empty(), "{run_dirs:?}");
    let got = doxygen_referenced_paths(&build_dir, &root, &doxyfile, &run_dirs);
    assert_eq!(got[0], root.join("readme.md"));
    assert!(got.contains(&root.join("./doc/misc/header.html")));
    assert!(got.contains(&root.join("include/")));
    assert!(got.contains(&root.join("../qt.tag")), "{got:?}");
    assert!(!got.iter().any(|p| p.ends_with("commented.md")));
    assert!(doxygen_referenced_paths(
        Path::new("/nonexistent"),
        Path::new("/nonexistent"),
        Path::new("Doxyfile"),
        &[]
    )
    .is_empty());
    let _ = std::fs::remove_dir_all(&root);
}

/// libxkbcommon 1.13.2's doc edge, as meson writes it: a wrapper runs
/// doxygen after `cd <srcdir>`, so the Doxyfile's `EXAMPLE_PATH = test`
/// names `<srcdir>/test`, where its FAQ's `@snippet "test/modifiers.c"`
/// lives. Resolved against the build dir alone it named nothing, and the
/// B-built faq.html rendered that snippet as an empty fragment.
#[test]
fn a_wrapper_names_the_directory_doxygen_runs_in() {
    let root = std::env::temp_dir().join(format!("nn-doxy-wrap-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let src = root.join("source");
    let build_dir = src.join("build");
    std::fs::create_dir_all(&build_dir).expect("mkdir");
    std::fs::create_dir_all(src.join("test")).expect("mkdir");
    std::fs::write(src.join("test/modifiers.c"), "int x;\n").expect("write");
    std::fs::write(
        build_dir.join("Doxyfile"),
        "INPUT = doc/faq.md\nRECURSIVE = YES\nEXAMPLE_PATH = test\n",
    )
    .expect("write");
    let orig = format!(
        "{s}/scripts/doxygen-wrapper /nix/store/x-doxygen-1.17.0/bin/doxygen {b}/Doxyfile {s}",
        s = src.display(),
        b = build_dir.display()
    );
    let args = shell_words::split(&super::rewrite_cmdline(&orig, &build_dir)).expect("split");
    let (doxyfile, run_dirs) = doxygen_invocation(&args).expect("a doxygen edge");
    assert_eq!(run_dirs.len(), 1, "{args:?}");
    let got = doxygen_referenced_paths(&build_dir, &build_dir, &doxyfile, &run_dirs);
    assert!(got.contains(&src.join("test")), "{got:?}");
    // Without the wrapper's directory the value resolves under the build
    // dir, where nothing exists.
    let alone = doxygen_referenced_paths(&build_dir, &build_dir, &doxyfile, &[]);
    assert!(!alone.contains(&src.join("test")), "{alone:?}");
    assert!(alone.contains(&build_dir.join("test")), "{alone:?}");
    let _ = std::fs::remove_dir_all(&root);
}
