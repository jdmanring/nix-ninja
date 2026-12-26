//! A unit opening with a byte order mark declares the header its first line
//! names and that header's own includes, as one without the mark does.
use super::Scratch;
use deps_infer::c_include_parser::retrieve_c_includes_checked;
use std::fs;
use std::path::{Path, PathBuf};

const BOM: &[u8] = b"\xEF\xBB\xBF";

/// `src/<unit>` with `first` as its first line, and `inc/h.h` (reached
/// only through an absolute `-I`) including `inc/g.h`, the qttools
/// litehtml shape.
fn fixture(d: &Path, unit: &str, first: &[u8]) -> (String, PathBuf) {
    let src = d.join("src");
    let inc = d.join("inc");
    fs::create_dir_all(&src).unwrap();
    fs::create_dir_all(&inc).unwrap();
    fs::write(inc.join("h.h"), "#include \"g.h\"\n").unwrap();
    fs::write(inc.join("g.h"), "#define G 1\n").unwrap();
    let mut body = first.to_vec();
    body.extend_from_slice(b"\nint a(void){return G;}\n");
    fs::write(src.join(unit), body).unwrap();
    let cmd = format!("g++ -I{} -c {}", inc.display(), src.join(unit).display());
    (cmd, src.join(unit))
}

fn reached(
    cmd: &str,
    unit: &Path,
    virtual_paths: Option<&rustc_hash::FxHashMap<PathBuf, PathBuf>>,
) -> Vec<PathBuf> {
    retrieve_c_includes_checked(cmd, vec![unit.into()], virtual_paths)
        .unwrap()
        .includes
}

#[test]
fn a_marked_first_line_is_read_as_one_without_the_mark() {
    let d = Scratch::new(format!("nn-bom-hit-{}", std::process::id()));
    for (at, first) in [
        &b"#include \"h.h\""[..],
        b"  #include <h.h>",
        b"#define H \"h.h\"\n#include H",
        b"#include \"h.h\"\n#include \"h.h\"",
        b"// comment",
        b"int a = 0;",
    ]
    .into_iter()
    .enumerate()
    {
        let (cmd, plain) = fixture(&d, &format!("plain{at}.cpp"), first);
        let want = reached(&cmd, &plain, None);
        let (cmd, marked) = fixture(&d, &format!("marked{at}.cpp"), &[BOM, first].concat());
        let got = reached(&cmd, &marked, None);
        assert_eq!(got[0], marked);
        assert_eq!(got[1..], want[1..]);
        let names = at < 4;
        for h in ["h.h", "g.h"] {
            assert_eq!(got.contains(&d.join("inc").join(h)), names, "{at} {got:?}");
        }
    }
}

/// The first line is read from the copy a file is declared at, where it has
/// one: a built file's bytes are in its realised copy, not at its path.
#[test]
fn a_marked_line_is_read_from_the_declared_copy() {
    let d = Scratch::new(format!("nn-bom-copy-{}", std::process::id()));
    let (cmd, unit) = fixture(&d, "plain.cpp", b"int b;");
    let copy = d.join("copy.cpp");
    fs::write(&copy, [BOM, b"#include \"h.h\"\n"].concat()).unwrap();
    let declared = rustc_hash::FxHashMap::from_iter([(unit.clone(), copy)]);
    let h = d.join("inc/h.h");
    assert!(!reached(&cmd, &unit, None).contains(&h));
    assert!(reached(&cmd, &unit, Some(&declared)).contains(&h));
}
