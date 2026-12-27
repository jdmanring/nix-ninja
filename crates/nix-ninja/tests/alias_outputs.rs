//! An output that is a SYMLINK is a name, not a product.
//!
//! A link edge declares `libfoo.so.1.2.3`, `libfoo.so.1` and `libfoo.so` as
//! three outputs, and its command writes one library and two links to it.
//! Storing those by copying through the link gave three real files of
//! identical size: the soname relationship is lost, and CMake's install-time
//! RPATH rewrite skips a path it believes is a link, so the alias shipped
//! with its build-tree RPATH intact and nixpkgs' forbidden-reference audit
//! refused brotli.
//!
//! In `crates/nix-ninja` on purpose: `nix-ninja-task`'s fileset allowlist
//! covers its own crate, so a test added there re-keys every banked per-TU
//! output. These reach the same `pub` functions from outside it.

use nix_ninja_task::derived_file::{alias_link_target, placement_link_text, store_output};
use std::path::{Path, PathBuf};

fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("nn-alias-{tag}-{}", std::process::id()));
    std::fs::remove_dir_all(&d).ok();
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// THE SHAPE BROTLI HAS. `cmake -E cmake_symlink_library` writes the library
/// and links the two alias names at it in the same directory.
#[test]
fn a_sibling_alias_is_stored_as_its_link_text() {
    let d = dir("sibling");
    std::fs::write(d.join("libfoo.so.1.2.3"), b"ELF").unwrap();
    std::os::unix::fs::symlink("libfoo.so.1.2.3", d.join("libfoo.so.1")).unwrap();

    assert_eq!(
        alias_link_target(&d.join("libfoo.so.1")),
        Some(PathBuf::from("libfoo.so.1.2.3")),
        "the TEXT is what is stored: each output is its own store object, so \
         a resolved path would name a directory the sibling is not in"
    );
    // The library itself is a product and must still be stored as content.
    assert_eq!(alias_link_target(&d.join("libfoo.so.1.2.3")), None);
    std::fs::remove_dir_all(&d).ok();
}

/// THE CONFINEMENT, and it is the half that keeps this from reaching outside
/// the build tree. A target with a separator names something no placement
/// recreates, so it is stored as content exactly as before.
#[test]
fn a_target_that_could_climb_out_is_not_treated_as_an_alias() {
    let d = dir("escape");
    std::fs::create_dir_all(d.join("sub")).unwrap();
    std::fs::write(d.join("real"), b"ELF").unwrap();

    std::os::unix::fs::symlink("../real", d.join("sub").join("up")).unwrap();
    assert_eq!(alias_link_target(&d.join("sub").join("up")), None);

    std::os::unix::fs::symlink("sub/deep", d.join("down")).unwrap();
    assert_eq!(alias_link_target(&d.join("down")), None);

    // An absolute target OUTSIDE the link's directory names something no
    // placement recreates beside it.
    std::os::unix::fs::symlink(d.join("real"), d.join("sub").join("abs")).unwrap();
    assert_eq!(alias_link_target(&d.join("sub").join("abs")), None);
    std::fs::remove_dir_all(&d).ok();
}

