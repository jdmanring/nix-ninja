use super::{gir_included_girs, gir_named_include_candidates};
use std::path::{Path, PathBuf};

/// gobject-introspection's Regress edge: an in-tree include by name, both
/// flag spellings. The CONTROL: a command that is not a scanner names
/// nothing, nor does a scanner with no include path.
#[test]
fn a_named_include_is_sought_in_every_include_path() {
    let argv = |s: &str| shell_words::split(s).unwrap();
    let got = gir_named_include_candidates(&argv(
        "/b/tools/g-ir-scanner --add-include-path /b/gir --add-include-path=/b/tests/scanner \
             --include=Gio-2.0 --include Utility-1.0 --output=tests/scanner/Regress-1.0.gir",
    ));
    assert_eq!(
        got,
        [
            "/b/gir/Gio-2.0.gir",
            "/b/gir/Utility-1.0.gir",
            "/b/tests/scanner/Gio-2.0.gir",
            "/b/tests/scanner/Utility-1.0.gir"
        ]
        .map(PathBuf::from)
    );
    assert!(gir_named_include_candidates(&argv(
        "g-ir-compiler --add-include-path /b/gir --include=Gio-2.0 x.gir"
    ))
    .is_empty());
    assert!(gir_named_include_candidates(&argv("g-ir-scanner --include=Gio-2.0")).is_empty());
    // A token that merely MENTIONS the scanner is not the scanner.
    assert!(gir_named_include_candidates(&argv(
        "tool --log=/b/g-ir-scanner.log --add-include-path /b/gir --include=Gio-2.0"
    ))
    .is_empty());
}

/// gnome-desktop's scanner edge for GnomeBG, as meson spells it, plus a
/// `g-ir-compiler` line that must contribute nothing (the compiler
/// consumes the map, it does not feed it).
#[test]
fn a_scanners_uninstalled_includes_are_read_and_a_compiler_line_is_not() {
    let scan = "/nix/store/x-gobject-introspection-1.86.0-dev/bin/g-ir-scanner --quiet --no-libtool --namespace=GnomeBG --nsversion=4.0 --include=GdkPixbuf-2.0 --include-uninstalled=/build/gnome-desktop-44.5/build/libgnome-desktop/GnomeDesktop-4.0.gir --output libgnome-desktop/gnome-bg/GnomeBG-4.0.gir";
    assert_eq!(
        gir_included_girs(scan),
        vec![
            Path::new("/build/gnome-desktop-44.5/build/libgnome-desktop/GnomeDesktop-4.0.gir")
                .to_path_buf()
        ]
    );
    let compile = "g-ir-compiler libgnome-desktop/gnome-bg/GnomeBG-4.0.gir --output x.typelib --includedir=/build/gnome-desktop-44.5/build/libgnome-desktop";
    assert!(gir_included_girs(compile).is_empty());
    assert!(gir_included_girs("g-ir-scanner --include-uninstalled=").is_empty());
    // The spelling meson actually emits (gnome-desktop's real scanner
    // drv `j6lplawg`): relative to the build dir, returned as given.
    let real = "g-ir-scanner --include-uninstalled=libgnome-desktop/GnomeDesktop-4.0.gir --output libgnome-desktop/gnome-bg/GnomeBG-4.0.gir";
    assert_eq!(
        gir_included_girs(real),
        vec![Path::new("libgnome-desktop/GnomeDesktop-4.0.gir").to_path_buf()]
    );
}
