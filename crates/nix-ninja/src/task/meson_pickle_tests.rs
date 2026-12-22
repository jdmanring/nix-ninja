use super::*;

/// A meson `ExecutableSerialisation` pickle in the opcode sequence of
/// task `r1y3wwf7`'s `.dat` (protocol 4, read with `pickletools`): the
/// object header, `cmd_args` as one APPENDS batch, then `env`, whose
/// tuples (`t`) end the walk. `body` is the batch's items, as opcodes.
fn pickle(body: &[u8]) -> Vec<u8> {
    pickle_keyed("cmd_args", body, true)
}

fn pickle_keyed(key: &str, body: &[u8], close: bool) -> Vec<u8> {
    let mut b = vec![0x80, 4, 0x95, 0, 0, 0, 0, 0, 0, 0, 0];
    for s in ["mesonbuild.utils.core", "ExecutableSerialisation"] {
        b.extend(string(s));
    }
    b.extend([0x93, 0x94, b')', 0x81, 0x94, b'}', 0x94, b'(']);
    b.extend(string(key));
    b.extend([b']', 0x94, b'(']);
    b.extend(body);
    if close {
        b.push(b'e');
    }
    b.extend(string("env"));
    b.extend([b'h', 0]);
    b.extend(string("EnvironmentVariables"));
    b.extend([0x93, 0x94, b')', 0x81, 0x94, b'}', 0x94, b'(']);
    b.extend(string("envvars"));
    b.extend([b']', 0x94, b'(', b'(']);
    b.extend(string("PKG_CONFIG_PATH"));
    b.extend(*b"Ntb.");
    b
}

fn string(s: &str) -> Vec<u8> {
    let mut b = vec![0x8c, u8::try_from(s.len()).unwrap()];
    b.extend(s.as_bytes());
    b.push(0x94);
    b
}

fn args(items: &[&str]) -> Vec<u8> {
    items.iter().flat_map(|s| string(s)).collect()
}

#[test]
fn the_scanner_argv_is_read_from_the_pickle() {
    // Memo 0-6 are the header, `cmd_args` and its list, so the first
    // argument is memo 7 and BINGET 7 repeats it, as a pickle does for
    // one string object named twice.
    let mut body = args(&["/b/tools/g-ir-scanner", "--cflags-begin"]);
    body.extend([b'h', 7]);
    let got = meson_pickle_cmd_args(&pickle(&body));
    assert_eq!(
        got.as_deref(),
        Some(
            &[
                "/b/tools/g-ir-scanner",
                "--cflags-begin",
                "/b/tools/g-ir-scanner"
            ]
            .map(String::from)[..]
        ),
        "{got:?}"
    );
}

/// NEGATIVE CONTROLS: a batch still open where the walk stopped, a list
/// holding a non-string, and a pickle with no `cmd_args` read nothing
/// rather than a partial or foreign list.
#[test]
fn an_unfinished_or_foreign_list_reads_nothing() {
    let ab = args(&["a", "b"]);
    assert!(meson_pickle_cmd_args(&pickle(&ab)).is_some());
    assert_eq!(
        meson_pickle_cmd_args(&pickle_keyed("cmd_args", &ab, false)),
        None
    );
    let mut body = args(&["a"]);
    body.push(b'N');
    assert_eq!(meson_pickle_cmd_args(&pickle(&body)), None);
    assert_eq!(
        meson_pickle_cmd_args(&pickle_keyed("cmd_argz", &ab, true)),
        None
    );
}

/// Task `7mkqmvhy`'s program, and the CONTROLS: an installed scanner, a
/// build-tree program not under `tools/`, a climb out of the build dir,
/// and a command with no scanner name nothing.
#[test]
fn an_in_tree_scanner_reads_its_build_trees_gdump() {
    let build = Path::new("/build/gobject-introspection-1.86.0/build");
    let argv = |s: &str| shell_words::split(s).unwrap();
    assert_eq!(
            in_tree_scanner_gdump(
                &argv("/build/gobject-introspection-1.86.0/build/tools/g-ir-scanner --quiet --output=tests/scanner/Utility-1.0.gir"),
                build
            ),
            Some(PathBuf::from("giscanner/gdump.c"))
        );
    assert_eq!(
        in_tree_scanner_gdump(&argv("python3 sub/tools/g-ir-scanner x.c"), build),
        Some(PathBuf::from("sub/giscanner/gdump.c"))
    );
    for cmd in [
        "/nix/store/8xflmr65-gobject-introspection-1.86.0-dev/bin/g-ir-scanner x.c",
        "/build/gobject-introspection-1.86.0/build/bin/g-ir-scanner x.c",
        "../tools/g-ir-scanner x.c",
        "/build/gobject-introspection-1.86.0/build/tools/g-ir-compiler x.gir",
    ] {
        assert_eq!(in_tree_scanner_gdump(&argv(cmd), build), None, "{cmd}");
    }
}