/// mesa 26.3.2's dril edge: `ln -sf <build>/.../libdril_dri.so
/// rcar-du_dri.so`, the library neither declared nor present in the task.
/// The absolute target is the link's own sibling, so it is stored as the
/// sibling's name; copying through it failed `No such file or directory`.
#[test]
fn an_absolute_link_to_a_sibling_is_stored_as_its_name() {
    let d = dir("abs-sibling");
    let dril = d.join("build/src/gallium/targets/dril");
    std::fs::create_dir_all(&dril).unwrap();
    let link = dril.join("rcar-du_dri.so");
    std::os::unix::fs::symlink(dril.join("libdril_dri.so"), &link).unwrap();
    assert_eq!(
        alias_link_target(&link),
        Some(PathBuf::from("libdril_dri.so"))
    );
    // Through `store_output`, as the task stores it: a link, not an error.
    let stored = d.join("store/rcar-du_dri.so");
    std::fs::create_dir_all(stored.parent().unwrap()).unwrap();
    store_output(&link, &stored).unwrap();
    assert_eq!(
        std::fs::read_link(&stored).unwrap(),
        PathBuf::from("libdril_dri.so")
    );
    // Spelled with a climb that comes back to the same directory.
    let round = dril.join("round");
    std::os::unix::fs::symlink(dril.join("../dril/libdril_dri.so"), &round).unwrap();
    assert_eq!(
        alias_link_target(&round),
        Some(PathBuf::from("libdril_dri.so"))
    );
    // A sibling the task HAS is copied through, as before: a consumer that
    // carries the link alone keeps its bytes.
    std::fs::write(dril.join("input.dat"), "bytes").unwrap();
    let present = dril.join("out.dat");
    std::os::unix::fs::symlink(dril.join("input.dat"), &present).unwrap();
    assert_eq!(alias_link_target(&present), None);
    let copied = d.join("store/out.dat");
    store_output(&present, &copied).unwrap();
    assert!(!std::fs::symlink_metadata(&copied)
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(std::fs::read_to_string(&copied).unwrap(), "bytes");
    std::fs::remove_dir_all(&d).ok();
}

/// THE OTHER HALF, AND WITHOUT IT THE FIRST ONE SHIPS A DANGLING LINK. The
/// stored object is itself a symlink naming a sibling that exists in the
/// BUILD directory, not beside the store object. A placement pointing at the
/// store object gives a link to a link to nothing.
#[test]
fn placement_carries_the_text_rather_than_the_store_path() {
    let d = dir("place");
    let store = d.join("store");
    std::fs::create_dir_all(&store).unwrap();
    let stored_alias = store.join("libfoo.so.1");
    std::os::unix::fs::symlink("libfoo.so.1.2.3", &stored_alias).unwrap();

    assert_eq!(
        placement_link_text(&stored_alias),
        PathBuf::from("libfoo.so.1.2.3"),
        "pointing at the store object would resolve the sibling inside \
         /nix/store, where it does not exist"
    );

    // An ordinary product is still linked AT its store path.
    let stored_file = store.join("libfoo.so.1.2.3");
    std::fs::write(&stored_file, b"ELF").unwrap();
    assert_eq!(placement_link_text(&stored_file), stored_file);
    std::fs::remove_dir_all(&d).ok();
}

/// THE ROUND TRIP, because the two halves are only correct together and each
/// passes its own test while the pair is broken. Store the alias, place both
/// outputs into a fresh build directory, and require the alias to resolve to
/// the library's content.
#[test]
fn the_alias_resolves_after_a_store_and_place_round_trip() {
    let d = dir("roundtrip");
    let build = d.join("build");
    let store = d.join("store");
    let out = d.join("out");
    for p in [&build, &store, &out] {
        std::fs::create_dir_all(p).unwrap();
    }

    // What the edge's command leaves behind.
    std::fs::write(build.join("libfoo.so.1.2.3"), b"ELF-LIBRARY").unwrap();
    std::os::unix::fs::symlink("libfoo.so.1.2.3", build.join("libfoo.so.1")).unwrap();

    // Store through the task binary's own step, not a re-statement of it:
    // the production call once reverted to a copy with this test green.
    for name in ["libfoo.so.1.2.3", "libfoo.so.1"] {
        store_output(&build.join(name), &store.join(name)).unwrap();
    }
    assert!(
        std::fs::symlink_metadata(store.join("libfoo.so.1"))
            .unwrap()
            .file_type()
            .is_symlink(),
        "the alias must reach the store as a link, or nothing downstream can \
         tell it from a product"
    );

    // Place, the way create_symlinks does.
    for name in ["libfoo.so.1.2.3", "libfoo.so.1"] {
        std::os::unix::fs::symlink(placement_link_text(&store.join(name)), out.join(name)).unwrap();
    }

    assert_eq!(
        std::fs::read(out.join("libfoo.so.1")).unwrap(),
        b"ELF-LIBRARY",
        "the placed alias must resolve to the library's content"
    );
    assert!(
        std::fs::symlink_metadata(out.join("libfoo.so.1"))
            .unwrap()
            .file_type()
            .is_symlink(),
        "and must still BE a link, which is what makes CMake's install \
         rewrite skip it instead of shipping a build-tree RPATH"
    );
    // Not a copy: three real files of identical size is the signature this
    // whole change exists to prevent.
    let placed = std::fs::read_link(out.join("libfoo.so.1")).unwrap();
    assert_eq!(placed, Path::new("libfoo.so.1.2.3"));

    std::fs::remove_dir_all(&d).ok();
}

/// THE REGRESSION THE ALIAS FIX SHIPPED, and it is a class rather than a case.
///
/// Every declared output of an edge becomes its OWN store object, so an alias
/// stored as its link text is DANGLING when read in the store: the sibling it
/// names lives in a different store path. That is the correct state - the link
/// resolves once both are placed in a build directory - but `create_symlinks`
/// guarded its placement with `exists()`, which FOLLOWS the link and therefore
/// answers no about exactly the object the fix stores.
///
/// The producing package never sees it. brotli's own alias is consumed by
/// nothing within brotli, so brotli builds and the round-trip test passes;
/// the failure needs a CONSUMER that takes the alias as an input. In a live
/// round this took out fmt, gtest, json-c, lz4, snappy and libbrotlicommon
/// itself - the fix written for brotli made brotli's alias unusable
/// downstream.
///
/// The sibling is placed beside it because the driver expands an edge's
/// co-outputs into any consumer's inputs (`task.rs`, `co_outputs`), so the
/// recreated text resolves where the task runs.
#[test]
fn a_consumer_may_take_a_dangling_alias_as_an_input() {
    let d = std::env::temp_dir().join(format!("nn-alias-consumer-{}", std::process::id()));
    let store = d.join("store-libfoo.so");
    std::fs::create_dir_all(&store).unwrap();

    // The alias output exactly as it lands in the store: one entry, a
    // relative link to a sibling that is NOT in this store path.
    std::os::unix::fs::symlink("libfoo.so.1.2.3", store.join("libfoo.so")).unwrap();
    let alias = store.join("libfoo.so");

    assert!(
        !alias.exists(),
        "the guard's own predicate: exists() follows the link and says no"
    );
    assert!(
        std::fs::symlink_metadata(&alias).is_ok(),
        "while the LINK is plainly there, which is what the guard means to ask"
    );

    // What placement then produces, given the co-output is present.
    let out = d.join("build");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("libfoo.so.1.2.3"), b"ELF-LIBRARY").unwrap();
    std::os::unix::fs::symlink(placement_link_text(&alias), out.join("libfoo.so")).unwrap();

    assert_eq!(
        std::fs::read(out.join("libfoo.so")).unwrap(),
        b"ELF-LIBRARY",
        "placed beside its co-output, the alias resolves"
    );

    std::fs::remove_dir_all(&d).ok();
}

