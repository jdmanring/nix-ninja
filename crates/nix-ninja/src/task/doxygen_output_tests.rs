use super::*;

/// kdsoap-ws-discovery-client 0.4.0's docs edge, in the shape cmake's
/// `doxygen_add_docs(docs ... ALL USE_STAMP_FILE)` writes it: the stamp
/// is the declared output, the source dir is the working directory, and
/// the generated Doxyfile carries an absolute OUTPUT_DIRECTORY with the
/// HTML_OUTPUT default.
const DOCS_CMD: &str = "cd /build/kdsoap-ws-discovery-client-0.4.0/docs && /nix/store/x-cmake-4.4.3/bin/cmake -E make_directory /build/kdsoap-ws-discovery-client-0.4.0/build/docs/html && /nix/store/x-doxygen-1.17.0/bin/doxygen /build/kdsoap-ws-discovery-client-0.4.0/build/docs/Doxyfile.docs && /nix/store/x-cmake-4.4.3/bin/cmake -E touch /build/kdsoap-ws-discovery-client-0.4.0/build/docs/docs.stamp";

const DOCS_DOXYFILE: &str = "PROJECT_NAME = kdsoap\nOUTPUT_DIRECTORY = /build/kdsoap-ws-discovery-client-0.4.0/build/docs\nGENERATE_HTML = YES\nINPUT = /build/kdsoap-ws-discovery-client-0.4.0/src\n";

