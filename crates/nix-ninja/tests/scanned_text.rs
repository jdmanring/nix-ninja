//! What the include scan read of a file is there for one more reader, once,
//! while the file is as it was. One test, alone in its process: `keep_texts`
//! is one switch for all threads.

use deps_infer::c_include_parser::{file_key, keep_texts, scan_directives, take_text};

#[test]
fn a_scanned_text_is_given_once_for_the_file_it_was_read_from() {
    let d = std::env::temp_dir().join(format!("nn-scanned-text-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let d = std::fs::canonicalize(&d).unwrap();
    // With the mark the scan passes over: the reader gets the file as it is.
    let text = b"\xEF\xBB\xBF#include \"b.h\"\n";
    let [early, late, changed] = ["early.h", "late.h", "changed.h"].map(|name| {
        let path = d.join(name);
        std::fs::write(&path, text).unwrap();
        path
    });
    let key = |p| file_key(p).unwrap();

    assert_eq!(scan_directives(&early).unwrap().directives.len(), 1);
    assert_eq!(
        take_text(&early, key(&early)),
        None,
        "nobody asked for them"
    );
    keep_texts();
    assert_eq!(scan_directives(&late).unwrap().directives.len(), 1);
    assert_eq!(take_text(&late, key(&late)).as_deref(), Some(&text[..]));
    assert_eq!(take_text(&late, key(&late)), None, "a second time");

    scan_directives(&changed).unwrap();
    std::fs::write(&changed, "#include <c.h>\n\n").unwrap();
    assert_eq!(take_text(&changed, key(&changed)), None, "another file now");
    // The one read again takes the place of the one nobody took.
    for text in ["#include <d.h>\n\n\n", "#include <e.h>\n\n\n\n"] {
        std::fs::write(&changed, text).unwrap();
        scan_directives(&changed).unwrap();
    }
    let last = take_text(&changed, key(&changed));
    assert_eq!(last.as_deref(), Some(&b"#include <e.h>\n\n\n\n"[..]));
    assert!(scan_directives(&d.join("absent.h")).is_err());
    let _ = std::fs::remove_dir_all(&d);
}