/// THE PLACEMENT ITSELF, CALLED, which every test above this line avoids.
///
/// Three defects have now been fixed inside `create_symlinks` and not one of
/// them was covered by a test that RUNS it: the guard that refused a dangling
/// alias, and the duplicate check that called an alias a conflict with itself.
/// Both passed every predicate test in this file while the function was
/// broken. A predicate test states what a rule answers; only a test that
/// calls the function states that anything asks it.
///
/// The shape is gtest's, from a live round: an edge declares the versioned
/// library and its unversioned alias, the driver's co-output expansion hands a
/// consumer BOTH, and the alias is then placed by two routes - once as its
/// recreated link text and once as its own store object.
#[test]
fn placing_one_alias_by_two_routes_is_a_duplicate_not_a_conflict() {
    use harmonia_store_path::StoreDir;
    use nix_ninja_task::derived_file::{create_symlinks, DerivedFile};

    let d = dir("wiring");
    let store_root = d.join("store");
    let build = d.join("build");
    std::fs::create_dir_all(&build).unwrap();

    // Two store objects, as an edge's two declared outputs really land.
    let h_lib = "1aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let h_alias = "1bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    let lib = store_root.join(format!("{h_lib}-ninja-build-lib-libgtest_main.so.1.17.0"));
    let alias = store_root.join(format!("{h_alias}-ninja-build-lib-libgtest_main.so"));
    std::fs::create_dir_all(lib.join("lib")).unwrap();
    std::fs::create_dir_all(alias.join("lib")).unwrap();
    std::fs::write(lib.join("lib/libgtest_main.so.1.17.0"), b"ELF-LIBRARY").unwrap();
    // The alias output: a relative link to a sibling in ANOTHER store object.
    std::os::unix::fs::symlink(
        "libgtest_main.so.1.17.0",
        alias.join("lib/libgtest_main.so"),
    )
    .unwrap();

    let store_dir = StoreDir::new(&store_root).unwrap();
    let enc = |h: &str, name: &str, rel: &str| {
        let sp = format!("{}/{h}-{name}", store_root.display());
        DerivedFile::from_encoded(&store_dir, &format!("{sp}:{rel}:{rel}")).unwrap()
    };
    let inputs = vec![
        enc(
            h_lib,
            "ninja-build-lib-libgtest_main.so.1.17.0",
            "lib/libgtest_main.so.1.17.0",
        ),
        enc(
            h_alias,
            "ninja-build-lib-libgtest_main.so",
            "lib/libgtest_main.so",
        ),
        // The SAME alias again, which is what the co-output expansion
        // produces and what aborted the round.
        enc(
            h_alias,
            "ninja-build-lib-libgtest_main.so",
            "lib/libgtest_main.so",
        ),
    ];

    create_symlinks(&build, &store_dir, &inputs, false)
        .expect("one alias reaching the placer twice is a duplicate, not two claimants");

    assert_eq!(
        std::fs::read(build.join("lib/libgtest_main.so")).unwrap(),
        b"ELF-LIBRARY",
        "and the placed alias resolves through to the library"
    );

    std::fs::remove_dir_all(&d).ok();
}

/// `overwrite = true` IS A SECOND CALLER AND NOTHING EXERCISED IT.
///
/// The driver's local placement passes `overwrite=true`; the task binary
/// passes false into a fresh sandbox. Only the second was covered, and the
/// defect lived in the first: the branch asked `dest_path.exists()`, which
/// FOLLOWS the link, so a stale placement that dangles was skipped instead of
/// replaced and then reported as a conflict with the input replacing it.
///
/// The shape is an ordinary version bump: the alias text moves from
/// `libfoo.so.1.2.3` to `libfoo.so.1.2.4` and the old sibling is gone.
#[test]
fn a_stale_dangling_placement_is_replaced_rather_than_refused() {
    use harmonia_store_path::StoreDir;
    use nix_ninja_task::derived_file::{create_symlinks, DerivedFile};

    let d = dir("overwrite");
    let store_root = d.join("store");
    let build = d.join("build");
    std::fs::create_dir_all(&build).unwrap();

    let h = "1ccccccccccccccccccccccccccccccc";
    let alias = store_root.join(format!("{h}-ninja-build-libfoo.so"));
    std::fs::create_dir_all(&alias).unwrap();
    std::os::unix::fs::symlink("libfoo.so.1.2.4", alias.join("libfoo.so")).unwrap();

    // What the previous run left: the OLD text, whose sibling is gone.
    std::os::unix::fs::symlink("libfoo.so.1.2.3", build.join("libfoo.so")).unwrap();
    assert!(
        !build.join("libfoo.so").exists(),
        "the stale placement dangles, which is what made the branch skip it"
    );
    std::fs::write(build.join("libfoo.so.1.2.4"), b"NEW-LIBRARY").unwrap();

    let store_dir = StoreDir::new(&store_root).unwrap();
    let df = DerivedFile::from_encoded(
        &store_dir,
        &format!(
            "{}/{h}-ninja-build-libfoo.so:libfoo.so:libfoo.so",
            store_root.display()
        ),
    )
    .unwrap();

    create_symlinks(&build, &store_dir, &[df], true)
        .expect("a stale dangling placement must be replaced, not called a conflict");

    assert_eq!(
        std::fs::read(build.join("libfoo.so")).unwrap(),
        b"NEW-LIBRARY",
        "and the replacement must point at the new sibling"
    );
    std::fs::remove_dir_all(&d).ok();
}

