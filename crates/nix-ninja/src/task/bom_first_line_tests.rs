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
