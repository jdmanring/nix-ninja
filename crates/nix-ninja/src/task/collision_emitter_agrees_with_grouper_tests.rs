use super::{collision_groups, relative_from};
use std::path::PathBuf;

/// Drive the REAL detector to get the key, then the REAL round trip the
/// emitter uses, so both halves of the agreement are exercised.
#[test]
fn the_detected_key_survives_the_emitter_round_trip() {
    let build_dir = std::path::Path::new("/build/pkg/build");
    let got = collision_groups(
        &[
            PathBuf::from("src/port/../include/pg_config_os.h"),
            PathBuf::from("src/include/pg_config_os.h"),
        ],
        &["aaa".to_string(), "bbb".to_string()],
    );
    assert_eq!(got.len(), 1, "the fixture did not collide");
    let (key, _) = &got[0];
    let emitted = relative_from(&build_dir.join(key), build_dir);
    assert_eq!(
        emitted,
        Some(PathBuf::from("src/include/pg_config_os.h")),
        "the key the grouper returned emits an unnormalized build_path"
    );
}
