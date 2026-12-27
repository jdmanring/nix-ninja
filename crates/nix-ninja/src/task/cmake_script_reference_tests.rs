use super::{
    cfgcmd_install_prefix, cmake_definitions, cmake_dotted_stamp_outputs, cmake_list_composed_dirs,
    cmake_p_references, cmake_p_stamp_edge_writes, cmake_script_arg, cmake_script_included_modules,
    cmake_script_included_paths, cmake_script_referenced_paths, expand_cmake_vars,
    external_project_custom_step_trees, external_project_extract_dirs,
    external_project_install_dir, gtkdoc_dirs_to_carry, gtkdoc_make_dirs, gtkdoc_written_outputs,
    lexical_join, referenced_file_rel, rewrite_cmdline, rewritten_cd_dir, riding_trees,
    undeclared_outputs, StoreDir,
};
use rustc_hash::FxHashMap as HashMap;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// freerdp 3.32.1's `cmake/GenerateManpages.cmake`, verbatim.
const FREERDP_MANPAGE_SCRIPT: &str = r#"get_filename_component(GENERATE_MANPAGES_SCRIPT_DIR "${CMAKE_CURRENT_LIST_DIR}" ABSOLUTE)
list(APPEND CMAKE_MODULE_PATH ${GENERATE_MANPAGES_SCRIPT_DIR})

set(SRC "${CURRENT_SOURCE_DIR}/${target}.${section}.in")
configure_file(${SRC} ${manpage}.tmp @ONLY IMMEDIATE)

# write header (aka name of the manpage), truncate existing
file(READ ${CURRENT_BINARY_DIR}/${manpage}.tmp CONTENTS)
file(WRITE ${CURRENT_BINARY_DIR}/${manpage} "${CONTENTS}")

string(REPLACE " " ";" DEPS ${dependencies})
foreach(DEP IN LISTS DEPS)
  get_filename_component(DNAME "${DEP}" NAME)
  set(SRC_IN ${CURRENT_SOURCE_DIR}/${DEP}.in)
  set(DST_IN ${CURRENT_BINARY_DIR}/${DEP}.in)
  set(SRC ${CURRENT_SOURCE_DIR}/${DEP})
  set(BIN ${CURRENT_BINARY_DIR}/${DEP})
  set(DST ${CURRENT_BINARY_DIR}/${DNAME})

  if(EXISTS ${SRC_IN})
    message("using generated ${DST} from ${SRC_IN}")
    configure_file(${SRC_IN} ${DST} @ONLY IMMEDIATE)
  elseif(EXISTS ${DST_IN})
    message("using generated ${DST} from ${DST_IN}")
    configure_file(${DST_IN} ${DST} @ONLY IMMEDIATE)
  elseif(EXISTS ${SRC})
    set(DST ${SRC})
    message("using ${DST}")
  elseif(EXISTS ${BIN})
    set(DST ${BIN})
    message("using ${DST}")
  elseif(EXISTS ${DST})
    message("using ${DST}")
  else()
    message(WARNING "Missing manpage section, considered:")
    message(WARNING "   ${SRC_IN}")
    message(WARNING "   ${DST_IN}")
    message(WARNING "   ${SRC}")
    message(WARNING "   ${BIN}")
    message(WARNING "   ${DST}")
    message(FATAL_ERROR "Can not continue, terminating")
  endif()

  file(READ ${DST} CONTENTS)
  file(APPEND ${CURRENT_BINARY_DIR}/${manpage} "${CONTENTS}")
endforeach()
"#;

/// The reader chain `new_task` runs on a `cmake -P` edge, from the ORIGINAL
/// command line: `rewrite_cmdline`, the split, the command's directory,
/// `cmake_p_references`, then `referenced_file_rel`. Returns the
/// build-dir-relative files the task would be handed, normalized.
fn staged_by_cmake_p(cmdline: &str, build: &Path) -> BTreeSet<PathBuf> {
    let a = shell_words::split(&rewrite_cmdline(cmdline, build)).unwrap();
    let cd = rewritten_cd_dir(&a);
    let script = cmake_script_arg(&a).expect("a -P script");
    let (_, refs) = cmake_p_references(build, &cd, script, &cmake_definitions(&a))
        .expect("the script is readable");
    let store = StoreDir::new(Path::new("/nix/store")).unwrap();
    refs.iter()
        .filter_map(|r| referenced_file_rel(build, &store, &cd, r))
        .map(|r| lexical_join(Path::new(""), &r))
        .collect()
}

fn touch(p: &Path, body: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, body).unwrap();
}

fn args(s: &str) -> Vec<String> {
    s.split_whitespace().map(String::from).collect()
}

/// FREERDP'S OWN SHAPE: the manpage edge's argv from task `gpy1sk9l`
/// (KDE round 2026-10-17) and freerdp 3.32.1's `GenerateManpages.cmake`
/// verbatim. The section `.in` files sit in a sibling tree the elements
/// climb into, named by no argument.
#[test]
fn a_foreach_over_a_split_definition_recovers_each_section() {
    // THE SDL3 MANPAGES OF THE SAME FREERDP RELEASE: the edge's argv
    // from task `gpy1sk9l` (KDE round 2026-10-17) and the release's
    // `GenerateManpages.cmake` verbatim. `client/SDL/SDL3/man` owns
    // two of the eight section `.in` files, the rest climb into
    // sibling `man` trees; a DEP whose `.in` sits beside the edge's
    // own directory is the spelling no `-D` argument names.
    let cmdline = r#"cd /build/source/build/client/SDL/SDL3/man && /nix/store/7yy1d055r9sdx22r02bqbpb0x66ms3m4-cmake-4.4.3/bin/cmake -Dtemplate="sdl3-freerdp.1" -DMANPAGE_NAME="sdl-freerdp" -Dmanpage="sdl-freerdp.1" -DMAN_TODAY="1980-01-01" -DCURRENT_SOURCE_DIR="/build/source/client/SDL/SDL3/man" -DCURRENT_BINARY_DIR="/build/source/build/client/SDL/SDL3/man" -Dtarget="sdl3-freerdp" -Dsection="1" -Ddependencies="../../../common/man/freerdp-global-options.1 ../../../common/man/freerdp-global-envvar.1 sdl3-freerdp-envvar.1 ../../common/man/sdl-freerdp-config.1 ../../../common/man/freerdp-global-config.1 ../../common/man/sdl-global-config.1 ../../common/man/sdl-freerdp-examples.1 ../../../common/man/freerdp-global-links.1" -DVENDOR=FreeRDP -DPRODUCT=FreeRDP -DVENDOR_PRODUCT=freerdp -DSYSCONF_DIR=/nix/store/hjbdq8s5j5dkn2a110sy8zlhfcs4lxsx-freerdp-3.32.1/etc/FreeRDP -DSDL_WIKI_BASE_URL=https://wiki.libsdl.org/SDL3 -P "/build/source/cmake/GenerateManpages.cmake""#;
    let a = shell_words::split(cmdline).unwrap();
    let script = FREERDP_MANPAGE_SCRIPT;
    let got = cmake_script_referenced_paths(script, &cmake_definitions(&a));
    for want in [
        "/build/source/client/common/man/freerdp-global-envvar.1.in",
        "/build/source/client/SDL/common/man/sdl-freerdp-config.1.in",
        "/build/source/client/SDL/SDL3/man/sdl3-freerdp-envvar.1",
    ] {
        assert!(
            got.iter().any(|g| g == want),
            "{want} not recovered; got {got:?}"
        );
    }
}

