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
