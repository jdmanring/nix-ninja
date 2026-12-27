use super::{DerivedFile, InputLines, InputSet, Kinds};
use crate::task::{encoded_build_path, join_encoded_inputs};
use harmonia_store_derivation::derived_path::SingleDerivedPath;
use std::path::{Path, PathBuf};

fn file(store: &str, build: &str) -> DerivedFile {
    let name = format!("00000000000000000000000000000000-{store}");
    DerivedFile::new(
        SingleDerivedPath::Opaque(name.parse().unwrap()),
        PathBuf::from(build),
        None,
    )
}

/// A clone shares the record until one of the two is changed, and the change
/// is that one's alone.
#[test]
fn a_changed_clone_leaves_the_other_as_it_was() {
    let one = file("a", "a.h");
    let mut two = one.clone();
    assert!(std::ptr::eq(&*one, &*two), "one record");
    two.build_path = PathBuf::from("b.h");
    assert_eq!(one.build_path, Path::new("a.h"));
    assert_eq!(two.build_path, Path::new("b.h"));
}

/// A path is found under every spelling `Path` holds equal, by the hash kept
/// from an earlier set as by a new one, and a changed path has a new hash.
#[test]
fn a_kept_hash_is_the_one_its_path_has() {
    let spelled = [
        "a.h", "./a.h", "x/a.h", "x//a.h", "x/./a.h", "x/a.h/", "../a.h", "/x/a.h", "",
    ];
    for one in spelled {
        let mut f = file("a", one);
        let mut set = InputSet::default();
        set.put(f.clone());
        for other in spelled {
            let same = Path::new(one) == Path::new(other);
            assert_eq!(set.contains(Path::new(other)), same, "{one} {other}");
            let mut both = InputSet::default();
            both.put(f.clone());
            both.put_if_absent(&file("b", other));
            assert_eq!(
                both.iter().count(),
                if same { 1 } else { 2 },
                "{one} {other}"
            );
        }
        f.build_path = PathBuf::from("moved.h");
        let mut set = InputSet::default();
        set.put(f);
        assert!(set.contains(Path::new("moved.h")), "{one}");
    }
}

/// The order files are met in is that of a set hashing the path itself: a
/// reader that takes the first of several takes the one it did.
#[test]
fn a_kept_hash_leaves_the_order_as_it_was() {
    let paths = (0..300).map(|i| format!("../d{}/f{i}.h", i % 7));
    let mut set = InputSet::default();
    let mut plain = rustc_hash::FxHashSet::default();
    for p in paths {
        set.put(file("a", &p));
        plain.replace(PathBuf::from(p));
    }
    assert!(set.paths().eq(plain.iter()));
}

/// Each kind is what the reader that asks for it tested by name, and a set
/// answers for one put in either way, and for none it does not hold.
#[test]
fn a_set_gives_the_files_of_a_kind() {
    let paths = [
        "a.py",
        "d/b.py",
        ".py",
        "a.pyc",
        "x.template",
        "t.grd",
        "t.grdp",
        "t.grdx",
        "gcc",
        "d.py/README",
        "n/node_modules/p/bin/p",
        "node_modules.txt",
        "h.h",
        "..",
    ];
    let ext = |p: &str, of: &[&str]| {
        let ext = Path::new(p).extension();
        ext.is_some_and(|e| of.iter().any(|o| e == *o))
    };
    type Holds<'a> = &'a dyn Fn(&str) -> bool;
    let wanted: [(Kinds, Holds); 5] = [
        (Kinds::PYTHON, &|p| ext(p, &["py"])),
        (Kinds::TEMPLATE, &|p| ext(p, &["template"])),
        (Kinds::GRD, &|p| ext(p, &["grd", "grdp"])),
        (Kinds::PROGRAM, &|p| {
            ext(p, &["py"]) || Path::new(p).extension().is_none()
        }),
        (Kinds::NODE_MODULES, &|p| p.contains("node_modules")),
    ];
    for (kind, by_name) in wanted {
        let mut set = InputSet::default();
        for (i, p) in paths.iter().enumerate() {
            assert_eq!(
                set.of_kind(kind).count(),
                paths[..i].iter().filter(|p| by_name(p)).count()
            );
            if i % 2 == 0 {
                set.put(file("a", p));
            } else {
                set.put_if_absent(&file("a", p));
            }
        }
        let all = set
            .iter()
            .filter(|f| by_name(f.build_path.to_str().unwrap()));
        assert!(set.of_kind(kind).eq(all), "{kind:?}");
    }
}

/// One file a build path: `put` takes the place of the one there,
/// `put_if_absent` leaves it.
#[test]
fn a_step_has_one_input_for_a_build_path() {
    let mut set = InputSet::default();
    let store = |set: &InputSet| set.get(Path::new("x/a.h")).map(|f| f.derived_path.clone());
    set.put_if_absent(&file("first", "x/a.h"));
    set.put_if_absent(&file("second", "x/a.h"));
    assert!(store(&set) == Some(file("first", "").derived_path.clone()));
    set.put(file("third", "x/a.h"));
    assert!(store(&set) == Some(file("third", "").derived_path.clone()));
    set.put(file("b", "x/b.h"));
    assert!(set.contains(Path::new("x/b.h")) && set.iter().count() == 2);
    assert!(set.remove(Path::new("x/a.h")) && !set.remove(Path::new("x/a.h")));
    assert_eq!(set.paths().collect::<Vec<_>>(), [Path::new("x/b.h")]);
    assert_eq!(set.into_files().len(), 1);
}

/// The lines of a step answer as a set of the texts does, and a changed file
/// has a line of its own.
#[test]
fn kept_lines_are_the_texts_a_file_encodes_to() {
    let store_dir = harmonia_store_path::StoreDir::default();
    let built = |drv: &str| SingleDerivedPath::Built {
        drv_path: std::sync::Arc::new(file(drv, "").derived_path.clone()),
        output: "out".parse().unwrap(),
    };
    let mut files = vec![
        file("a", "a.h"),
        file("a", "./a.h"),
        file("b", "a.h"),
        file("a", "x:y.h"),
        file("a", ""),
        DerivedFile::new(built("p.drv"), "gen/a.h".into(), Some("sub/a.h".into())),
        DerivedFile::new(built("q.drv"), "gen/a.h".into(), None),
    ];
    let mut moved = files[0].clone();
    assert_eq!(moved.line(&store_dir), files[0].to_encoded(&store_dir));
    moved.build_path = "moved.h".into();
    files.extend([moved, file("a", "a.h")]);

    for step in [1, 2, 4, 5, 7] {
        let mut lines = InputLines::new([], &store_dir);
        let mut texts = std::collections::BTreeSet::new();
        for n in 0..files.len() * 3 {
            let f = &files[n * step % files.len()];
            let text = f.to_encoded(&store_dir);
            assert_eq!(f.line(&store_dir), text);
            assert_eq!(lines.contains(f), texts.contains(&text));
            if n % 3 == 2 {
                assert_eq!(lines.remove(f), texts.remove(&text));
            } else {
                assert_eq!(lines.insert(f), texts.insert(text));
            }
            let pairs = texts.iter().map(|t| (encoded_build_path(t), t.as_str()));
            assert_eq!(lines.joined(), join_encoded_inputs(pairs.collect()));
        }
    }
    for e in [
        "", ":", "::", "a", "a:", "a:b", "a:b:", "a:b:c:d", ":b:c", "é:ü:",
    ] {
        assert_eq!(
            encoded_build_path(e),
            e.split(':').nth(1).unwrap_or(e),
            "{e}"
        );
    }
}
