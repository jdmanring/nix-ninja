use super::{
    gdbus_c_code_writes, gdbus_docbook_interface_outputs, gdbus_unwritten_outputs,
    vapigen_unwritten_outputs, vapigen_vapi,
};
use std::path::{Path, PathBuf};

/// libayatana-appindicator 0.5.92's edge, argv as its task drv carried
/// it: the `.vapi` lands in the `cd` target, and the declared `.vala` is
/// the name vapigen never writes.
#[test]
fn a_vapigen_edge_writes_its_library_vapi_not_its_declared_name() {
    let bd = Path::new("/build/source/build");
    let cmd = "cd /build/source/build/bindings/vala && /nix/store/x-vala-0.56.19/bin/vapigen \
                   --library=ayatana-appindicator3-0.1 --pkg gtk+-3.0 --girdir=\"/build/source/src\" \
                   --metadatadir /build/source/src /build/source/build/src/AyatanaAppIndicator3-0.1.gir \
                   /build/source/bindings/vala/ayatana-appindicator-0.1-custom.vala";
    assert_eq!(
        vapigen_vapi(cmd, bd),
        Some(PathBuf::from(
            "bindings/vala/ayatana-appindicator3-0.1.vapi"
        ))
    );
    let declared = [PathBuf::from("bindings/vala/AyatanaAppIndicator3-0.1.vala")];
    assert_eq!(
        vapigen_unwritten_outputs(cmd, bd, &declared),
        declared.to_vec()
    );
    let honest = [PathBuf::from(
        "bindings/vala/ayatana-appindicator3-0.1.vapi",
    )];
    assert!(vapigen_unwritten_outputs(cmd, bd, &honest).is_empty());
    let quoted = cmd.replace(
        "/nix/store/x-vala-0.56.19/bin/vapigen",
        "'/nix/store/x-vala-0.56.19/bin/vapigen'",
    );
    assert_eq!(
        vapigen_vapi(&quoted, bd),
        vapigen_vapi(cmd, bd),
        "quoted program"
    );
    let not_vapigen = "cd /build/source/build && valac --library=x a.vala";
    assert!(vapigen_vapi(not_vapigen, bd).is_none());
    assert!(vapigen_unwritten_outputs(not_vapigen, bd, &declared).is_empty());
}

/// flatpak 1.18.4's `dbus` docbook edge from task `cv596rws`
/// (2026-10-17): meson's `gnome.gdbus_codegen(docbook: 'dbus')`
/// declares one docbook output per input xml, each named
/// `<output-directory>/dbus-<input-stem>.xml`. The command's argv is
/// verbatim from the failing task drv. Its inputs are not on disk here,
/// so the edge must keep the emission it had: which names are unwritten
/// is read from the inputs' interfaces, and the stamped case is
/// `a_docbook_edge_stamps_only_what_no_interface_writes_and_declares_the_rest`.
#[test]
fn a_gdbus_docbook_edge_with_unreadable_inputs_keeps_its_emission() {
    let bd = Path::new("/build/flatpak-1.18.4");
    let cmd = "/nix/store/7y3yxnzk3yy1x8njrsa3m8804b1h1hz7-glib-2.88.3-dev/bin/gdbus-codegen \
                   --c-generate-autocleanup all --c-namespace doc \
                   --output-directory doc/reference --generate-docbook dbus \
                   /build/flatpak-1.18.4/data/org.freedesktop.Flatpak.Authenticator.xml \
                   /build/flatpak-1.18.4/data/org.freedesktop.Flatpak.xml \
                   /build/flatpak-1.18.4/data/org.freedesktop.impl.portal.PermissionStore.xml \
                   /build/flatpak-1.18.4/data/org.freedesktop.portal.Documents.xml \
                   /build/flatpak-1.18.4/data/org.freedesktop.portal.Flatpak.xml";
    // The five docbook outputs meson declared, one per input xml.
    let declared = [
        PathBuf::from("doc/reference/dbus-org.freedesktop.Flatpak.Authenticator.xml"),
        PathBuf::from("doc/reference/dbus-org.freedesktop.Flatpak.xml"),
        PathBuf::from("doc/reference/dbus-org.freedesktop.impl.portal.PermissionStore.xml"),
        PathBuf::from("doc/reference/dbus-org.freedesktop.portal.Documents.xml"),
        PathBuf::from("doc/reference/dbus-org.freedesktop.portal.Flatpak.xml"),
    ];
    let unwritten = gdbus_unwritten_outputs(cmd, bd, &declared);
    assert!(
        unwritten.is_empty(),
        "unreadable inputs must not be guessed at; got {unwritten:?}"
    );
    // A command without `--generate-docbook` stamps nothing: the
    // ordinary `gdbus-codegen` run has no docbook half.
    let plain = "/nix/store/x/bin/gdbus-codegen --c-namespace doc \
                     --output-directory doc/reference \
                     /build/flatpak-1.18.4/data/org.freedesktop.Flatpak.xml";
    assert!(
        gdbus_unwritten_outputs(plain, bd, &declared).is_empty(),
        "an ordinary run must stamp nothing"
    );
    // A declared set with no docbook spelling matches nothing.
    let no_docbook_declared = [PathBuf::from("doc/reference/other.xml")];
    assert!(
        gdbus_unwritten_outputs(cmd, bd, &no_docbook_declared).is_empty(),
        "a non-docbook declared name must not be stamped"
    );
}

