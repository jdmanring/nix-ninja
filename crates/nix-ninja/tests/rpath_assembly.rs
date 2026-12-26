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
    use nix_ninja_task::patchelf::copied_input_location;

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

    let inputs = [store.clone(), util.clone()];
    let at = |placed: &Path| {
        let placed = std::fs::canonicalize(placed).unwrap();
        copied_input_location(&build, &inputs, &store_dir, &placed)
    };
    assert_eq!(
        at(&build.join("src/libstore/libnixstore.so.2.36.0")),
        Some(store.absolute_path(&store_dir))
    );
    assert_eq!(at(&build.join("src/libutil/libnixutil.so.2.36.0")), None);
    // Another file of the copy's name is not the copy.
    let other = build.join("libnixstore.so.2.36.0");
    std::fs::write(&other, b"ELF").unwrap();
    assert_eq!(at(&other), None);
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
    use nix_ninja_task::patchelf::{copied_input_location, fix_rpaths};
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
        "-nostdlib".as_ref(),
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
        // No libc here or in libfoo: a compiler outside the store puts no
        // libc directory on the RPATH, and this test is about libfoo's.
        "-nostdlib".as_ref(),
        "-Wl,-e,main".as_ref(),
    ]);
    let out = DerivedFile::from_encoded(&store_dir, &format!("{sp}:{}:", app.display())).unwrap();

    fix_rpaths(&store_root, &[out], |placed| {
        copied_input_location(&build, std::slice::from_ref(&lib), &store_dir, placed)
    })
    .unwrap();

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

/// An install step copies step outputs into the installation, and each copy
/// still names the step outputs on its RPATH, so the installed program loads
/// its libraries from the steps and keeps them in its closure:
/// example-meson-install's `bin/main` named both library step outputs, 2 of
/// the 9 paths in its closure.
/// A library the installation contains must be found through `$ORIGIN` and
/// the step output's entry dropped; one it does not contain keeps its entry.
#[test]
fn an_installed_copy_finds_its_libraries_in_the_installation() {
    use nix_ninja_task::derived_file::materialize_store_links;
    use nix_ninja_task::patchelf::fix_installed_rpaths;
    use std::collections::HashSet;
    use std::process::Command;

    let d = std::env::temp_dir().join(format!("nn-rpath-install-{}", std::process::id()));
    std::fs::remove_dir_all(&d).ok();
    let store = d.join("store");
    let cc = |args: &[&std::ffi::OsStr]| {
        let st = Command::new("cc").args(args).status().expect("cc must run");
        assert!(st.success(), "cc {args:?}");
    };
    // Two step outputs: libfoo, which the installation will contain, and
    // libbar, which it will not.
    let foo = store.join("1ddddddddddddddddddddddddddddddd-ninja-build-libfoo.so");
    let bar = store.join("1eeeeeeeeeeeeeeeeeeeeeeeeeeeeeee-ninja-build-libbar.so");
    let app = store.join("1fffffffffffffffffffffffffffffff-ninja-build-app");
    for p in [&foo, &bar, &app] {
        std::fs::create_dir_all(p).unwrap();
    }
    std::fs::write(d.join("foo.c"), "int foo(void) { return 3; }\n").unwrap();
    std::fs::write(d.join("bar.c"), "int bar(void) { return 4; }\n").unwrap();
    std::fs::write(
        d.join("main.c"),
        "int foo(void); int bar(void);\nint main(void) { return foo() + bar(); }\n",
    )
    .unwrap();
    for (dir, src, name) in [(&foo, "foo.c", "libfoo.so"), (&bar, "bar.c", "libbar.so")] {
        cc(&[
            "-shared".as_ref(),
            "-fPIC".as_ref(),
            "-o".as_ref(),
            dir.join(name).as_os_str(),
            d.join(src).as_os_str(),
        ]);
    }
    let rpath = format!("-Wl,-rpath,{}:{}", foo.display(), bar.display());
    cc(&[
        "-o".as_ref(),
        app.join("app").as_os_str(),
        d.join("main.c").as_os_str(),
        "-L".as_ref(),
        foo.as_os_str(),
        "-L".as_ref(),
        bar.as_os_str(),
        "-lfoo".as_ref(),
        "-lbar".as_ref(),
        rpath.as_ref(),
    ]);

    // The installation as an install command leaves it: links into the
    // step outputs, libfoo under lib/ and the program under bin/.
    let out = d.join("out");
    std::fs::create_dir_all(out.join("bin")).unwrap();
    std::fs::create_dir_all(out.join("lib")).unwrap();
    std::os::unix::fs::symlink(app.join("app"), out.join("bin/app")).unwrap();
    std::os::unix::fs::symlink(foo.join("libfoo.so"), out.join("lib/libfoo.so")).unwrap();
    // Second copies: deeper, which no program outside their directory may
    // take, and one of them beside a program of its own.
    for dir in ["a/deep/er", "z/deep/er", "plugin"] {
        std::fs::create_dir_all(out.join(dir)).unwrap();
        std::fs::copy(foo.join("libfoo.so"), out.join(dir).join("libfoo.so")).unwrap();
    }
    std::fs::copy(app.join("app"), out.join("plugin/app")).unwrap();
    let store = std::fs::canonicalize(&store).unwrap();
    let out = std::fs::canonicalize(&out).unwrap();

    materialize_store_links(&store, &out).unwrap();
    // meson install leaves a regular-file copy, not a link: the same rule
    // must reach it.
    std::fs::copy(app.join("app"), out.join("bin/app-meson")).unwrap();
    let steps: HashSet<_> = [&foo, &bar, &app]
        .iter()
        .map(|p| p.file_name().unwrap().to_os_string())
        .collect();
    fix_installed_rpaths(&store, &out, &steps).unwrap();

    let rpath = |name: &str| {
        let printed = Command::new("patchelf")
            .arg("--print-rpath")
            .arg(out.join(name))
            .output()
            .expect("patchelf must run");
        String::from_utf8_lossy(&printed.stdout).trim().to_string()
    };
    let (got, meson) = (rpath("bin/app"), rpath("bin/app-meson"));
    let entries: Vec<&str> = got.split(':').collect();
    let plugin = rpath("plugin/app");
    std::fs::remove_dir_all(&d).ok();
    assert!(
        plugin.starts_with("$ORIGIN/.:"),
        "a program beside its own copy takes that one: {plugin}"
    );
    assert_eq!(
        got, meson,
        "a link copy and an installer's copy get one rule"
    );
    assert!(
        entries.contains(&"$ORIGIN/../lib"),
        "libfoo through the installation: {got}"
    );
    assert!(
        !entries.iter().any(|e| e.contains("ninja-build-libfoo")),
        "the step output libfoo came from must be dropped: {got}"
    );
    assert!(
        entries.iter().any(|e| e.contains("ninja-build-libbar")),
        "libbar is in no other place, so its entry stays: {got}"
    );
}