/// THE NEGATIVE CASE THE WIDENING NEEDS, absent until an audit asked for it.
///
/// Reading one alias arriving twice as a duplicate is only safe if two
/// GENUINELY different objects still abort. Without this, a mutation widening
/// the comparison to "any symlink source is a duplicate" passes every other
/// test in this file, and the result is a silently wrong build rather than a
/// failed one.
#[test]
fn two_different_aliases_on_one_build_path_still_abort() {
    use harmonia_store_path::StoreDir;
    use nix_ninja_task::derived_file::{create_symlinks, DerivedFile};

    let d = dir("conflict");
    let store_root = d.join("store");
    let build = d.join("build");
    std::fs::create_dir_all(&build).unwrap();

    let (h1, h2) = (
        "1ddddddddddddddddddddddddddddddd",
        "1fffffffffffffffffffffffffffffff",
    );
    for (h, target) in [(h1, "libfoo.so.1"), (h2, "libfoo.so.2")] {
        let p = store_root.join(format!("{h}-ninja-build-libfoo.so"));
        std::fs::create_dir_all(&p).unwrap();
        std::os::unix::fs::symlink(target, p.join("libfoo.so")).unwrap();
    }

    let store_dir = StoreDir::new(&store_root).unwrap();
    let enc = |h: &str| {
        DerivedFile::from_encoded(
            &store_dir,
            &format!(
                "{}/{h}-ninja-build-libfoo.so:libfoo.so:libfoo.so",
                store_root.display()
            ),
        )
        .unwrap()
    };

    let err = create_symlinks(&build, &store_dir, &[enc(h1), enc(h2)], false)
        .expect_err("two different aliases claiming one build path is a real conflict");
    assert!(
        err.to_string().contains("claim one build path"),
        "and it must abort with the conflict message, not something else: {err}"
    );
    std::fs::remove_dir_all(&d).ok();
}

/// A TREE CO-OUTPUT REACHING THE OUTER BUILD DIRECTORY IS ADDITIVE.
///
/// Target resolution expands an edge's co-outputs, and one of the two
/// populations recorded in that map is the synthetic id of a DIRECTORY
/// output (a Qt `_autogen` tree, the syncqt include tree). A tree already
/// reached the outer build directory under `NIX_NINJA_MATERIALIZE_ALL`,
/// which hands every built file to the placement - `create_symlinks`'s
/// EISDIR case was measured there. What is new is that a PLAIN TARGET
/// reaches one, so the path no longer sits behind an environment variable
/// and lands on a directory holding cmake's configure-time content.
///
/// What must hold there is that the placement adds and never replaces: a
/// file the build tree already has is the authority, and the tree carries a
/// copy of every forwarding header. `link_tree` skips an existing entry and
/// has no abort path, so a directory input cannot produce the conflict a
/// file input can - asserted here rather than read, because the overwrite
/// guard three lines above it excludes directories for a different reason.
#[test]
fn a_tree_placed_over_a_populated_build_dir_adds_without_replacing() {
    use harmonia_store_path::StoreDir;
    use nix_ninja_task::derived_file::{create_symlinks, DerivedFile};

    let d = dir("tree-outer");
    let store_root = d.join("store");
    let build = d.join("build");
    let hash = "1ccccccccccccccccccccccccccccccc";

    let tree = store_root.join(format!("{hash}-ninja-build-gen"));
    std::fs::create_dir_all(tree.join("gen")).unwrap();
    std::fs::write(tree.join("gen/kept.h"), b"from the store").unwrap();
    std::fs::write(tree.join("gen/new.h"), b"from the store").unwrap();

    // The build tree's own copy, which must survive.
    std::fs::create_dir_all(build.join("gen")).unwrap();
    std::fs::write(build.join("gen/kept.h"), b"from the build tree").unwrap();

    let store_dir = StoreDir::new(&store_root).unwrap();
    let df = DerivedFile::from_encoded(
        &store_dir,
        &format!("{}/{hash}-ninja-build-gen:gen:gen", store_root.display()),
    )
    .unwrap();

    create_symlinks(&build, &store_dir, &[df], true)
        .expect("a directory co-output places file by file rather than aborting");

    assert_eq!(
        std::fs::read(build.join("gen/kept.h")).unwrap(),
        b"from the build tree",
        "an entry the build tree already holds is the authority"
    );
    assert!(
        build.join("gen/new.h").exists(),
        "and the entries it does not hold are placed"
    );
    std::fs::remove_dir_all(&d).ok();
}

/// THE ALIAS ARRIVED AND ITS TARGET DID NOT. openfec's `all` names the
/// unversioned alias phony, so placement received `libopenfec.so` and
/// `libopenfec.so.1` as link text and never the library they name, which no
/// target requested; the installer copied through a dangling link
/// (configuration B, 2026-09-04). The placement step asks each placed link
/// for its target and pulls that output in, one link per round.
#[test]
fn a_placed_link_pulls_in_the_output_it_names() {
    use harmonia_store_path::StoreDir;
    use nix_ninja::derived::DerivedFile;
    use nix_ninja::local::link_targets_to_place;
    use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};

    let d = dir("linktarget");
    let store_root = d.join("store");
    let store_dir = StoreDir::new(&store_root).unwrap();
    let enc = |h: &str, name: &str, rel: &str| {
        let sp = format!("{}/{h}-{name}", store_root.display());
        DerivedFile::from_encoded(&store_dir, &format!("{sp}:{rel}:{rel}")).unwrap()
    };
    let h_alias = "1aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let h_lib = "1bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    let alias_obj = store_root.join(format!("{h_alias}-ninja-build-libopenfec.so.1"));
    std::fs::create_dir_all(alias_obj.join("bin/Release")).unwrap();
    std::os::unix::fs::symlink(
        "libopenfec.so.1.4.2",
        alias_obj.join("bin/Release/libopenfec.so.1"),
    )
    .unwrap();
    let alias = enc(
        h_alias,
        "ninja-build-libopenfec.so.1",
        "bin/Release/libopenfec.so.1",
    );
    let lib = enc(
        h_lib,
        "ninja-build-libopenfec.so.1.4.2",
        "bin/Release/libopenfec.so.1.4.2",
    );

    let all: HashMap<_, _> = [(lib.build_path.clone(), lib.clone())]
        .into_iter()
        .collect();
    let have: HashSet<_> = [alias.build_path.clone()].into_iter().collect();
    let extra = link_targets_to_place(std::slice::from_ref(&alias), &store_dir, &all, &have);
    assert_eq!(extra.len(), 1, "the library the alias names is pulled in");
    assert_eq!(extra[0].build_path, lib.build_path);

    // Already in the placement set: nothing to add.
    let have_both: HashSet<_> = [alias.build_path.clone(), lib.build_path.clone()]
        .into_iter()
        .collect();
    assert!(
        link_targets_to_place(std::slice::from_ref(&alias), &store_dir, &all, &have_both)
            .is_empty()
    );

    // A link that leaves its directory is not an alias and is left alone.
    let h_climb = "1ccccccccccccccccccccccccccccccc";
    let climb_obj = store_root.join(format!("{h_climb}-ninja-build-x"));
    std::fs::create_dir_all(climb_obj.join("bin")).unwrap();
    std::os::unix::fs::symlink("../lib/libopenfec.so.1.4.2", climb_obj.join("bin/x")).unwrap();
    let climb = enc(h_climb, "ninja-build-x", "bin/x");
    assert!(link_targets_to_place(&[climb], &store_dir, &all, &have).is_empty());

    std::fs::remove_dir_all(&d).ok();
}