fn docs_tree(tag: &str, doxyfile: &str) -> (Scratch, PathBuf) {
    let root = Scratch::new(format!("nn-doxy-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(root.join("build/docs")).unwrap();
    std::fs::create_dir_all(root.join("src/docs")).unwrap();
    std::fs::write(
        root.join("build/docs/Doxyfile.docs"),
        doxyfile.replace(
            "/build/kdsoap-ws-discovery-client-0.4.0",
            root.to_str().unwrap(),
        ),
    )
    .unwrap();
    let cmd = DOCS_CMD.replace(
        "/build/kdsoap-ws-discovery-client-0.4.0",
        root.to_str().unwrap(),
    );
    let build = root.join("build");
    let got = doxygen_html_output(&[PathBuf::from("docs/docs.stamp")], &cmd, &build);
    (root, got.unwrap_or_default())
}

#[test]
fn stamp_edge_html_tree_is_declared() {
    let (_root, got) = docs_tree("subject", DOCS_DOXYFILE);
    assert_eq!(got, PathBuf::from("docs/html"));
}

#[test]
fn html_off_and_unresolvable_config_refuse() {
    let (_root, got) = docs_tree(
            "nohtml",
            "OUTPUT_DIRECTORY = /build/kdsoap-ws-discovery-client-0.4.0/build/docs\nGENERATE_HTML = NO\n",
        );
    assert!(got.as_os_str().is_empty());
    let build = Path::new("/build/x/build");
    assert!(doxygen_html_output(
        &[PathBuf::from("docs/docs.stamp")],
        "cd /build/x/src/docs && /bin/doxygen /build/x/build/docs/Doxyfile.docs",
        build,
    )
    .is_none());
}

#[test]
fn non_stamp_and_escaping_outputs_refuse() {
    let build = Path::new("/build/x/build");
    assert!(doxygen_html_output(
        &[PathBuf::from("docs/manual.pdf")],
        "cd /build/x/src/docs && /bin/doxygen /build/x/build/docs/Doxyfile",
        build,
    )
    .is_none());
    let (_root, got) = docs_tree(
        "escape",
        "OUTPUT_DIRECTORY = /other/docs\nGENERATE_HTML = YES\n",
    );
    assert!(got.as_os_str().is_empty());
}

/// editorconfig-core-c 0.12's doc edges, through `undeclared_outputs`:
/// the html edge runs doxygen with section 3 and declares only
/// `html/index.html`, so `man/man3` rides it; the man1 edge declares its
/// page there and gains nothing; GENERATE_MAN = NO gains nothing.
#[test]
fn a_doxygen_man_tree_rides_the_edge_that_writes_it_undeclared() {
    let root = Scratch::new(format!("nn-doxy-man-{}", std::process::id()));
    let build = root.join("source/build");
    fs::create_dir_all(build.join("doc")).unwrap();
    fs::create_dir_all(root.join("source/doc")).unwrap();
    let doxyfile = |name: &str, section: &str, man: &str| {
        fs::write(
                build.join("doc").join(name),
                format!(
                    "OUTPUT_DIRECTORY = {}\nGENERATE_MAN = {man}\nMAN_OUTPUT = man\nMAN_EXTENSION = .{section}\nMAN_SUBDIR =\n",
                    build.join("doc").display()
                ),
            )
            .unwrap();
    };
    doxyfile("Doxyfile", "3", "YES");
    doxyfile("Doxyfile-1", "1", "YES");
    doxyfile("Doxyfile-off", "3", "NO");
    let cmd = |name: &str| {
        format!(
            "cd {s}/doc && /nix/store/x-doxygen-1.17.0/bin/doxygen \"{b}/doc/{name}\"",
            s = root.join("source").display(),
            b = build.display()
        )
    };
    let html = [PathBuf::from("doc/html/index.html")];
    let got = undeclared_outputs(&html, Some(&cmd("Doxyfile")), &build);
    assert!(got.contains(&PathBuf::from("doc/man/man3")), "{got:?}");
    let page = [PathBuf::from("doc/man/man1/editorconfig.1")];
    let got = undeclared_outputs(&page, Some(&cmd("Doxyfile-1")), &build);
    assert!(!got.iter().any(|p| p.starts_with("doc/man")), "{got:?}");
    let got = undeclared_outputs(&html, Some(&cmd("Doxyfile-off")), &build);
    assert!(!got.iter().any(|p| p.starts_with("doc/man")), "{got:?}");
}

/// pipewire 1.6.12's docs edge (B, task `h7fzizrg`), argv shape from its
/// drv: meson runs doxygen behind `env` and quoted assignments, declares
/// the `doc/html` directory, and the Doxyfile quotes its absolute
/// OUTPUT_DIRECTORY and gives MAN_EXTENSION without a dot. The man-page
/// edges depend on `doc/html` alone and read `doc/html/../man/man3`, so
/// the tree must ride the declared output, not only be stored.
#[test]
fn a_doxygen_man_tree_behind_env_rides_the_declared_html() {
    let root = Scratch::new(format!("nn-doxy-env-{}", std::process::id()));
    let build = root.join("source/build");
    fs::create_dir_all(build.join("doc")).unwrap();
    let write = |man: &str| {
        fs::write(
                build.join("doc/Doxyfile"),
                format!(
                    "OUTPUT_DIRECTORY       = \"{}\"\nGENERATE_MAN           = {man}\nMAN_EXTENSION          = 3\n",
                    build.join("doc").display()
                ),
            )
            .unwrap();
    };
    let cmd = format!(
            "env PACKAGE_NAME=pipewire BUILD_DIR={}/doc 'PIPEWIRE_PULSE_MODULES=<ul><li>\\ref page_x \"x(7)\"</li></ul>' /nix/store/x-doxygen-1.17.0/bin/doxygen doc/Doxyfile",
            build.display()
        );
    let html = [PathBuf::from("doc/html")];
    let man3 = PathBuf::from("doc/man/man3");
    write("YES");
    let got = riding_trees(&html, &cmd, &build);
    assert!(got.contains(&man3), "{got:?}");
    assert!(undeclared_outputs(&html, Some(&cmd), &build).contains(&man3));
    write("NO");
    assert!(!riding_trees(&html, &cmd, &build).contains(&man3));
    // meson spells `env` by the path it found as often as bare.
    write("YES");
    let abs_env = cmd.replacen("env ", "/nix/store/x-coreutils-9.12/bin/env ", 1);
    assert!(riding_trees(&html, &abs_env, &build).contains(&man3));
}
