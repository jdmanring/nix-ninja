use super::forwarded_to_tasks;

#[test]
fn the_wrapper_variables_are_forwarded() {
    for k in [
        "NIX_CFLAGS_COMPILE",
        "NIX_CFLAGS_COMPILE_FOR_TARGET",
        "NIX_LDFLAGS",
        "NIX_CC_WRAPPER_TARGET_HOST_x86_64_unknown_linux_gnu",
        "NIX_BINTOOLS_WRAPPER_TARGET_HOST_x86_64_unknown_linux_gnu",
        "NIX_HARDENING_ENABLE",
    ] {
        assert!(forwarded_to_tasks(k), "{k}");
    }
}

/// qtsvg's: `separateDebugInfo` sets it and the ld wrapper reads it, in
/// the plain and the role-suffixed spelling. Collected here; which tasks
/// it reaches is `link_scoped`'s gate in `new_task`.
#[test]
fn the_build_id_switch_is_collected_for_links() {
    for k in [
        "NIX_SET_BUILD_ID",
        "NIX_SET_BUILD_ID_x86_64_unknown_linux_gnu",
        "NIX_BUILD_ID_STYLE",
        "NIX_CFLAGS_LINK",
        "NIX_CFLAGS_LINK_x86_64_unknown_linux_gnu",
    ] {
        assert!(forwarded_to_tasks(k), "{k}");
        assert!(super::link_scoped(k), "{k}");
    }
    assert!(!super::link_scoped("NIX_LDFLAGS"));
    assert!(!super::link_scoped("NIX_BUILD_ID_STYLE_EXTRA"));
}

/// The stdenv's no-native switch, plain and role-suffixed, and its
/// purity switch, which the wrappers read unsuffixed only: collected, and
/// scoped to tasks that carry the compiler wrapper.
#[test]
fn the_wrapper_enforcement_switches_are_collected_for_the_compiler() {
    for k in [
        "NIX_ENFORCE_NO_NATIVE",
        "NIX_ENFORCE_NO_NATIVE_x86_64_unknown_linux_gnu",
        "NIX_ENFORCE_PURITY",
    ] {
        assert!(forwarded_to_tasks(k), "{k}");
        assert!(super::cc_scoped(k), "{k}");
    }
    assert!(!super::cc_scoped(
        "NIX_ENFORCE_PURITY_x86_64_unknown_linux_gnu"
    ));
    assert!(!forwarded_to_tasks(
        "NIX_ENFORCE_PURITY_x86_64_unknown_linux_gnu"
    ));
}

/// p11-kit's: absent, xsltproc reaches for the network instead of failing.
#[test]
fn the_xml_catalog_is_forwarded() {
    assert!(forwarded_to_tasks("XML_CATALOG_FILES"));
}

/// tinysparql's man pages: absent, a task stamps the day it runs.
#[test]
fn the_source_date_is_forwarded() {
    assert!(forwarded_to_tasks("SOURCE_DATE_EPOCH"));
    assert!(!forwarded_to_tasks("SOURCE_DATE_EPOCH_FALLBACK"));
}

/// qemu's decoders: absent, a script that walks a set writes another order
/// each run. Python's setup hook exports two more names beside it, and neither
/// has a step that was seen to need it.
#[test]
fn the_python_hash_seed_is_forwarded() {
    assert!(forwarded_to_tasks("PYTHONHASHSEED"));
    for k in [
        "PYTHONHASHSEED_EXTRA",
        "DETERMINISTIC_BUILD",
        "PYTHONNOUSERSITE",
    ] {
        assert!(!forwarded_to_tasks(k), "{k}");
    }
}

/// mesa's: absent, every generator importing a packaged module dies.
///
/// Exact match and not a PREFIX, which is what the negative case below
/// pins. A `starts_with` here would admit PYTHONPATH_EXTRA and anything
/// else a stdenv hook invents, and the entries above are prefixes only
/// because the wrapper variables are genuinely target-suffixed.
#[test]
fn the_python_path_is_forwarded() {
    assert!(forwarded_to_tasks("PYTHONPATH"));
}

/// g-ir-scanner's include search path, the loud half.
#[test]
fn the_xdg_data_dirs_are_forwarded() {
    assert!(forwarded_to_tasks("XDG_DATA_DIRS"));
}

