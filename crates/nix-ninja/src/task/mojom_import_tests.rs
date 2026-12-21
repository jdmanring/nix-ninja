use super::{mojom_invocation, protoc_referenced_paths};
use std::path::Path;

/// libcamera's softisp module edge as meson pickles it: the import of
/// `core.mojom` resolves under `--input-root` and is spelled relative to
/// the build dir; an import no root holds, and a command with no
/// `--mojoms`, add nothing.
#[test]
fn a_mojom_import_resolves_under_its_input_root() {
    let d = super::Scratch::new(format!("nn-mojom-import-{}", std::process::id()));
    let ipa = d.join("include/libcamera/ipa");
    std::fs::create_dir_all(&ipa).unwrap();
    std::fs::create_dir_all(d.join("build")).unwrap();
    std::fs::write(ipa.join("core.mojom"), "module ipa;\n").unwrap();
    std::fs::write(
            ipa.join("softisp.mojom"),
            "module ipa.soft;\nimport \"include/libcamera/ipa/core.mojom\";\nimport \"include/libcamera/ipa/absent.mojom\";\n",
        )
        .unwrap();
    let src = d.to_string_lossy().into_owned();
    let argv: Vec<String> = [
        "/src/utils/codegen/ipc/parser.py",
        "--output-root",
        "/build",
        "--input-root",
        &src,
        "--mojoms",
        "../include/libcamera/ipa/softisp.mojom",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let (roots, mojoms) = mojom_invocation(&argv).expect("a mojom parser run");
    let got = protoc_referenced_paths(&d.join("build"), Path::new(""), &roots, &mojoms);
    assert_eq!(got, vec!["../include/libcamera/ipa/core.mojom".to_string()]);
    let plain: Vec<String> = ["python3", "gen.py", "--input-root", &src]
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert!(mojom_invocation(&plain).is_none());
}
