use super::rust_crate_root;
use std::fs;
use std::path::{Path, PathBuf};

fn rust_module_files(root: &Path) -> Vec<PathBuf> {
    super::rust_module_files(root, &mut |p| fs::read_to_string(p).ok(), &|p| p.is_file())
}

/// mesa 26.3.2's nouveau headers crate: the root and its modules are
/// produced and none is on disk. Read through the producers' copies they
/// are found, nested ones included; a module named nowhere is not.
/// Control: the same walk over the disk alone finds nothing.
#[test]
fn a_produced_crate_root_names_the_produced_modules_it_declares() {
    let b = Path::new("/nn-absent/build/src/nouveau/headers");
    let produced: std::collections::HashMap<PathBuf, &str> = [
        (
            b.join("lib.rs"),
            "mod nvh_hwref_gp100_mmu;\npub mod nvh_classes_cl85b5;\n",
        ),
        (b.join("nvh_hwref_gp100_mmu.rs"), "pub const X: u32 = 1;\n"),
        (b.join("nvh_classes_cl85b5.rs"), "mod mthd;\n"),
        (b.join("nvh_classes_cl85b5/mthd.rs"), ""),
        (b.join("nvh_unnamed.rs"), ""),
    ]
    .into_iter()
    .collect();
    let mut got = super::rust_module_files(
        &b.join("lib.rs"),
        &mut |p| produced.get(p).map(|t| t.to_string()),
        &|p| produced.contains_key(p),
    );
    got.sort();
    assert_eq!(
        got,
        vec![
            b.join("nvh_classes_cl85b5/mthd.rs"),
            b.join("nvh_classes_cl85b5.rs"),
            b.join("nvh_hwref_gp100_mmu.rs"),
        ]
    );
    assert!(rust_module_files(&b.join("lib.rs")).is_empty());
}