/// msgfmt's its search path, exact name: the hook also writes a
/// `GETTEXTDATADIRS_FOR_BUILD` role, which names the build platform's
/// tools and is not what a host-platform msgfmt reads.
#[test]
fn the_gettext_data_dirs_are_forwarded() {
    assert!(forwarded_to_tasks("GETTEXTDATADIRS"));
    assert!(!forwarded_to_tasks("GETTEXTDATADIRS_FOR_BUILD"));
}

/// node.py's interpreter, scoped to the tasks that run node.py: named on
/// the command, or carried as an input through an import closure
/// (ts_library.py). Every other task keys as it did without it.
#[test]
fn the_node_executable_reaches_node_py_alone() {
    use std::path::Path;
    assert!(forwarded_to_tasks("NODEJS_EXECUTABLE"));
    assert_eq!(
        super::command_scoped("NODEJS_EXECUTABLE"),
        Some(&["node.py"][..])
    );
    let k = "NODEJS_EXECUTABLE";
    let none = std::iter::empty::<&Path>;
    assert!(super::scoped_key_reaches(
        k,
        Some("python3 ../third_party/node/node.py x.js"),
        none()
    ));
    let carried = [
        Path::new("../tools/typescript/ts_library.py"),
        Path::new("../third_party/node/node.py"),
    ];
    assert!(
        super::scoped_key_reaches(
            k,
            Some("python3 ../tools/typescript/ts_library.py"),
            carried.into_iter()
        ),
        "an import-closure consumer must get the variable"
    );
    let other = [
        Path::new("../tools/grit/grit.py"),
        Path::new("../third_party/node/node.pyc"),
    ];
    assert!(!super::scoped_key_reaches(
        k,
        Some("python3 ../tools/grit/grit.py"),
        other.into_iter()
    ));
    assert!(super::scoped_key_reaches("PYTHONPATH", None, none()));
}

/// pulseaudio's man pages: meson's exe wrapper runs perl by store path
/// and xmltoman dies without XML::Parser. A compile in the same build
/// keys as it did.
#[test]
fn the_perl_library_path_reaches_perl_alone() {
    use std::path::Path;
    let k = "PERL5LIB";
    assert!(forwarded_to_tasks(k));
    assert!(!forwarded_to_tasks("PERL5LIB_EXTRA"));
    let none = std::iter::empty::<&Path>;
    assert!(super::scoped_key_reaches(
            k,
            Some("/nix/store/n45z-meson-1.12.1/bin/meson --internal exe --capture man/pacmd.1 -- /nix/store/kp7s-perl-5.42.3/bin/perl ../man/xmltoman man/pacmd.1.xml"),
            none()
        ));
    assert!(!super::scoped_key_reaches(
        k,
        Some("gcc -Isrc -c ../src/pulse/context.c -o context.o"),
        none()
    ));
    // A bare `perl` runs perl as surely as its store path does.
    assert!(super::scoped_key_reaches(
        k,
        Some("perl ../doc/gen.pl > doc/gen.1"),
        none()
    ));
    // So does a quoted one.
    assert!(super::scoped_key_reaches(
        k,
        Some("'/nix/store/kp7s-perl-5.42.3/bin/perl' ../doc/gen.pl > doc/gen.1"),
        none()
    ));
    // `perl` as text inside a path is not a perl run: a compile that
    // embeds perl and a link against superlu keep their keys.
    assert!(!super::scoped_key_reaches(
            k,
            Some("gcc -I/nix/store/kp7s-perl-5.42.3/lib/perl5/5.42.3/x86_64-linux/CORE -c ../src/if_perl.c -o if_perl.o"),
            none()
        ));
    assert!(!super::scoped_key_reaches(
        k,
        Some("gcc -o solver solver.o /nix/store/q1w2-superlu-7.0.0/lib/libsuperlu.so"),
        none()
    ));
    // msgfmt stays a substring match: meson's `msgfmthelper` runs it.
    assert!(super::scoped_key_reaches(
            "GETTEXTDATADIRS",
            Some("/nix/store/n45z-meson-1.12.1/bin/meson --internal msgfmthelper --msgfmt=/nix/store/g7h8-gettext-0.26/bin/msgfmt in.desktop.in out.desktop desktop po"),
            none()
        ));
}

