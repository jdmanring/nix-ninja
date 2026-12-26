//! The bytes an input is encoded as are part of every task's key.

use harmonia_store_derivation::derived_path::SingleDerivedPath;
use harmonia_store_derivation::placeholder::StorePathOrPlaceholder;
use harmonia_store_path::{StoreDir, StorePath};
use nix_ninja_task::derived_file::DerivedFile;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn store() -> StoreDir {
    StoreDir::new(Path::new("/nix/store")).unwrap()
}

/// An uploaded file with and without a path inside it, and a file another
/// step builds: each encodes to its path, its build path and its inner path
/// joined by colons, as three strings made apart and joined would read, and an
/// uploaded one decodes to itself. The first is spelled out, so the form is pinned by more
/// than the two ways of writing it agreeing.
#[test]
fn an_input_encodes_to_the_same_bytes_as_its_three_parts_joined() {
    let st = store();
    let file: StorePath = st
        .parse("/nix/store/qfy4xvpy89qp6pd8aj8ywzr7k4hdghqs-QtCore")
        .unwrap();
    let drv: StorePath = st
        .parse("/nix/store/2kv2vqgrga5y6m5fxz98878rg29yygkv-ninja-build.drv")
        .unwrap();
    let plain = DerivedFile {
        derived_path: SingleDerivedPath::Opaque(file.clone()),
        build_path: PathBuf::from("include/QtCore/QtCore"),
        rel_path: None,
    };
    let inner = DerivedFile {
        derived_path: SingleDerivedPath::Opaque(file),
        build_path: PathBuf::from("../src/a b/x.h"),
        rel_path: Some(PathBuf::from("include/x.h")),
    };
    let built = DerivedFile {
        derived_path: SingleDerivedPath::Built {
            drv_path: Arc::new(SingleDerivedPath::Opaque(drv)),
            output: "out".parse().unwrap(),
        },
        build_path: PathBuf::from("gen/made.h"),
        rel_path: None,
    };
    assert_eq!(
        plain.to_encoded(&st),
        "/nix/store/qfy4xvpy89qp6pd8aj8ywzr7k4hdghqs-QtCore:include/QtCore/QtCore:"
    );
    for df in [&plain, &inner, &built] {
        let joined = format!(
            "{}:{}:{}",
            st.display(&StorePathOrPlaceholder::from(&df.derived_path)),
            df.build_path.display(),
            df.rel_path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_default()
        );
        assert_eq!(df.to_encoded(&st), joined);
        // A built file is written as a placeholder that Nix swaps for the
        // path before the step reads it, so only an uploaded one decodes here.
        if matches!(df.derived_path, SingleDerivedPath::Opaque(_)) {
            let back = DerivedFile::from_encoded(&st, &joined).unwrap();
            assert_eq!(back.to_encoded(&st), joined, "decoded and encoded again");
        }
    }
}