/// A HEADER ALIAS, WHICH THE COPY RULE WOULD OTHERWISE DESTROY.
///
/// Headers are placed as COPIES rather than links, because under
/// `#pragma GCC system_header` a header reached by a directory search is
/// recorded at its resolved path and its own quoted includes then resolve
/// from the store directory holding that one file (glslang's SymbolTable.h
/// reaching `../Include/Common.h`).
///
/// That rule and this file's subject collide on one input. An alias output is
/// a symlink carrying link TEXT for a sibling in another store object, so it
/// is dangling in its own store path BY DESIGN, and `fs::copy` on it is
/// ENOENT. Every extension the copy rule covered before headers was a script,
/// and no build system makes an alias out of one; syncqt's forwarding headers
/// are exactly that shape, so the exclusion became load bearing the moment
/// `.h` joined the list.
///
/// Reverting the `is_symlink` guard fails this test with the copy's own
/// ENOENT rather than with a wrong placement, which is the failure a package
/// would see.
#[test]
fn a_header_alias_is_placed_as_text_and_not_copied() {
    use harmonia_store_path::StoreDir;
    use nix_ninja_task::derived_file::{create_symlinks, DerivedFile};

    let d = dir("header-alias");
    let store_root = d.join("store");
    let build = d.join("build");
    std::fs::create_dir_all(&build).unwrap();

    let h_real = "1ccccccccccccccccccccccccccccccc";
    let h_alias = "1ddddddddddddddddddddddddddddddd";
    let real = store_root.join(format!("{h_real}-ninja-build-include-qtsvgversion.h"));
    let alias = store_root.join(format!("{h_alias}-ninja-build-include-QtSvgVersion"));
    std::fs::create_dir_all(real.join("include")).unwrap();
    std::fs::create_dir_all(alias.join("include")).unwrap();
    std::fs::write(real.join("include/qtsvgversion.h"), b"#define V 1\n").unwrap();
    std::os::unix::fs::symlink("qtsvgversion.h", alias.join("include/QtSvgVersion.h")).unwrap();

    let store_dir = StoreDir::new(&store_root).unwrap();
    let enc = |h: &str, name: &str, rel: &str| {
        let sp = format!("{}/{h}-{name}", store_root.display());
        DerivedFile::from_encoded(&store_dir, &format!("{sp}:{rel}:{rel}")).unwrap()
    };
    let inputs = vec![
        enc(
            h_real,
            "ninja-build-include-qtsvgversion.h",
            "include/qtsvgversion.h",
        ),
        enc(
            h_alias,
            "ninja-build-include-QtSvgVersion",
            "include/QtSvgVersion.h",
        ),
    ];

    create_symlinks(&build, &store_dir, &inputs, false)
        .expect("a header alias is link text, and copying it is ENOENT on a dangling source");

    assert!(
        build.join("include/QtSvgVersion.h").is_symlink(),
        "the alias stays a link: copying it would lose the forwarding relationship"
    );
    assert_eq!(
        std::fs::read(build.join("include/QtSvgVersion.h")).unwrap(),
        b"#define V 1\n",
        "and it resolves to its co-output beside it"
    );

    // The ordinary header, the case the copy rule exists for, is a real file.
    assert!(
        !build.join("include/qtsvgversion.h").is_symlink(),
        "a plain header is COPIED, so a searched includer keeps its build-tree \
         directory and finds its own siblings"
    );

    std::fs::remove_dir_all(&d).ok();
}

