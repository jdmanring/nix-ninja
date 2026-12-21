use super::new_built_file;
use harmonia_store_derivation::derived_path::SingleDerivedPath;
use harmonia_store_path::StorePath;
use std::path::PathBuf;

fn dummy_drv() -> SingleDerivedPath {
    SingleDerivedPath::Opaque(
        "zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz-x.drv"
            .parse::<StorePath>()
            .unwrap(),
    )
}

#[test]
fn wl_groups_yield_files_and_skip_output_flags() {
    // json-c, 2026-08-23: the version script travels inside a -Wl
    // group. Both spellings parse; output-taking flags' values are
    // never candidates in either spelling; a soname's value is a NAME
    // and never a candidate (a file of that name exists in any pass
    // after the alias is placed, so an existence check cannot reject it).
    assert_eq!(
        super::wl_file_candidates("--version-script,/src/json-c.sym"),
        vec!["/src/json-c.sym"]
    );
    assert_eq!(
        super::wl_file_candidates("--version-script=/src/json-c.sym"),
        vec!["/src/json-c.sym"]
    );
    assert_eq!(
        super::wl_file_candidates("--dependency-file,x/link.d,-soname,libx.so.5"),
        Vec::<&str>::new()
    );
    assert_eq!(
        super::wl_file_candidates("-soname=libx.so.5,--version-script,/s/x.map"),
        vec!["/s/x.map"]
    );
    assert_eq!(
        super::wl_file_candidates("--dependency-file=x/link.d,-Bsymbolic-functions"),
        Vec::<&str>::new()
    );
}

/// libssh-0.12.2, and the token arrives with its quotes attached.
///
/// `target_link_libraries(ssh PRIVATE "-Wl,--version-script,\\"${MAP_PATH}\\"")`
/// puts literal double quotes inside LINK_LIBRARIES, so build.ninja
/// carries them and this parser sees them - the cmdline at that call site
/// is raw ninja text and is never shell-split. The map is named ONCE in
/// the whole ninja file, inside that flag, so nothing else can declare it.
///
/// The failure names a file that is present the whole time:
/// `ld.bfd: cannot open linker script file
/// /build/libssh-0.12.2/src/libssh.map: No such file or directory`,
/// with the map 14,965 bytes in the outer tree and absent from the task's
/// 98 declared inputs.
///
/// THE CONTROL SAYS QUOTES AND NOT PLACEMENT. Twenty unquoted links in
/// the same round succeeded, one of them
/// `-Wl,--version-script,/build/source/p11-kit/p11-module.map`, which is
/// also a source-root file outside the build directory. Across 425,031
/// log lines there is exactly one `cannot open linker script`.
#[test]
fn linker_files_are_read_from_xlinker_pairs_and_the_rspfile() {
    let cands = |cmd: &str, rsp: Option<&str>| -> Vec<String> {
        super::linker_arg_groups(cmd, rsp)
            .iter()
            .flat_map(|g| super::wl_file_candidates(g))
            .map(str::to_string)
            .collect()
    };
    // qemu 11.1.2's emulator link (B, task `c37y57n6`): meson writes the
    // link arguments to the rspfile, the symbol list as an -Xlinker pair.
    let rsp = "-o qemu-system-i386 a.o -Wl,--as-needed -Xlinker \
                   --dynamic-list=plugins/qemu-plugin.symbols /s/libz.so -lm";
    assert_eq!(
        cands("gcc -m64 @qemu-system-i386.rsp", Some(rsp)),
        vec!["plugins/qemu-plugin.symbols"]
    );
    assert!(cands("gcc -m64 @qemu-system-i386.rsp", None).is_empty());
    // The command line is still read, first.
    assert_eq!(
        cands("gcc -Wl,--version-script,x.map a.o", Some("-Xlinker y.map")),
        vec!["x.map", "y.map"]
    );
    // A flag and its value in separate pairs.
    assert_eq!(
        cands("gcc -Xlinker --dynamic-list -Xlinker d.list a.o", None),
        vec!["d.list"]
    );
    // A run of pairs is one list, so a map the linker writes stays an
    // output even when its flag sits in the pair before it.
    assert!(cands("gcc -Xlinker -Map -Xlinker out.map a.o", None).is_empty());
    // A run ends at the first other word: `-o`'s value is no linker arg.
    assert!(cands("gcc -Xlinker -Map -Xlinker out.map -o x.so a.o", None).is_empty());
    assert_eq!(
        cands("gcc -Xlinker --dynamic-list -Xlinker d.list x.map", None),
        vec!["d.list"]
    );
}

#[test]
fn a_quoted_wl_path_is_still_a_candidate() {
    assert_eq!(
        super::wl_file_candidates("--version-script,\"/build/libssh-0.12.2/src/libssh.map\""),
        vec!["/build/libssh-0.12.2/src/libssh.map"],
        "quotes belong to the ninja text, not to the file name"
    );
    assert_eq!(
        super::wl_file_candidates("--version-script=\"/src/json-c.sym\""),
        vec!["/src/json-c.sym"]
    );
    assert_eq!(
        super::wl_file_candidates("--version-script,'/src/json-c.sym'"),
        vec!["/src/json-c.sym"]
    );
    // Stripping happens BEFORE the leading-dash test, so a quoted flag is
    // still not a candidate. Without that ordering this widening would
    // hand every quoted linker option to an existence check.
    assert_eq!(
        super::wl_file_candidates("\"-Bsymbolic-functions\""),
        Vec::<&str>::new(),
        "a quoted FLAG is not a path"
    );
}