/// syn 2.0.87's crate root declares its generated modules inside an
/// inline `mod gen { ... }` (lines verbatim, doc comments shortened), so
/// rustc reads them from `gen/`. A brace inside a doc comment, a string
/// or a char literal does not move the depth, and a declaration after the
/// inline module closes resolves beside the root again. Controls:
/// `src/clone.rs` and `src/verbatim2.rs` exist and are not read.
#[test]
fn a_module_declared_inside_an_inline_module_is_read_from_its_directory() {
    let d = std::env::temp_dir().join(format!("nn-rust-inline-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    let s = d.join("src");
    fs::create_dir_all(s.join("gen")).unwrap();
    let w = |rel: &str, text: &str| fs::write(s.join(rel), text).unwrap();
    w(
            "lib.rs",
            "#[cfg(all(any(feature = \"full\", feature = \"derive\"), feature = \"parsing\"))]\nmod verbatim;\n\n\
             #[rustfmt::skip] // https://github.com/rust-lang/rustfmt/issues/6176\nmod gen {\n\
             \x20   /// pub trait Fold {\n\
             \x20   #[cfg(feature = \"visit-mut\")]\n    #[cfg_attr(docsrs, doc(cfg(feature = \"visit-mut\")))]\n    #[rustfmt::skip]\n    pub mod visit_mut;\n\n\
             \x20   const S: &str = \"{\"; const C: char = '}';\n\
             \x20   #[cfg(feature = \"clone-impls\")]\n    #[rustfmt::skip]\n    mod clone;\n}\n\n\
             mod whitespace;\n",
        );
    w("verbatim.rs", "\n");
    w("whitespace.rs", "\n");
    w("gen/visit_mut.rs", "\n");
    w("gen/clone.rs", "\n");
    w("clone.rs", "\n");
    w("verbatim2.rs", "\n");
    let mut got = rust_module_files(&s.join("lib.rs"));
    got.sort();
    let _ = fs::remove_dir_all(&d);
    let mut want: Vec<PathBuf> = [
        "gen/clone.rs",
        "gen/visit_mut.rs",
        "verbatim.rs",
        "whitespace.rs",
    ]
    .iter()
    .map(|r| s.join(r))
    .collect();
    want.sort();
    assert_eq!(got, want);
}

/// An include cycle spelled through a climb is one file, walked once,
/// never until the walk's limit.
#[test]
fn a_climbing_include_cycle_is_walked_once() {
    let d = std::env::temp_dir().join(format!("nn-rust-cycle-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(d.join("x")).unwrap();
    fs::write(d.join("main.rs"), "include!(\"x/a.rs\");\n").unwrap();
    fs::write(d.join("x/a.rs"), "include!(\"../x/a.rs\");\n").unwrap();
    let got = rust_module_files(&d.join("main.rs"));
    let _ = fs::remove_dir_all(&d);
    assert_eq!(got, vec![d.join("x/a.rs")]);
}

#[test]
fn a_crate_root_names_every_module_file_rustc_reads_and_nothing_else() {
    let d = std::env::temp_dir().join(format!("nn-rust-mods-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    let p = d.join("ptp");
    fs::create_dir_all(p.join("args")).unwrap();
    fs::create_dir_all(p.join("clock")).unwrap();
    fs::create_dir_all(p.join("x")).unwrap();
    let w = |rel: &str, text: &str| fs::write(p.join(rel), text).unwrap();
    w(
            "main.rs",
            "// mod commented;\nmod log;\npub(crate) mod args;\npub mod clock;\n\
             #[path = \"x/y.rs\"]\nmod z;\nconst D: &str = include_str!(\"data.txt\");\nfn main() {}\n\
             #[cfg(unix)] mod sys;\n#[cfg_attr(feature = \"f\", path = \"x/imp.rs\")]\n#[allow(dead_code)]\nmod imp;\n\
             #[cfg(not(unix))]\nfn after_an_attribute() {}\nmod later;\n\
             #[cfg(unix)] #[path = \"x/two.rs\"] mod two;\n",
        );
    w("sys.rs", "\n");
    w("x/imp.rs", "\n");
    w("later.rs", "\n");
    w("x/two.rs", "\n");
    w("two.rs", "\n");
    w("imp.rs", "\n");
    // Control: a plain `#[path]` is unconditional, so `z.rs` is never read.
    w("z.rs", "\n");
    w("log.rs", "pub fn f() {}\n");
    w("args.rs", "mod inner;\n");
    w("args/inner.rs", "\n");
    w("clock/mod.rs", "\n");
    w("x/y.rs", "\n");
    w("data.txt", "x\n");
    w("commented.rs", "\n");
    w("unrelated.rs", "\n");
    let mut got = rust_module_files(&p.join("main.rs"));
    got.sort();
    let mut want: Vec<PathBuf> = [
        "args.rs",
        "args/inner.rs",
        "clock/mod.rs",
        "data.txt",
        "imp.rs",
        "later.rs",
        "log.rs",
        "sys.rs",
        "x/imp.rs",
        "x/two.rs",
        "x/y.rs",
    ]
    .iter()
    .map(|r| p.join(r))
    .collect();
    want.sort();
    let _ = fs::remove_dir_all(&d);
    assert_eq!(got, want);

    let argv: Vec<String> = "rustc -C linker=gcc --crate-type bin --edition=2018 --crate-name t \
             --emit dep-info=t.d --cfg 'x=\"y\"' --extern c=libc.rlib -L libs ../libs/ptp/main.rs"
        .split(' ')
        .map(String::from)
        .collect();
    assert_eq!(
        rust_crate_root(&argv).as_deref(),
        Some("../libs/ptp/main.rs")
    );
    let gcc: Vec<String> = ["gcc", "-c", "a.rs"].map(String::from).to_vec();
    assert_eq!(
        rust_crate_root(&gcc),
        None,
        "only a rustc or cbindgen run has a crate root"
    );
}

/// mesa 26.3.2's `nil.h` edge (B, task `wnhw33n2`), argv verbatim: the
/// root is the positional `lib.rs` past `--`, and no flag value is read
/// as one. Controls: a crate directory argument has no root, and a
/// `.rs` that is a flag's value is not one.
#[test]
fn a_cbindgen_run_names_its_crate_root() {
    let words = |s: &str| shell_words::split(s).unwrap();
    let real = words(
            "/nix/store/qiiy6rlqnwf56qm6dfjdqy971np9akfl-rust-cbindgen-0.29.4/bin/cbindgen -q --config ../src/nouveau/nil/cbindgen.toml --lang c --output src/nouveau/nil/nil.h --depfile src/nouveau/nil/nil.h.d -- ../src/nouveau/nil/lib.rs",
        );
    assert_eq!(
        rust_crate_root(&real).as_deref(),
        Some("../src/nouveau/nil/lib.rs")
    );
    assert_eq!(rust_crate_root(&words("cbindgen -o x.h ../crate")), None);
    assert_eq!(
        rust_crate_root(&words("cbindgen --metadata m.rs -o x.h")),
        None
    );
    // What follows `||` is another command's arguments.
    assert_eq!(
        rust_crate_root(&words("cbindgen -o x.h || cp fallback.rs x.h")),
        None
    );
}
