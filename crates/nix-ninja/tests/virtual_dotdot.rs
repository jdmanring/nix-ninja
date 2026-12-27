//! A GENERATED HEADER SPELLED WITH `..` NEVER MATCHES ITS DECLARATION.
//!
//! `virtual_paths` is keyed by the path the build graph declares, and
//! `canonicalize_cached` probes it with `include_dir.join(spelling)` exactly
//! as written. An include spelled `../config.h` therefore probes
//! `build/coregrind/../config.h` while the graph declares `build/config.h`,
//! the lookup misses, and the file is scanned off a disk that does not have
//! it yet.
//!
//! `lexical_normalize` already exists a few lines above for this, and is
//! applied to the SPELLING recorded for the compiler and not to the KEY. The
//! two are different paths through the same function.
//!
//! Reached from `crates/nix-ninja` on purpose: the fix lives in
//! `crates/deps-infer`, inside `nix-ninja-task`'s fileset, and a test beside
//! it would re-key the task binary a second time for coverage that runs in no
//! build.
//!
//! valgrind spells its config header this way and is opted out of Saxum for
//! it; dav1d, p11-kit and svt-av1 are the same class one spelling out.

use deps_infer::c_include_parser::canonicalize_cached;
use rustc_hash::FxHashMap as HashMap;
use std::path::PathBuf;

#[test]
fn a_dotdot_spelling_resolves_to_its_declared_generated_header() {
    let declared = PathBuf::from("/b/config.h");
    let mut vp = HashMap::default();
    vp.insert(declared.clone(), declared.clone());

    // What a compile edge in `/b/coregrind` does with `#include "../config.h"`.
    let probed = PathBuf::from("/b/coregrind/../config.h");
    let got = canonicalize_cached(probed, Some(&vp)).unwrap();

    assert_eq!(
        got,
        Some(declared),
        "a `..` spelling missed the virtual map, so the header is scanned off \
         disk before the build has written it"
    );
}

