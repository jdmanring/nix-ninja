//! THE WIRING THROUGH `scan_c_includes`, the walk `discover_c_includes`
//! runs: a unit opening with a byte order mark declares the header its
//! first line names and that header's own includes, and a unit without
//! one gets the walk's answer unchanged.
use super::{scan_c_includes, Scratch};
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

fn walks(cmd: &str, unit: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let fixed = scan_c_includes(cmd, vec![unit.into()], None, None, Path::new("/nix/store"))
        .unwrap()
        .includes;
    let unfixed =
        deps_infer::c_include_parser::retrieve_c_includes_checked(cmd, vec![unit.into()], None)
            .unwrap()
            .includes;
    (fixed, unfixed)
}

#[test]
fn a_byte_order_mark_first_line_include_is_declared_with_its_closure() {
    let d = Scratch::new(format!("nn-bom-hit-{}", std::process::id()));
    let line = [BOM, b"#include \"h.h\""].concat();
    let (cmd, unit) = fixture(&d, "num_cvt.cpp", &line);
    let (fixed, unfixed) = walks(&cmd, &unit);
    // The fixture reaches the defect: the scanner alone misses the line.
    assert!(
        !unfixed.iter().any(|p| p.ends_with("h.h")),
        "the scanner already reads the marked line: {unfixed:?}"
    );
    let inc = d.join("inc");
    for h in ["h.h", "g.h"] {
        assert!(
            fixed.contains(&inc.join(h)),
            "{h} must be declared: {fixed:?}"
        );
    }
}

#[test]
fn a_unit_without_a_marked_include_line_keeps_the_walks_answer() {
    let d = Scratch::new(format!("nn-bom-ctl-{}", std::process::id()));
    // No mark: the scanner reads the line itself.
    let (cmd, unit) = fixture(&d, "plain.cpp", b"#include \"h.h\"");
    let (fixed, unfixed) = walks(&cmd, &unit);
    assert_eq!(fixed, unfixed);
    assert!(fixed.iter().any(|p| p.ends_with("g.h")), "{fixed:?}");
    // A mark over a line that is no include: nothing to add.
    let line = [BOM, b"// comment"].concat();
    let (cmd, unit) = fixture(&d, "comment.cpp", &line);
    let (fixed, unfixed) = walks(&cmd, &unit);
    assert_eq!(fixed, unfixed);
    assert_eq!(fixed, vec![unit]);
}

/// A marked first line that names a header the walk reached by another line
/// adds nothing: what the walk reached is what the pass starts from.
#[test]
fn a_marked_include_the_walk_already_reached_is_not_declared_again() {
    let d = Scratch::new(format!("nn-bom-known-{}", std::process::id()));
    let lines = [BOM, b"#include \"h.h\"\n#include \"h.h\""].concat();
    let (cmd, unit) = fixture(&d, "twice.cpp", &lines);
    let (fixed, unfixed) = walks(&cmd, &unit);
    assert!(unfixed.contains(&d.join("inc/h.h")), "{unfixed:?}");
    assert_eq!(fixed, unfixed);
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
    let store = Path::new("/nix/store");
    let reached = |declared| {
        scan_c_includes(&cmd, vec![unit.clone()], None, declared, store)
            .unwrap()
            .includes
    };
    assert!(!reached(None).contains(&d.join("inc/h.h")));
    assert!(reached(Some(&declared)).contains(&d.join("inc/h.h")));
}
