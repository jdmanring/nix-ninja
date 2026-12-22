//! What scripts read beside themselves, and how text is read at all.

use super::{read_text, Scratch};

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