/// THE COLLISION MESSAGE STATES WHAT IT MEASURED, NOT WHAT IT ASSUMED.
///
/// It used to assert the two claimants were DIFFERENT without opening either.
/// In both witnessed instances (dav1d's `vcs_version.h`, dtc's
/// `version_gen.h`) they held identical bytes, and a reader took the sentence
/// for a measurement and drew a class distinction from it that does not
/// exist. The wrong belief survived because the remedy is the same either
/// way, so nothing downstream could contradict it.
///
/// Both verdicts are asserted here. Checking only the identical case would
/// pass against a message that says "identical" unconditionally.
#[test]
fn the_collision_message_reports_whether_the_claimants_agree() {
    use harmonia_store_path::StoreDir;
    use nix_ninja_task::derived_file::{create_symlinks, DerivedFile};

    let run = |tag: &str, bytes_b: &[u8]| -> String {
        let d = dir(tag);
        let store_root = d.join("store");
        let build = d.join("build");
        std::fs::create_dir_all(build.join("include")).unwrap();

        let h_a = "1fffffffffffffffffffffffffffffff";
        let h_b = "1fffffffffffffffffffffffffffffff";
        for (h, n) in [(h_a, "a"), (h_b, "b")] {
            std::fs::create_dir_all(store_root.join(format!("{h}-ninja-build-{n}/include")))
                .unwrap();
        }
        std::fs::write(
            store_root.join(format!("{h_a}-ninja-build-a/include/version_gen.h")),
            b"#define V \"1\"\n",
        )
        .unwrap();
        std::fs::write(
            store_root.join(format!("{h_b}-ninja-build-b/include/version_gen.h")),
            bytes_b,
        )
        .unwrap();

        // A placement already standing, as the first claimant leaves it.
        std::os::unix::fs::symlink(
            store_root.join(format!("{h_a}-ninja-build-a/include/version_gen.h")),
            build.join("include/version_gen.h"),
        )
        .unwrap();

        let store_dir = StoreDir::new(&store_root).unwrap();
        let sp = format!("{}/{h_b}-ninja-build-b", store_root.display());
        let input = DerivedFile::from_encoded(
            &store_dir,
            &format!("{sp}:include/version_gen.h:include/version_gen.h"),
        )
        .unwrap();

        let err = create_symlinks(&build, &store_dir, &[input], false)
            .expect_err("a second claimant on one build path aborts");
        std::fs::remove_dir_all(&d).ok();
        err.to_string()
    };

    let same = run("collide-same", b"#define V \"1\"\n");
    assert!(
        same.contains("IDENTICAL bytes"),
        "byte-identical claimants are one content under two names: {same}"
    );

    let diff = run("collide-diff", b"#define V \"2\"\n");
    assert!(
        diff.contains("DIFFERENT bytes"),
        "and a genuine disagreement must still say so: {diff}"
    );
}

/// THE COPY RULE AND THE DRIVER'S FILTER ARE ONE PREDICATE, and this pins the
/// spelling that showed they were not. With the rule listing four suffixes a
/// declared `.inl` was placed as a link, and under a precompiled header its
/// own quoted sibling then resolved from the store directory holding that one
/// file, so the compile failed while the same chain in `.h` built. Measured on
/// configuration B: at the revision before the fix every suffix failed, and
/// after it `.h` built while `.inl`, `.inc`, `.ipp` and `.tcc` still failed.
#[test]
fn every_header_spelling_is_placed_as_a_copy() {
    use harmonia_store_path::StoreDir;
    use nix_ninja_task::derived_file::{create_symlinks, header_like, DerivedFile};

    let d = dir("header-suffixes");
    let store_root = d.join("store");
    let build = d.join("build");
    std::fs::create_dir_all(&build).unwrap();

    let store_dir = StoreDir::new(&store_root).unwrap();
    let mut inputs = Vec::new();
    let spellings = [
        "h", "H", "hh", "hp", "hpp", "hxx", "h++", "inc", "ipp", "inl", "tcc",
    ];
    for (i, ext) in spellings.iter().enumerate() {
        let hash = format!("{:0>32}", format!("{i}aaaaaaaa"));
        let name = format!("ninja-build-include-sib.{ext}");
        let sp = store_root.join(format!("{hash}-{name}"));
        std::fs::create_dir_all(sp.join("include")).unwrap();
        std::fs::write(sp.join(format!("include/sib.{ext}")), b"#include \"n.h\"\n").unwrap();
        let rel = format!("include/sib.{ext}");
        inputs.push(
            DerivedFile::from_encoded(
                &store_dir,
                &format!("{}/{hash}-{name}:{rel}:{rel}", store_root.display()),
            )
            .unwrap(),
        );
    }

    create_symlinks(&build, &store_dir, &inputs, false).expect("headers place as copies");

    for ext in spellings {
        let placed = build.join(format!("include/sib.{ext}"));
        assert!(
            header_like(std::path::Path::new(&format!("x.{ext}"))),
            ".{ext} must be header-shaped to the shared predicate"
        );
        assert!(
            !placed.is_symlink(),
            ".{ext} was placed as a link, so its quoted siblings resolve from \
             the store directory holding that one file"
        );
        assert!(placed.is_file(), ".{ext} was not placed at all");
    }
}

/// TWO ROUTES TO ONE HEADER, NOW THAT A HEADER IS A COPY. The duplicate
/// check asks `dest_path.is_symlink()`, which was true of every placement
/// when it was written and is false of a header since the copy rule landed.
/// qtsvg measured the two-route shape on `.cmake` files: one file discovered
/// relative to the build dir and again through a `../` climb that resolves
/// back to it, same store path, same destination. A store file is 0444, so
/// the second placement copies onto a read-only regular file.
#[test]
fn one_header_reached_by_two_routes_is_a_duplicate_not_a_failure() {
    use harmonia_store_path::StoreDir;
    use nix_ninja_task::derived_file::{create_symlinks, DerivedFile};

    let d = dir("header-two-routes");
    let store_root = d.join("store");
    let build = d.join("build");
    std::fs::create_dir_all(build.join("sub")).unwrap();

    let hash = "1fffffffffffffffffffffffffffffff";
    let name = "ninja-build-include-two.h";
    let sp = store_root.join(format!("{hash}-{name}"));
    std::fs::create_dir_all(sp.join("include")).unwrap();
    std::fs::write(sp.join("include/two.h"), b"#define TWO 2\n").unwrap();
    let mut perms = std::fs::metadata(sp.join("include/two.h"))
        .unwrap()
        .permissions();
    perms.set_readonly(true);
    std::fs::set_permissions(sp.join("include/two.h"), perms).unwrap();

    let store_dir = StoreDir::new(&store_root).unwrap();
    let enc = |rel: &str| {
        DerivedFile::from_encoded(
            &store_dir,
            &format!("{}/{hash}-{name}:{rel}:include/two.h", store_root.display()),
        )
        .unwrap()
    };
    // The same file, spelled twice: directly, and through a climb that
    // resolves back to the same destination.
    let inputs = vec![enc("include/two.h"), enc("sub/../include/two.h")];

    create_symlinks(&build, &store_dir, &inputs, false)
        .expect("one file reached by two spellings is a duplicate, not a conflict");
    assert!(build.join("include/two.h").is_file());
}