/// The loaders cache reaches a task that runs gdk-pixbuf-pixdata, by
/// name or through a gresource manifest's `to-pixdata`, and no compile
/// against gdk-pixbuf's headers.
#[test]
fn the_pixbuf_loaders_cache_reaches_the_pixdata_run_alone() {
    use std::path::Path;
    let k = "GDK_PIXBUF_MODULE_FILE";
    assert!(forwarded_to_tasks(k));
    let none = std::iter::empty::<&Path>;
    let d = super::Scratch::new(format!("nn-pixbuf-cache-{}", std::process::id()));
    std::fs::write(
        d.join("pix.gresource.xml"),
        "<gresources><file preprocess=\"to-pixdata\">a.png</file></gresources>\n",
    )
    .unwrap();
    std::fs::write(
        d.join("css.gresource.xml"),
        "<gresources><file>gtk.css</file></gresources>\n",
    )
    .unwrap();
    let gcr = |m: &str| {
        format!(
            "/nix/store/x-glib-dev/bin/glib-compile-resources {} --target t.gresource",
            d.join(m).display()
        )
    };
    assert!(super::scoped_key_reaches(
        k,
        Some(&gcr("pix.gresource.xml")),
        none()
    ));
    assert!(!super::scoped_key_reaches(
        k,
        Some(&gcr("css.gresource.xml")),
        none()
    ));
    assert!(super::scoped_key_reaches(
        k,
        Some("/nix/store/y-gdk-pixbuf-2.44.8-dev/bin/gdk-pixbuf-csource --raw icon.png"),
        none()
    ));
    assert!(!super::scoped_key_reaches(
        k,
        Some("gcc -I/nix/store/y-gdk-pixbuf-2.44.8-dev/include/gdk-pixbuf-2.0 -c a.c -o a.o"),
        none()
    ));
}

/// The silent half, and the reason it is not a NIX_ PREFIX like the
/// wrapper entries above: those are prefixes because they are genuinely
/// target-suffixed, and a `starts_with("NIX_GOBJECT")` here would admit
/// whatever else that hook later invents, which is the same widening the
/// PYTHONPATH case refuses.
#[test]
fn the_gi_fallback_libpath_is_forwarded() {
    assert!(forwarded_to_tasks(
        "NIX_GOBJECT_INTROSPECTION_DEFAULT_FALLBACK_LIBPATH"
    ));
    assert!(!forwarded_to_tasks(
        "NIX_GOBJECT_INTROSPECTION_DEFAULT_FALLBACK_LIBPATH_EXTRA"
    ));
}

/// The half that keeps the key still. `out` and the outer derivation's
/// other variables move with every edit to it, and forwarding one re-keys
/// every task in the package on a source change anywhere.
#[test]
fn the_outer_derivations_own_variables_are_not() {
    for k in [
        "out",
        "PATH",
        "TMPDIR",
        "NIX_BUILD_TOP",
        "XML_CATALOG_FILES_EXTRA",
        "PYTHONPATH_EXTRA",
        "XDG_DATA_HOME",
        "XDG_DATA_DIRS_EXTRA",
        "GI_TYPELIB_PATH",
    ] {
        assert!(!forwarded_to_tasks(k), "{k}");
    }
}

/// mesa 26.3.2's Rust edges (B at `ab4302f`): `separateDebugInfo` passes its
/// flags through the rustc wrapper's variable. A compile, and a link of a
/// Rust archive, key as they did.
#[test]
fn the_rust_flags_reach_a_rust_compile_alone() {
    use std::path::Path;
    let none = std::iter::empty::<&Path>;
    let reaches = |k: &str, c: &str| super::scoped_key_reaches(k, Some(c), none());
    let rustc = "rustc -C linker=gcc --crate-type staticlib --edition=2021 --crate-name nak_rs \
                 --emit link=src/nouveau/compiler/libnak_rs.a ../src/nouveau/compiler/nak/lib.rs";
    let stored = "/nix/store/x-rustc-wrapper-1.99.1/bin/rustc --crate-type rlib a.rs";
    let rustdoc = "/nix/store/x-rustc-1.99.1/bin/rustdoc --crate-name nak_rs lib.rs";
    let cc = "gcc -I/nix/store/x-rustc-1.99.1/include -c ../src/rustc.c -o rustc.o";
    for k in ["NIX_RUSTFLAGS", "RUSTC_BOOTSTRAP"] {
        assert!(forwarded_to_tasks(k), "{k}");
        assert!(reaches(k, rustc) && reaches(k, stored), "{k}");
        assert!(!reaches(k, cc), "{k}");
    }
    assert!(!reaches("NIX_RUSTFLAGS", rustdoc));
    assert!(reaches("NIX_RUSTDOCFLAGS", rustdoc) && reaches("RUSTC_BOOTSTRAP", rustdoc));
    assert!(!reaches("NIX_RUSTDOCFLAGS", rustc));
}

