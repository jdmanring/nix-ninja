use super::{xml_closure, xml_invocation, xml_references, XmlRun};

fn xincludes(doc: &str) -> XmlRun {
    XmlRun {
        docs: vec![doc.into()],
        xinclude: true,
        ..Default::default()
    }
}

fn scratch(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!(
        "nn-xinc-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// AN HREF IS RELATIVE TO THE DOCUMENT CARRYING IT, and the second level
/// is what says so: the part lives in a different directory from the
/// seed and names its own sibling, so a reader resolving everything
/// against the seed's directory finds the first and loses the second.
/// linux-pam's own hrefs climb out of the document's directory, which is
/// the arrangement this fixture has.
#[test]
fn the_xinclude_closure_is_transitive_and_per_document() {
    let d = scratch("closure");
    std::fs::create_dir_all(d.join("doc/adg")).unwrap();
    std::fs::create_dir_all(d.join("doc/man")).unwrap();
    std::fs::write(
        d.join("doc/adg/main.xml"),
        "<book><xi:include href=\"../man/pam_start.xml\"/></book>\n",
    )
    .unwrap();
    std::fs::write(
        d.join("doc/man/pam_start.xml"),
        "<refentry><xi:include href=\"desc.xml\"/></refentry>\n",
    )
    .unwrap();
    std::fs::write(d.join("doc/man/desc.xml"), "<para/>\n").unwrap();

    let got = xml_closure(&d, &xincludes("doc/adg/main.xml"), 4096);
    let names: Vec<String> = got
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert!(
        names.iter().any(|n| n == "pam_start.xml"),
        "the direct part is missing: {names:?}"
    );
    assert!(
        names.iter().any(|n| n == "desc.xml"),
        "the transitive part is missing, resolved against the wrong directory: {names:?}"
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// `xi:include` parts load only under `--xinclude`; a stylesheet's own
/// imports load always. The output named by `-o` is not a document.
#[test]
fn an_xml_run_names_its_documents_and_whether_parts_load() {
    let mk = |s: &str| xml_invocation(&shell_words::split(s).unwrap());
    assert_eq!(mk("cp a.xml b.xml"), None);
    assert_eq!(mk("xsltproc --version"), None);
    let run = mk(
        "/n/bin/xsltproc --nonet --dumpextensions=no.xml --path 'p q' -o out.xml style.xsl doc.xml",
    )
    .unwrap();
    assert_eq!(
        run.docs,
        ["style.xsl", "doc.xml"].map(std::path::PathBuf::from)
    );
    assert_eq!(run.path, ["p", "q"].map(std::path::PathBuf::from));
    assert!(!run.xinclude);
    assert!(mk("xmllint --xinclude doc.xml").unwrap().xinclude);
}

/// Measured with xsltproc by `reader-tool-conformance.sh`: a stylesheet's
/// imports, external entities and the DTD load without a flag, and nothing in
/// a comment or a CDATA section does.
#[test]
fn a_document_names_stylesheets_entities_and_its_dtd() {
    let text = "<!DOCTYPE a SYSTEM 'a.dtd' [ <!ENTITY v SYSTEM \"v.xml\"> \
        <!ENTITY % p PUBLIC \"-//x//y\" 'p.ent'> <!ENTITY i \"plain\"> ]>\
        <!-- <xsl:import href=\"no.xsl\"/> --><![CDATA[<xsl:import href=\"no.xsl\"/>]]>\
        <xsl:import href=\"i.xsl\"/><xsl:include\n href='c.xsl'/><xi:include href=\"part.xml\"/>";
    let always = ["a.dtd", "v.xml", "p.ent", "i.xsl", "c.xsl"];
    assert_eq!(xml_references(text, false), always);
    assert_eq!(xml_references(text, true)[..5], always);
    assert_eq!(xml_references(text, true)[5..], ["part.xml"]);
}

/// THE REFUSALS ARE TESTED AT THE PARSER, BECAUSE AT THE CLOSURE THEY
/// ARE INERT. An earlier version of this arm ran the closure and
/// asserted nothing came back, which passes with the whole refusal
/// predicate deleted: `<dir>/#frag` and `<dir>/https:/...` do not
/// exist, so the caller's `is_file` check hides the parser's behavior.
/// The one refusal that is NOT redundant there is the absolute path,
/// which joins to a real file and would be uploaded, and nothing
/// covered it.
#[test]
fn a_fragment_a_url_and_an_absolute_path_are_refused() {
    let got = xml_references(
        "<book>\n<xi:include href=\"#frag\"/>\n\
             <xi:include href=\"https://example.invalid/x.xml\"/>\n\
             <xi:include href=\"/etc/passwd\"/>\n\
             <xi:include href=\"real.xml\"/>\n</book>\n",
        true,
    );
    assert_eq!(
        got,
        vec!["real.xml".to_string()],
        "refusals leaked: {got:?}"
    );
}

/// A plain and a prefixed include in one document, in both orders. A
/// scanner that asks for one spelling and falls back to the other loses
/// whichever fallback tag comes first.
#[test]
fn both_include_spellings_are_kept_in_either_order() {
    let got = xml_references(
        "<book>\n<include href=\"first.xml\"/>\n<xi:include href=\"second.xml\"/>\n</book>\n",
        true,
    );
    assert_eq!(got, vec!["first.xml".to_string(), "second.xml".to_string()]);
    let got = xml_references(
        "<book>\n<xi:include href=\"first.xml\"/>\n<include href=\"second.xml\"/>\n</book>\n",
        true,
    );
    assert_eq!(got, vec!["first.xml".to_string(), "second.xml".to_string()]);
}

/// An element whose NAME merely begins with the token is a different
/// element, and a single-quoted href is valid XML.
#[test]
fn the_element_name_must_end_and_single_quotes_count() {
    assert!(xml_references("<includes href=\"x.xml\"/>", true).is_empty());
    // An `import` of the document's own vocabulary is no stylesheet's.
    assert!(xml_references("<import href='x.xml'/><xi:import href='y.xml'/>", true).is_empty());
    assert_eq!(
        xml_references("<xi:include href='y.xml'/>", true),
        vec!["y.xml".to_string()]
    );
}

/// Retained from the closure side, but asserting the thing the closure
/// CAN see: that a refused href never reaches the walk at all.
#[test]
fn a_fragment_or_a_url_is_not_a_file() {
    let d = scratch("skip");
    std::fs::write(
        d.join("main.xml"),
        "<book>\n<xi:include href=\"#frag\"/>\n\
             <xi:include href=\"https://example.invalid/x.xml\"/>\n</book>\n",
    )
    .unwrap();
    let got = xml_closure(&d, &xincludes("main.xml"), 4096);
    assert!(got.is_empty(), "expected nothing to upload, got {got:?}");
    let _ = std::fs::remove_dir_all(&d);
}