/// A file the loader finds libraries beside is placed as a copy whatever its
/// name and mode say: a prebuilt `addon.node` is stored without an execute
/// bit. One with no such search path stays a link, and so does an object.
#[test]
fn a_loaded_file_with_an_origin_search_path_is_copied_under_any_name() {
    use harmonia_store_path::StoreDir;
    use nix_ninja_task::derived_file::{create_symlinks, DerivedFile};
    use std::os::unix::fs::PermissionsExt;
    use std::process::Command;

    let d = std::env::temp_dir().join(format!("nn-origin-place-{}", std::process::id()));
    std::fs::remove_dir_all(&d).ok();
    let name = "1aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-prebuilt";
    let store = d.join("store");
    let object = store.join(name);
    let build = d.join("build");
    std::fs::create_dir_all(&object).unwrap();
    std::fs::create_dir_all(&build).unwrap();
    std::fs::write(d.join("a.c"), "int a(void) { return 3; }\n").unwrap();
    let files = [
        ("addon.node", "-Wl,-rpath,$ORIGIN/lib", 0o444, true),
        ("libx.so.1", "-Wl,-rpath,$ORIGIN/lib", 0o444, true),
        ("tool", "-Wl,-rpath,$ORIGIN/lib", 0o555, true),
        ("plain.node", "-Wl,-rpath,/nowhere", 0o444, false),
        ("a.o", "-Wl,-rpath,$ORIGIN/lib", 0o444, false),
    ];
    let mut inputs = Vec::new();
    for (file, rpath, mode, _) in files {
        let kind = if file == "a.o" { "-c" } else { "-shared" };
        let at = object.join(file);
        let st = Command::new("cc")
            .args([kind, "-fPIC", rpath, "-o"])
            .args([&at, &d.join("a.c")])
            .status()
            .expect("cc must run");
        assert!(st.success(), "{file}");
        std::fs::set_permissions(&at, std::fs::Permissions::from_mode(mode)).unwrap();
        inputs.push(format!("{}:{file}:{file}", object.display()));
    }
    let store_dir = StoreDir::new(&store).unwrap();
    let inputs: Vec<DerivedFile> = inputs
        .iter()
        .map(|i| DerivedFile::from_encoded(&store_dir, i).unwrap())
        .collect();
    create_symlinks(&build, &store_dir, &inputs, false).unwrap();
    for (file, _, _, copied) in files {
        assert_eq!(!build.join(file).is_symlink(), copied, "{file}");
    }
    std::fs::remove_dir_all(&d).ok();
}