/// krb5-1.22.2 through the compiler shim, and the fork's own test for
/// this class covers a spelling the shim does not emit.
///
/// The rule `.c.so:` compiles as `gcc ... -c $< -o $*.so.o`, so the edge
/// output is `threads.so.o` and not `threads.so`. Both contain `.so.`,
/// so `link_shaped_outputs` calls each a link and switches header
/// discovery off - the task then declared exactly `threads.c` and died on
/// `threads.c:28:10: fatal error: k5-platform.h: No such file or
/// directory`. Its driver line reads `nar 1/1 sent, scan 0/0 parsed`, and
/// of 6,227 stats lines in that round exactly three read `scan 0/0`.
///
/// So the rescue rests entirely on `command_is_compile` finding the `-c`,
/// which is what this pins. The existing test asserts `-o threads.so`;
/// the shape that actually failed is asserted here.
#[test]
fn the_shims_object_suffix_is_still_a_compile() {
    let cmd = "/nix/store/aaaa-gcc/bin/gcc -fPIC -DPIC -I../../include \
             -c threads.c -o threads.so.o";
    assert!(
        super::command_is_compile(Some(cmd)),
        "the -c is what tells a .so.o compile from a link"
    );
    // The negative side of the same predicate: a real link carries none.
    assert!(!super::command_is_compile(Some(
        "/nix/store/aaaa-gcc/bin/gcc -shared -o libssh.so.4 a.o b.o"
    )));
    // And a shell's own -c must never count, or every shell-wrapped LINK
    // reads as a compile - the regression 618a686 exists for.
    assert!(!super::command_is_compile(Some(
        "/bin/sh -c \"gcc -shared -o libssh.so.4 a.o\""
    )));
}

/// THE DOUBLE-NAMED STORE PATH, pinned at the line that mints it.
///
/// openblas' installPhase died on
/// `add_to_store of "2j9lfgwk...-sgtts2.f.o"`, and the name in that
/// message is the diagnosis: a materialized build product is a symlink
/// into the store, so canonicalizing it yields the store FILE, whose
/// basename already carries a hash.
///
/// The daemon-side half is why this matters beyond tidiness. Every
/// DISTINCT path a builder-rpc client adds is bind-mounted into the
/// derivation's mount namespace and deduped per goal, so a re-add under a
/// fresh name takes a fresh mount, and the ENOSPC openblas reported was
/// `move_mount(2)` hitting `fs/mount-max` rather than a full disk.
#[test]
fn an_upload_is_named_for_the_path_asked_about() {
    let canonical = std::path::Path::new("/nix/store/syw437nmaaaaaaaaaaaaaaaaaaaaaaaa-sgtts2.f.o");
    assert_eq!(
        super::opaque_upload_name("lapack-netlib/TESTING/sgtts2.f.o", canonical),
        "sgtts2.f.o",
        "naming from the canonical path is what nests a second hash"
    );
}

/// The fallback is not decorative: a spelling with no file name at all
/// must still yield a legal store name rather than an empty one.
///
/// AND IT STILL CARRIES THE HASH, which is asserted rather than fixed.
/// The fallback reaches for the canonical basename, so on a store file it
/// reproduces exactly the double name this change exists to stop. That is
/// acceptable only because it fires when the source spelling has NO file
/// name - `..` or the empty string - which no caller produces for a
/// materialized build product. Asserted so that if a caller ever does,
/// this reads as the known ceiling rather than as the fix having failed.
/// DEFER(a caller reaches this with a store path): strip a leading store
/// hash in the fallback.
#[test]
fn a_nameless_spelling_falls_back_to_the_resolved_file() {
    let canonical = std::path::Path::new("/nix/store/aaaa-libfoo.so.1");
    assert_eq!(
        super::opaque_upload_name("..", canonical),
        "aaaa-libfoo.so.1",
        "the fallback keeps the resolved basename, hash and all"
    );
    assert_eq!(super::opaque_upload_name("", canonical), "aaaa-libfoo.so.1");
}

/// An ordinary source file is unaffected, which is the regression this
/// widening could plausibly cause: the two spellings agree, so every
/// upload that was already correct keeps the name it had and the banked
/// objects that depend on it do not move.
#[test]
fn an_ordinary_file_keeps_the_name_it_had() {
    let canonical = std::path::Path::new("/build/source/src/util.c");
    assert_eq!(super::opaque_upload_name("src/util.c", canonical), "util.c");
}

#[test]
fn rel_path_never_climbs() {
    // An out-of-build-dir output keeps its climb in build_path (a
    // sandbox location) and must NOT keep it in rel_path (a location
    // inside the store output): carried verbatim, the producer copies
    // to $out/../... (outside the output, silently empty result) and
    // the consumer reads store-path/../... (cannot exist). openfec,
    // server edition attempt 8, 2026-08-23.
    let df = new_built_file(
        dummy_drv(),
        PathBuf::from("../bin/Release/libopenfec.so.1.4.2"),
    );
    assert_eq!(
        df.build_path,
        PathBuf::from("../bin/Release/libopenfec.so.1.4.2")
    );
    assert_eq!(
        df.rel_path,
        Some(PathBuf::from(".nn-up/bin/Release/libopenfec.so.1.4.2"))
    );
}

#[test]
fn in_tree_output_keeps_rel_path_equal() {
    let df = new_built_file(dummy_drv(), PathBuf::from("src/main.o"));
    assert_eq!(df.rel_path, Some(PathBuf::from("src/main.o")));
}
