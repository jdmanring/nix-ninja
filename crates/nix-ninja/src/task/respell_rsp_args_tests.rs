use super::*;

// qtbase 6.11.2's moc edge, verbatim shape: the cd target sits above the
// build dir, so `rewrite_cmdline` drops the prologue and the discovery
// argv is `[moc, @params]` while the original is five tokens long.
const ORIG: &str = "cd /build/q/src/corelib && /build/q/build/libexec/moc \
                        @/build/q/build/src/corelib/kernel/moc_qobject.cpp_parameters_Release";

#[test]
fn a_dropped_cd_prologue_still_suffixes_the_rsp_argument() {
    let rewritten = rewrite_cmdline(ORIG, Path::new("/build/q/build"));
    let args = shell_words::split(&rewritten).unwrap();
    assert!(
        args[0] != "cd",
        "fixture must drop the prologue: {rewritten}"
    );
    let at = args.iter().position(|a| a.starts_with('@')).unwrap();
    let out = respell_rsp_args(ORIG, &[args.len() - at]).unwrap();
    assert!(out.ends_with("cpp_parameters_Release.nn-rsp"), "{out}");
    assert!(out.starts_with("cd /build/q/src/corelib && "), "{out}");
}

#[test]
fn a_kept_prologue_suffixes_the_same_token() {
    let orig = "cd sub && moc @params";
    let out = respell_rsp_args(orig, &[1]).unwrap();
    assert_eq!(out, "cd sub && moc @params.nn-rsp");
}
