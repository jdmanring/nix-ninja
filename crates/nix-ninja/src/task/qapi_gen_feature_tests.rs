use super::qapi_gen_feature_writes;
use std::path::{Path, PathBuf};

/// qemu 11.1.2's five qapi-gen commands, verbatim from its build.ninja
/// (B, `/build/qemu-11.1.2/build`): each writes the features pair into
/// its `-o` directory under its `-p` prefix, an absolute `-o` included.
#[test]
fn a_qapi_gen_run_declares_the_features_pair_it_writes() {
    let b = Path::new("/build/qemu-11.1.2/build");
    let py = "/build/qemu-11.1.2/build/pyvenv/bin/python3 /build/qemu-11.1.2/scripts/qapi-gen.py";
    let pair = |d: &str| -> Vec<PathBuf> {
        vec![
            PathBuf::from(format!("{d}qapi-features.c")),
            PathBuf::from(format!("{d}qapi-features.h")),
        ]
    };
    for (args, want) in [
            ("-o qapi -b ../qapi/qapi-schema.json", "qapi/"),
            ("-o qga -p qga- ../qga/qapi-schema.json --suppress-tracing", "qga/qga-"),
            ("-o storage-daemon/qapi ../storage-daemon/qapi/qapi-schema.json", "storage-daemon/qapi/"),
            ("-o /build/qemu-11.1.2/build/tests -b -p test- ../tests/qapi-schema/qapi-schema-test.json --suppress-tracing", "tests/test-"),
            ("-o /build/qemu-11.1.2/build/tests/qapi-schema -p doc-good- ../tests/qapi-schema/doc-good.json", "tests/qapi-schema/doc-good-"),
        ] {
            assert_eq!(qapi_gen_feature_writes(&format!("{py} {args}"), b, &[]), pair(want), "{args}");
        }
    // argparse's other spellings name the same files.
    assert_eq!(
        qapi_gen_feature_writes(
            &format!("{py} --output-dir=qga --prefix=qga- s.json"),
            b,
            &[]
        ),
        pair("qga/qga-")
    );
    assert_eq!(
        qapi_gen_feature_writes(&format!("{py} -oqga -pqga- s.json"), b, &[]),
        pair("qga/qga-")
    );
    // No -o: the directory the command runs in.
    assert_eq!(
        qapi_gen_feature_writes(&format!("{py} s.json"), b, &[]),
        pair("")
    );
    // Controls: another backend, another program, a directory outside the tree.
    assert!(
        qapi_gen_feature_writes(&format!("{py} -B mybackend -o qapi s.json"), b, &[]).is_empty()
    );
    assert!(qapi_gen_feature_writes("python3 other-gen.py -o qapi s.json", b, &[]).is_empty());
    assert!(qapi_gen_feature_writes(&format!("{py} -o /elsewhere s.json"), b, &[]).is_empty());
    // The pair an edge declares itself is not named again.
    assert!(qapi_gen_feature_writes(
        &format!("{py} -o tests -p test- s.json"),
        b,
        &pair("tests/test-")
    )
    .is_empty());
}
