use super::{collision_groups, normalize_build_path_lexical};
use std::path::{Path, PathBuf};

fn bps(v: &[&str]) -> Vec<PathBuf> {
    v.iter().map(PathBuf::from).collect()
}

/// libpq's DEFECT, driven through the DETECTOR rather than the helper. The
/// two spellings are one file carrying two contents; the raw keying put
/// them in different groups, so nothing fired and the task died at emit.
/// The detector must return that one group AND the normalized key, because
/// the caller re-reads through the key: a group returned without it lets
/// the call site invent a different spelling.
#[test]
fn two_spellings_of_one_file_are_detected_as_a_collision() {
    let got = collision_groups(
        &bps(&[
            "src/port/../include/pg_config_os.h",
            "src/include/pg_config_os.h",
        ]),
        &[
            "/nix/store/aaa-x".to_string(),
            "/nix/store/bbb-y".to_string(),
        ],
    );
    assert_eq!(
        got,
        vec![(PathBuf::from("src/include/pg_config_os.h"), vec![0, 1])],
        "collision not detected, or the key is not the normalized spelling"
    );
}

/// THE CONTROL: a detector that grouped by the FIRST component, or returned
/// one group always, would pass the arm above and fail here by merging
/// unrelated files and dropping one.
#[test]
fn different_files_are_not_a_collision() {
    let got = collision_groups(
        &bps(&["src/include/pg_config_os.h", "src/include/linux.h"]),
        &[
            "/nix/store/aaa-x".to_string(),
            "/nix/store/bbb-y".to_string(),
        ],
    );
    assert!(got.is_empty(), "unrelated files were merged: {got:?}");
}

/// ONE PATH, ONE CONTENT IS NOT A COLLISION. The ordinary duplicate upload
/// must not trigger a re-read.
#[test]
fn one_path_one_content_is_not_a_collision() {
    let got = collision_groups(
        &bps(&["src/a.h", "src/a.h"]),
        &[
            "/nix/store/aaa-x".to_string(),
            "/nix/store/aaa-x".to_string(),
        ],
    );
    assert!(got.is_empty(), "an identical duplicate fired: {got:?}");
}

/// A LONE INPUT IS NOT A COLLISION, whatever it spells.
#[test]
fn a_single_input_is_never_a_collision() {
    let got = collision_groups(&bps(&["src/port/../include/x.h"]), &["c".to_string()]);
    assert!(got.is_empty());
}

/// The normalizer's semantics, which the detector relies on: a climb past
/// the start is PRESERVED (the caller rebases it), and `.` disappears.
#[test]
fn the_normalizer_pops_and_preserves_correctly() {
    assert_eq!(
        normalize_build_path_lexical(Path::new("src/port/../include/x.h")),
        Path::new("src/include/x.h")
    );
    assert_eq!(
        normalize_build_path_lexical(Path::new("../a/../b.h")),
        Path::new("../b.h")
    );
    assert_eq!(
        normalize_build_path_lexical(Path::new("a/./b/c.h")),
        Path::new("a/b/c.h")
    );
}