/// qemu's generated `tests/include/test-qapi-types-sub-module.h` includes
/// `"../test-qapi-types-sub-sub-module.h"`, which is generated too, and its
/// compiles are given relative paths. The header is not at its place yet, so
/// it must be listed as the graph names it: by its place from the root no step
/// makes it, and the walk stops with "Required file not found".
#[test]
fn a_climb_to_a_header_still_to_be_made_is_listed_as_it_is_declared() {
    let top = std::env::temp_dir().join(format!("nn-climb-made-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&top);
    std::fs::create_dir_all(top.join("gen/sub")).unwrap();
    std::fs::create_dir_all(top.join("store")).unwrap();
    std::fs::write(top.join("gen/sub/u.c"), "#include \"../made.h\"\n").unwrap();
    std::fs::write(top.join("store/made.h"), "").unwrap();
    // The same place from the working directory.
    let here = std::env::current_dir().unwrap();
    let up: PathBuf = here.components().skip(1).map(|_| "..").collect();
    let rel = up.join(top.strip_prefix("/").unwrap());

    let mut vp = HashMap::default();
    vp.insert(rel.join("gen/made.h"), top.join("store/made.h"));
    let unit = rel.join("gen/sub/u.c");
    let cmd = format!("gcc -c {}", unit.display());
    let got = deps_infer::c_include_parser::retrieve_c_includes(&cmd, vec![unit], Some(&vp));
    std::fs::remove_dir_all(&top).unwrap();
    let got = got.expect("the walk refused a header the build is still to make");
    assert!(got.contains(&rel.join("gen/made.h")), "{got:?}");
}

#[test]
fn a_dot_spelling_resolves_to_its_declared_generated_header() {
    let declared = PathBuf::from("gen/version.h");
    let mut vp = HashMap::default();
    vp.insert(declared.clone(), declared.clone());

    let got = canonicalize_cached(PathBuf::from("./gen/version.h"), Some(&vp)).unwrap();
    assert_eq!(got, Some(declared), "a leading `./` missed the virtual map");
}

/// A preprocessed Fortran source depends on the file its line markers name,
/// and no include directive mentions it. Reached from `crates/nix-ninja` for
/// the same reason as the tests above.
#[test]
fn a_preprocessed_fortran_source_declares_the_original_it_was_made_from() {
    use deps_infer::c_include_parser::retrieve_c_includes;

    let dir = std::env::temp_dir().join(format!("nn-fpp-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let original = dir.join("dtpmv.f");
    std::fs::write(&original, "      end\n").unwrap();
    let pp = dir.join("dtpmv.f-pp.f");
    std::fs::write(&pp, format!("# 1 \"{}\"\n      end\n", original.display())).unwrap();

    let got = retrieve_c_includes(
        &format!("gfortran -fpreprocessed -c {}", pp.display()),
        vec![pp.clone()],
        None,
    )
    .unwrap();

    assert!(
        !got.iter().any(|p| p.to_string_lossy().starts_with('<')),
        "a preprocessor pseudo-file was declared as an input: {got:?}"
    );
    assert!(
        got.contains(&original),
        "the original named in the line markers was not declared, so the \
         compile runs in a sandbox without it: {got:?}"
    );

    // NEGATIVE CONTROL, and it is the half that matters: the same markers in
    // a file that is not CMake's `-pp.` spelling must declare nothing, or
    // every preprocessed C source drags its whole system include set in.
    let plain = dir.join("plain.f");
    std::fs::write(
        &plain,
        // `<built-in>` beside the real one: the preprocessor names itself in
        // these markers, and queuing that as a file fails the whole edge
        // rather than the lookup. Measured on liblapack's configure.
        format!(
            "# 1 \"<built-in>\"\n# 1 \"{}\"\n      end\n",
            original.display()
        ),
    )
    .unwrap();
    let got = retrieve_c_includes(
        &format!("gfortran -c {}", plain.display()),
        vec![plain],
        None,
    )
    .unwrap();
    assert!(
        !got.contains(&original),
        "line markers were followed outside the -pp. spelling: {got:?}"
    );

    std::fs::remove_dir_all(&dir).ok();
}

/// The walk gives the climbs of the files it began at, and `seed_dotdot_dirs`
/// the same ones without a walk: a depfile read-back takes the second, every
/// other compile the first. A header further in is in neither, and a seed
/// that is still to be generated has none.
#[test]
fn a_walk_and_its_seeds_name_the_same_climbs() {
    use deps_infer::c_include_parser::{retrieve_c_includes_checked, seed_dotdot_dirs};

    let dir = std::env::temp_dir().join(format!("nn-seed-climbs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["src/inner", "inc/deep", "lib", "built"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    let write = |name: &str, text: &str| {
        std::fs::write(dir.join(name), text).unwrap();
        dir.join(name)
    };
    let climbs = write(
        "src/a.c",
        "#include \"inner/../b.h\"\n#include <deep/../top.h>\n#include \"plain.h\"\n",
    );
    let plain = write("src/c.c", "#include \"plain.h\"\n");
    let flat = write("src/d.c", "#include <flat.h>\n#include \"plain.h\"\n");
    let through = dir.join("src/inner/../c.c");
    write("inc/flat.h", "");
    write("src/b.h", "");
    write("src/plain.h", "#include \"../lib/nested.h\"\n");
    write("inc/top.h", "");
    write("lib/nested.h", "");
    let made = dir.join("src/made.c");
    let store_copy = write("built/made.c", "#include <deep/../top.h>\n");
    let ungenerated = dir.join("src/later.c");
    let virt: HashMap<PathBuf, PathBuf> = [
        (made.clone(), store_copy),
        (ungenerated.clone(), ungenerated.clone()),
    ]
    .into_iter()
    .collect();

    let d = dir.display();
    for (flags, seeds, want) in [
        (
            format!("-I{d}/inc"),
            vec![&plain, &climbs],
            vec!["src/inner", "inc/deep"],
        ),
        (format!("-I{d}/inc"), vec![&plain], vec![]),
        (
            format!("-I{d}/lib/../inc"),
            vec![&climbs],
            vec!["src/inner", "lib", "inc/deep"],
        ),
        // Spelled in the directory alone, and in the seed's own path alone.
        (format!("-I{d}/lib/../inc"), vec![&flat], vec!["lib"]),
        (format!("-I{d}/inc"), vec![&through], vec!["src/inner"]),
        (format!("-I{d}/inc"), vec![&made, &ungenerated], vec![]),
    ] {
        let cmd = format!("gcc {flags} -c x.c");
        let seeds: Vec<PathBuf> = seeds.into_iter().cloned().collect();
        let want: Vec<PathBuf> = want.iter().map(|w| dir.join(w)).collect();
        let walk = retrieve_c_includes_checked(&cmd, seeds.clone(), Some(&virt)).unwrap();
        assert_eq!(walk.dotdot_dirs, want, "the walk, {cmd} {seeds:?}");
        assert_eq!(
            seed_dotdot_dirs(&cmd, &seeds, Some(&virt)),
            want,
            "the seeds, {cmd} {seeds:?}"
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
