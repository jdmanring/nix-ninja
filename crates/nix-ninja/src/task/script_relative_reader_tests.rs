//! What scripts read beside themselves, and how text is read at all.

use super::{cmake_file_reads, read_text, Scratch};

fn tree(name: &str, files: &[(&str, &str)]) -> Scratch {
    let s = Scratch::new(format!("nn-script-rel-{name}-{}", std::process::id()));
    std::fs::create_dir_all(s.join("b")).unwrap();
    for (p, text) in files {
        std::fs::create_dir_all(s.join(p).parent().unwrap()).unwrap();
        std::fs::write(s.join(p), text).unwrap();
    }
    s
}

#[test]
fn text_in_any_encoding_is_read_and_a_binary_is_not() {
    let s = tree("text", &[]);
    let at = |bytes: &[u8]| {
        std::fs::write(s.join("f"), bytes).unwrap();
        read_text(s.join("f")).ok()
    };
    assert_eq!(at("caf\u{e9} x".as_bytes()).as_deref(), Some("caf\u{e9} x"));
    // Latin-1: the name after the byte is still there to be found.
    assert_eq!(at(b"\xe9 import").as_deref(), Some("\u{fffd} import"));
    assert_eq!(at(b"\x7fELF\0\xff"), None);
}

#[test]
fn cmake_file_calls_name_what_they_read() {
    let text = "file(READ \"${D}/a\" X)\nfile(STRINGS b Y REGEX \"z\")\n# file(READ no X)\n\
        file(SHA256 c H)\nfile(COPY \"d\" e DESTINATION no)\nfile(WRITE no \"READ\")\n\
        file(GENERATE OUTPUT no CONTENT x)\nfile(COPY_FILE f no)\n";
    assert_eq!(cmake_file_reads(text), ["${D}/a", "b", "c", "d", "e", "f"]);
}
