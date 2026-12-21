use super::{gresource_preprocess_programs, Scratch};

/// greybird's dark theme manifest, run the way its meson edge runs it:
/// `to-pixdata` and `xml-stripblanks` each name their tool once; a
/// manifest with no preprocess option and another program name nothing.
#[test]
fn a_manifest_preprocess_option_names_the_tool_it_runs() {
    let d = Scratch::new(format!("nn-gres-pre-{}", std::process::id()));
    std::fs::write(
        d.join("gtk.gresource.xml"),
        "<gresources><gresource prefix=\"/org/gtk\">\n\
             <file preprocess=\"to-pixdata\">assets/a.png</file>\n\
             <file preprocess='xml-stripblanks,to-pixdata'>ui/b.ui</file>\n\
             <file>gtk.css</file>\n</gresource></gresources>\n",
    )
    .unwrap();
    std::fs::write(
        d.join("plain.gresource.xml"),
        "<gresources><file>x.css</file></gresources>\n",
    )
    .unwrap();
    let run = |m: &str| {
        format!(
            "/nix/store/x-glib-2.90.1-dev/bin/glib-compile-resources {} --target out.gresource",
            d.join(m).display()
        )
    };
    assert_eq!(
        gresource_preprocess_programs(&run("gtk.gresource.xml")),
        vec!["gdk-pixbuf-pixdata", "xmllint"]
    );
    assert_eq!(
        gresource_preprocess_programs(&run("gtk.gresource.xml").replace(
            "/nix/store/x-glib-2.90.1-dev/bin/glib-compile-resources",
            "\"/nix/store/x-glib-2.90.1-dev/bin/glib-compile-resources\""
        )),
        vec!["gdk-pixbuf-pixdata", "xmllint"],
        "quoted program"
    );
    assert!(gresource_preprocess_programs(&run("plain.gresource.xml")).is_empty());
    assert!(gresource_preprocess_programs(&format!(
        "cat {}",
        d.join("gtk.gresource.xml").display()
    ))
    .is_empty());
}
