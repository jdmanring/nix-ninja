use super::{rst_include_closure, rst_invocation};
use std::path::PathBuf;

#[test]
fn a_docutils_writer_names_its_rst_and_the_includes_are_closed_over() {
    let args: Vec<String> = "python3 /src/buildlib/pandoc-prebuilt.py --build /b --rst /nix/store/x/bin/rst2man /b/man/ibsysstat.8.rst /b/man/ibsysstat.8"
            .split(' ')
            .map(String::from)
            .collect();
    assert_eq!(
        rst_invocation(&args),
        Some(vec![PathBuf::from("/b/man/ibsysstat.8.rst")])
    );
    let plain: Vec<String> = "gcc -c a.c -o a.o".split(' ').map(String::from).collect();
    assert_eq!(rst_invocation(&plain), None);

    let d = std::env::temp_dir().join(format!(
        "nn-rst-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(d.join("build/man/common")).unwrap();
    std::fs::write(
            d.join("build/man/page.8.rst"),
            "Title\n=====\n\n.. include:: ../../build/man/common/opt_G.rst\n.. include:: common/opt_C.rst\n",
        )
        .unwrap();
    std::fs::write(
        d.join("build/man/common/opt_G.rst"),
        ".. include:: opt_inner.rst\n",
    )
    .unwrap();
    std::fs::write(d.join("build/man/common/opt_inner.rst"), "inner\n").unwrap();
    let got = rst_include_closure(&d.join("build/man"), &[PathBuf::from("page.8.rst")], 64);
    let mut names: Vec<String> = got
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(
        names,
        vec!["opt_C.rst", "opt_G.rst", "opt_inner.rst"],
        "{got:?}"
    );
    // The missing one is still named: existence is the caller's check.
    assert!(got.iter().any(|p| p.ends_with("common/opt_C.rst")));
    std::fs::remove_dir_all(&d).ok();
}

fn argv(s: &str) -> Vec<String> {
    s.split(' ').map(String::from).collect()
}

/// qemu 11.1.2's two sphinx edges as `rewrite_cmdline` leaves them (B at
/// 4d48651, tasks `6k06b9cm` and `qlbzxfr9`).
#[test]
fn a_sphinx_run_names_its_source_and_conf_dirs() {
    use super::sphinx_invocation;
    let manual = argv(
        "/nix/store/x-coreutils/bin/env CONFDIR=/etc/qemu pyvenv/bin/sphinx-build -q \
             -Dversion=11.1.2 -Drelease= -Ddepfile=docs/docs.d -b html -d docs/manual.p \
             ../docs docs/manual",
    );
    assert_eq!(
        sphinx_invocation(&manual),
        Some((PathBuf::from("../docs"), PathBuf::from("../docs")))
    );
    let test = argv(
        "pyvenv/bin/sphinx-build -q -b text -E -c ../docs -D master_doc=doc-good \
             -Ddepfile=tests/qapi-schema/docs.d ../tests/qapi-schema tests/qapi-schema",
    );
    assert_eq!(
        sphinx_invocation(&test),
        Some((
            PathBuf::from("../tests/qapi-schema"),
            PathBuf::from("../docs")
        ))
    );
    let long = argv("sphinx-build --conf-dir=c --doctree-dir d s o");
    assert_eq!(
        sphinx_invocation(&long),
        Some((PathBuf::from("s"), PathBuf::from("c")))
    );
    assert_eq!(
        sphinx_invocation(&argv("python3 build.py ../docs out")),
        None
    );
    // What follows `||` is another command's arguments.
    assert_eq!(
        sphinx_invocation(&argv(
            "sphinx-build --version || sphinx-build -c docs/alt -b html docs docs/_build"
        )),
        None
    );
}

#[test]
fn a_sphinx_run_carries_what_conf_py_and_its_directives_read() {
    use super::sphinx_referenced_files;
    let d = std::env::temp_dir().join(format!(
        "nn-sphinx-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let q = d.join("qemu");
    for dir in [
        "build",
        "docs/devel",
        "docs/sphinx",
        "include/qom",
        "qapi",
        "storage-daemon/qapi",
        "ui/icons",
    ] {
        std::fs::create_dir_all(q.join(dir)).unwrap();
    }
    let w = |rel: &str, text: &str| std::fs::write(q.join(rel), text).unwrap();
    // conf.py as qemu writes it: the VERSION read sits in an indented
    // `with`, the logo in a join on a name bound inside `except`.
    w(
            "docs/conf.py",
            "try:\n    qemu_docdir\nexcept NameError:\n    qemu_docdir = os.path.abspath(\".\")\n\
             try:\n    with open(os.path.join(qemu_docdir, '../VERSION')) as f:\n        v = f.readline()\n\
             except:\n    pass\n\
             html_logo = os.path.join(qemu_docdir, \"../ui/icons/qemu_128x128.png\")\n\
             templates_path = [os.path.join(qemu_docdir, '_templates')]\n\
             # a comment naming '../NOT_READ'\n\
             leak = '../../../../../../../../etc/hostname'\n\
             linked = '../ui/hostname.txt'\n",
        );
    // An in-tree spelling that leads out of the tree is not returned.
    std::os::unix::fs::symlink("/etc/hostname", q.join("ui/hostname.txt")).unwrap();
    w("VERSION", "11.1.2\n");
    w("NOT_READ", "");
    w("ui/icons/qemu_128x128.png", "");
    w(
        "docs/devel/qom.rst",
        ".. kernel-doc:: include/qom/object.h\n\
             .. qapi-doc:: qapi/qapi-schema.json\n\
             .. code-block:: c\n\
             .. program:: qemu-img\n\
             .. image:: /devel/pic.png\n\
             .. kernel-doc:: include/qom/missing.h\n",
    );
    w("docs/devel/pic.png", "");
    w(
        "docs/devel/include.rst.inc",
        ".. hxtool-doc:: qemu-options.hx\n",
    );
    w("qemu-options.hx", "");
    w("qemu-img", "");
    w("include/qom/object.h", "");
    w("qapi/qapi-schema.json", "{ 'include': 'common.json' }\n");
    w("qapi/common.json", "{ 'include': 'common.json' }\n");
    w(
        "storage-daemon/qapi/qapi-schema.json",
        "{ 'include': '../../qapi/pragma.json' }\n",
    );
    w("qapi/pragma.json", "");
    w(
        "docs/devel/sd.rst",
        ".. qapi-doc:: storage-daemon/qapi/qapi-schema.json\n",
    );

    let build = q.join("build");
    let got = sphinx_referenced_files(
        &build,
        &build,
        std::path::Path::new("../docs"),
        std::path::Path::new("../docs"),
        4096,
    );
    let mut rel: Vec<String> = got
        .iter()
        .map(|p| p.strip_prefix(&q).unwrap().to_string_lossy().into_owned())
        .collect();
    rel.sort();
    assert_eq!(
        rel,
        vec![
            "VERSION",
            "docs/devel/pic.png",
            "include/qom/object.h",
            "qapi/common.json",
            "qapi/pragma.json",
            "qapi/qapi-schema.json",
            "qemu-options.hx",
            "storage-daemon/qapi/qapi-schema.json",
            "ui/icons/qemu_128x128.png",
        ],
        "{got:?}"
    );
    // A source dir outside the project tree is not walked or read.
    let outside = sphinx_referenced_files(
        &build,
        &build,
        std::path::Path::new("/etc"),
        std::path::Path::new("/etc"),
        4096,
    );
    assert!(outside.is_empty(), "{outside:?}");
    // The cap bounds the answer.
    let capped = sphinx_referenced_files(
        &build,
        &build,
        std::path::Path::new("../docs"),
        std::path::Path::new("../docs"),
        2,
    );
    assert_eq!(capped.len(), 2, "{capped:?}");
    std::fs::remove_dir_all(&d).ok();
}

/// qemu 11.1.2's html edge declares a stamp and writes `docs/manual`; its man
/// edge declares pages in its output directory. Argv from the task
/// `0qp95xly` (B at `ab4302f`), which spells every path absolutely.
#[test]
fn a_sphinx_tree_no_output_declares_rides_its_stamp() {
    let root = super::Scratch::new(format!("nn-sphinx-out-{}", std::process::id()));
    let build = root.join("qemu-11.1.2/build");
    std::fs::create_dir_all(&build).unwrap();
    let b = build.display();
    let run = |out: &str| {
        format!(
            "/nix/store/x-coreutils-9.12/bin/env CONFDIR=/etc/qemu {b}/pyvenv/bin/sphinx-build -q \
             -Dversion=11.1.2 -Drelease= -Ddepfile=docs/docs.d -Ddepfile_stamp=docs/docs.stamp \
             -b html -d {b}/docs/manual.p {b}/../docs {out}"
        )
    };
    let stamp = [PathBuf::from("docs/docs.stamp")];
    let tree = PathBuf::from("docs/manual");
    for out in [format!("{b}/docs/manual"), "docs/manual".into()] {
        let got = super::undeclared_outputs(&stamp, Some(&run(&out)), &build);
        assert!(got.contains(&tree), "{out}: {got:?}");
        assert!(super::riding_trees(&stamp, &run(&out), &build).contains(&tree));
    }
    // An edge that declares the tree, or a page in it, already carries it.
    for declared in ["docs", "docs/manual", "docs/manual/index.html"] {
        let got = super::undeclared_outputs(
            &[PathBuf::from(declared)],
            Some(&run("docs/manual")),
            &build,
        );
        assert!(!got.contains(&tree), "{declared}: {got:?}");
    }
    // Neither a directory outside the build tree nor the tree itself.
    for out in ["/nix/store/x-out/share/doc", ".", "../docs"] {
        let got = super::sphinx_output_tree(&stamp, &run(out), &build);
        assert_eq!(got, None, "{out}");
    }
    for (cmd, want) in [
        ("python3 -m sphinx -b html docs docs/manual", "docs/manual"),
        (
            "sphinx-build -b html docs docs/manual index.rst",
            "docs/manual",
        ),
        ("sphinx-build -M html docs docs/_build", "docs/_build/html"),
    ] {
        let got = super::sphinx_output_tree(&stamp, cmd, &build);
        assert_eq!(got, Some(PathBuf::from(want)), "{cmd}");
    }
    assert_eq!(
        super::sphinx_output_tree(&stamp, "python3 sphinx docs docs/manual", &build),
        None
    );
}

/// pipewire 1.6.12's doxygen edge and wireplumber 0.5.21's sphinx edge, from
/// their tasks (B at `ab4302f`): each lost its diagrams for want of `dot`.
#[test]
fn a_documentation_generator_carries_the_programs_it_looks_up() {
    let dot = |c: &str| super::doc_generator_programs(c).iter().any(|p| p == "dot");
    assert!(dot(
        "env PACKAGE_NAME=pipewire BUILD_DIR=doc 'MODULES=<ul><li>\\ref page_x</li></ul>' \
         /nix/store/x-doxygen/bin/doxygen doc/Doxyfile"
    ));
    assert!(dot(
        "/nix/store/x-python3-env/bin/sphinx-build -q -E -j auto \
         -d docs/html.p -c docs ../docs/rst docs/html"
    ));
    assert!(dot(
        "/nix/store/x-gi-docgen-2026.1/bin/gi-docgen generate a.gir"
    ));
    assert!(dot("python3 -m sphinx -b html docs manual"));
    assert!(!dot("python3 -m sphinx_gallery sphinx"));
    assert!(!dot("gcc -I../doxygen -c doxygen.c -o doxygen.o"));
    assert!(!dot("cp ../docs/doxygen.css docs/html/doxygen.css"));
}
