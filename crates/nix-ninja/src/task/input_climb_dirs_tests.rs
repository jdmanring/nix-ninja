use super::input_climb_dirs;
use std::path::Path;

#[test]
fn a_carried_input_spelled_through_empty_dirs_creates_them() {
    let build = Path::new("/build/source/build");
    let carried = |p: &Path| p == Path::new("../src/libcamera/control_ids_core.yaml");
    let args: Vec<String> = [
        "--template",
        "../include/libcamera/../../src/libcamera/control_ids_core.yaml",
        "../include/other/../../src/libcamera/not_carried.yaml",
        "../src/libcamera/control_ids_core.yaml",
        "-I../include/x/../../src",
    ]
    .map(String::from)
    .to_vec();
    let got = input_climb_dirs(build, Path::new(""), args.iter(), carried);
    assert_eq!(got, vec!["../include", "../include/libcamera"]);
}
