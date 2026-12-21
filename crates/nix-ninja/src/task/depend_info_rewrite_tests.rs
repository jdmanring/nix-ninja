use super::{is_cmake_depend_info, rewrite_to_sandbox_build_dir, TASK_SANDBOX_BUILD_DIR};
use std::path::Path;

/// THE DEFECT. `cmake -E cmake_ninja_dyndep` follows `linked-target-dirs`
/// to a sibling target's module info, and those entries are host
/// absolute. Inside the sandbox only the build tree is mirrored, so the
/// open failed on a file that WAS an input and WAS materialized - at its
/// build-dir relative path.
#[test]
fn a_sibling_target_dir_is_moved_into_the_sandbox() {
    let bd = Path::new("/tmp/x/build/CMakeFiles/FortranCInterface");
    let json = r#"{"linked-target-dirs":["/tmp/x/build/CMakeFiles/FortranCInterface/CMakeFiles/myfort.dir"]}"#;
    assert_eq!(
        rewrite_to_sandbox_build_dir(json, bd),
        format!(r#"{{"linked-target-dirs":["{TASK_SANDBOX_BUILD_DIR}/CMakeFiles/myfort.dir"]}}"#)
    );
}

/// THE SAME CASE INSIDE A DERIVATION, which is the one that shipped
/// broken. A configure-time sub-project builds in a SUBDIRECTORY of the
/// package's build tree, so the task's build directory is
/// `<build>/CMakeFiles/FortranCInterface` while the constant names
/// `<build>` itself. Replacing the first with the second deleted the
/// `CMakeFiles/FortranCInterface` segment and pointed cmake at the OUTER
/// tree:
///
/// ```text
/// cmake_ninja_dyndep failed to open
/// /build/source/build/CMakeFiles/myfort.dir/FortranModules.json
/// ```
///
/// The file was declared AND materialized the whole time, one directory
/// level down, which is why reading the input set said nothing. The test
/// above cannot catch this because its build directory is under `/tmp`,
/// where the fallback is correct.
#[test]
fn a_sub_project_keeps_its_own_directory_segment() {
    let bd = Path::new("/build/source/build/CMakeFiles/FortranCInterface");
    let json = r#"{"linked-target-dirs":["/build/source/build/CMakeFiles/FortranCInterface/CMakeFiles/myfort.dir"]}"#;
    assert_eq!(
            rewrite_to_sandbox_build_dir(json, bd),
            json,
            "a build directory already under /build is where the task runs,              so the rewrite is the identity"
        );
}

/// AND IT MUST STAY ABSOLUTE. Rewriting the build directory to a
/// relative path, the way the command line gets it, is refused outright:
/// "--tdi= file has no absolute dir-cur-bld".
#[test]
fn the_result_is_still_an_absolute_path() {
    let bd = Path::new("/tmp/x/build");
    let got = rewrite_to_sandbox_build_dir(r#"{"dir-cur-bld":"/tmp/x/build"}"#, bd);
    assert!(got.contains(r#""dir-cur-bld":"/"#), "got {got}");
    assert!(!got.contains(r#""dir-cur-bld":"."#), "went relative: {got}");
}

/// A SOURCE PATH IN THE STORE IS NOT THE BUILD TREE and must survive: it
/// is mounted at that exact path inside the sandbox.
#[test]
fn a_store_path_is_untouched() {
    let bd = Path::new("/tmp/x/build");
    let json = r#"{"dir-cur-src":"/nix/store/abc-cmake/share/Modules"}"#;
    assert_eq!(rewrite_to_sandbox_build_dir(json, bd), json);
}

#[test]
fn only_cmake_depend_info_is_rewritten() {
    assert!(is_cmake_depend_info(Path::new("a/FortranDependInfo.json")));
    assert!(is_cmake_depend_info(Path::new("a/CXXDependInfo.json")));
    assert!(!is_cmake_depend_info(Path::new("a/DependInfo.cmake")));
    assert!(!is_cmake_depend_info(Path::new("a/FortranModules.json")));
    assert!(!is_cmake_depend_info(Path::new("a/compile_commands.json")));
}
