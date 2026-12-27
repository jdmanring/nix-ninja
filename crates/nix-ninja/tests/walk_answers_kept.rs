//! What a header's includes resolve to is kept from one walk to the next. It
//! is given again while the header is as it was read and the build makes the
//! same files of its names, and in no other case. One test, alone in its
//! process: `outside_stands` is one switch for all threads.

use deps_infer::c_include_parser::{outside_stands, retrieve_c_includes_checked};
use rustc_hash::FxHashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[test]
fn a_kept_answer_is_given_again_only_while_it_holds() {
    let d = std::env::temp_dir().join(format!("nn-walk-kept-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    for sub in ["src", "build/gen", "made"] {
        fs::create_dir_all(d.join(sub)).unwrap();
    }
    let d = fs::canonicalize(&d).unwrap();
    let write = |at: &str, text: &str| fs::write(d.join(at), text).unwrap();
    write("src/u.c", "#include \"a.h\"\n");
    write("src/a.h", "#include \"b.h\"\n");
    write("src/b.h", "");
    write("src/c.h", "");
    let cmd = format!("cc -I{0}/build/gen -c {0}/src/u.c", d.display());
    let walk = |map: Option<&FxHashMap<PathBuf, PathBuf>>| -> String {
        let scan = retrieve_c_includes_checked(&cmd, vec![d.join("src/u.c")], map.map(|m| m as _))
            .unwrap();
        assert_eq!(scan.scans.len(), scan.includes.len());
        let name = |p: &&Path| p.strip_prefix(&d).unwrap().display().to_string();
        scan.includes.iter().map(name).collect::<Vec<_>>().join(" ")
    };

    for _ in 0..3 {
        assert_eq!(walk(None), "src/u.c src/a.h src/b.h");
    }
    write("src/a.h", "#include \"b.h\"\n#include \"c.h\"\n");
    for _ in 0..2 {
        assert_eq!(walk(None), "src/u.c src/a.h src/b.h src/c.h");
    }

    // A source stands as it was first read until the period ends.
    outside_stands(Some(&d.join("build")), &[]);
    for _ in 0..2 {
        assert_eq!(walk(None), "src/u.c src/a.h src/b.h src/c.h");
    }
    write("src/a.h", "#include \"c.h\"\n");
    assert_eq!(walk(None), "src/u.c src/a.h src/b.h src/c.h");
    outside_stands(None, &[]);
    for _ in 0..2 {
        assert_eq!(walk(None), "src/u.c src/a.h src/c.h");
    }

    // More builds than one header keeps answers for, each making a file of
    // the included name of its own.
    write("src/a.h", "#include <made.h>\n");
    let key = d.join("build/gen/made.h");
    let maps: Vec<FxHashMap<PathBuf, PathBuf>> = (0..12)
        .map(|n| {
            let copy = d.join(format!("made/{n}.h"));
            fs::write(&copy, "").unwrap();
            [(key.clone(), copy)].into_iter().collect()
        })
        .collect();
    for (n, map) in (0..12).zip(&maps).chain((0..12).zip(&maps)) {
        for _ in 0..2 {
            let want = format!("src/u.c src/a.h build/gen/made.h made/{n}.h");
            assert_eq!(walk(Some(map)), want);
        }
    }
    assert_eq!(walk(None), "src/u.c src/a.h");
    assert!(!Path::new(&key).exists());
    fs::remove_dir_all(&d).ok();
}
