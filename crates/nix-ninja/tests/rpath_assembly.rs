//! The RPATH retention rule, pinned WHERE IT IS APPLIED.
//!
//! This file lives in `crates/nix-ninja` on purpose. `nix-ninja-task`'s `src`
//! fileset allowlist covers its own crate, so a test added there re-keys the
//! task binary and every per-TU output a consumer has already built. Reaching
//! the same `pub` function from here costs nothing.

use nix_ninja_task::patchelf::assemble_rpath;
use std::path::Path;

/// THE CASE TWO PACKAGES DIED ON, and the reason this file's central
/// assertion is the reverse of what it was.
///
/// CMake reserves space for its install-time RPATH rewrite by padding the
/// build-time RPATH with a run of EMPTY entries sized to the install value,
/// and `file(RPATH_CHANGE)` records the padding as part of `OLD_RPATH`. The
/// rewrite is in place, so the reservation IS the allocation. Dropping the
/// padding removed it, and openexr and libjpeg-turbo both failed to install
/// a library this code had rewritten.
///
/// It read as two unrelated symptoms - one install cannot find its record,
/// another says the replacement is too long - and they are one arithmetic
/// seen from either side. openexr reserved 78 bytes for a 77-byte value; the
/// filter left 31.
#[test]
fn cmake_padding_survives_assembly() {
    let current = vec![
        "/build/source/build/src/lib/Iex".to_string(),
        String::new(),
        String::new(),
        String::new(),
    ];
    let needed = vec!["/nix/store/aaaa-glibc/lib".to_string()];

    let got = assemble_rpath(&current, &needed).expect("a new dir was added, so Some");

    assert_eq!(
        got.iter().filter(|e| e.is_empty()).count(),
        3,
        "the padding is CMake's byte reservation for its own rewrite, and \
         removing it is what refuses the install: {got:?}"
    );
    // The recorded sequence must still be findable, which means the padding
    // stays CONTIGUOUS with the entry it pads and anything we add goes after.
    assert!(
        got.join(":")
            .starts_with("/build/source/build/src/lib/Iex:::"),
        "CMake matches OLD_RPATH as an entry sequence: {got:?}"
    );
    assert!(
        got.contains(&"/nix/store/aaaa-glibc/lib".to_string()),
        "the resolved library directory must be kept: {got:?}"
    );
}

/// `$ORIGIN` STAYS, AND THE ASSERTION HERE USED TO BE THE OPPOSITE. Its
/// reason was that the entry is relative to an output which moves into the
/// store, and that much is true: after the move it names a directory inside
/// our own output and usually resolves to nothing. What does not follow is
/// that removing it is safe. A stale relative entry inside our own output is
/// INERT, while the entry is CMake's record - it locates its old RPATH as an
/// entry sequence and refuses the install outright when it is gone, which is
/// how abseil-cpp failed on a library we had rewritten.
#[test]
fn origin_survives_assembly() {
    let current = vec!["$ORIGIN/../lib".to_string()];
    let needed = vec!["/nix/store/aaaa-glibc/lib".to_string()];
    let got = assemble_rpath(&current, &needed).unwrap();
    assert_eq!(
        got,
        vec![
            "$ORIGIN/../lib".to_string(),
            "/nix/store/aaaa-glibc/lib".to_string()
        ]
    );
}

/// WHAT THE RULE COSTS, asserted rather than left to be discovered. An empty
/// entry means the current directory, so a binary CMake never rewrites
/// carries a cwd library search into the store.
///
/// Accepted, because the alternative is a third predicate over this one
/// string and the previous two both shipped defects - and because the case is
/// loud: a binary keeping an empty entry also keeps the build-tree entry
/// beside it, which is what nixpkgs' forbidden-reference audit refuses by
/// name. A predicate that guessed wrong would fail silently instead.
#[test]
fn an_empty_entry_with_no_padding_role_survives_too() {
    let current = vec![String::new(), "/build/source/build/lib".to_string()];
    let needed = vec!["/nix/store/bbbb-zlib/lib".to_string()];
    let got = assemble_rpath(&current, &needed).unwrap();
    assert_eq!(
        got,
        vec![
            String::new(),
            "/build/source/build/lib".to_string(),
            "/nix/store/bbbb-zlib/lib".to_string()
        ],
        "nothing here can tell CMake's padding from a build's own empty entry"
    );
}

#[test]
fn nothing_new_means_leave_the_binary_alone() {
    // Not merely "empty result": returning Some here would rewrite a binary
    // that needed no rewrite, and every rewrite is a chance to get it wrong.
    let current = vec!["/nix/store/aaaa-glibc/lib".to_string()];
    let needed = vec!["/nix/store/aaaa-glibc/lib".to_string()];
    assert!(assemble_rpath(&current, &needed).is_none());
}

