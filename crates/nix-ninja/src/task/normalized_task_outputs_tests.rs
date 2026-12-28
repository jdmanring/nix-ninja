use super::{normalized_task_outputs, SingleDerivedPath};
use harmonia_store_path::StorePath;
use std::path::Path;

fn drv() -> SingleDerivedPath {
    SingleDerivedPath::Opaque(
        "zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz-x.drv"
            .parse::<StorePath>()
            .unwrap(),
    )
}

/// An output above the build directory is the feature, not the defect,
/// and refusing a climbing path - the obvious repair - refuses the
/// package the `.nn-up` mapping was written for. openfec's link edge
/// declares its library in a sibling of the build directory, so this
/// must be accepted while `/etc/passwd` above is not.
#[test]
fn an_output_in_a_sibling_of_the_build_directory_is_kept() {
    let got = normalized_task_outputs(
        Path::new("/build/source/build"),
        &["/build/source/bin/Release/libopenfec.so.1.4.2".to_string()],
        &drv(),
        "libopenfec",
        true,
    )
    .expect("an output in the package's own tree must be accepted");
    assert_eq!(got.len(), 1);
    assert_eq!(
        got[0].build_path,
        Path::new("../bin/Release/libopenfec.so.1.4.2")
    );
}

#[test]
fn ordinary_outputs_all_come_back() {
    let got = normalized_task_outputs(
        Path::new("/build/source/build"),
        &["src/a.o".to_string(), "src/b.o".to_string()],
        &drv(),
        "src/a.o",
        true,
    )
    .unwrap();
    assert_eq!(got.len(), 2);
}

/// The regression. An output that cannot be placed under the build
/// directory used to be logged and skipped, so the task reported success
/// with that output missing from its DerivedFiles and every consumer of
/// it resolved against nothing.
///
/// The build directory is absolute here because the driver's is, and
/// this arm asserted the refusal against a relative one for as long as
/// it existed. `relative_from` hands an absolute path straight back when
/// the base is relative, so the fixture reached the error by a route no
/// task takes; with the real shape the output relativized to a climbing
/// path and was accepted. The arm passed, the guard did not fire, and
/// nothing in between said so.
#[test]
fn an_output_that_cannot_be_placed_fails_the_whole_task() {
    let err = normalized_task_outputs(
        Path::new("/build/source/build"),
        &["src/a.o".to_string(), "/etc/passwd".to_string()],
        &drv(),
        "src/a.o",
        true,
    )
    .map(|v| v.len())
    .expect_err("an unplaceable output must fail, not be dropped");
    let text = format!("{err:#}");
    assert!(
        text.contains("/etc/passwd"),
        "the error must name the offending output: {text}"
    );
    assert!(
        text.contains("src/a.o"),
        "and the task it belongs to: {text}"
    );
}

/// A partial set is the same defect with a SMALLER number, so the good
/// outputs before the bad one must not be returned either.
#[test]
fn no_partial_output_set_is_returned() {
    assert!(normalized_task_outputs(
        Path::new("/build/source/build"),
        &["src/a.o".to_string(), "/etc/passwd".to_string()],
        &drv(),
        "t",
        true,
    )
    .map(|v| v.len())
    .is_err());
}