/// librsvg's pickled `cargo_wrapper.py` is a cargo build, and so is one meson
/// spells after `--`. The same wrapper running `cargo test`, a build with no
/// cargo, and an unreadable pickle are not.
#[test]
fn a_cargo_build_behind_mesons_exe_wrapper_is_seen() {
    let d = std::env::temp_dir().join(format!("nn-cargo-pickle-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    let dat = d.join(format!("meson_exe_cargo_wrapper.py_{}.dat", "0".repeat(40)));
    let cmdline = format!("/s/meson --internal exe --unpickle {}", dat.display());
    let seen = |words: &[&str]| {
        fs::write(&dat, pickle(&args(words))).unwrap();
        meson_exe_builds_with_cargo(&cmdline, &d)
    };
    let wrapper = "/b/meson/cargo_wrapper.py";
    let cargo = "/s/auditable-cargo-1.99.1/bin/cargo";
    assert!(seen(&[
        wrapper,
        "--cargo",
        cargo,
        "--release",
        "--command=cbuild"
    ]));
    assert!(seen(&[cargo, "build", "--release"]));
    assert!(!seen(&[wrapper, "--cargo", cargo, "--command=test"]));
    assert!(!seen(&[
        wrapper,
        "--cargo",
        "/s/bin/cargo-lint",
        "--command=build"
    ]));
    fs::write(&dat, b"not a pickle").unwrap();
    assert!(!meson_exe_builds_with_cargo(&cmdline, &d));
    let _ = fs::remove_dir_all(&d);
    let inline = |c: &str| meson_exe_builds_with_cargo(c, &d);
    assert!(inline("/s/meson --internal exe --capture o -- cargo build"));
    assert!(!inline(
        "/s/meson --internal exe --capture cargo -- echo build"
    ));
    assert!(
        !inline("cargo build"),
        "local_edge reads a bare cargo itself"
    );
}

/// The failing shape end to end, on a tree of its own: the pickled
/// scanner is handed `../girepository/gitypes.h`, which includes
/// `<giversionmacros.h>` through the pickle's
/// `-I<src>/gir/../girepository`. Read from the pickle, the walk reaches
/// the header; read from meson's own command line (the CONTROL, what the
/// driver did before), it reaches nothing.
#[test]
fn a_pickled_scanner_carries_what_its_sources_include() {
    let d = std::env::temp_dir().join(format!("nn-gir-pickle-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    let src = d.join("gi");
    let build = src.join("build");
    fs::create_dir_all(src.join("girepository")).unwrap();
    fs::create_dir_all(src.join("gir")).unwrap();
    fs::create_dir_all(build.join("meson-private")).unwrap();
    let types = src.join("girepository/gitypes.h");
    fs::write(&types, "#include <glib.h>\n#include <giversionmacros.h>\n").unwrap();
    let macros = src.join("girepository/giversionmacros.h");
    fs::write(&macros, "#define GI_AVAILABLE_IN_ALL\n").unwrap();
    let inc = format!("-I{}/gir/../girepository", src.display());
    let dat = build.join(format!(
        "meson-private/meson_exe_g-ir-scanner_{}.dat",
        "a".repeat(40)
    ));
    fs::write(
        &dat,
        pickle(&args(&[
            "/b/tools/g-ir-scanner",
            "--output=gir/GIRepository-2.0.gir",
            "--cflags-begin",
            &inc,
            "--cflags-end",
            "../girepository/gitypes.h",
        ])),
    )
    .unwrap();
    let cmdline = format!("/s/meson --internal exe --unpickle {}", dat.display());

    let argv = meson_pickled_scanner_argv(&cmdline, &build, false).unwrap();
    let sources = gir_positional_sources_invocation(&argv).unwrap();
    assert_eq!(sources, ["../girepository/gitypes.h"]);
    let got = gir_header_closure(
        &shell_words::join(&argv),
        &build,
        std::slice::from_ref(&types),
        None,
    );
    let bare = gir_header_closure(&cmdline, &build, std::slice::from_ref(&types), None);
    // Another program meson pickled is not the scanner, though its
    // pickle reads: the same bytes under that program's name.
    let other_dat = dat
        .to_string_lossy()
        .replace("g-ir-scanner", "glib-mkenums");
    fs::copy(&dat, &other_dat).unwrap();
    let other = cmdline.replace("g-ir-scanner", "glib-mkenums");
    let other_argv = meson_pickled_scanner_argv(&other, &build, false);
    let _ = fs::remove_dir_all(&d);
    assert_eq!(got, vec![macros.to_string_lossy().into_owned()], "{got:?}");
    assert!(bare.is_empty(), "{bare:?}");
    assert_eq!(
        gir_positional_sources_invocation(&shell_words::split(&cmdline).unwrap()),
        None
    );
    assert_eq!(other_argv, None);
}
