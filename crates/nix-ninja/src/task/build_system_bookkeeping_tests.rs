use super::{blanket_inputs, configure_headers_under_include_dirs, is_build_system_bookkeeping};
use std::path::{Path, PathBuf};

#[test]
fn bookkeeping_files_are_recognized() {
    for path in [
        "build.ninja",
        "cmake_install.cmake",
        "CMakeCache.txt",
        "compile_commands.json",
        "CMakeFiles/CMakeConfigureLog.yaml",
        "CMakeFiles/_relu_cpu.dir/cmake_clean.cmake",
        "CPackConfig.cmake",
        "CPackSourceConfig.cmake",
        ".cmake/api/v1/reply/index-2026-12-16.json",
    ] {
        assert!(is_build_system_bookkeeping(Path::new(path)), "{path}");
    }
    for path in [
        "config.h",
        "gen/version.h",
        "relu_hip/relu.hip",
        "sub/build.ninja",
        "sub/CMakeFiles/x.dir/link.txt",
        // ctest reads it unnamed from its working directory.
        "CTestTestfile.cmake",
        "sub/CPackConfig.cmake",
    ] {
        assert!(!is_build_system_bookkeeping(Path::new(path)), "{path}");
    }
}

fn paths(names: &[&str]) -> Vec<PathBuf> {
    names.iter().map(PathBuf::from).collect()
}

fn taken(walk: &[PathBuf], is_gcc_task: bool, limit: usize) -> Vec<String> {
    let mut out: Vec<String> = blanket_inputs(walk.iter(), |p| p.as_path(), is_gcc_task, limit)
        .into_iter()
        .map(|p| p.display().to_string())
        .collect();
    out.sort();
    out
}

// nix 2.36.0's parser.cc compile, its build-tree include directories as
// meson spells them: the configure headers under them are carried, a
// header elsewhere in the tree, a non-header and anything under a
// source-side (`../`) directory are not.
#[test]
fn configure_headers_under_the_compiles_build_tree_include_dirs() {
    let walk = paths(&[
        "src/libexpr/include/nix/expr/config.hh",
        "src/libutil/include/nix/util/config.hh",
        "src/libstore/include/nix/store/config.hh",
        "src/libexpr/include/nix/expr/meson.build.stamp",
        "config-private.hh",
    ]);
    let cmd = "g++ -Isrc/libexpr/libnixexpr-parser.a.p -Isrc/libexpr -I../src/libexpr \
                   -Isrc/libexpr/include -I../src/libexpr/include -Isrc/libutil/include \
                   -c ../src/libexpr/parser.cc -o parser.cc.o";
    let mut got: Vec<String> = configure_headers_under_include_dirs(
        walk.iter(),
        |p| p.as_path(),
        cmd,
        Path::new("/build/source/build"),
    )
    .into_iter()
    .map(|p| p.display().to_string())
    .collect();
    got.sort();
    assert_eq!(
        got,
        [
            "src/libexpr/include/nix/expr/config.hh",
            "src/libutil/include/nix/util/config.hh"
        ]
    );
    // The same directory spelled absolute, and one outside the tree.
    let abs = "g++ -I/build/source/build/src/libexpr/include -I/nix/store/x/include -c a.cc";
    assert_eq!(
        configure_headers_under_include_dirs(
            walk.iter(),
            |p| p.as_path(),
            abs,
            Path::new("/build/source/build")
        )
        .len(),
        1
    );
    assert!(configure_headers_under_include_dirs(
        walk.iter(),
        |p| p.as_path(),
        "g++ -c a.cc",
        Path::new("/build/source/build")
    )
    .is_empty());
}

// The blanket a link or custom command receives: configure-generated
// files no edge declares, without the files that record the whole
// configuration. Reverting the filter in `blanket_inputs` fails this.
#[test]
fn blanket_drops_bookkeeping_and_keeps_configure_files() {
    let walk = paths(&[
        "config.h",
        "version.script",
        "build.ninja",
        "cmake_install.cmake",
        "CMakeCache.txt",
        "CMakeFiles/app.dir/link.txt",
    ]);
    assert_eq!(taken(&walk, false, 100), ["config.h", "version.script"]);
}

// The two gates the blanket had before the filter, unchanged: a compile
// takes nothing, and the limit counts the whole walk (six here), not
// what survives the filter (two).
#[test]
fn blanket_gates_are_unchanged() {
    let walk = paths(&[
        "config.h",
        "version.script",
        "build.ninja",
        "cmake_install.cmake",
        "CMakeCache.txt",
        "CMakeFiles/app.dir/link.txt",
    ]);
    assert!(taken(&walk, true, 100).is_empty());
    assert!(taken(&walk, false, 5).is_empty());
    assert_eq!(taken(&walk, false, 6).len(), 2);
}
