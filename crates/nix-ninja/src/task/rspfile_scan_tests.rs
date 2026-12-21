use super::*;

/// The libQt6WebEngineCore link's objects.rsp, as GN writes it: every
/// token double-quoted. A whitespace split left the quotes on, and all
/// 6,516 tokens failed `is_file`.
#[test]
fn a_gn_response_file_tokenizes_to_bare_paths() {
    let content = "\"/build/source/build/obj/a.o\"\n\"/build/source/build/obj/b c.o\"\n";
    assert_eq!(
        rsp_tokens(content, "objects.rsp"),
        vec![
            "/build/source/build/obj/a.o".to_string(),
            "/build/source/build/obj/b c.o".to_string(),
        ]
    );
}

#[test]
fn unbalanced_quoting_keeps_the_whitespace_split() {
    assert_eq!(
        rsp_tokens("a.o \"b.o", "x.rsp"),
        vec!["a.o".to_string(), "\"b.o".to_string()]
    );
}

/// GN's spelling for an object whose source sits outside its root
/// repeats an ancestor of the build dir mid-token; only the leading
/// one is relativized.
#[test]
fn a_token_is_rebased_at_its_leading_ancestor_only() {
    let bd = Path::new("/build/source/build");
    assert_eq!(
        rsp_token_rebased("/build/source/build/obj/ABS_PATH/build/source/src/x.o", bd),
        "obj/ABS_PATH/build/source/src/x.o"
    );
    assert_eq!(rsp_token_rebased("/build/source/src/y.h", bd), "../src/y.h");
    assert_eq!(rsp_token_rebased("/build/source", bd), "..");
    assert_eq!(rsp_token_rebased("/build/source/build", bd), ".");
    assert_eq!(rsp_token_rebased("/build/other/z", bd), "/build/other/z");
    assert_eq!(
        rsp_token_rebased("/build/sourcex/z", bd),
        "/build/sourcex/z"
    );
    assert_eq!(rsp_token_rebased("obj/a.o", bd), "obj/a.o");
}
