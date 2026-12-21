use super::*;

fn graph_of(text: &str) -> n2::graph::Graph {
    let mut loader = n2::load::Loader::new();
    let mut content = text.as_bytes().to_vec();
    content.push(0);
    loader
        .parse(PathBuf::from("build.ninja"), &content)
        .unwrap();
    loader.graph
}

/// gobject-introspection 1.86.0's shape: the extension module is an edge's
/// output beside configure-time `.py` copies. A source file on disk, a
/// produced non-`.so`, and a library whose stem is not an identifier are
/// not modules.
#[test]
fn the_index_holds_produced_extension_modules_by_directory() {
    let g = graph_of(
        "
rule cc
  command = cc $in -o $out
build giscanner/_giscanner.cpython-313-x86_64-linux-gnu.so: cc giscanner/giscannermodule.c
build giscanner/_plain.so: cc giscanner/plain.c
build giscanner/gen.py: cc giscanner/gen.in
build lib/libfoo-1.0.so: cc lib/foo.c
build giscanner/user: cc giscanner/_vendored.so
",
    );
    let index = produced_ext_modules_by_dir(&g.files);
    let mut mods: Vec<&str> = index[Path::new("giscanner")]
        .iter()
        .map(|(_, m)| m.as_str())
        .collect();
    mods.sort();
    // `_vendored.so` is an INPUT only: on disk, never produced.
    assert_eq!(mods, ["_giscanner", "_plain"]);
    assert!(!index.contains_key(Path::new("lib")), "{index:?}");
    assert_eq!(ext_module_name(Path::new("giscannermodule.c")), None);
    assert_eq!(ext_module_name(Path::new("9x.so")), None);
}

/// The import spellings that load a sibling extension, and the CONTROL:
/// a file mentioning the name outside an import line names nothing.
#[test]
fn import_lines_name_the_extension_in_every_spelling() {
    for line in [
        "from giscanner._giscanner import SourceScanner as CSourceScanner",
        "    from . import _giscanner",
        "from ._giscanner import X  # a comment naming nothing",
        "import giscanner._giscanner as s",
        "from giscanner import (\n_giscanner",
    ] {
        assert!(
            import_line_segments(line).contains(&"_giscanner".to_string()),
            "{line}"
        );
    }
    for body in [
        "x = '_giscanner'\n# import _giscanner?",
        "from a import (b)\n_giscanner = 1",
        "from a import (\nb)\n_giscanner = 1",
        "from a import b  # _giscanner",
    ] {
        assert!(
            !import_line_segments(body).contains(&"_giscanner".to_string()),
            "{body}"
        );
    }
}

#[test]
fn a_directory_read_collects_only_py_import_lines() {
    let d = Scratch::new(format!("nn-ext-import-{}", std::process::id()));
    fs::write(
        d.join("sourcescanner.py"),
        "from giscanner._giscanner import S\n",
    )
    .unwrap();
    fs::write(d.join("notes.txt"), "import _other\n").unwrap();
    let got = python_imported_segments(&d);
    assert!(got.contains("_giscanner"), "{got:?}");
    assert!(!got.contains("_other"), "{got:?}");
}