/// A COPIED HEADER MUST BE WRITABLE. `fs::copy` carries the source mode and
/// every store file is 0444, so a later task that overwrites the placement
/// dies EACCES. `copy_tree` repairs this for directory inputs and the
/// per-file copy did not.
#[test]
fn a_copied_header_is_writable_at_its_destination() {
    use harmonia_store_path::StoreDir;
    use nix_ninja_task::derived_file::{create_symlinks, DerivedFile};

    let d = dir("header-mode");
    let store_root = d.join("store");
    let build = d.join("build");
    std::fs::create_dir_all(&build).unwrap();

    let hash = "1ggggggggggggggggggggggggggggggg";
    let name = "ninja-build-include-mode.h";
    let sp = store_root.join(format!("{hash}-{name}"));
    std::fs::create_dir_all(sp.join("include")).unwrap();
    let src = sp.join("include/mode.h");
    std::fs::write(&src, b"#define M 1\n").unwrap();
    let mut ro = std::fs::metadata(&src).unwrap().permissions();
    ro.set_readonly(true);
    std::fs::set_permissions(&src, ro).unwrap();

    let store_dir = StoreDir::new(&store_root).unwrap();
    let input = DerivedFile::from_encoded(
        &store_dir,
        &format!(
            "{}/{hash}-{name}:include/mode.h:include/mode.h",
            store_root.display()
        ),
    )
    .unwrap();

    create_symlinks(&build, &store_dir, &[input], false).unwrap();

    let placed = build.join("include/mode.h");
    assert!(
        !std::fs::metadata(&placed).unwrap().permissions().readonly(),
        "the placed header is read-only, so a task overwriting it dies EACCES"
    );
    std::fs::write(&placed, b"#define M 2\n").expect("a placed header must be writable");
}

/// A SHADER OR AN ICON IS PLACED AS A COPY, AND NOTHING ELSE JOINS WITH IT.
/// qsb resolves a shader's `#include` against the shader's resolved
/// directory and breeze-icons' tools read a linked icon as an alias, so each
/// suffix below failed or did nothing while placed as a link into the store.
/// The controls share no suffix with the arm and must still arrive as links:
/// `.qsb` is the shader's own output, `.svgx` and `.fragment` sit one
/// character off a member, `.png` is the other icon format.
#[test]
fn a_shader_or_an_icon_is_a_copy_and_its_neighbours_stay_links() {
    use harmonia_store_path::StoreDir;
    use nix_ninja_task::derived_file::{create_symlinks, DerivedFile};

    let d = dir("shader-icon-suffixes");
    let store_root = d.join("store");
    let build = d.join("build");
    std::fs::create_dir_all(&build).unwrap();

    let store_dir = StoreDir::new(&store_root).unwrap();
    let copied = [
        "vert", "tesc", "tese", "geom", "frag", "comp", "glsl", "glsllib", "svg", "svgz",
    ];
    let linked = ["qsb", "png", "svgx", "fragment", "c", "txt"];
    // The store's own mtime: rcc embeds what the placed file stats as.
    let store_mtime = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1);
    let mut inputs = Vec::new();
    for (i, ext) in copied.iter().chain(linked.iter()).enumerate() {
        let hash = format!("{:0>32}", format!("{i}aaaaaaaa"));
        let name = format!("ninja-build-res-x.{ext}");
        let sp = store_root.join(format!("{hash}-{name}"));
        std::fs::create_dir_all(sp.join("res")).unwrap();
        std::fs::write(sp.join(format!("res/x.{ext}")), b"x\n").unwrap();
        std::fs::File::options()
            .write(true)
            .open(sp.join(format!("res/x.{ext}")))
            .and_then(|f| f.set_modified(store_mtime))
            .unwrap();
        let rel = format!("res/x.{ext}");
        inputs.push(
            DerivedFile::from_encoded(
                &store_dir,
                &format!("{}/{hash}-{name}:{rel}:{rel}", store_root.display()),
            )
            .unwrap(),
        );
    }

    create_symlinks(&build, &store_dir, &inputs, false).expect("inputs place");

    for ext in copied {
        let placed = build.join(format!("res/x.{ext}"));
        assert!(
            !placed.is_symlink() && placed.is_file(),
            ".{ext} was placed as a link, so its consumer resolves it in the store"
        );
        assert_eq!(
            std::fs::metadata(&placed).unwrap().modified().unwrap(),
            store_mtime,
            ".{ext} was copied at the wall clock, so rcc embeds the placement time"
        );
    }
    for ext in linked {
        assert!(
            build.join(format!("res/x.{ext}")).is_symlink(),
            ".{ext} is not a member of the arm and must still be placed as a link"
        );
    }
}

/// plasma-workspace 6.8.4 links `lookandfeeltool` into its own `$out`, which
/// no task has: the link is stored as it is. A dangling target anywhere else
/// is an input the task was not given, and stays an error.
#[test]
fn a_link_into_an_absent_store_path_is_stored_as_it_is() {
    let d = dir("own-out");
    let (link, stored) = (d.join("lookandfeeltool"), d.join("stored"));
    let target = "/nix/store/hjbdq8s5j5dkn2a110sy8zlhfcs4lxsx-pkg/bin/tool";
    std::os::unix::fs::symlink(target, &link).unwrap();
    assert_eq!(alias_link_target(&link), Some(PathBuf::from(target)));
    store_output(&link, &stored).unwrap();
    assert_eq!(std::fs::read_link(&stored).unwrap(), PathBuf::from(target));

    let lost = d.join("lost");
    std::os::unix::fs::symlink("/build/source/gone", &lost).unwrap();
    assert_eq!(alias_link_target(&lost), None);
    assert!(store_output(&lost, &d.join("stored2")).is_err());
    std::fs::remove_dir_all(&d).ok();
}

