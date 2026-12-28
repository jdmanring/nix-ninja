use super::*;

#[test]
fn the_failing_argv_names_its_roots_and_source() {
    let argv: Vec<String> = "/nix/store/x-nasm-3.02/bin/nasm -I../gst/deinterlace \
            -I../gst/deinterlace/x86/ -DARCH_X86_64=1 -DPIC -UPREFIX -f elf64 \
            -o gst/deinterlace/libgstdeinterlace.so.p/yadif.asm.o \
            ../gst/deinterlace/x86/yadif.asm"
        .split_whitespace()
        .map(String::from)
        .collect();
    let (incs, srcs, defines) = nasm_invocation(&argv).unwrap();
    assert_eq!(incs, vec!["../gst/deinterlace", "../gst/deinterlace/x86/"]);
    assert_eq!(srcs, vec!["../gst/deinterlace/x86/yadif.asm"]);
    assert_eq!(defines["ARCH_X86_64"], "1");
    // Each value of a flag written as two words, one of them named as a
    // source is.
    let argv: Vec<String> = "nasm -I inc -i inc2 -o out.s a.asm"
        .split(' ')
        .map(String::from)
        .collect();
    let (incs, srcs, _) = nasm_invocation(&argv).unwrap();
    assert_eq!(
        (incs, srcs),
        (vec!["inc".into(), "inc2".into()], vec!["a.asm".into()])
    );
    let cc: Vec<String> = "gcc -c a.s -o a.o".split(' ').map(String::from).collect();
    assert_eq!(nasm_invocation(&cc), None);
}

#[test]
fn an_include_is_resolved_through_the_roots_and_an_absent_one_is_not() {
    let d = std::env::temp_dir().join(format!("nn-nasm-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    let x86 = d.join("src/gst/x86");
    let build = d.join("src/build");
    fs::create_dir_all(&x86).unwrap();
    fs::create_dir_all(&build).unwrap();
    fs::write(
        x86.join("yadif.asm"),
        "%include \"x86inc.asm\"\n%INCLUDE 'gone.asm'\n",
    )
    .unwrap();
    fs::write(x86.join("x86inc.asm"), "; nothing\n").unwrap();
    let got = nasm_referenced_paths(
        &build,
        Path::new(""),
        &["../gst/x86/".into()],
        &["../gst/x86/yadif.asm".into()],
        &HashMap::default(),
    );
    assert_eq!(
        got,
        vec![x86.join("x86inc.asm").to_string_lossy().into_owned()]
    );
    // The control: without the root the include is not reached.
    let bare = nasm_referenced_paths(
        &build,
        Path::new(""),
        &[],
        &["../gst/x86/yadif.asm".into()],
        &HashMap::default(),
    );
    assert!(bare.is_empty(), "{bare:?}");
    let _ = fs::remove_dir_all(&d);
}

/// Measured with nasm 3.02 by `reader-tool-conformance.sh`: a macro names an
/// include, whether `-D`, this file or an included one defines it, and
/// `incbin` reads a file through the same roots.
#[test]
fn a_macro_names_an_include_and_incbin_reads_a_file() {
    let d = Scratch::new(format!("nn-nasm-mac-{}", std::process::id()));
    let put = |n: &str, t: &str| fs::write(d.join(n), t).unwrap();
    put("m.asm", "%include \"cfg.inc\"\n%include FROM_CFG\n%include DEF ; c\nl: INCBIN 'b.bin', 0\n; incbin \"no.bin\"\nxincbin \"no.bin\"\n%include UNKNOWN\n");
    put("cfg.inc", "%define FROM_CFG \"late.inc\"\n");
    for n in ["late.inc", "d.inc", "b.bin", "no.bin", "UNKNOWN"] {
        put(n, "");
    }
    let args: Vec<String> = ["nasm", "-DDEF='\"d.inc\"'", "m.asm"]
        .map(String::from)
        .into();
    let (incs, srcs, defines) = nasm_invocation(&args).unwrap();
    let got = nasm_referenced_paths(&d, Path::new(""), &incs, &srcs, &defines);
    let want =
        ["cfg.inc", "late.inc", "d.inc", "b.bin"].map(|n| d.join(n).to_string_lossy().into_owned());
    assert_eq!(got, want);
}