/// THE X11 MANPAGES OF THE SAME FREERDP RELEASE: the edge's argv from
/// task `z0lihmjr` (X11 round 2026-10-17) and the release's
/// `GenerateManpages.cmake` verbatim. `client/X11/man` owns three of
/// the seven section `.in` files, the rest climb into
/// `client/common/man`; a DEP whose `.in` sits beside the edge's own
/// directory is the spelling no `-D` argument names.
#[test]
fn the_x11_manpage_edge_recovers_each_section_it_climbs_to() {
    let cmdline = r#"cd /build/source/build/client/X11/man && /nix/store/7yy1d055r9sdx22r02bqbpb0x66ms3m4-cmake-4.4.3/bin/cmake -Dtemplate="xfreerdp.1" -DMANPAGE_NAME="xfreerdp" -Dmanpage="xfreerdp.1" -DMAN_TODAY="1980-01-01" -DCURRENT_SOURCE_DIR="/build/source/client/X11/man" -DCURRENT_BINARY_DIR="/build/source/build/client/X11/man" -Dtarget="xfreerdp" -Dsection="1" -Ddependencies="../../common/man/freerdp-global-options.1 xfreerdp-shortcuts.1 ../../common/man/freerdp-global-envvar.1 ../../common/man/freerdp-global-config.1 xfreerdp-global-config.1 xfreerdp-examples.1 ../../common/man/freerdp-global-links.1" -DVENDOR=FreeRDP -DPRODUCT=FreeRDP -DVENDOR_PRODUCT=freerdp -DSYSCONF_DIR=/nix/store/hjbdq8s5j5dkn2a110sy8zlhfcs4lxsx-freerdp-3.32.1/etc/FreeRDP -P "/build/source/cmake/GenerateManpages.cmake""#;
    let a = shell_words::split(cmdline).unwrap();
    let script = r#"get_filename_component(GENERATE_MANPAGES_SCRIPT_DIR "${CMAKE_CURRENT_LIST_DIR}" ABSOLUTE)
list(APPEND CMAKE_MODULE_PATH ${GENERATE_MANPAGES_SCRIPT_DIR})

set(SRC "${CURRENT_SOURCE_DIR}/${target}.${section}.in")
configure_file(${SRC} ${manpage}.tmp @ONLY IMMEDIATE)

# write header (aka name of the manpage), truncate existing
file(READ ${CURRENT_BINARY_DIR}/${manpage}.tmp CONTENTS)
file(WRITE ${CURRENT_BINARY_DIR}/${manpage} "${CONTENTS}")

string(REPLACE " " ";" DEPS ${dependencies})
foreach(DEP IN LISTS DEPS)
  get_filename_component(DNAME "${DEP}" NAME)
  set(SRC_IN ${CURRENT_SOURCE_DIR}/${DEP}.in)
  set(DST_IN ${CURRENT_BINARY_DIR}/${DEP}.in)
  set(SRC ${CURRENT_SOURCE_DIR}/${DEP})
  set(BIN ${CURRENT_BINARY_DIR}/${DEP})
  set(DST ${CURRENT_BINARY_DIR}/${DNAME})

  if(EXISTS ${SRC_IN})
    message("using generated ${DST} from ${SRC_IN}")
    configure_file(${SRC_IN} ${DST} @ONLY IMMEDIATE)
  elseif(EXISTS ${DST_IN})
    message("using generated ${DST} from ${DST_IN}")
    configure_file(${DST_IN} ${DST} @ONLY IMMEDIATE)
  elseif(EXISTS ${SRC})
    set(DST ${SRC})
    message("using ${DST}")
  elseif(EXISTS ${BIN})
    set(DST ${BIN})
    message("using ${DST}")
  elseif(EXISTS ${DST})
    message("using ${DST}")
  else()
    message(WARNING "Missing manpage section, considered:")
    message(WARNING "   ${SRC_IN}")
    message(WARNING "   ${DST_IN}")
    message(WARNING "   ${SRC}")
    message(WARNING "   ${BIN}")
    message(WARNING "   ${DST}")
    message(FATAL_ERROR "Can not continue, terminating")
  endif()

  file(READ ${DST} CONTENTS)
  file(APPEND ${CURRENT_BINARY_DIR}/${manpage} "${CONTENTS}")
endforeach()
"#;
    let got = cmake_script_referenced_paths(script, &cmake_definitions(&a));
    // Each source the release actually ships: the X11-owned sections in
    // the edge's own directory, the shared ones one climb up, and the
    // configure_file template it opens first.
    for want in [
        "/build/source/client/X11/man/xfreerdp.1.in",
        "/build/source/client/X11/man/xfreerdp-shortcuts.1.in",
        "/build/source/client/X11/man/xfreerdp-examples.1.in",
        "/build/source/client/X11/man/xfreerdp-global-config.1.in",
        "/build/source/client/common/man/freerdp-global-options.1.in",
        "/build/source/client/common/man/freerdp-global-envvar.1.in",
        "/build/source/client/common/man/freerdp-global-config.1.in",
        "/build/source/client/common/man/freerdp-global-links.1.in",
    ] {
        assert!(
            got.iter().any(|g| g == want),
            "{want} not recovered; got {got:?}"
        );
    }
    // A .in that ships NOWHERE is a candidate the reader still tests
    // and finds nothing; what it recovers must not pretend to exist.
    // xfreerdp-global-links.1.in is not among the X11-owned set.
    assert!(
        got.iter()
            .all(|g| g != "/build/source/client/X11/man/xfreerdp-global-links.1.in"),
        "an unshipped section was recovered: {got:?}"
    );
}

/// ONETBB'S OWN SHAPE, taken from the failing edge and the script it
/// runs rather than from a reduction. The composed path is what no
/// argument names and no pairing of argument values produces, because
/// `integration/` exists only inside the script.
#[test]
fn the_composed_template_path_is_recovered() {
    let a = args(
        "cmake -DBINARY_DIR=/build/source/build/src/tbb -DSOURCE_DIR=/build/source \
             -DVARS_TEMPLATE=linux/env/vars.sh.in -DVARS_NAME=vars.sh \
             -P /build/source/integration/cmake/generate_vars.cmake",
    );
    assert_eq!(
        cmake_script_arg(&a),
        Some("/build/source/integration/cmake/generate_vars.cmake")
    );
    let script = r#"
            # generate_vars.cmake
            set(INPUT_FILE "${SOURCE_DIR}/integration/${VARS_TEMPLATE}")
            set(OUTPUT_FILE "${BINARY_DIR}/${VARS_NAME}")
            configure_file(${INPUT_FILE} ${OUTPUT_FILE} @ONLY)
        "#;
    let got = cmake_script_referenced_paths(script, &cmake_definitions(&a));
    assert!(
        got.contains(&"/build/source/integration/linux/env/vars.sh.in".to_string()),
        "the template the sweep cannot reach: {got:?}"
    );
    // AND THE PAIRING THAT LOOKS LIKE IT WOULD WORK DOES NOT, which is
    // why this needs the script at all.
    assert!(!got.contains(&"/build/source/linux/env/vars.sh.in".to_string()));
}

/// An unresolvable reference is DROPPED, never half-expanded. A path
/// with a `${` still in it names nothing and stat-ing it is noise.
#[test]
fn an_unknown_reference_yields_nothing_rather_than_a_partial_path() {
    let vars = HashMap::from_iter([("A".to_string(), "/x".to_string())]);
    assert_eq!(
        expand_cmake_vars("${A}/lit/${B}", &vars),
        None,
        "half of a path is not a path"
    );
    assert_eq!(
        expand_cmake_vars("${A}/lit", &vars),
        Some("/x/lit".to_string())
    );
    // No references at all is still a value.
    assert_eq!(expand_cmake_vars("plain/x", &vars), Some("plain/x".into()));
}

/// Both `-D` spellings, and the `:TYPE` a cache entry carries - a script
/// referring to ${NAME} would never match a key called `NAME:PATH`.
#[test]
fn definitions_are_read_in_every_spelling_cmake_accepts() {
    let d = cmake_definitions(&args("cmake -DA=1 -D B=2 -DC:PATH=/p -DD= -P s.cmake"));
    assert_eq!(d.get("A").map(String::as_str), Some("1"));
    assert_eq!(d.get("B").map(String::as_str), Some("2"));
    assert_eq!(d.get("C").map(String::as_str), Some("/p"));
    assert_eq!(d.get("D").map(String::as_str), Some(""));
}

/// `set` INSIDE ANOTHER WORD IS NOT A CALL. `unset(` and `offset(` both
/// end in the same three letters, and a comment naming set() is prose.
/// Reading either as an assignment invents a variable and can only
/// mislead the expansion that follows.
#[test]
fn only_real_set_calls_are_read() {
    let script = r#"
            # set(NOTE "${A}/from-a-comment")
            unset(A)
            set(REAL "${A}/kept")
        "#;
    let defs = HashMap::from_iter([("A".to_string(), "/a".to_string())]);
    assert_eq!(
        cmake_script_referenced_paths(script, &defs),
        vec!["/a/kept".to_string()]
    );
}

/// A value set EARLIER in the file is available to a later one, which is
/// how a script builds a path in two steps.
#[test]
fn a_name_set_by_the_script_feeds_the_next_one() {
    let script = "set(ROOT \"${SRC}/integration\")\nset(F \"${ROOT}/env/vars.in\")\n";
    let defs = HashMap::from_iter([("SRC".to_string(), "/b/s".to_string())]);
    let got = cmake_script_referenced_paths(script, &defs);
    assert!(
        got.contains(&"/b/s/integration/env/vars.in".to_string()),
        "{got:?}"
    );
}

/// LLVM'S OWN SHAPE: `GenerateVersionFromVCS.cmake` puts its own
/// directory on the module path and includes a sibling by bare name.
/// The edge's DEPENDS names the script only.
#[test]
fn a_module_included_by_bare_name_resolves_beside_the_script() {
    let script = r#"
            get_filename_component(LLVM_CMAKE_DIR "${CMAKE_SCRIPT_MODE_FILE}" PATH)
            list(APPEND CMAKE_MODULE_PATH "${LLVM_CMAKE_DIR}")
            include(VersionFromVCS)
            # include(FromAComment)
            include(${LLVM_CMAKE_DIR}/Composed.cmake)
            set(ENV{TERM} "dumb")
        "#;
    let got = cmake_script_included_modules(
        Path::new("/build/source/llvm/cmake/modules/GenerateVersionFromVCS.cmake"),
        script,
    );
    assert_eq!(
        got,
        vec!["/build/source/llvm/cmake/modules/VersionFromVCS.cmake".to_string()]
    );
}

