//! The lookup `new_task` hands `rebind_produced_inputs`. What these
//! assertions cannot reach is the call's position: it must run after every
//! upload route in `new_task`, and only `-t drv` over the real edge (or a
//! package build) witnesses that.
use super::produced_output;
use crate::derived::DerivedFile;
use harmonia_store_derivation::derived_path::SingleDerivedPath;
use harmonia_store_path::StorePath;
use n2::graph::{BuildId, FileId, GraphFiles};
use rustc_hash::FxHashMap as HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const BD: &str = "/build/qtdeclarative-everywhere-src-6.11.2/build";
const JSON: &str = "src/qml/meta_types/qt6qml_metatypes.json";

fn sp(name: &str) -> StorePath {
    StorePath::from_bytes(format!("00000000000000000000000000000000-{name}").as_bytes())
        .expect("fixture store path")
}
fn built(name: &str) -> DerivedFile {
    DerivedFile::new(
        SingleDerivedPath::Built {
            drv_path: Arc::new(SingleDerivedPath::Opaque(sp("ninja-build.drv"))),
            output: "out".parse().unwrap(),
        },
        PathBuf::from(name),
        None,
    )
}
fn opaque(name: &str) -> DerivedFile {
    DerivedFile::new(
        SingleDerivedPath::Opaque(sp("x")),
        PathBuf::from(name),
        None,
    )
}

/// The moc edge's json (produced, registered Built), an output declared
/// absolute outside the build dir (produced, registered Built), a source
/// file the graph holds, a produced node whose edge has not registered,
/// and a produced node registered by an upload (Opaque).
fn fixture() -> (GraphFiles, HashMap<FileId, DerivedFile>) {
    let mut files = GraphFiles::default();
    let mut derived = HashMap::default();
    let json = files.id_from_canonical(JSON.to_string());
    files.by_id[json].input = Some(BuildId::from(0usize));
    derived.insert(json, built(JSON));
    let outside = files.id_from_canonical(
        "/build/qtdeclarative-everywhere-src-6.11.2/bin/Release/libx.so".to_string(),
    );
    files.by_id[outside].input = Some(BuildId::from(1usize));
    derived.insert(outside, built("../bin/Release/libx.so"));
    // Outside the build dir, held by the graph, produced by no edge.
    let ext =
        files.id_from_canonical("/build/qtdeclarative-everywhere-src-6.11.2/ext/y.h".to_string());
    derived.insert(ext, built("../ext/y.h"));
    let source = files.id_from_canonical("src/qml/qml.h".to_string());
    derived.insert(source, opaque("src/qml/qml.h"));
    let pending = files.id_from_canonical("src/pending.json".to_string());
    files.by_id[pending].input = Some(BuildId::from(2usize));
    let uploaded = files.id_from_canonical("src/uploaded.json".to_string());
    files.by_id[uploaded].input = Some(BuildId::from(3usize));
    derived.insert(uploaded, opaque("src/uploaded.json"));
    (files, derived)
}

fn ask(p: &str) -> Option<PathBuf> {
    let (files, derived) = fixture();
    produced_output(Path::new(BD), &files, &derived, Path::new(p)).map(|d| d.build_path.clone())
}

#[test]
fn a_produced_node_answers_with_its_edges_built_output() {
    assert_eq!(ask(JSON), Some(PathBuf::from(JSON)));
    // An upload's build path is not canonical.
    assert_eq!(
        ask("src/qml/./meta_types/../meta_types/qt6qml_metatypes.json"),
        Some(PathBuf::from(JSON))
    );
    // A climb out of the build dir is asked as its absolute node.
    assert_eq!(
        ask("../bin/Release/libx.so"),
        Some(PathBuf::from("../bin/Release/libx.so"))
    );
}

#[test]
fn a_source_an_unregistered_producer_and_an_upload_answer_nothing() {
    assert_eq!(ask("src/qml/qml.h"), None);
    assert_eq!(ask("src/pending.json"), None);
    assert_eq!(ask("src/uploaded.json"), None);
    assert_eq!(ask("src/not-a-node.json"), None);
    assert_eq!(ask("../ext/y.h"), None);
}

/// Paths of every shape, against the name the graph's own rules make of each.
#[test]
fn every_spelling_reaches_the_node_its_canonical_name_has() {
    let bd = Path::new("/b/d");
    let mut files = GraphFiles::default();
    let mut derived = HashMap::default();
    for (n, name) in ["a", "a/a", "/b/a", "/a", "/b/d/a", "../a", "a\\a"]
        .iter()
        .enumerate()
    {
        let fid = files.id_from_canonical(name.to_string());
        files.by_id[fid].input = Some(BuildId::from(n));
        derived.insert(fid, built(name));
    }
    let node = |name: &str| {
        let fid = files.lookup(name)?;
        Some(derived[&fid].build_path.clone())
    };
    let canon = |p: String| n2::canon::to_owned_canon_path(p);
    let want = |p: &str| {
        let name = canon(p.to_string());
        let below = match name.starts_with('/') {
            true => Path::new(&name)
                .strip_prefix(bd)
                .ok()
                .map(|p| p.to_str().unwrap()),
            false => Some(name.as_str()),
        };
        below.and_then(node).or_else(|| {
            let rest = name.strip_prefix("../")?;
            node(&canon(format!("/b/d/../{rest}")))
        })
    };
    let pieces = ["", "a", "/", "../", "./", ".a", "\\", "/b/d/"];
    let mut found = 0;
    for mut at in 0..pieces.len().pow(5) {
        let mut p = String::new();
        while at > 0 {
            p += pieces[at % pieces.len()];
            at /= pieces.len();
        }
        if p.is_empty() {
            continue;
        }
        let got = produced_output(bd, &files, &derived, Path::new(&p));
        found += usize::from(got.is_some());
        assert_eq!(got.map(|d| d.build_path.clone()), want(&p), "{p}");
    }
    assert!(found > 500, "{found}");
}