/// xdg-desktop-portal 1.22.1's docbook edge (task `8sszzqpz`, argv
/// verbatim) passes `--generate-docbook portal`, so `gdbus-codegen`
/// writes `src/portal-<interface>.xml`, the name meson declares. Read as
/// `dbus`, the driver declared a `src/dbus-...` output nothing writes and
/// the task died in its written-output check. The input sits where the
/// edge reads it, `../data` from the build dir, with its one interface.
#[test]
fn a_docbook_edge_names_its_files_by_the_prefix_it_passes() {
    let root = std::env::temp_dir().join(format!("nn-gdbus-prefix-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let bd = root.join("source/build");
    let data = root.join("source/data");
    std::fs::create_dir_all(&bd).unwrap();
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(
            data.join("org.freedesktop.host.portal.Registry.xml"),
            "<node>\n  <interface name=\"org.freedesktop.host.portal.Registry\">\n  </interface>\n</node>\n",
        )
        .unwrap();
    let cmd = "/nix/store/7y3yxnzk3yy1x8njrsa3m8804b1h1hz7-glib-2.88.3-dev/bin/gdbus-codegen \
                   --c-generate-autocleanup all --interface-prefix org.freedesktop.host.portal \
                   --c-namespace XdpDbusHost --output-directory src --generate-docbook portal \
                   ../data/org.freedesktop.host.portal.Registry.xml";
    let declared = [PathBuf::from(
        "src/portal-org.freedesktop.host.portal.Registry.xml",
    )];
    let extra = gdbus_docbook_interface_outputs(cmd, &bd, &declared);
    let unwritten = gdbus_unwritten_outputs(cmd, &bd, &declared);
    // Control: the same input under `dbus` writes `src/dbus-...`, which
    // this declared set lacks, so it is declared.
    let dbus = cmd.replace("--generate-docbook portal", "--generate-docbook dbus");
    let dbus_extra = gdbus_docbook_interface_outputs(&dbus, &bd, &declared);
    // The `=` spelling carries its prefix too: an empty answer here
    // would also be what an unparsed flag gives, so it rides the control.
    let eq = cmd.replace("--generate-docbook portal", "--generate-docbook=dbus");
    let eq_extra = gdbus_docbook_interface_outputs(&eq, &bd, &declared);
    // An input with two interfaces under the same prefix: meson's
    // bare-stem name is never written, so it is the one stamped.
    std::fs::write(
        data.join("org.freedesktop.portal.Pair.xml"),
        "<node>\n  <interface name=\"org.freedesktop.portal.Pair.A\"/>\n  \
             <interface name=\"org.freedesktop.portal.Pair.B\"/>\n</node>\n",
    )
    .unwrap();
    let pair = cmd.replace(
        "../data/org.freedesktop.host.portal.Registry.xml",
        "../data/org.freedesktop.portal.Pair.xml",
    );
    let pair_declared = [PathBuf::from("src/portal-org.freedesktop.portal.Pair.xml")];
    let pair_unwritten = gdbus_unwritten_outputs(&pair, &bd, &pair_declared);
    // An rst edge: meson declares `<prefix>-<stem>.xml`, the tool writes
    // `<prefix>-<interface>.rst`. The declared name is stamped and the
    // written one declared.
    let rst = cmd.replace("--generate-docbook portal", "--generate-rst portal");
    let rst_unwritten = gdbus_unwritten_outputs(&rst, &bd, &declared);
    let rst_extra = gdbus_docbook_interface_outputs(&rst, &bd, &declared);
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        extra.is_empty(),
        "nothing beyond meson's name; got {extra:?}"
    );
    assert!(
        unwritten.is_empty(),
        "the declared name is written; got {unwritten:?}"
    );
    assert_eq!(
        dbus_extra,
        vec![PathBuf::from(
            "src/dbus-org.freedesktop.host.portal.Registry.xml"
        )],
        "the control must still read the interface"
    );
    assert_eq!(eq_extra, dbus_extra, "`=` spelling");
    assert_eq!(
        pair_unwritten,
        pair_declared.to_vec(),
        "the bare stem under the passed prefix is stamped"
    );
    assert_eq!(
        rst_unwritten,
        declared.to_vec(),
        "rst: the .xml name is stamped"
    );
    assert_eq!(
        rst_extra,
        vec![PathBuf::from(
            "src/portal-org.freedesktop.host.portal.Registry.rst"
        )],
        "rst: the written file is declared"
    );
}

/// gcr 4.4.0.1 (meson "assuming 2.54"): the source and header edges both
/// run `--output-directory gcr --generate-c-code gcr-dbus-generated`
/// (argv verbatim from task `ihmjzqg4`), which writes the `.c` and the
/// `.h`. The `--body`/`--header` form libsecret and flatpak take writes
/// one named file and must yield nothing, as must any other command.
#[test]
fn a_generate_c_code_run_writes_both_halves() {
    let cmd = "/nix/store/7y3yxnzk3yy1x8njrsa3m8804b1h1hz7-glib-2.88.3-dev/bin/gdbus-codegen \
                   --c-generate-autocleanup all --interface-prefix org.gnome.keyring.internal. \
                   --c-namespace _GcrDbus --output-directory gcr --generate-c-code \
                   gcr-dbus-generated ../gcr/org.gnome.keyring.Prompter.xml";
    // The header edge declares the `.h`: only the `.c` is overwritten.
    let header_edge = [PathBuf::from("gcr/gcr-dbus-generated.h")];
    assert_eq!(
        gdbus_c_code_writes(cmd, &header_edge),
        vec![PathBuf::from("gcr/gcr-dbus-generated.c")]
    );
    assert_eq!(
        gdbus_c_code_writes(cmd, &[]),
        vec![
            PathBuf::from("gcr/gcr-dbus-generated.c"),
            PathBuf::from("gcr/gcr-dbus-generated.h"),
        ]
    );
    let body = "/nix/store/x/bin/gdbus-codegen --c-generate-autocleanup all \
                    --interface-prefix org.freedesktop.Secret. --c-namespace _SecretGen \
                    --body --output libsecret/secret-dbus-generated.c \
                    ../libsecret/org.freedesktop.Secrets.xml";
    assert!(gdbus_c_code_writes(body, &[]).is_empty());
    assert!(gdbus_c_code_writes("cc -c --generate-c-code x a.c", &[]).is_empty());
    // Without `--output-directory` the base carries its own directory.
    assert_eq!(
        gdbus_c_code_writes("gdbus-codegen --generate-c-code=gcr/./g a.xml", &[]),
        vec![PathBuf::from("gcr/g.c"), PathBuf::from("gcr/g.h")]
    );
}

/// flatpak's docbook edge with its five inputs as the release ships
/// them (interface names, both quote styles), plus a decoy interface in
/// a comment. Only the bare `dbus-org.freedesktop.Flatpak.xml` is never
/// written; the five per-interface files the gtkdoc edge xi:includes and
/// nobody declares become outputs. The control is an edge whose inputs
/// each carry one interface named for the file: it builds today and must
/// gain neither a stamp nor an output.
#[test]
fn a_docbook_edge_stamps_only_what_no_interface_writes_and_declares_the_rest() {
    let root = std::env::temp_dir().join(format!("nn-gdbus-doc-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let data = root.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let iface = |n: &str, q: char| format!("  <interface name={q}{n}{q}>\n  </interface>\n");
    let files: [(&str, Vec<String>); 5] = [
        (
            "org.freedesktop.Flatpak.Authenticator",
            vec![
                iface("org.freedesktop.Flatpak.Authenticator", '"'),
                iface("org.freedesktop.Flatpak.AuthenticatorRequest", '"'),
            ],
        ),
        (
            "org.freedesktop.Flatpak",
            vec![
                "<!-- <interface name=\"org.freedesktop.Flatpak.Bogus\"> -->\n".to_string(),
                iface("org.freedesktop.Flatpak.SessionHelper", '\''),
                iface("org.freedesktop.Flatpak.Development", '\''),
                iface("org.freedesktop.Flatpak.SystemHelper", '\''),
            ],
        ),
        (
            "org.freedesktop.impl.portal.PermissionStore",
            vec![iface("org.freedesktop.impl.portal.PermissionStore", '\'')],
        ),
        (
            "org.freedesktop.portal.Documents",
            vec![iface("org.freedesktop.portal.Documents", '"')],
        ),
        (
            "org.freedesktop.portal.Flatpak",
            vec![
                iface("org.freedesktop.portal.Flatpak", '\''),
                iface("org.freedesktop.portal.Flatpak.UpdateMonitor", '"'),
            ],
        ),
    ];
    for (stem, ifaces) in &files {
        std::fs::write(
            data.join(format!("{stem}.xml")),
            format!("<node>\n{}</node>\n", ifaces.concat()),
        )
        .unwrap();
    }
    let gdbus = "/nix/store/7y3yxnzk3yy1x8njrsa3m8804b1h1hz7-glib-2.88.3-dev/bin/gdbus-codegen \
                     --c-generate-autocleanup all --c-namespace doc \
                     --output-directory doc/reference --generate-docbook dbus";
    let cmd_for = |stems: &[&str]| {
        let xs: Vec<String> = stems
            .iter()
            .map(|s| data.join(format!("{s}.xml")).display().to_string())
            .collect();
        format!("{gdbus} {}", xs.join(" "))
    };
    let declared_for = |stems: &[&str]| -> Vec<PathBuf> {
        stems
            .iter()
            .map(|s| PathBuf::from(format!("doc/reference/dbus-{s}.xml")))
            .collect()
    };
    let all: Vec<&str> = files.iter().map(|(s, _)| *s).collect();
    let (cmd, declared) = (cmd_for(&all), declared_for(&all));
    let unwritten = gdbus_unwritten_outputs(&cmd, &root, &declared);
    let extra = gdbus_docbook_interface_outputs(&cmd, &root, &declared);
    let green = [
        "org.freedesktop.impl.portal.PermissionStore",
        "org.freedesktop.portal.Documents",
    ];
    let green_unwritten = gdbus_unwritten_outputs(&cmd_for(&green), &root, &declared_for(&green));
    let green_extra =
        gdbus_docbook_interface_outputs(&cmd_for(&green), &root, &declared_for(&green));
    // The derivation half: the same names reach `undeclared_outputs`.
    let via_undeclared = super::undeclared_outputs(&declared, Some(&cmd), &root);
    // A generated input not on disk yet: the edge keeps its emission,
    // no stamp and no extra output, rather than a guess.
    let mut with_missing = all.clone();
    with_missing.push("org.example.Generated");
    let missing_unwritten =
        gdbus_unwritten_outputs(&cmd_for(&with_missing), &root, &declared_for(&with_missing));
    let missing_extra = gdbus_docbook_interface_outputs(
        &cmd_for(&with_missing),
        &root,
        &declared_for(&with_missing),
    );
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(
        unwritten,
        vec![PathBuf::from(
            "doc/reference/dbus-org.freedesktop.Flatpak.xml"
        )]
    );
    let want: Vec<PathBuf> = [
        "org.freedesktop.Flatpak.AuthenticatorRequest",
        "org.freedesktop.Flatpak.SessionHelper",
        "org.freedesktop.Flatpak.Development",
        "org.freedesktop.Flatpak.SystemHelper",
        "org.freedesktop.portal.Flatpak.UpdateMonitor",
    ]
    .iter()
    .map(|n| PathBuf::from(format!("doc/reference/dbus-{n}.xml")))
    .collect();
    assert_eq!(extra, want);
    for w in &want {
        assert!(
            via_undeclared.contains(w),
            "{w:?} not in {via_undeclared:?}"
        );
    }
    assert!(missing_unwritten.is_empty(), "{missing_unwritten:?}");
    assert!(missing_extra.is_empty(), "{missing_extra:?}");
    assert!(green_unwritten.is_empty(), "{green_unwritten:?}");
    assert!(green_extra.is_empty(), "{green_extra:?}");
}