/// Every flag variable nixpkgs' cc and ld wrappers read and a package may set.
#[test]
fn the_language_flags_are_collected_for_the_compiler() {
    for k in [
        "NIX_CXXSTDLIB_COMPILE",
        "NIX_FFLAGS_COMPILE",
        "NIX_GNATFLAGS_COMPILE",
        "NIX_GNATMAKE_CARGS",
    ] {
        for k in [k.to_string(), format!("{k}_x86_64_unknown_linux_gnu")] {
            assert!(forwarded_to_tasks(&k) && super::cc_scoped(&k), "{k}");
        }
    }
    for k in ["NIX_CXXSTDLIB_LINK", "NIX_DONT_SET_RPATH"] {
        assert!(forwarded_to_tasks(k) && super::link_scoped(k), "{k}");
    }
}

/// What a compile cannot read does not reach it; anything that could run more
/// than the compiler keeps every variable.
#[test]
fn a_lone_compile_is_told_from_what_may_read_more() {
    for c in [
        "gcc -MMD -MF a.o.d -DX=1 -c ../a.c -o a.o",
        "gcc -I../plugins/pre-loader -c ../plugins/a.c -o a.o",
        "/nix/store/x-gcc-wrapper-16.2.0/bin/g++ -Iinc -o a.o -c /build/source/a.cc",
        "x86_64-unknown-linux-gnu-clang -c a.c -o a.o",
    ] {
        assert!(super::is_lone_cc_compile(c), "{c}");
    }
    for c in [
        "gcc a.o -o prog",
        "gcc -c a.c -o a.o && ./gen.py a.o",
        "ccache gcc -c a.c -o a.o",
        "python3 wrap.py gcc -c a.c -o a.o",
        "./libtool --mode=compile gcc -c a.c -o a.lo",
        "gcc -fplugin=python.so -c a.c -o a.o",
        "clang -fpass-plugin=p.so -c a.c -o a.o",
        "clang -Xclang -load -Xclang p.so -c a.c -o a.o",
        "gcc -wrapper ./log.py -c a.c -o a.o",
        "gcc -specs=my.specs -c a.c -o a.o",
        "gcc --specs=nano.specs -c a.c -o a.o",
        "gcc @flags.rsp -c a.c -o a.o",
        "clang --config=flags.cfg -c a.c -o a.o",
        "sh -c 'gcc a.c -o prog'",
    ] {
        assert!(!super::is_lone_cc_compile(c), "{c}");
    }
    for k in [
        "XDG_DATA_DIRS",
        "PYTHONPATH",
        "PYTHONHASHSEED",
        "NIX_LDFLAGS_x86_64_unknown_linux_gnu",
    ] {
        assert!(
            forwarded_to_tasks(k) && super::unread_by_a_compile(k),
            "{k}"
        );
    }
    for k in [
        "SOURCE_DATE_EPOCH",
        "NIX_CFLAGS_COMPILE",
        "NIX_HARDENING_ENABLE",
        "NIX_CC_WRAPPER_TARGET_HOST_x",
    ] {
        assert!(!super::unread_by_a_compile(k), "{k}");
    }
}

#[test]
fn an_input_is_named_by_its_whole_last_component() {
    let named = |p: &str| super::is_named(std::path::Path::new(p), "node.py");
    assert!(named("node.py") && named("third_party/node/node.py"));
    assert!(!named("a/xnode.py") && !named("node.py/a") && !named("de.py") && !named(""));
}

/// `new_task` shows a scoped key only the inputs of this kind.
#[test]
fn every_program_a_scoped_key_waits_for_is_named_as_a_program() {
    use crate::derived::Kinds;
    let keys = [
        "GETTEXTDATADIRS",
        "NODEJS_EXECUTABLE",
        "PERL5LIB",
        "GDK_PIXBUF_MODULE_FILE",
        "NIX_RUSTFLAGS",
        "NIX_RUSTDOCFLAGS",
        "RUSTC_BOOTSTRAP",
    ];
    for key in keys {
        for program in super::command_scoped(key).unwrap() {
            let kinds = Kinds::of(std::path::Path::new(program));
            assert_eq!(kinds, kinds | Kinds::PROGRAM, "{key}: {program}");
        }
    }
    let source = include_str!("../task.rs");
    let arms = source.split("fn command_scoped").nth(1).unwrap();
    let arms = arms.split("_ => None").next().unwrap();
    assert_eq!(
        arms.matches("=> Some(&[").count(),
        keys.len(),
        "every key is above"
    );
}
