use super::lto_needs_make;

/// Both directions matter: a false negative leaves LTRANS serial, a false
/// positive re-keys derivations that gain nothing from `make`.
#[test]
fn reads_the_parallel_spellings() {
    assert!(lto_needs_make("gcc -flto=8 a.o -o t", None));
    assert!(lto_needs_make("gcc -flto=auto a.o -o t", None));
    assert!(lto_needs_make("gcc -flto=jobserver a.o -o t", None));
    assert!(lto_needs_make(
        "gcc -O2 -flto=24 -march=znver4 a.o -o t",
        None
    ));
    assert!(lto_needs_make(r#"gcc "-flto=8" a.o -o t"#, None));
}

/// Bare `-flto` and `-flto=1` DO need make - measured, after a first
/// version excluded both and left 18 of a round's links serial.
#[test]
fn the_serial_looking_spellings_still_need_make() {
    assert!(lto_needs_make("gcc -flto a.o -o t", None));
    assert!(lto_needs_make("gcc -flto=1 a.o -o t", None));
    assert!(lto_needs_make("gcc -flto= a.o -o t", None));
}

#[test]
fn declines_what_is_not_lto() {
    assert!(!lto_needs_make("gcc -c a.c -o a.o", None));
    // A prefix match would pull this in and re-key every non-LTO link.
    assert!(!lto_needs_make("gcc -fno-lto a.o -o t", None));
    assert!(!lto_needs_make("gcc -fltrans-output-list=x a.o -o t", None));
}

/// THE FLAG IS USUALLY NOT IN THE COMMAND LINE. A gate reading only argv
/// covered 13 links in a round that emitted 57 serial-LTRANS warnings,
/// because nixpkgs' cc-wrapper injects `cc-cflags-before` at exec time.
#[test]
fn the_wrappers_injected_flags_count() {
    let dir = std::env::temp_dir().join(format!("nn-cc-{}", std::process::id()));
    let ns = dir.join("nix-support");
    std::fs::create_dir_all(&ns).unwrap();

    // A wrapper that injects LTO: the gate must fire on a plain command.
    std::fs::write(ns.join("cc-cflags-before"), "-O3 -march=znver4 -flto=8\n").unwrap();
    assert!(lto_needs_make("gcc -o t a.o b.o", Some(dir.as_path())));

    // A wrapper that does not: it must not.
    std::fs::write(ns.join("cc-cflags-before"), "-O3 -march=znver4\n").unwrap();
    assert!(!lto_needs_make("gcc -o t a.o b.o", Some(dir.as_path())));
    // ... but an explicit flag on the command line still wins.
    assert!(lto_needs_make(
        "gcc -flto=auto -o t a.o",
        Some(dir.as_path())
    ));

    // No such file, and no cc at all, must both be handled rather than panic.
    std::fs::remove_file(ns.join("cc-cflags-before")).unwrap();
    assert!(!lto_needs_make("gcc -o t a.o", Some(dir.as_path())));
    assert!(!lto_needs_make("gcc -o t a.o", None));

    std::fs::remove_dir_all(&dir).ok();
}

/// A substring must not trip the gate, which is how a `-Werror` in a
/// command line trips a scanner looking for the word `error`.
#[test]
fn a_substring_is_not_the_flag() {
    assert!(!lto_needs_make("gcc -DFLAGS=-flto=8 -c a.c -o a.o", None));
}
