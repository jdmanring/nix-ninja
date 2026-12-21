use super::{gi_docgen_extra_names, gi_docgen_invocation, gi_docgen_referenced_files};
use std::path::PathBuf;

/// libgweather 4.6.0's own manifest. `logo_url` is a URL under
/// `[library]` and must not be read as a file; the three `[extra]` keys
/// are, in file order, across a multi-line array.
#[test]
fn the_extra_table_names_are_read_and_nothing_else_is() {
    let text = r#"[library]
namespace = "GWeather"
logo_url = "libgweather-logo.svg"
dependencies = [ "GObject-2.0", "Gio-2.0" ]

  [dependencies."GObject-2.0"]
  name = "GObject"

[extra]
urlmap_file = "urlmap.js"
content_files = [
  "adding-locations.md",
  "migrating-3to4.md",
]
content_images = [
  "libgweather-logo.svg",
]

[[object]]
pattern = "DEPRECATED"
"#;
    assert_eq!(
        gi_docgen_extra_names(text),
        vec![
            "urlmap.js".to_string(),
            "adding-locations.md".to_string(),
            "migrating-3to4.md".to_string(),
            "libgweather-logo.svg".to_string(),
        ]
    );
}

/// The real edge's argv (task `zdrin8s7`), and the two negatives: another
/// program naming the TOML, and the `check` subcommand.
#[test]
fn only_a_generate_run_opens_the_manifest() {
    let args: Vec<String> = [
        "/nix/store/x-gi-docgen-2026.1/bin/gi-docgen",
        "generate",
        "--quiet",
        "--fatal-warnings",
        "--config",
        "doc/libgweather.toml",
        "--output-dir=doc/libgweather-4.0",
        "--no-namespace-dir",
        "--content-dir=/build/libgweather-4.6.0/doc",
        "libgweather/GWeather-4.0.gir",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let (config, dirs) = gi_docgen_invocation(&args).expect("the tool is named");
    assert_eq!(config, PathBuf::from("doc/libgweather.toml"));
    assert_eq!(dirs, vec![PathBuf::from("/build/libgweather-4.6.0/doc")]);

    // libsoup 3.6.6's edge (kept tree `nix-22736-4212444523`): an `env`
    // prologue and the `--config=` spelling.
    let soup: Vec<String> = [
        "env",
        "PKG_CONFIG_PATH=/build/libsoup-3.6.6/build/meson-uninstalled",
        "/nix/store/x-gi-docgen-2026.1/bin/gi-docgen",
        "generate",
        "--quiet",
        "--add-include-path=/build/libsoup-3.6.6/build/docs/reference/../../libsoup",
        "--config=docs/reference/libsoup.toml",
        "--output-dir=docs/reference/libsoup-3.0",
        "--no-namespace-dir",
        "--content-dir=/build/libsoup-3.6.6/docs/reference",
        "libsoup/Soup-3.0.gir",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let (config, dirs) = gi_docgen_invocation(&soup).expect("env prologue, --config=");
    assert_eq!(config, PathBuf::from("docs/reference/libsoup.toml"));
    assert_eq!(
        dirs,
        vec![PathBuf::from("/build/libsoup-3.6.6/docs/reference")]
    );

    let cp: Vec<String> = ["cp", "doc/libgweather.toml", "x.toml"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert!(gi_docgen_invocation(&cp).is_none());
    let mut check = args.clone();
    check[1] = "check".to_string();
    assert!(gi_docgen_invocation(&check).is_none());
}

/// Every name under every content dir; the cwd (root) only when no
/// `--content-dir` is given, which is the tool's default.
#[test]
fn a_named_file_is_offered_under_every_content_directory() {
    let root = std::env::temp_dir().join(format!("nn-gidoc-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("doc")).expect("mkdir");
    std::fs::write(
        root.join("doc/x.toml"),
        "[extra]\ncontent_images = [\"logo.svg\"]\n",
    )
    .expect("write");
    let got = gi_docgen_referenced_files(
        &root,
        &PathBuf::from("doc/x.toml"),
        &[PathBuf::from("/build/p/doc"), PathBuf::from("src/doc")],
    );
    assert_eq!(
        got,
        vec![
            PathBuf::from("/build/p/doc/logo.svg"),
            root.join("src/doc/logo.svg"),
        ]
    );
    let none = gi_docgen_referenced_files(&root, &PathBuf::from("doc/x.toml"), &[]);
    assert_eq!(none, vec![root.join("logo.svg")]);
    let _ = std::fs::remove_dir_all(&root);
}
