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

    // From the working directory a header is named as it is spelled, and by
    // its real path too only where that is another place.
    write("src/a.h", "#include \"b.h\"\n#include <../src/c.h>\n");
    std::os::unix::fs::symlink("src", d.join("link")).unwrap();
    std::env::set_current_dir(d.join("build")).unwrap();
    let relative = |dir: &str| {
        let cmd = format!("cc -I../{dir} -c ../src/u.c");
        let unit = PathBuf::from("../src/u.c");
        write("src/u.c", "#include <a.h>\n");
        let scan = retrieve_c_includes_checked(&cmd, vec![unit], None).unwrap();
        assert_eq!(scan.scans.len(), scan.includes.len());
        let all: Vec<_> = scan
            .includes
            .iter()
            .map(|p| p.display().to_string())
            .collect();
        all.join(" ").replace(d.to_str().unwrap(), "$d")
    };
    outside_stands(Some(&d.join("build")), &[]);
    assert_eq!(
        relative("src"),
        "../src/u.c ../src/a.h ../src/b.h ../src/c.h"
    );
    let linked = relative("link");
    for both in ["../link/a.h $d/src/a.h", "../link/b.h $d/src/b.h"] {
        assert!(linked.contains(both), "{linked}");
    }
    outside_stands(None, &[]);
    fs::remove_dir_all(&d).ok();
}
