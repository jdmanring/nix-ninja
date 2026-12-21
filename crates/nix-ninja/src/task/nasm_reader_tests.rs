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
    let (incs, srcs) = nasm_invocation(&argv).unwrap();
    assert_eq!(incs, vec!["../gst/deinterlace", "../gst/deinterlace/x86/"]);
    assert_eq!(srcs, vec!["../gst/deinterlace/x86/yadif.asm"]);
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
    );
    assert_eq!(
        got,
        vec![x86.join("x86inc.asm").to_string_lossy().into_owned()]
    );
    // THE CONTROL: without the root the include is not reached.
    let bare = nasm_referenced_paths(&build, Path::new(""), &[], &["../gst/x86/yadif.asm".into()]);
    assert!(bare.is_empty(), "{bare:?}");
    let _ = fs::remove_dir_all(&d);
}
