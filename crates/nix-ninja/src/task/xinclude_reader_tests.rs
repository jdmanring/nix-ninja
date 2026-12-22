use super::{xinclude_closure, xinclude_invocation};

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

    let got = xinclude_closure(&d, &[std::path::PathBuf::from("doc/adg/main.xml")], 4096);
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

/// The key is `--xinclude`. Without it xsltproc reads the one document
/// and its parts are not inputs, so uploading them would be work for a
/// run that never opens them.
#[test]
fn only_an_xinclude_command_is_read() {
    let mk = |s: &str| shell_words::split(s).unwrap();
    assert!(xinclude_invocation(&mk("xsltproc --nonet style.xsl doc.xml")).is_none());
    assert!(xinclude_invocation(&mk("cp a.xml b.xml")).is_none());
    let got = xinclude_invocation(&mk("xsltproc --nonet --xinclude style.xsl doc.xml"))
        .expect("an xinclude run must be recognized");
    assert_eq!(got, vec![std::path::PathBuf::from("doc.xml")]);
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
    use super::xinclude_hrefs;
    let got = xinclude_hrefs(
        "<book>\n<xi:include href=\"#frag\"/>\n\
             <xi:include href=\"https://example.invalid/x.xml\"/>\n\
             <xi:include href=\"/etc/passwd\"/>\n\
             <xi:include href=\"real.xml\"/>\n</book>\n",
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
    use super::xinclude_hrefs;
    let got = xinclude_hrefs(
        "<book>\n<include href=\"first.xml\"/>\n<xi:include href=\"second.xml\"/>\n</book>\n",
    );
    assert_eq!(got, vec!["first.xml".to_string(), "second.xml".to_string()]);
    let got = xinclude_hrefs(
        "<book>\n<xi:include href=\"first.xml\"/>\n<include href=\"second.xml\"/>\n</book>\n",
    );
    assert_eq!(got, vec!["first.xml".to_string(), "second.xml".to_string()]);
}

/// An element whose NAME merely begins with the token is a different
/// element, and a single-quoted href is valid XML.
#[test]
fn the_element_name_must_end_and_single_quotes_count() {
    use super::xinclude_hrefs;
    assert!(xinclude_hrefs("<includes href=\"x.xml\"/>").is_empty());
    assert_eq!(
        xinclude_hrefs("<xi:include href='y.xml'/>"),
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
    let got = xinclude_closure(&d, &[std::path::PathBuf::from("main.xml")], 4096);
    assert!(got.is_empty(), "expected nothing to upload, got {got:?}");
    let _ = std::fs::remove_dir_all(&d);
}
