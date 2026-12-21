use super::{doxygen_xml_trees, riding_trees, undeclared_outputs};
use std::path::{Path, PathBuf};

fn p(v: &[&str]) -> Vec<PathBuf> {
    v.iter().map(PathBuf::from).collect()
}

/// wayland 1.25.0's `xml-Client-doc` outputs as its task carries them, and
/// its argv: the tree is the pair's directory, reached through
/// `undeclared_outputs` as well as the reader itself.
#[test]
fn a_declared_doxygen_xml_pair_carries_its_directory() {
    let declared = p(&[
        "doc/doxygen/xml/Client/combine.xslt",
        "doc/doxygen/xml/Client/index.xml",
    ]);
    let want = vec![PathBuf::from("doc/doxygen/xml/Client")];
    assert_eq!(doxygen_xml_trees(&declared), want);
    let cmd = "/build/wayland-1.25.0/doc/doxygen/gen-doxygen.py --builddir=doc/doxygen/xml/Client \
                   --section=Client --output-format=xml doc/doxygen/wayland.doxygen \
                   ../doc/doxygen/../../src/wayland-util.h";
    let build_dir = Path::new("/build/wayland-1.25.0/build");
    assert!(
        undeclared_outputs(&declared, Some(cmd), build_dir).contains(&want[0]),
        "the task must carry the tree"
    );
    assert!(
        riding_trees(&declared, cmd, build_dir).contains(&want[0]),
        "the tree must ride the co-outputs to the consumers of the pair"
    );
}

/// One file of the pair, the pair split across directories, the pair at
/// the build root, and a climb out of it each move nothing.
#[test]
fn anything_short_of_the_pair_in_one_tree_moves_nothing() {
    for declared in [
        p(&["doc/xml/index.xml"]),
        p(&["doc/xml/combine.xslt"]),
        p(&["doc/a/index.xml", "doc/b/combine.xslt"]),
        p(&["index.xml", "combine.xslt"]),
        p(&["../up/index.xml", "../up/combine.xslt"]),
    ] {
        assert!(doxygen_xml_trees(&declared).is_empty(), "{declared:?}");
    }
}