/// A copied input keeps the store's execute bit and time and gains its owner's
/// write bit, whichever way its length has it copied, and the same input under
/// a second name for one place is a duplicate while another is a conflict.
#[test]
fn a_copied_input_is_writable_and_keeps_its_bytes_and_time() {
    use harmonia_store_path::StoreDir;
    use nix_ninja_task::derived_file::{create_symlinks, DerivedFile};
    use std::os::unix::fs::PermissionsExt as _;

    let d = dir("copied-input");
    let store_root = d.join("store");
    let build = d.join("build");
    std::fs::create_dir_all(&build).unwrap();
    std::fs::create_dir_all(&store_root).unwrap();
    let store_dir = StoreDir::new(&store_root).unwrap();
    let long: Vec<u8> = (0..600 * 1024u32).map(|i| (i % 251) as u8).collect();
    let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1);
    let store = |hash: char, bytes: &[u8], mode: u32, build_path: &str| {
        let path = store_root.join(format!("1{}-x", hash.to_string().repeat(31)));
        std::fs::write(&path, bytes).unwrap();
        let file = std::fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(old).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
        DerivedFile::from_encoded(&store_dir, &format!("{}:{build_path}:", path.display())).unwrap()
    };
    let inputs = [
        store('a', b"", 0o444, "include/empty.h"),
        store('b', &long, 0o444, "include/long.h"),
        store('c', b"#!/bin/sh\n", 0o555, "tool.py"),
    ];
    create_symlinks(&build, &store_dir, &inputs, false).unwrap();
    for (name, bytes, exec) in [
        ("include/empty.h", &b""[..], false),
        ("include/long.h", &long, false),
        ("tool.py", b"#!/bin/sh\n", true),
    ] {
        let path = build.join(name);
        let md = std::fs::symlink_metadata(&path).unwrap();
        assert!(md.is_file(), "{name} is a copy");
        assert_eq!(std::fs::read(&path).unwrap(), bytes, "{name}");
        assert_eq!(md.modified().unwrap(), old, "{name}");
        assert_ne!(md.permissions().mode() & 0o200, 0, "{name} is writable");
        assert_eq!(md.permissions().mode() & 0o100 != 0, exec, "{name}");
    }

    // The same content under another spelling of the same place.
    let again = store('d', &long, 0o444, "include/../include/long.h");
    create_symlinks(&build, &store_dir, [&again], false).expect("a duplicate");
    let other = store('0', b"other", 0o444, "include/long.h");
    let err = create_symlinks(&build, &store_dir, [&other], false).unwrap_err();
    assert!(err.to_string().contains("already a file"), "{err}");
    // Asked to replace, it does, and nothing being there is not an error.
    let new = store('f', b"new", 0o444, "include/new.h");
    create_symlinks(&build, &store_dir, [&other, &new], true).unwrap();
    assert_eq!(
        std::fs::read(build.join("include/long.h")).unwrap(),
        b"other"
    );
    std::fs::remove_dir_all(&d).ok();
}

/// A directory made once is not made again, by its own spelling or as the
/// parent of one that was.
#[test]
fn a_directory_is_made_once() {
    use nix_ninja_task::derived_file::Made;
    let d = dir("made");
    let mut made = Made::default();
    made.dir(&d.join("a/b/c")).unwrap();
    assert!(d.join("a/b/c").is_dir());
    std::fs::remove_dir_all(d.join("a")).unwrap();
    made.dir(&d.join("a/b")).unwrap();
    assert!(!d.join("a").exists(), "known, so not asked for again");
    made.dir(&d.join("a/x")).unwrap();
    assert!(d.join("a/x").is_dir());
    std::fs::write(d.join("file"), b"").unwrap();
    assert!(made.dir(&d.join("file/below")).is_err());
    std::fs::remove_dir_all(&d).ok();
}

/// A stored output has the bytes and the mode of what the command wrote, over
/// a target that is there already as over none.
#[test]
fn a_stored_output_keeps_its_mode() {
    use nix_ninja_task::derived_file::store_output;
    use std::os::unix::fs::PermissionsExt;

    let d = dir("mode");
    let long = vec![b'x'; 300 * 1024];
    for (bytes, name) in [(&b""[..], "none"), (b"one", "small"), (&long, "long")] {
        for mode in [0o644, 0o755, 0o444, 0o600, 0o666, 0o4755] {
            let from = d.join(format!("{name}-{mode:o}"));
            std::fs::write(&from, bytes).unwrap();
            let set = std::fs::set_permissions(&from, std::fs::Permissions::from_mode(mode));
            if set.is_err() && mode & 0o4000 != 0 {
                // A Nix build may not make a file setuid.
                continue;
            }
            set.unwrap();
            for there in [false, true] {
                let to = d.join(format!("{name}-{mode:o}-{there}"));
                if there {
                    std::fs::write(&to, "longer than what replaces it").unwrap();
                }
                store_output(&from, &to).unwrap();
                assert_eq!(std::fs::read(&to).unwrap(), bytes);
                let got = std::fs::metadata(&to).unwrap().permissions().mode() & 0o7777;
                assert_eq!(got, mode, "{name} {mode:o} {there}");
            }
        }
    }
}
