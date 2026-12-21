use super::*;

// gnome-desktop 44.5's GnomeBG gir edge: the scanner is handed
// `gnome-bg/gnome-bg.h`, which includes a sibling-directory header
// through `-I<src>/libgnome-desktop/..`, and the build dir is a child of
// the source tree.
#[test]
fn a_header_the_scanned_source_includes_is_carried() {
    let d = std::env::temp_dir().join(format!("nn-gir-closure-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    let src = d.join("gd");
    let build = src.join("build");
    fs::create_dir_all(src.join("libgnome-desktop/gnome-bg")).unwrap();
    fs::create_dir_all(&build).unwrap();
    let bg = src.join("libgnome-desktop/gnome-bg/gnome-bg.h");
    fs::write(
        &bg,
        "#include <glib.h>\n#include <libgnome-desktop/gnome-desktop-thumbnail.h>\n",
    )
    .unwrap();
    let thumb = src.join("libgnome-desktop/gnome-desktop-thumbnail.h");
    fs::write(&thumb, "#define T 1\n").unwrap();
    let cmd = format!(
        "g-ir-scanner -I{s}/libgnome-desktop/.. --filelist=x --cflags-begin \
             -I{s}/libgnome-desktop/.. --cflags-end",
        s = src.display()
    );
    let got = gir_header_closure(&cmd, &build, std::slice::from_ref(&bg), None);
    assert_eq!(got, vec![thumb.to_string_lossy().into_owned()], "{got:?}");

    // THE CONTROL: without the include path the header is not reached,
    // so the arm above cannot pass on a walk that returns every file.
    let bare = gir_header_closure("g-ir-scanner --filelist=x", &build, &[bg], None);
    assert!(bare.is_empty(), "{bare:?}");
    let _ = fs::remove_dir_all(&d);
}

// gcr 4.4.0.1's Gcr gir edge: `gck/gck.h` in the source tree includes
// `<gck/gck-enum-types.h>`, which a glib-mkenums edge writes into the
// build dir and which is not on disk when the gir edge resolves. The
// include dirs are the edge's own (`-I<src>/gck/..`, `-I<build>/gck/..`).
#[test]
fn a_header_another_edge_produces_is_reached_before_it_exists() {
    let d = std::env::temp_dir().join(format!("nn-gir-produced-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    let src = d.join("gcr-4.4.0.1");
    let build = src.join("build");
    fs::create_dir_all(src.join("gck")).unwrap();
    fs::create_dir_all(build.join("gck")).unwrap();
    let gck = src.join("gck/gck.h");
    fs::write(&gck, "#include <glib.h>\n#include <gck/gck-enum-types.h>\n").unwrap();
    let enum_types = build.join("gck/gck-enum-types.h");
    let cmd = format!(
        "g-ir-scanner -I{s}/gck/.. -I{b}/gck/.. --filelist=x",
        s = src.display(),
        b = build.display()
    );
    let produced: HashMap<PathBuf, PathBuf> = [(enum_types.clone(), enum_types.clone())]
        .into_iter()
        .collect();
    let got = gir_header_closure(&cmd, &build, std::slice::from_ref(&gck), Some(produced));
    // THE CONTROL: without the map the unwritten header is not reached.
    let bare = gir_header_closure(&cmd, &build, &[gck], None);
    let _ = fs::remove_dir_all(&d);
    assert_eq!(
        got,
        vec![enum_types.to_string_lossy().into_owned()],
        "{got:?}"
    );
    assert!(bare.is_empty(), "{bare:?}");
}

// libical 3.0.20's ICal gir edge: `ical.h` is assembled by an edge in
// the build dir and includes `"libical_ical_export.h"`, which configure
// wrote beside it. The seed is absent from the tree; its realised copy
// lives elsewhere (the store) and is what the walk reads.
#[test]
fn a_produced_seed_is_read_from_its_realised_copy_beside_its_tree_place() {
    let d = std::env::temp_dir().join(format!("nn-gir-realised-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    let build = d.join("libical/build");
    fs::create_dir_all(build.join("src/libical")).unwrap();
    fs::create_dir_all(d.join("store")).unwrap();
    let export = build.join("src/libical/libical_ical_export.h");
    fs::write(&export, "#define LIBICAL_ICAL_EXPORT\n").unwrap();
    let seed = build.join("src/libical/ical.h");
    let real = d.join("store/abc-ical.h");
    fs::write(&real, "#include \"libical_ical_export.h\"\n").unwrap();
    let cmd = format!(
        "g-ir-scanner -I{}/src/libical {}",
        d.display(),
        seed.display()
    );
    let mapped: HashMap<PathBuf, PathBuf> = [(seed.clone(), real.clone())].into_iter().collect();
    let got = gir_header_closure(&cmd, &build, std::slice::from_ref(&seed), Some(mapped));
    // THE CONTROL: the seed mapped to itself (not realised) reads nothing.
    let unrealised: HashMap<PathBuf, PathBuf> =
        [(seed.clone(), seed.clone())].into_iter().collect();
    let bare = gir_header_closure(&cmd, &build, &[seed], Some(unrealised));
    let _ = fs::remove_dir_all(&d);
    assert_eq!(got, vec![export.to_string_lossy().into_owned()], "{got:?}");
    assert!(bare.is_empty(), "{bare:?}");
}

// gtk 4.24.1's Gdk gir edge: a source header includes the produced
// `gdk/version/gdkversionmacros.h`, which includes the produced
// `gdk/version/gdk-visibility.h`. The walk reaches the first through the
// edge's `-I<build>`; only its realised copy says it needs the second.
#[test]
fn a_produced_header_reached_by_the_walk_is_read_from_its_realised_copy() {
    let d = std::env::temp_dir().join(format!("nn-gir-transitive-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    let src = d.join("gtk");
    let build = src.join("build");
    fs::create_dir_all(src.join("gdk")).unwrap();
    fs::create_dir_all(build.join("gdk/version")).unwrap();
    fs::create_dir_all(d.join("store")).unwrap();
    let seed = src.join("gdk/gdk.h");
    fs::write(&seed, "#include <gdk/version/gdkversionmacros.h>\n").unwrap();
    let macros = build.join("gdk/version/gdkversionmacros.h");
    let visibility = build.join("gdk/version/gdk-visibility.h");
    let real = d.join("store/abc-gdkversionmacros.h");
    fs::write(&real, "#include <gdk/version/gdk-visibility.h>\n").unwrap();
    let cmd = format!(
        "g-ir-scanner -I{} -I{} --filelist=x",
        src.display(),
        build.display()
    );
    let map = |m: PathBuf| -> HashMap<PathBuf, PathBuf> {
        [
            (macros.clone(), m),
            (visibility.clone(), visibility.clone()),
        ]
        .into_iter()
        .collect()
    };
    let got = gir_header_closure(&cmd, &build, std::slice::from_ref(&seed), Some(map(real)));
    // THE CONTROL: unrealised, the produced header is declared and not read.
    let bare = gir_header_closure(&cmd, &build, &[seed], Some(map(macros.clone())));
    let _ = fs::remove_dir_all(&d);
    let s = |p: &PathBuf| p.to_string_lossy().into_owned();
    assert!(got.contains(&s(&macros)), "{got:?}");
    assert!(got.contains(&s(&visibility)), "{got:?}");
    assert_eq!(bare, vec![s(&macros)], "{bare:?}");
}
