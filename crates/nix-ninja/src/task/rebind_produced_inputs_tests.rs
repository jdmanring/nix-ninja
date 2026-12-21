use super::{rebase_post_cd, rebind_produced_inputs, rewrite_cmdline};
use harmonia_store_derivation::derived_path::SingleDerivedPath;
use harmonia_store_path::StoreDir;
use nix_ninja_task::derived_file::DerivedFile;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn store() -> StoreDir {
    StoreDir::new(Path::new("/nix/store")).unwrap()
}
fn upload(name: &str, build: &Path) -> DerivedFile {
    DerivedFile {
        derived_path: SingleDerivedPath::Opaque(
            store()
                .parse(&format!(
                    "/nix/store/caia63n1jh7d05nkq8mr30392vv3q170-{name}"
                ))
                .unwrap(),
        ),
        build_path: build.to_path_buf(),
        rel_path: None,
    }
}
fn built(build: &Path) -> DerivedFile {
    let drv = store()
        .parse("/nix/store/95s00phgrda36g09s74vcc9qs3fppm7c-ninja-build.drv")
        .unwrap();
    DerivedFile {
        derived_path: SingleDerivedPath::Built {
            drv_path: Arc::new(SingleDerivedPath::Opaque(drv)),
            output: "src-qml-meta_types-qt6qml_metatypes.json".parse().unwrap(),
        },
        build_path: build.to_path_buf(),
        rel_path: None,
    }
}

/// qtdeclarative 6.11.2's qmltyperegistrar edge as build.ninja holds it.
/// The json token, rewritten and rebased the way the argv scan does it,
/// is the moc edge's node; its upload of configure's placeholder is
/// rebound to the moc edge's output. A source file no edge produces, a
/// produced node whose producer has not registered, and an input
/// already bound to an edge are left alone.
#[test]
fn an_upload_of_a_produced_node_is_bound_to_its_producer() {
    let bd = Path::new("/build/qtdeclarative-everywhere-src-6.11.2/build");
    let cmd = "cd /build/qtdeclarative-everywhere-src-6.11.2/build/src/qml && \
                   /build/qtdeclarative-everywhere-src-6.11.2/build/libexec/qmltyperegistrar \
                   --generate-qmltypes=/build/qtdeclarative-everywhere-src-6.11.2/build/lib/qt-6/qml/QML/plugins.qmltypes \
                   --import-name=QML --major-version=1 --minor-version=0 \
                   @/build/qtdeclarative-everywhere-src-6.11.2/build/src/qml/qmltypes/Qml_foreign_types.txt \
                   --private-includes \
                   -o /build/qtdeclarative-everywhere-src-6.11.2/build/src/qml/qml_qmltyperegistrations.cpp \
                   /build/qtdeclarative-everywhere-src-6.11.2/build/src/qml/meta_types/qt6qml_metatypes.json";
    let rewritten = rewrite_cmdline(cmd, bd);
    let args = shell_words::split(&rewritten).unwrap();
    let cd_dir = PathBuf::from(&args[1]);
    let tok = args.last().unwrap();
    let json = rebase_post_cd(&cd_dir, tok);
    assert_eq!(
        json,
        Path::new("src/qml/meta_types/qt6qml_metatypes.json"),
        "the scan's spelling of the json token ({rewritten})"
    );

    let source = PathBuf::from("../src/qml/qml.h");
    let pending = PathBuf::from("src/qml/meta_types/pending.json");
    let gen = PathBuf::from("src/qml/meta_types/qt6qml_metatypes.json.gen");
    let mut inputs: rustc_hash::FxHashMap<PathBuf, DerivedFile> = [
        (json.clone(), upload("qt6qml_metatypes.json", &json)),
        (source.clone(), upload("qml.h", &source)),
        (pending.clone(), upload("pending.json", &pending)),
        (gen.clone(), built(&gen)),
    ]
    .into_iter()
    .collect();
    let producer = |p: &Path| (p == json || p == gen).then(|| built(p));
    let rebound = rebind_produced_inputs(&mut inputs, producer);
    assert_eq!(rebound, vec![json.clone()]);
    assert!(inputs[&json] == built(&json));
    assert!(inputs[&source] == upload("qml.h", &source));
    assert!(inputs[&pending] == upload("pending.json", &pending));
    assert!(inputs[&gen] == built(&gen));
}