/// nix 2.36.0's `nix` binary: libnixstore carries an `$ORIGIN`-relative
/// RUNPATH, so the task places it as a COPY, and a NEEDED entry resolving
/// to the copy canonicalizes into the build dir. The copy must map back to
/// its store object; a symlinked input (libnixutil) needs no entry.
#[test]
fn a_placed_copy_maps_to_its_store_object_and_a_link_does_not() {
    use harmonia_store_path::StoreDir;
    use nix_ninja_task::derived_file::DerivedFile;
    use nix_ninja_task::patchelf::copied_input_locations;

    let d = std::env::temp_dir().join(format!("nn-rpath-copy-{}", std::process::id()));
    std::fs::remove_dir_all(&d).ok();
    let store_root = d.join("store");
    let build = d.join("build");
    std::fs::create_dir_all(build.join("src/libstore")).unwrap();
    std::fs::create_dir_all(build.join("src/libutil")).unwrap();
    let store_dir = StoreDir::new(&store_root).unwrap();
    let enc = |h: &str, rel: &str| {
        let sp = format!("{}/{h}-ninja-build-x", store_root.display());
        std::fs::create_dir_all(Path::new(&sp).join(rel).parent().unwrap()).unwrap();
        std::fs::write(Path::new(&sp).join(rel), b"ELF").unwrap();
        DerivedFile::from_encoded(&store_dir, &format!("{sp}:{rel}:{rel}")).unwrap()
    };
    let store = enc(
        "1aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        "src/libstore/libnixstore.so.2.36.0",
    );
    let util = enc(
        "1bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
        "src/libutil/libnixutil.so.2.36.0",
    );
    // Placed as the task places them: the first copied, the second linked.
    std::fs::copy(
        store.absolute_path(&store_dir),
        build.join("src/libstore/libnixstore.so.2.36.0"),
    )
    .unwrap();
    std::os::unix::fs::symlink(
        util.absolute_path(&store_dir),
        build.join("src/libutil/libnixutil.so.2.36.0"),
    )
    .unwrap();

    let got = copied_input_locations(&build, &[store.clone(), util], &store_dir);
    let copy = std::fs::canonicalize(build.join("src/libstore/libnixstore.so.2.36.0")).unwrap();
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got.get(&copy), Some(&store.absolute_path(&store_dir)));
    std::fs::remove_dir_all(&d).ok();
}

/// The same case at the call site: a program linked against a library the
/// task placed as a COPY must come out of `fix_rpaths` with the copy's
/// store directory on its RPATH. Without the map the NEEDED entry resolves
/// to the copy, its directory is already on the RPATH, and nothing is added:
/// the program then loads from a build directory that does not exist at run
/// time. Needs `cc` and `patchelf`, as the task itself does.
#[test]
fn fix_rpaths_points_a_copied_library_at_its_store_directory() {
    use harmonia_store_path::StoreDir;
    use nix_ninja_task::derived_file::DerivedFile;
    use nix_ninja_task::patchelf::{copied_input_locations, fix_rpaths};
    use std::process::Command;

    let d = std::env::temp_dir().join(format!("nn-rpath-fix-{}", std::process::id()));
    std::fs::remove_dir_all(&d).ok();
    let store_root = d.join("store");
    let build = d.join("build");
    std::fs::create_dir_all(build.join("lib")).unwrap();
    let store_dir = StoreDir::new(&store_root).unwrap();
    let cc = |args: &[&std::ffi::OsStr]| {
        let st = Command::new("cc").args(args).status().expect("cc must run");
        assert!(st.success(), "cc {args:?}");
    };

    std::fs::write(d.join("foo.c"), "int foo(void) { return 7; }\n").unwrap();
    std::fs::write(
        d.join("main.c"),
        "int foo(void);\nint main(void) { return foo(); }\n",
    )
    .unwrap();
    let sp = format!(
        "{}/1ccccccccccccccccccccccccccccccc-ninja-build-x",
        store_root.display()
    );
    std::fs::create_dir_all(Path::new(&sp).join("lib")).unwrap();
    let store_lib = Path::new(&sp).join("lib/libfoo.so");
    cc(&[
        "-shared".as_ref(),
        "-fPIC".as_ref(),
        "-o".as_ref(),
        store_lib.as_os_str(),
        d.join("foo.c").as_os_str(),
    ]);
    // Placed as a copy, as an `$ORIGIN`-carrying library is.
    std::fs::copy(&store_lib, build.join("lib/libfoo.so")).unwrap();
    let lib = DerivedFile::from_encoded(&store_dir, &format!("{sp}:lib/libfoo.so:lib/libfoo.so"))
        .unwrap();

    let app = build.join("app");
    let rpath = format!("-Wl,-rpath,{}", build.join("lib").display());
    cc(&[
        "-o".as_ref(),
        app.as_os_str(),
        d.join("main.c").as_os_str(),
        "-L".as_ref(),
        build.join("lib").as_os_str(),
        "-lfoo".as_ref(),
        rpath.as_ref(),
    ]);
    let out = DerivedFile::from_encoded(&store_dir, &format!("{sp}:{}:", app.display())).unwrap();

    let copied = copied_input_locations(&build, &[lib], &store_dir);
    fix_rpaths(&store_root, &[out], &copied).unwrap();

    let printed = Command::new("patchelf")
        .arg("--print-rpath")
        .arg(&app)
        .output()
        .expect("patchelf must run");
    let got = String::from_utf8_lossy(&printed.stdout).trim().to_string();
    std::fs::remove_dir_all(&d).ok();
    assert!(
        got.split(':').any(|e| e == format!("{sp}/lib")),
        "the copy's store directory must be on the RPATH: {got}"
    );
}
