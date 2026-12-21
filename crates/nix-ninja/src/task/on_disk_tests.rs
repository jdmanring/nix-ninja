use super::{on_disk, Scratch};

#[test]
fn a_header_nothing_has_written_is_counted_and_not_returned() {
    let d = Scratch::new(format!("nn-on-disk-{}", std::process::id()));
    let there = d.join("there.h");
    std::fs::write(&there, "").unwrap();
    let absent = std::path::PathBuf::from("nn-absent-config-poison.h");
    assert_eq!(on_disk(vec![there.clone(), absent]), (vec![there], 1));
}
