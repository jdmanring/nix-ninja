use super::{apply_moc_walk, moc_virtual_paths, Discovered};
use harmonia_store_derivation::derivation::Derivation;
use harmonia_store_derivation::derived_path::SingleDerivedPath;
use harmonia_store_path::StoreDir;
use nix_ninja_task::derived_file::DerivedFile;
use rustc_hash::FxHashSet as HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn store() -> StoreDir {
    StoreDir::new(Path::new("/nix/store")).unwrap()
}
fn opaque(name: &str, build: &str) -> DerivedFile {
    let sp = store()
        .parse(&format!(
            "/nix/store/7d34cd6g6q3jmldxb6z4q8pysy4sq1c8-{name}"
        ))
        .unwrap();
    DerivedFile {
        derived_path: SingleDerivedPath::Opaque(sp),
        build_path: PathBuf::from(build),
        rel_path: None,
    }
}
fn built(build: &str) -> DerivedFile {
    let drv = store()
        .parse("/nix/store/2kv2vqgrga5y6m5fxz98878rg29yygkv-ninja-build.drv")
        .unwrap();
    DerivedFile {
        derived_path: SingleDerivedPath::Built {
            drv_path: Arc::new(SingleDerivedPath::Opaque(drv)),
            output: "out".parse().unwrap(),
        },
        build_path: PathBuf::from(build),
        rel_path: None,
    }
}

/// The generated header is read from its realised copy, so a Built seed
/// is handed back for realising in local mode and only there; any other
/// Built input is declared at its own path, an Opaque one at its store
/// copy.
#[test]
fn a_built_seed_is_realised_only_where_a_build_is_allowed() {
    let header = "examples/helloworld_server/wsdl_helloworld.h";
    let inputs = vec![
        built(header),
        built("examples/other.h"),
        opaque("kdsoap_version.h", "kdsoap_version.h"),
    ];
    let seeds = vec![PathBuf::from(header)];
    let (map, unbuilt) = moc_virtual_paths(&inputs, &seeds, &store(), true);
    assert_eq!(unbuilt.len(), 1);
    assert_eq!(unbuilt[0].build_path, Path::new(header));
    assert!(!map.contains_key(Path::new(header)));
    assert_eq!(
        map[Path::new("examples/other.h")],
        Path::new("examples/other.h")
    );
    assert_eq!(
        map[Path::new("kdsoap_version.h")],
        Path::new("/nix/store/7d34cd6g6q3jmldxb6z4q8pysy4sq1c8-kdsoap_version.h")
    );
    // DRV mode or a `-t drv` query: nothing is built.
    let (map, unbuilt) = moc_virtual_paths(&inputs, &seeds, &store(), false);
    assert!(unbuilt.is_empty());
    assert_eq!(map[Path::new(header)], Path::new(header));
}

/// What the walk found reaches the derivation: the reached file once,
/// the store path as an input, and the `-I` climb's directory in
/// NIX_NINJA_MKDIRS. An empty walk leaves the derivation unchanged.
#[test]
fn a_walk_lands_in_the_inputs_and_the_mkdirs() {
    let build_dir = Path::new("/build/kdsoap-2.2.0/build");
    let fresh = || {
        Derivation::new(
            "ninja-build".parse().unwrap(),
            b"x86_64-linux".to_vec().into(),
            b"/b".to_vec().into(),
        )
    };
    let iface = opaque(
        "KDSoapServerObjectInterface.h",
        "../src/KDSoapServer/KDSoapServerObjectInterface.h",
    );
    let boost: harmonia_store_path::StorePath = store()
        .parse("/nix/store/afi66ica100hgzl8ik05n5bkcvpyclry-boost-1.89.0-dev")
        .unwrap();

    let mut drv = fresh();
    let mut set: HashSet<String> = HashSet::default();
    let mut discovered: Vec<DerivedFile> = Vec::new();
    let found = Discovered {
        deps: vec![iface.clone(), iface.clone()],
        store_paths: vec![boost.clone()],
        dotdot_dirs: vec![],
    };
    let entered = [PathBuf::from("/build/kdsoap-2.2.0/examples")];
    apply_moc_walk(
        &mut drv,
        build_dir,
        &store(),
        &mut set,
        &mut discovered,
        found,
        &entered,
    );
    assert_eq!(discovered.len(), 1, "a file reached twice is one input");
    assert!(drv.inputs.contains(&iface.derived_path));
    assert!(drv.inputs.contains(&SingleDerivedPath::Opaque(boost)));
    let mk = drv
        .env
        .iter()
        .find(|(k, _)| k.as_ref() == b"NIX_NINJA_MKDIRS")
        .map(|(_, v)| String::from_utf8_lossy(v).into_owned());
    assert_eq!(mk.as_deref(), Some("../examples"));

    // A file already among the inputs is not added again.
    let mut drv2 = fresh();
    let mut set2: HashSet<String> = [iface.to_encoded(&store())].into_iter().collect();
    let mut d2: Vec<DerivedFile> = Vec::new();
    let found2 = Discovered {
        deps: vec![iface.clone()],
        store_paths: vec![],
        dotdot_dirs: vec![],
    };
    apply_moc_walk(
        &mut drv2,
        build_dir,
        &store(),
        &mut set2,
        &mut d2,
        found2,
        &[],
    );
    assert!(d2.is_empty());
    let empty = fresh();
    assert_eq!(drv2.env, empty.env);
    assert_eq!(drv2.inputs, empty.inputs);
}