/// Includes are followed to a fixed depth: a path composed from the including
/// file's directory can spell the same file anew each time around a cycle.
#[test]
fn an_include_chain_is_followed_four_files_deep() {
    let d = super::Scratch::new(format!("nn-cmake-chain-{}", std::process::id()));
    for n in 0..7 {
        let next = format!(
            "include(\"${{CMAKE_CURRENT_LIST_DIR}}/f{}.cmake\")\n",
            n + 1
        );
        std::fs::write(d.join(format!("f{n}.cmake")), next).unwrap();
    }
    let got = cmake_script_included_paths(
        &d.join("s.cmake"),
        "include(\"${CMAKE_CURRENT_LIST_DIR}/f0.cmake\")\n",
        &HashMap::default(),
        &d,
    );
    let want: Vec<String> = (0..5)
        .map(|n| d.join(format!("f{n}.cmake")).to_string_lossy().into_owned())
        .collect();
    assert_eq!(got, want, "f3 is read and names f4, which is not");
}

/// opencv's `opencv4.pc` edge, lines as the 4.13.0 sources spell them:
/// the helper the definition names sets `OpenCV_SOURCE_DIR`, the next
/// include composes from it, and that module includes through
/// `CMAKE_CURRENT_LIST_DIR`. A reference nothing sets is not offered.
#[test]
fn a_composed_include_follows_what_earlier_includes_set() {
    let root = std::env::temp_dir().join(format!("nn-cmake-incl-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (src, build) = (root.join("source"), root.join("source/build"));
    std::fs::create_dir_all(src.join("cmake/vars")).unwrap();
    std::fs::create_dir_all(&build).unwrap();
    let helper = build.join("OpenCVGenPkgConfig.info.cmake");
    std::fs::write(
        &helper,
        format!(
            "\nset(BUILD_SHARED_LIBS \"ON\")\nset(OpenCV_SOURCE_DIR \"{}\")\n",
            src.display()
        ),
    )
    .unwrap();
    std::fs::write(
        src.join("cmake/OpenCVUtils.cmake"),
        "include(CMakeParseArguments)\n      include(\"${__hook}\")\n\
             include(\"${CMAKE_CURRENT_LIST_DIR}/vars/EnableModeVars.cmake\")\n",
    )
    .unwrap();
    std::fs::write(src.join("cmake/vars/EnableModeVars.cmake"), "").unwrap();
    let script = src.join("cmake/OpenCVGenPkgconfig.cmake");
    let text = "cmake_policy(SET CMP0012 NEW)\ninclude(\"${CMAKE_HELPER_SCRIPT}\")\n\
                    include(\"${OpenCV_SOURCE_DIR}/cmake/OpenCVUtils.cmake\")\n";
    let defs = cmake_definitions(&args(&format!(
        "cmake -DCMAKE_HELPER_SCRIPT={} -P {}",
        helper.display(),
        script.display()
    )));
    let got = cmake_script_included_paths(&script, text, &defs, &build);
    let _ = std::fs::remove_dir_all(&root);
    let want: Vec<String> = [helper.clone(), src.join("cmake/OpenCVUtils.cmake")]
        .iter()
        .map(|p| p.display().to_string())
        .collect();
    assert_eq!(got.len(), 3, "{got:?}");
    assert_eq!(got[..2], want[..], "{got:?}");
    assert!(
        got[2].ends_with("/cmake/vars/EnableModeVars.cmake"),
        "{got:?}"
    );
}

/// qtwebengine 6.11.2's gn ExternalProject configure (task `h7h6s56r`,
/// KDE round 2026-10-19): the source root comes from a REALPATH
/// component whose mode sits in a variable, `.cmake.conf` is included
/// from it and `FindNinja.cmake` is found on the module path it
/// appends. Text is the head of the real `src/gn/CMakeLists.txt`.
#[test]
fn the_gn_configure_reads_the_root_conf_and_its_find_module() {
    let root = std::env::temp_dir().join(format!("nn-cmake-gn-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("src/gn")).unwrap();
    std::fs::create_dir_all(root.join("cmake")).unwrap();
    std::fs::create_dir_all(root.join("build/src/gn")).unwrap();
    std::fs::write(
        root.join(".cmake.conf"),
        "set(QT_REPO_MODULE_VERSION \"6.11.2\")\n",
    )
    .unwrap();
    std::fs::write(
        root.join("cmake/FindNinja.cmake"),
        "include(FindPackageHandleStandardArgs)\n",
    )
    .unwrap();
    let lists = root.join("src/gn/CMakeLists.txt");
    let text = r#"cmake_minimum_required(VERSION 3.19)
project(Gn LANGUAGES CXX C)
if(NOT DEFINED WEBENGINE_ROOT_SOURCE_DIR)
    set(path_mode REALPATH)
    if(APPLE AND QT_ALLOW_SYMLINK_IN_PATHS)
        set(path_mode ABSOLUTE)
    endif()
    get_filename_component(WEBENGINE_ROOT_SOURCE_DIR "${CMAKE_CURRENT_LIST_DIR}/../.." ${path_mode})
endif()
include(${WEBENGINE_ROOT_SOURCE_DIR}/.cmake.conf)
set(GN_SOURCE_DIR ${WEBENGINE_ROOT_SOURCE_DIR}/src/3rdparty/gn)
set(CMAKE_MODULE_PATH ${CMAKE_MODULE_PATH} "${WEBENGINE_ROOT_SOURCE_DIR}/cmake")
find_package(Python3 3.8 REQUIRED)
find_package(Ninja 1.7.2 REQUIRED)
"#;
    std::fs::write(&lists, text).unwrap();
    let got = cmake_script_included_paths(
        &lists,
        text,
        &HashMap::default(),
        &root.join("build/src/gn"),
    );
    let _ = std::fs::remove_dir_all(&root);
    let conf = root.join(".cmake.conf").display().to_string();
    let find = root.join("cmake/FindNinja.cmake").display().to_string();
    assert!(got.contains(&conf), "{got:?}");
    assert!(got.contains(&find), "{got:?}");
}

/// The gn build step's tree is the one its CMakeLists composes
/// (`GN_SOURCE_DIR`), never the root that holds the build dir nor the
/// build dir itself (`GN_BINARY_DIR` under it).
#[test]
fn the_gn_build_step_carries_the_composed_source_tree_and_not_the_root() {
    let root = std::env::temp_dir().join(format!("nn-cmake-gnb-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("src/gn")).unwrap();
    std::fs::create_dir_all(root.join("src/3rdparty/gn/build")).unwrap();
    std::fs::create_dir_all(root.join("build/src/gn")).unwrap();
    let lists = root.join("src/gn/CMakeLists.txt");
    let text = format!(
            "get_filename_component(WEBENGINE_ROOT_SOURCE_DIR \"${{CMAKE_CURRENT_LIST_DIR}}/../..\" REALPATH)\n\
             get_filename_component(PARENT_DIR \"${{CMAKE_CURRENT_LIST_DIR}}/..\" REALPATH)\n\
             set(GN_SOURCE_DIR ${{WEBENGINE_ROOT_SOURCE_DIR}}/src/3rdparty/gn)\n\
             set(GN_BINARY_DIR {})\n",
            root.join("build/src/gn").display()
        );
    let build = root.join("build");
    let got = cmake_list_composed_dirs(&lists, &text, &HashMap::default(), &build, &build);
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(got, vec![root.join("src/3rdparty/gn")], "{got:?}");
}

/// qtwebengine's gn `tmp/gn-mkdirs.cmake` as CMake 4.4.3 writes it: the
/// install step declares `<build>/install`, the second MAKE_DIRECTORY
/// entry; the build step and an install dir outside the tree declare
/// nothing.
#[test]
fn the_install_step_declares_the_install_dir_its_mkdirs_script_names() {
    let root = std::env::temp_dir().join(format!("nn-ep-inst-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let build = root.join("build");
    std::fs::create_dir_all(build.join("src/gn/tmp")).unwrap();
    let mkdirs = |install: &Path| {
        format!(
                "if(NOT EXISTS \"{r}/src/gn\")\n  file(MAKE_DIRECTORY \"{r}/src/gn\")\nendif()\n\
                 file(MAKE_DIRECTORY\n  \"{b}/src/gn\"\n  \"{i}\"\n  \"{b}/src/gn/tmp\"\n  \
                 \"{b}/src/gn/src/gn-stamp\"\n  \"{b}/src/gn/src\"\n  \"{b}/src/gn/src/gn-stamp\"\n)\n",
                r = root.display(),
                b = build.display(),
                i = install.display()
            )
    };
    let script = build.join("src/gn/tmp/gn-mkdirs.cmake");
    std::fs::write(&script, mkdirs(&build.join("install"))).unwrap();
    let install = [PathBuf::from("src/gn/src/gn-stamp/gn-install")];
    let got = external_project_install_dir(&install, &build);
    let build_step =
        external_project_install_dir(&[PathBuf::from("src/gn/src/gn-stamp/gn-build")], &build);
    std::fs::write(&script, mkdirs(Path::new("/opt/elsewhere"))).unwrap();
    let outside = external_project_install_dir(&install, &build);
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(got, vec![PathBuf::from("install")]);
    assert!(build_step.is_empty(), "{build_step:?}");
    assert!(outside.is_empty(), "{outside:?}");
}

/// curl-impersonate 2.1.1's boringssl: INSTALL_DIR left at its default
/// (the prefix the mkdirs script names) and `-DCMAKE_INSTALL_PREFIX=`
/// in CMAKE_ARGS, recorded in `boringssl-cfgcmd.txt` as CMake 4.5.0
/// writes it. The install step declares both. A `<INSTALL_DIR>`
/// placeholder and a prefix outside the tree add nothing.
#[test]
fn the_install_step_declares_the_prefix_its_configure_command_names() {
    let root = std::env::temp_dir().join(format!("nn-ep-cfgcmd-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let build = root.join("build");
    let tmp = build.join("boringssl-prefix/tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let b = build.display();
    std::fs::write(
        tmp.join("boringssl-mkdirs.cmake"),
        format!(
            "file(MAKE_DIRECTORY\n  \"{b}/deps/src/boringssl\"\n  \"{b}/boringssl-prefix\"\n  \
                 \"{b}/boringssl-prefix/tmp\"\n)\n"
        ),
    )
    .unwrap();
    let cfgcmd = |prefix: &str| {
        format!(
            "cmd='/nix/store/x-cmake/bin/cmake;-DCMAKE_BUILD_TYPE=Release;\
                 -DCMAKE_C_FLAGS= -Wno-macro-redefined;-DCMAKE_INSTALL_PREFIX={prefix};\
                 -GNinja;-S;<SOURCE_DIR><SOURCE_SUBDIR>;-B;<BINARY_DIR>'\n"
        )
    };
    let install = [PathBuf::from(
        "boringssl-prefix/src/boringssl-stamp/boringssl-install",
    )];
    let write = |p: &str| std::fs::write(tmp.join("boringssl-cfgcmd.txt"), cfgcmd(p)).unwrap();
    write(&format!("{b}/deps/install"));
    let got = external_project_install_dir(&install, &build);
    write("<INSTALL_DIR>");
    let placeholder = external_project_install_dir(&install, &build);
    write("/opt/elsewhere");
    let outside = external_project_install_dir(&install, &build);
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(
        got,
        vec![
            PathBuf::from("boringssl-prefix"),
            PathBuf::from("deps/install")
        ]
    );
    assert_eq!(placeholder, vec![PathBuf::from("boringssl-prefix")]);
    assert_eq!(outside, vec![PathBuf::from("boringssl-prefix")]);
    assert_eq!(
        cfgcmd_install_prefix("cmd='cmake;-DCMAKE_INSTALL_PREFIX:PATH=/b/i;-GNinja'\n"),
        Some("/b/i")
    );
    assert_eq!(
        cfgcmd_install_prefix("cmd='cmake;-DCMAKE_INSTALL_PREFIXES=/b/i'\n"),
        None
    );
    assert_eq!(
        cfgcmd_install_prefix(
            "cmd='cmake;-DCMAKE_INSTALL_PREFIX=/b/first;-DCMAKE_INSTALL_PREFIX=/b/last'\n"
        ),
        Some("/b/last")
    );
}

/// A custom `ExternalProject_Add_Step` without WORKING_DIRECTORY, as
/// CMake 4.5.0 writes it: `cd <build> && cmake -E copy <new>
/// <SOURCE_DIR>/hello.c && cmake -E touch <stamp>/dep-edit`, and the
/// mkdirs script in its real shape (SOURCE_DIR alone, then BINARY_DIR
/// first in the list). The step declares SOURCE_DIR, through both lists
/// that place trees. A file named inside BINARY_DIR declares that tree.
/// A standard step naming a path inside SOURCE_DIR (configure with a
/// SOURCE_SUBDIR), a custom step naming SOURCE_DIR itself or only paths
/// outside both trees, and a non-step edge add nothing.
#[test]
fn a_custom_external_project_step_declares_the_tree_it_writes_into() {
    let root = std::env::temp_dir().join(format!("nn-ep-custom-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let build = root.join("build");
    let tmp = build.join("dep-prefix/tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let b = build.display();
    std::fs::write(
        tmp.join("dep-mkdirs.cmake"),
        format!(
            "if(NOT EXISTS \"{b}/deps/src/dep\")\n  file(MAKE_DIRECTORY \"{b}/deps/src/dep\")\n\
                 endif()\nfile(MAKE_DIRECTORY\n  \"{b}/dep-prefix/src/dep-build\"\n  \
                 \"{b}/dep-prefix\"\n  \"{b}/dep-prefix/tmp\"\n  \
                 \"{b}/dep-prefix/src/dep-stamp\"\n  \"{b}/dep-prefix/src\"\n  \
                 \"{b}/dep-prefix/src/dep-stamp\"\n)\n"
        ),
    )
    .unwrap();
    let stamp = |s: &str| [PathBuf::from(format!("dep-prefix/src/dep-stamp/dep-{s}"))];
    let touch = |s: &str| format!("cmake -E touch {b}/dep-prefix/src/dep-stamp/dep-{s}");
    let edit = format!(
        "cd {b} && cmake -E copy /src/hello-edited.c {b}/deps/src/dep/hello.c && {}",
        touch("edit")
    );
    let src = vec![PathBuf::from("deps/src/dep")];
    assert_eq!(
        external_project_custom_step_trees(&stamp("edit"), &edit, &build),
        src
    );
    assert!(riding_trees(&stamp("edit"), &edit, &build).contains(&src[0]));
    assert!(undeclared_outputs(&stamp("edit"), Some(&edit), &build).contains(&src[0]));
    let relative = format!(
        "cd {b}/dep-prefix/src/dep-build && cmake -E copy /x/gen.h gen/gen.h && {}",
        touch("gen")
    );
    assert_eq!(
        external_project_custom_step_trees(&stamp("gen"), &relative, &build),
        vec![PathBuf::from("dep-prefix/src/dep-build")]
    );
    let configure = format!(
        "cd {b}/dep-prefix/src/dep-build && cmake -GNinja -S {b}/deps/src/dep/sub -B . && {}",
        touch("configure")
    );
    assert!(external_project_custom_step_trees(&stamp("configure"), &configure, &build).is_empty());
    let equal = format!("cd {b} && tool {b}/deps/src/dep && {}", touch("lint"));
    assert!(external_project_custom_step_trees(&stamp("lint"), &equal, &build).is_empty());
    let outside = format!("cd {b} && cmake -E copy /a /b/c && {}", touch("other"));
    assert!(external_project_custom_step_trees(&stamp("other"), &outside, &build).is_empty());
    // With the extract script present the extract reader carries the
    // same tree for a step running in SOURCE_DIR: one entry, not two.
    let stamp_dir = build.join("dep-prefix/src/dep-stamp");
    std::fs::create_dir_all(&stamp_dir).unwrap();
    std::fs::write(
        stamp_dir.join("extract-dep.cmake"),
        format!("get_filename_component(directory \"{b}/deps/src/dep\" ABSOLUTE)\n"),
    )
    .unwrap();
    let in_src = format!(
        "cd {b}/deps/src/dep && cmake -E touch x && {}",
        touch("edit2")
    );
    assert_eq!(external_project_extract_dirs(&in_src, &build), src);
    assert_eq!(
        external_project_custom_step_trees(&stamp("edit2"), &in_src, &build),
        src
    );
    let ride = riding_trees(&stamp("edit2"), &in_src, &build);
    assert_eq!(ride.iter().filter(|t| **t == src[0]).count(), 1, "{ride:?}");
    // The extract reader keeps the script's spelling; a `..` in it must
    // still dedupe against this reader's normalized tree, in both lists.
    std::fs::write(
        stamp_dir.join("extract-dep.cmake"),
        format!("get_filename_component(directory \"{b}/deps/src/x/../dep\" ABSOLUTE)\n"),
    )
    .unwrap();
    let norm = |v: &[PathBuf]| {
        v.iter()
            .filter(|t| lexical_join(Path::new(""), t) == src[0])
            .count()
    };
    let ride = riding_trees(&stamp("edit2"), &in_src, &build);
    assert_eq!(norm(&ride), 1, "{ride:?}");
    let undecl = undeclared_outputs(&stamp("edit2"), Some(&in_src), &build);
    assert_eq!(norm(&undecl), 1, "{undecl:?}");
    let not_a_step = [PathBuf::from("notastep.txt")];
    assert!(external_project_custom_step_trees(&not_a_step, &edit, &build).is_empty());
    let _ = std::fs::remove_dir_all(&root);
}

/// curl-impersonate 2.1.1's curl build step as the B round recorded it
/// (drv sixdax3x): `cmake --build <BINARY_DIR>` behind `cmake -E env`.
/// Its binary dir rides the step; so does a relative operand under a
/// leading `cd` (qtwebengine's gn install step). A `--build` given to
/// another program, an operand outside the tree, and a task that is not
/// an ExternalProject step add nothing.
#[test]
fn a_cmake_build_step_carries_the_binary_dir_it_builds() {
    use super::{external_project_build_dir, riding_trees};
    let build = Path::new("/build/source/build");
    let cmake = "/nix/store/alba1v6yhnp6j9r61vi1cvvqd613l5xk-cmake-4.5.0/bin/cmake";
    let curl = format!(
        "cd /build/source/build/deps/build/curl && {cmake} -E env CPATH= \
             PKG_CONFIG_PATH= {cmake} --build /build/source/build/deps/build/curl \
             --config Release --parallel 24 && {cmake} -E touch \
             /build/source/build/curl-prefix/src/curl-stamp/curl-build"
    );
    assert_eq!(
        external_project_build_dir(&curl, build),
        vec![PathBuf::from("deps/build/curl")]
    );
    let gn = format!("cd /build/source/build/src/gn && {cmake} --build . --target install");
    assert_eq!(
        external_project_build_dir(&gn, build),
        vec![PathBuf::from("src/gn")]
    );
    assert_eq!(
        external_project_build_dir(
            &format!("cd /build/source/build && \"{cmake}\" --build src/gn"),
            build
        ),
        vec![PathBuf::from("src/gn")],
        "quoted program"
    );
    assert!(external_project_build_dir("scons --build deps/build/x", build).is_empty());
    assert!(
        external_project_build_dir(&format!("{cmake} --build --preset release"), build).is_empty()
    );
    assert!(external_project_build_dir(&format!("{cmake} --build /opt/x"), build).is_empty());
    let step = [PathBuf::from("curl-prefix/src/curl-stamp/curl-build")];
    assert!(riding_trees(&step, &curl, build).contains(&PathBuf::from("deps/build/curl")));
    let plain = [PathBuf::from("CMakeFiles/all")];
    assert!(!riding_trees(&plain, &curl, build).contains(&PathBuf::from("deps/build/curl")));
}

/// Without a module path a `find_package` names nothing to stat.
#[test]
fn a_find_package_without_a_module_path_names_nothing() {
    let got = cmake_script_included_paths(
        Path::new("/src/CMakeLists.txt"),
        "find_package(Ninja 1.7.2 REQUIRED)\n",
        &HashMap::default(),
        Path::new("/src/build"),
    );
    assert!(got.is_empty(), "{got:?}");
}

/// A value that is not path-shaped is not a candidate to stat.
#[test]
fn a_non_path_value_is_not_offered() {
    let got = cmake_script_referenced_paths("set(V \"1.2.3\")\n", &HashMap::default());
    assert!(got.is_empty(), "{got:?}");
}

/// opencv's `opencv4.pc` edge from task `w8yfcxbv` (2026-10-17): the
/// helper the `-D` definition names is a configure-time file in the
/// build dir, and the module the script's second `include` composes
/// from a variable the helper sets sits in the SOURCE tree one climb
/// above it. The walk reads the helper off the build dir, so the module
/// is reached only if the helper's `set` is in force when the next
/// `include` expands.
#[test]
fn a_composed_include_reaches_a_module_set_by_a_build_dir_helper() {
    let root = std::env::temp_dir().join(format!("nn-cmake-build-helper-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (src, build) = (root.join("source"), root.join("source/build"));
    std::fs::create_dir_all(src.join("cmake/vars")).unwrap();
    std::fs::create_dir_all(&build).unwrap();
    // The helper is a configure-time file: generated into the build dir,
    // not in the source tree.
    let helper = build.join("OpenCVGenPkgConfig.info.cmake");
    std::fs::write(
        &helper,
        format!(
            "set(BUILD_SHARED_LIBS \"ON\")\nset(OpenCV_SOURCE_DIR \"{}\")\n",
            src.display()
        ),
    )
    .unwrap();
    // The module the second include names, one climb up into the source.
    let module = src.join("cmake/OpenCVUtils.cmake");
    std::fs::write(
        &module,
        "include(\"${CMAKE_CURRENT_LIST_DIR}/vars/EnableModeVars.cmake\")\n",
    )
    .unwrap();
    std::fs::write(src.join("cmake/vars/EnableModeVars.cmake"), "").unwrap();
    let script = src.join("cmake/OpenCVGenPkgconfig.cmake");
    let text = "cmake_policy(SET CMP0012 NEW)\n\
                    include(\"${CMAKE_HELPER_SCRIPT}\")\n\
                    include(\"${OpenCV_SOURCE_DIR}/cmake/OpenCVUtils.cmake\")\n";
    let defs = cmake_definitions(&args(&format!(
        "cmake -DCMAKE_HELPER_SCRIPT={} -P {}",
        helper.display(),
        script.display()
    )));
    let got = cmake_script_included_paths(&script, text, &defs, &build);
    // The helper and the module both ride the recovery.
    for want in [
        helper.to_string_lossy().into_owned(),
        module.to_string_lossy().into_owned(),
    ] {
        assert!(
            got.iter().any(|g| g == &want),
            "{want} not recovered; got {got:?}"
        );
    }
    // The sub-module the module pulls in through `CMAKE_CURRENT_LIST_DIR`
    // is reached too.
    assert!(
        got.iter()
            .any(|g| g.ends_with("/cmake/vars/EnableModeVars.cmake")),
        "the module's own include was not recovered; got {got:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// The negative arm of the same shape: a helper that sets no variable
/// the script's next `include` composes from. The second `include`
/// names nothing the walk can expand, so it is skipped and the module
/// is not recovered. A walk that invented a value here would recover
/// the module and let the test pass; it must not.
#[test]
fn a_composed_include_without_a_setting_helper_recovers_nothing_beyond_the_helper() {
    let root =
        std::env::temp_dir().join(format!("nn-cmake-build-helper-none-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (src, build) = (root.join("source"), root.join("source/build"));
    std::fs::create_dir_all(src.join("cmake")).unwrap();
    std::fs::create_dir_all(&build).unwrap();
    let helper = build.join("OpenCVGenPkgConfig.info.cmake");
    // No `set(OpenCV_SOURCE_DIR ...)` here.
    std::fs::write(&helper, "set(BUILD_SHARED_LIBS \"ON\")\n").unwrap();
    let module = src.join("cmake/OpenCVUtils.cmake");
    std::fs::write(&module, "").unwrap();
    let script = src.join("cmake/OpenCVGenPkgconfig.cmake");
    let text = "cmake_policy(SET CMP0012 NEW)\n\
                    include(\"${CMAKE_HELPER_SCRIPT}\")\n\
                    include(\"${OpenCV_SOURCE_DIR}/cmake/OpenCVUtils.cmake\")\n";
    let defs = cmake_definitions(&args(&format!(
        "cmake -DCMAKE_HELPER_SCRIPT={} -P {}",
        helper.display(),
        script.display()
    )));
    let got = cmake_script_included_paths(&script, text, &defs, &build);
    let _ = std::fs::remove_dir_all(&root);
    // The helper itself is still reached: it is named by a definition.
    assert!(
        got.iter()
            .any(|g| g == &helper.to_string_lossy().into_owned()),
        "the helper must ride the recovery; got {got:?}"
    );
    // The module is NOT reached: the variable that composes it is set by
    // nothing the walk reads.
    assert!(
        got.iter()
            .all(|g| g != &module.to_string_lossy().into_owned()),
        "the uncomposable module was recovered; got {got:?}"
    );
}

/// THE REAL EDGE, NOT ITS ARGV: freerdp's manpage task (`z0lihmjr`, KDE
/// round r8) still died `Missing manpage section` with the foreach reader
/// mounted, because production reads the REWRITTEN command, in which
/// `CURRENT_SOURCE_DIR` is a climb from `client/X11/man`, and the reader
/// kept only absolute values. This runs the original command line through
/// the same chain `new_task` does, against a tree shaped like the sandbox.
#[test]
fn the_manpage_edge_stages_every_section_through_the_rewritten_argv() {
    let root = std::env::temp_dir().join(format!("nn-manpage-rw-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (src, build) = (root.join("source"), root.join("source/build"));
    std::fs::create_dir_all(build.join("client/X11/man")).unwrap();
    touch(
        &src.join("cmake/GenerateManpages.cmake"),
        FREERDP_MANPAGE_SCRIPT,
    );
    let x11 = [
        "xfreerdp",
        "xfreerdp-shortcuts",
        "xfreerdp-examples",
        "xfreerdp-global-config",
    ];
    let common = ["options", "envvar", "config", "links"];
    for n in x11 {
        touch(&src.join(format!("client/X11/man/{n}.1.in")), "");
    }
    for n in common {
        touch(
            &src.join(format!("client/common/man/freerdp-global-{n}.1.in")),
            "",
        );
    }
    let cmdline = format!(
        r#"cd {b}/client/X11/man && /nix/store/7yy1d055r9sdx22r02bqbpb0x66ms3m4-cmake-4.4.3/bin/cmake -Dtemplate="xfreerdp.1" -DMANPAGE_NAME="xfreerdp" -Dmanpage="xfreerdp.1" -DMAN_TODAY="1980-01-01" -DCURRENT_SOURCE_DIR="{s}/client/X11/man" -DCURRENT_BINARY_DIR="{b}/client/X11/man" -Dtarget="xfreerdp" -Dsection="1" -Ddependencies="../../common/man/freerdp-global-options.1 xfreerdp-shortcuts.1 ../../common/man/freerdp-global-envvar.1 ../../common/man/freerdp-global-config.1 xfreerdp-global-config.1 xfreerdp-examples.1 ../../common/man/freerdp-global-links.1" -DVENDOR=FreeRDP -DPRODUCT=FreeRDP -DVENDOR_PRODUCT=freerdp -DSYSCONF_DIR=/nix/store/hjbdq8s5j5dkn2a110sy8zlhfcs4lxsx-freerdp-3.32.1/etc/FreeRDP -P "{s}/cmake/GenerateManpages.cmake""#,
        b = build.display(),
        s = src.display()
    );
    let got = staged_by_cmake_p(&cmdline, &build);
    // Negative control on the same edge: a section the release does not
    // ship beside the X11 pages is a candidate the reader composes and
    // the existence filter refuses.
    let unshipped = PathBuf::from("../client/X11/man/xfreerdp-global-links.1.in");
    let _ = std::fs::remove_dir_all(&root);
    let mut want: BTreeSet<PathBuf> = x11
        .iter()
        .map(|n| PathBuf::from(format!("../client/X11/man/{n}.1.in")))
        .chain(
            common
                .iter()
                .map(|n| PathBuf::from(format!("../client/common/man/freerdp-global-{n}.1.in"))),
        )
        .collect();
    want.insert(PathBuf::from("../cmake/GenerateManpages.cmake"));
    assert_eq!(got, want);
    assert!(!got.contains(&unshipped));
}

/// opencv 4.13.0's pkg-config edge (`w8yfcxbv`, KDE round r8): line 116
/// includes `${OpenCV_SOURCE_DIR}/cmake/OpenCVUtils.cmake`, a name the
/// helper included on line 115 sets. The rewritten argv names the helper
/// BARE, and the walk read only absolute includes, so the helper was
/// staged and never read. Same chain as `new_task`; the control is the
/// same edge with a helper that sets nothing.
#[test]
fn the_pkgconfig_edge_reads_the_helper_its_rewritten_argv_names_bare() {
    let root = std::env::temp_dir().join(format!("nn-pkgconfig-rw-{}", std::process::id()));
    for (sets, want_utils) in [(true, true), (false, false)] {
        let _ = std::fs::remove_dir_all(&root);
        let (src, build) = (root.join("source"), root.join("source/build"));
        let helper = if sets {
            format!("set(OpenCV_SOURCE_DIR \"{}\")\n", src.display())
        } else {
            "set(BUILD_SHARED_LIBS \"ON\")\n".to_string()
        };
        touch(&build.join("OpenCVGenPkgConfig.info.cmake"), &helper);
        touch(
            &src.join("cmake/OpenCVGenPkgconfig.cmake"),
            "include(\"${CMAKE_HELPER_SCRIPT}\")\n\
                 include(\"${OpenCV_SOURCE_DIR}/cmake/OpenCVUtils.cmake\")\n\
                 configure_file(\"${OpenCV_SOURCE_DIR}/cmake/templates/opencv-XXX.pc.in\"\n\
                 \x20              \"${CMAKE_BINARY_DIR}/unix-install/${OPENCV_PC_FILE_NAME}\"\n\
                 \x20              @ONLY)\n",
        );
        touch(&src.join("cmake/OpenCVUtils.cmake"), "");
        touch(&src.join("cmake/templates/opencv-XXX.pc.in"), "");
        let cmdline = format!(
            "cd {b} && /nix/store/7yy1d055r9sdx22r02bqbpb0x66ms3m4-cmake-4.4.3/bin/cmake \
                 -DCMAKE_HELPER_SCRIPT={b}/OpenCVGenPkgConfig.info.cmake \
                 -P {s}/cmake/OpenCVGenPkgconfig.cmake",
            b = build.display(),
            s = src.display()
        );
        let got = staged_by_cmake_p(&cmdline, &build);
        assert!(
            got.contains(Path::new("OpenCVGenPkgConfig.info.cmake")),
            "{got:?}"
        );
        assert_eq!(
            got.contains(Path::new("../cmake/OpenCVUtils.cmake")),
            want_utils,
            "helper sets OpenCV_SOURCE_DIR: {sets}; staged {got:?}"
        );
        // Line 148's template, composed from the same helper `set`.
        assert_eq!(
            got.contains(Path::new("../cmake/templates/opencv-XXX.pc.in")),
            want_utils,
            "helper sets OpenCV_SOURCE_DIR: {sets}; staged {got:?}"
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// libaom 3.15's aom.pc edge (task `ish77qr9`): the script hands a path
/// it composes to a function another file defines, and only that
/// function's `file(STRINGS)` reads it. Negative: a composed path that
/// is not on disk, and a keyword-first call.
#[test]
fn a_path_a_script_hands_to_its_own_function_is_staged() {
    let root = std::env::temp_dir().join(format!("nn-aompc-rw-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (src, build) = (root.join("source"), root.join("source/build"));
    touch(
        &src.join("cmake/pkg_config.cmake"),
        "include(\"${AOM_ROOT}/cmake/util.cmake\")\n\
             extract_version_string(\"${AOM_CONFIG_DIR}/config/aom_version.h\" aom_version)\n\
             check_absent(\"${AOM_CONFIG_DIR}/config/absent.h\")\n\
             message(STATUS \"${AOM_CONFIG_DIR}/config/status.h\")\n",
    );
    touch(
        &src.join("cmake/util.cmake"),
        "function(extract_version_string version_file out)\n\
             \x20 file(STRINGS \"${version_file}\" v REGEX \"VERSION_STRING_NOSP\")\n\
             endfunction()\n",
    );
    touch(
        &build.join("config/aom_version.h"),
        "#define VERSION_STRING_NOSP \"v3\"\n",
    );
    touch(&build.join("config/status.h"), "");
    let cmdline = format!(
        "cd {b} && /nix/store/alba1v6yhnp6j9r61vi1cvvqd613l5xk-cmake-4.5.0/bin/cmake \
             -DAOM_CONFIG_DIR={b} -DAOM_ROOT={s} -P {s}/cmake/pkg_config.cmake",
        b = build.display(),
        s = src.display()
    );
    let got = staged_by_cmake_p(&cmdline, &build);
    let _ = std::fs::remove_dir_all(&root);
    assert!(got.contains(Path::new("config/aom_version.h")), "{got:?}");
    assert!(got.contains(Path::new("../cmake/util.cmake")), "{got:?}");
    assert!(!got.contains(Path::new("config/absent.h")), "{got:?}");
    assert!(!got.contains(Path::new("config/status.h")), "{got:?}");
}

/// freerdp's manpage edge, its own declared output: after the sections
/// were staged the task died `declared output
/// client/X11/man/CMakeFiles/xfreerdp.1.target was not written by the
/// command`. The controls are the stamps whose emission must not move:
/// an extensionless stamp (the task binary creates it), an object under
/// `<target>.dir/`, and the manpage the command does write.
#[test]
fn a_dotted_custom_target_stamp_is_stamped_and_nothing_else_is() {
    let p = |s: &str| PathBuf::from(s);
    assert_eq!(
        cmake_dotted_stamp_outputs(&[p("client/X11/man/CMakeFiles/xfreerdp.1.target")]),
        vec![p("client/X11/man/CMakeFiles/xfreerdp.1.target")]
    );
    assert_eq!(
        cmake_dotted_stamp_outputs(&[p("src/CMakeFiles/install.util")]),
        vec![p("src/CMakeFiles/install.util")]
    );
    assert!(cmake_dotted_stamp_outputs(&[
        p("client/X11/man/CMakeFiles/manpages"),
        p("client/X11/man/CMakeFiles/xfreerdp.dir/main.c.o"),
        p("client/X11/man/xfreerdp.1"),
    ])
    .is_empty());
}

/// freerdp's manpage edge writes `client/X11/man/xfreerdp.1` and declares
/// only its dotted stamp; `install_freerdp_man` installs the file from
/// the build tree. Both spellings production hands over are read: the
/// original command (the `/build` mirror) and the rewritten one. The
/// control is the same edge declaring a real output and no stamp, which
/// must emit exactly what it did.
#[test]
fn a_dotted_stamp_edge_declares_the_manpage_its_script_writes() {
    let root = std::env::temp_dir().join(format!("nn-manpage-out-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (src, build) = (root.join("source"), root.join("source/build"));
    std::fs::create_dir_all(build.join("client/X11/man")).unwrap();
    touch(
        &src.join("cmake/GenerateManpages.cmake"),
        FREERDP_MANPAGE_SCRIPT,
    );
    let cmdline = format!(
        r#"cd {b}/client/X11/man && /nix/store/7yy1d055r9sdx22r02bqbpb0x66ms3m4-cmake-4.4.3/bin/cmake -Dtemplate="xfreerdp.1" -DMANPAGE_NAME="xfreerdp" -Dmanpage="xfreerdp.1" -DMAN_TODAY="1980-01-01" -DCURRENT_SOURCE_DIR="{s}/client/X11/man" -DCURRENT_BINARY_DIR="{b}/client/X11/man" -Dtarget="xfreerdp" -Dsection="1" -Ddependencies="../../common/man/freerdp-global-options.1 xfreerdp-shortcuts.1" -P "{s}/cmake/GenerateManpages.cmake""#,
        b = build.display(),
        s = src.display()
    );
    let rewritten = rewrite_cmdline(&cmdline, &build);
    let stamp = vec![PathBuf::from("client/X11/man/CMakeFiles/xfreerdp.1.target")];
    let plain = vec![PathBuf::from("client/X11/man/manpages.txt")];
    // The script's first write is `configure_file(${SRC} ${manpage}.tmp`,
    // relative to the directory cmake runs in; it is never removed, so
    // it is an output like the page.
    let want = vec![
        PathBuf::from("client/X11/man/xfreerdp.1"),
        PathBuf::from("client/X11/man/xfreerdp.1.tmp"),
    ];
    let got_orig = cmake_p_stamp_edge_writes(&stamp, &cmdline, &build);
    let got_rw = cmake_p_stamp_edge_writes(&stamp, &rewritten, &build);
    let via_undeclared = undeclared_outputs(&stamp, Some(&cmdline), &build);
    let control = undeclared_outputs(&plain, Some(&cmdline), &build);
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(got_orig, want);
    assert_eq!(got_rw, want);
    assert!(via_undeclared.contains(&want[0]), "{via_undeclared:?}");
    assert!(!control.contains(&want[0]), "{control:?}");
}

/// shaderc 2026.1's `shaderc-pkg-config` edge declares only the
/// extensionless stamp `CMakeFiles/shaderc-pkg-config`; its script ends
/// in `configure_file(${TEMPLATE_FILE} ${OUT_FILE} @ONLY)` and the
/// install step died `cannot find ".../build/shaderc.pc"`. The command
/// is the real one from the kept B build tree. Controls: the same edge
/// declaring a real output instead of the stamp carries nothing, and a
/// write outside the build tree is never declared.
#[test]
fn an_extensionless_stamp_edge_declares_the_file_its_script_configures() {
    let root = std::env::temp_dir().join(format!("nn-shaderc-pc-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (src, build) = (root.join("source"), root.join("source/build"));
    std::fs::create_dir_all(&build).unwrap();
    touch(
            &src.join("cmake/write_pkg_config.cmake"),
            "file(STRINGS ${CHANGES_FILE} CHANGES_CONTENT)\n\
             cmake_path(APPEND PKG_CONFIG_LIBDIR \"\\${exec_prefix}\" \"${CMAKE_INSTALL_LIBDIR}\")\n\
             configure_file(${TEMPLATE_FILE} ${OUT_FILE} @ONLY)\n",
        );
    let cmd = |out: &str| {
        format!(
                "cd {b} && /nix/store/g19cd27vf7sznmddvsj05gvgjbf0z9ma-cmake-4.5.0/bin/cmake -DCHANGES_FILE={s}/CHANGES -DTEMPLATE_FILE={s}/cmake/shaderc.pc.in -DOUT_FILE={out} -DCMAKE_INSTALL_PREFIX=/nix/store/dagc84h64xjrcp4hhnzggs2w21dgx183-shaderc-2026.1 -DLIBS=-lshaderc_shared -P {s}/cmake/write_pkg_config.cmake",
                b = build.display(),
                s = src.display()
            )
    };
    let cmdline = cmd(&format!("{}/shaderc.pc", build.display()));
    let rewritten = rewrite_cmdline(&cmdline, &build);
    let outside = cmd(&format!("{}/shaderc.pc", root.join("elsewhere").display()));
    let stamp = vec![PathBuf::from("CMakeFiles/shaderc-pkg-config")];
    let real = vec![PathBuf::from("shaderc.pc.stamp")];
    let want = vec![PathBuf::from("shaderc.pc")];
    let got_orig = cmake_p_stamp_edge_writes(&stamp, &cmdline, &build);
    let got_rw = cmake_p_stamp_edge_writes(&stamp, &rewritten, &build);
    let riding = super::riding_files(&stamp, &cmdline, &build, &[]);
    let via_undeclared = undeclared_outputs(&stamp, Some(&cmdline), &build);
    let control = undeclared_outputs(&real, Some(&cmdline), &build);
    let outside_got = cmake_p_stamp_edge_writes(&stamp, &outside, &build);
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(got_orig, want);
    assert_eq!(got_rw, want);
    assert!(riding.contains(&want[0]), "{riding:?}");
    assert!(via_undeclared.contains(&want[0]), "{via_undeclared:?}");
    assert!(!control.contains(&want[0]), "{control:?}");
    assert!(outside_got.is_empty(), "{outside_got:?}");
}

/// flatpak 1.18.4's gtkdoc edge died `FileNotFoundError:
/// .../doc/reference/libflatpak-docs.xml`: meson's gtkdochelper copies the
/// main file from `<sourcedir>/<subdir>` and no edge declared it. The
/// command is the real one through every flag the reader parses, run
/// through `rewrite_cmdline` as `new_task` receives it. Controls: the
/// build-tree header dir is not carried, a source dir that does not exist
/// is not carried, and another `meson --internal` subcommand carries
/// nothing.
#[test]
fn a_gtkdoc_edge_carries_its_doc_dir_and_source_header_dirs() {
    let root = std::env::temp_dir().join(format!("nn-gtkdoc-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (src, build) = (
        root.join("flatpak-1.18.4"),
        root.join("flatpak-1.18.4/build"),
    );
    touch(&src.join("doc/reference/libflatpak-docs.xml"), "");
    touch(&src.join("common/flatpak.h"), "");
    touch(&build.join("common/flatpak-enum-types.h"), "");
    touch(&src.join("subprojects/libglnx/libglnx.h"), "");
    touch(&src.join("doc/reference/flatpak-sections.txt"), "");
    std::fs::create_dir_all(build.join("subprojects/libglnx")).unwrap();
    let s = src.display();
    // `--cflags` is ONE quoted argument, as meson writes it.
    let cmdline = format!(
            "/nix/store/wks9ln3yjvpymilzgw8yjj18p1n69qyb-meson-1.12.1/bin/meson --internal gtkdoc \
             --sourcedir={s} --builddir={s}/build --subdir=doc/reference \
             --headerdirs={s}/build/common@@{s}/common@@{s}/absent \
             --mainfile=libflatpak-docs.xml --modulename=flatpak --moduleversion= --mode=auto \
             --cc=gcc --ld=gcc '--cflags=-I/nix/store/7y3yxnzk3yy1x8njrsa3m8804b1h1hz7-glib-2.88.3-dev/include/glib-2.0 \
             -I{s}/. -I{s}/build/. -I{s}/build/common -I{s}/build/subprojects/libglnx/. \
             -I{s}/common -I{s}/subprojects/libglnx/.' '--ldflags=-L{s}/build/common'"
        );
    let store = StoreDir::new(Path::new("/nix/store")).unwrap();
    let a = shell_words::split(&rewrite_cmdline(&cmdline, &build)).unwrap();
    let got = gtkdoc_dirs_to_carry(&build, &store, &rewritten_cd_dir(&a), &a);
    let other = shell_words::split(&rewrite_cmdline(
        &format!("/nix/store/x-meson/bin/meson --internal exe --sourcedir={s} --subdir=common"),
        &build,
    ))
    .unwrap();
    let none = gtkdoc_dirs_to_carry(&build, &store, &rewritten_cd_dir(&other), &other);
    let made = gtkdoc_make_dirs(&build, &cmdline);
    let written = gtkdoc_written_outputs(&cmdline, &build);
    let written_rw = gtkdoc_written_outputs(&rewrite_cmdline(&cmdline, &build), &build);
    let decl = vec![PathBuf::from("doc/reference/flatpak-decl.txt")];
    let via_undeclared = undeclared_outputs(&decl, Some(&cmdline), &build);
    let made_other = gtkdoc_make_dirs(
        &build,
        &format!("/nix/store/x-meson/bin/meson --internal exe '--cflags=-I{s}/build/common'"),
    );
    let _ = std::fs::remove_dir_all(&root);
    // The source root (an ancestor of the build dir) and the build-tree
    // dirs are not carried; the libglnx source dir the scanner's
    // `-Werror=missing-include-dirs` died on is.
    assert_eq!(
        got,
        vec![
            src.join("doc/reference"),
            src.join("common"),
            src.join("subprojects/libglnx")
        ]
    );
    assert!(none.is_empty(), "{none:?}");
    // The build-tree `-I` dirs are created in the task instead.
    assert_eq!(
        made,
        vec!["common".to_string(), "subprojects/libglnx".to_string()]
    );
    assert!(made_other.is_empty(), "{made_other:?}");
    // What gtkdochelper writes into the build doc dir: html (meson's
    // install copies it), xml and three reports (mkdb), the copied main
    // file, and the
    // module's sections file the source dir has; read from either
    // spelling of the command, and nothing for another subcommand.
    let want: Vec<PathBuf> = [
        "html",
        "xml",
        "libflatpak-docs.xml",
        "flatpak-undocumented.txt",
        "flatpak-undeclared.txt",
        "flatpak-unused.txt",
        "flatpak-sections.txt",
    ]
    .iter()
    .map(|n| PathBuf::from("doc/reference").join(n))
    .collect();
    assert_eq!(written, want);
    assert_eq!(written_rw, want);
    for w in &want {
        assert!(
            via_undeclared.contains(w),
            "{w:?} not in {via_undeclared:?}"
        );
    }
    assert!(gtkdoc_written_outputs(
        &format!("meson --internal exe --builddir={s}/build --subdir=x"),
        &build
    )
    .is_empty());
}

/// libpsl's gtkdoc edge died `FileNotFoundError: /build/source/src`, which
/// is the SOURCE tree's `src`, not a build-tree directory: meson writes
/// `--headerdirs=src@@include` for a doc module whose headers live in the
/// source tree, and `gtkdochelper.build_gtkdoc` joins each entry with
/// `source_root` before `build_root`. Resolving the relative entry against
/// the build dir named `<builddir>/src`, which does not exist, so it was
/// dropped and the task materialized a tree without it.
///
/// Controls, each a way the fix could be too wide: the build-tree spelling
/// of the same relative name is not carried, an entry that exists in
/// NEITHER tree is not carried, and an absolute entry keeps its own meaning
/// rather than being joined with the source root.
#[test]
fn a_relative_gtkdoc_headerdir_resolves_against_the_source_root() {
    let root = std::env::temp_dir().join(format!("nn-gtkdoc-rel-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (src, build) = (root.join("libpsl-0.21.5"), root.join("libpsl-0.21.5/build"));
    touch(&src.join("src/lookup_string_in_fixed_set.c"), "");
    touch(&src.join("include/libpsl.h"), "");
    touch(&build.join("src/libpsl.so.5.3.8.p"), "");
    std::fs::create_dir_all(&src).unwrap();
    let s = src.display();
    let store = StoreDir::new(Path::new("/nix/store")).unwrap();
    // The real command line, with meson's relative spellings.
    let cmdline = format!(
        "/nix/store/ngk0r7y1lcakcrkmx0nbflzd5dc7n5ha-meson-1.12.1/bin/meson --internal gtkdoc \
             --sourcedir={s} --builddir={s}/build --subdir=docs/libpsl \
             --headerdirs=src@@include --mainfile=libpsl-docs.sgml --modulename=libpsl \
             --moduleversion= --mode=auto"
    );
    let a = shell_words::split(&rewrite_cmdline(&cmdline, &build)).unwrap();
    let got = gtkdoc_dirs_to_carry(&build, &store, &rewritten_cd_dir(&a), &a);
    let _ = std::fs::remove_dir_all(&root);
    // Both relative entries resolve under the SOURCE tree, and the
    // build-tree `src/<objdir>` of the same name is not what either names.
    assert_eq!(got, vec![src.join("src"), src.join("include")]);
}

/// openblas's `genlapacke` and freerdp's `ct-*` custom targets, commands
/// verbatim from build.ninja: each declares only its stamp and copies a
/// file its install later reads from the build tree. Controls: an edge
/// with a real declared output, and a copy whose destination is outside
/// the build dir, declare nothing more.
#[test]
fn a_stamp_only_copy_target_declares_what_it_copies() {
    let build = Path::new("/build/source/build");
    let openblas = "cd /build/source/build && /nix/store/vkdqhg9dd6x11phhdj28p5vbpwirkj7c-cmake-4.4.3/bin/cmake -E copy /build/source/lapack-netlib/LAPACKE/include/lapacke_mangling_with_flags.h.in /build/source/build/lapacke_mangling.h";
    let freerdp = "cd /build/source/build/winpr && /nix/store/7yy1d055r9sdx22r02bqbpb0x66ms3m4-cmake-4.4.3/bin/cmake -E make_directory /build/source/build/winpr && /nix/store/7yy1d055r9sdx22r02bqbpb0x66ms3m4-cmake-4.4.3/bin/cmake -E copy_if_different /build/source/build/winpr/cfg/wlog.7_Release /build/source/build/winpr/wlog.7";
    let stamp = |s: &str| vec![PathBuf::from(s)];
    assert_eq!(
        super::cmake_e_copy_stamp_edge_writes(&stamp("CMakeFiles/genlapacke"), openblas, build),
        vec![PathBuf::from("lapacke_mangling.h")]
    );
    assert_eq!(
        super::cmake_e_copy_stamp_edge_writes(
            &stamp("winpr/CMakeFiles/ct-c6620a4a"),
            freerdp,
            build
        ),
        vec![PathBuf::from("winpr/wlog.7")]
    );
    assert!(super::cmake_e_copy_stamp_edge_writes(
        &[
            PathBuf::from("CMakeFiles/genlapacke"),
            PathBuf::from("lapacke.h")
        ],
        openblas,
        build
    )
    .is_empty());
    let outside = "cd /build/source/build && cmake -E copy a.h /tmp/elsewhere.h";
    assert!(
        super::cmake_e_copy_stamp_edge_writes(&stamp("CMakeFiles/x"), outside, build).is_empty()
    );
    // Through the helper both production sites call: openblas declares
    // its copy; freerdp's destination is an input of its own edge (a file
    // configure wrote), so nothing is declared and the edge emits as it did.
    let input = |p: &str| {
        super::DerivedFile::new(
            super::SingleDerivedPath::Opaque("00000000000000000000000000000000-x".parse().unwrap()),
            PathBuf::from(p),
            None,
        )
    };
    assert_eq!(
        super::copy_writes_not_inputs(&stamp("CMakeFiles/genlapacke"), Some(openblas), build, &[]),
        vec![PathBuf::from("lapacke_mangling.h")]
    );
    assert!(super::copy_writes_not_inputs(
        &stamp("winpr/CMakeFiles/ct-c6620a4a"),
        Some(freerdp),
        build,
        &[input("winpr/cfg/wlog.7_Release"), input("winpr/wlog.7")]
    )
    .is_empty());
}

/// A loop's variable hides one of its name for the block and no longer, and
/// one it does not hide is gone after it.
#[test]
fn a_loop_puts_back_what_its_variable_hid() {
    let vars = |pairs: &[(&str, &str)]| {
        let own = pairs.iter().map(|(k, v)| (k.to_string(), v.to_string()));
        own.collect::<rustc_hash::FxHashMap<_, _>>()
    };
    let text = "foreach(D IN LISTS A)\nset(X /in/${D})\nendforeach()\n\
        foreach(E IN LISTS B)\nset(X /after/${D}/${E})\nendforeach()\n";
    let hides = vars(&[("A", "a;b"), ("B", "c"), ("D", "own")]);
    assert_eq!(
        super::cmake_script_foreach_paths(text, &hides),
        ["/in/a", "/in/b", "/after/own/c"]
    );
    let alone = vars(&[("A", "a;b"), ("B", "c")]);
    assert_eq!(
        super::cmake_script_foreach_paths(text, &alone),
        ["/in/a", "/in/b"]
    );
}
