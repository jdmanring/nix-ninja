use super::{gen_dynamic_list_writes_checked, undeclared_output_refusal, undeclared_outputs};
use std::path::{Path, PathBuf};

/// compiler-rt 21.1.8's msan_cxx export-list edge, argv verbatim from its
/// task drv (`dk19s3k1`, B): the list is written beside the archive, the
/// edge declares only the stamp. Controls: the other spellings argparse
/// takes, a run naming no output (refused), and a command that runs no
/// gen_dynamic_list.py.
#[test]
fn the_export_list_a_gen_dynamic_list_run_writes_is_declared() {
    let b = Path::new("/build/compiler-rt-src-21.1.8/compiler-rt/build");
    let head = "cd /build/compiler-rt-src-21.1.8/compiler-rt/lib/msan && /nix/store/phzh0ymkfypfmmcgcdmj6rhd73iypiax-python3-3.14.10/bin/python3.14 /build/compiler-rt-src-21.1.8/compiler-rt/lib/sanitizer_common/scripts/gen_dynamic_list.py --extra msan.syms.extra /build/compiler-rt-src-21.1.8/compiler-rt/build/lib/linux/libclang_rt.msan_cxx-x86_64.a --nm-executable /nix/store/2kc8y3acq22x2s36q52haxkagvvkj8ag-gcc-wrapper-16.2.0/bin/nm";
    let list = "/build/compiler-rt-src-21.1.8/compiler-rt/build/lib/linux/libclang_rt.msan_cxx-x86_64.a.syms";
    let tail = "&& /nix/store/g19cd27vf7sznmddvsj05gvgjbf0z9ma-cmake-4.5.0/bin/cmake -E touch /build/compiler-rt-src-21.1.8/compiler-rt/build/lib/msan/clang_rt.msan_cxx-x86_64.syms-stamp";
    let want = vec![PathBuf::from(
        "lib/linux/libclang_rt.msan_cxx-x86_64.a.syms",
    )];
    let real = format!("{head} -o {list} {tail}");
    assert_eq!(gen_dynamic_list_writes_checked(&real, b).unwrap(), want);
    for spelled in [
        format!("--output {list}"),
        format!("--output={list}"),
        format!("-o{list}"),
    ] {
        let c = format!("{head} {spelled} {tail}");
        assert_eq!(gen_dynamic_list_writes_checked(&c, b).unwrap(), want, "{c}");
    }
    assert!(undeclared_output_refusal(&format!("{head} {tail}"), b).is_err());
    assert!(undeclared_output_refusal(&real, b).is_ok());
    assert!(
        gen_dynamic_list_writes_checked("cmake -E touch x.syms-stamp", b)
            .unwrap()
            .is_empty()
    );
    // The wiring: the stamp edge's undeclared outputs carry the list.
    let stamp = [PathBuf::from(
        "lib/msan/clang_rt.msan_cxx-x86_64.syms-stamp",
    )];
    assert!(undeclared_outputs(&stamp, Some(&real), b).contains(&want[0]));
}

/// shaderc 2026.1's `build-version` custom target, argv verbatim from
/// its task drv (`r0ksr10q`, B): the header is the last argument and the
/// only declared output is the phony stamp. SPIRV-Tools' two-argument
/// form names its output last too; a path outside the build dir and a
/// command running no such script declare nothing.
#[test]
fn the_header_an_update_build_version_run_writes_is_declared() {
    use super::update_build_version_writes;
    let b = Path::new("/build/source/build");
    let real = "cd /build/source/build && /nix/store/phzh0ymkfypfmmcgcdmj6rhd73iypiax-python3-3.14.10/bin/python3.14 /build/source/utils/update_build_version.py dummy dummy dummy /build/source/build/build-version.inc";
    let want = vec![PathBuf::from("build-version.inc")];
    assert_eq!(update_build_version_writes(real, b), want);
    let spirv = "cd /build/source/build/source && python3 ../../utils/update_build_version.py ../../CHANGES build-version.inc";
    assert_eq!(
        update_build_version_writes(spirv, b),
        vec![PathBuf::from("source/build-version.inc")]
    );
    assert!(update_build_version_writes(
        "python3 /s/utils/update_build_version.py a /tmp/v.inc",
        b
    )
    .is_empty());
    assert!(update_build_version_writes("cmake -E touch CMakeFiles/build-version", b).is_empty());
    let stamp = [PathBuf::from("CMakeFiles/build-version")];
    assert!(undeclared_outputs(&stamp, Some(real), b).contains(&want[0]));
    // Declared is not delivered: `main.cc` depends on the stamp alone,
    // so the header reaches it only by riding the stamp's co-outputs.
    assert!(super::riding_files(&stamp, real, b, &[]).contains(&want[0]));
}
