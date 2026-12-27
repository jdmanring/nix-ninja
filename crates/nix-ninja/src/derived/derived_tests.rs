use super::{
    made_first_each_once, paths_differ, place_of, same_path, DerivedFile, Files, InPlace,
    InputLines, InputSet, Kinds,
};
use crate::task::encoded_build_path;
use harmonia_store_derivation::derivation::Derivation;
use harmonia_store_derivation::derived_path::SingleDerivedPath;
use harmonia_store_path::StoreDir;
use nix_ninja_task::derived_file::ENCODED_LIST_SEP;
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

/// A step's inputs looked through in place answer as a map from each path to
/// itself does, and hold none of the files the step writes.
#[test]
fn inputs_in_place_answer_as_a_map_of_them_does() {
    let paths = [
        "a.h", "x/a.h", "x/./b.h", "../s/c.c", "/abs/d.h", "own.h", "x//own.h",
    ];
    let inputs: Vec<DerivedFile> = paths.iter().map(|p| file("f", p)).collect();
    let outputs = ["own.h", "x/own.h", "a"].map(PathBuf::from);
    let kept = paths.iter().map(PathBuf::from);
    let map: rustc_hash::FxHashMap<PathBuf, PathBuf> = kept
        .filter(|p| !outputs.contains(p))
        .map(|p| (p.clone(), p))
        .collect();
    assert_eq!(map.len(), 5);
    let (map, held): (&dyn Files, &dyn Files) = (&map, &InPlace::new(&inputs, &outputs));
    let sorted = |f: &dyn Files| {
        let mut all: Vec<_> = f
            .entries()
            .map(|(p, at)| (p.to_path_buf(), at.to_path_buf()))
            .collect();
        all.sort();
        all
    };
    for asked in ["x/b.h", "x//a.h", "./a.h", "b.h", "c.c", "x", ""]
        .iter()
        .chain(&paths)
    {
        let asked = Path::new(asked);
        assert_eq!(held.get(asked), map.get(asked), "{asked:?}");
    }
    assert_eq!(sorted(held), sorted(map));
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
        let mut drv = derivation();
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
            let mut want: Vec<_> = texts.iter().map(String::as_str).collect();
            want.sort_by_key(|t| (encoded_build_path(t), *t));
            let want = want.join(ENCODED_LIST_SEP);
            lines.write_to(&mut drv);
            assert_eq!(drv.env[&b"NIX_NINJA_INPUTS"[..]], want.into_bytes());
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

/// Two files of one basename and one content are one store path. Taking out the
/// line of one leaves the path to the other (qtbase 6.11.2's
/// `include/QtCore/QtCore` and its `.syncqt_staging` twin), and what no line
/// names is an input all the same, once.
#[test]
fn a_step_has_the_inputs_its_lines_name() {
    let store_dir = StoreDir::new(Path::new("/nix/store")).unwrap();
    let path = |p: &str| SingleDerivedPath::Opaque(store_dir.parse(p).unwrap());
    let header = path("/nix/store/qfy4xvpy89qp6pd8aj8ywzr7k4hdghqs-QtCore");
    let tool = path("/nix/store/6zd1c66pp1qpjpryc2h3l8qgy3b94h4q-bash");
    let made = SingleDerivedPath::Built {
        drv_path: std::sync::Arc::new(tool.clone()),
        output: "out".parse().unwrap(),
    };
    let shown = DerivedFile::new(header.clone(), "include/QtCore/QtCore".into(), None);
    let staged = DerivedFile::new(header.clone(), "include/.staging/QtCore".into(), None);
    let gen = DerivedFile::new(made.clone(), "gen/a.h".into(), None);
    let mut lines = InputLines::new([&shown, &staged, &gen], &store_dir);
    let others = [tool.clone(), made.clone()].into_iter().collect();
    let placeholder = encoded_path(gen.line(&store_dir));
    let all = [(&made, Some(placeholder)), (&tool, None), (&header, None)];
    assert_eq!(lines.inputs_with(&others), all);
    lines.remove(&shown);
    assert_eq!(lines.inputs_with(&others), all);
    lines.remove(&staged);
    assert_eq!(lines.inputs_with(&others), all[..2]);
    lines.remove(&gen);
    assert_eq!(lines.inputs_with(&others), [(&made, None), (&tool, None)]);
}

fn encoded_path(line: &str) -> &str {
    line.split_once(':').unwrap().0
}

fn derivation() -> Derivation {
    Derivation::new(
        "ninja-build".parse().unwrap(),
        b"x86_64-linux"[..].into(),
        b"/b"[..].into(),
    )
}

/// A derivation read back holds the lines it was written with, each with the
/// input it names, one a step makes among them. A line that names none of the
/// derivation's inputs is an error.
#[test]
fn a_derivation_gives_back_the_lines_written_into_it() {
    let store_dir = StoreDir::new(Path::new("/nix/store")).unwrap();
    let source: SingleDerivedPath = SingleDerivedPath::Opaque(
        store_dir
            .parse("/nix/store/fixs6b76qaj5m5h3xbyjzkgwlqcd5480-a.h")
            .unwrap(),
    );
    let made = SingleDerivedPath::Built {
        drv_path: std::sync::Arc::new(source.clone()),
        output: "out".parse().unwrap(),
    };
    let files = [
        DerivedFile::new(source.clone(), "src/a.h".into(), None),
        DerivedFile::new(source, "b.h".into(), None),
        DerivedFile::new(made.clone(), "gen/a.h".into(), Some("gen/a.h".into())),
    ];
    let mut drv = derivation();
    let paths = InputLines::new(&files, &store_dir);
    assert_eq!(paths.write_to(&mut drv), ["b.h", "gen/a.h", "src/a.h"]);
    let named = files.iter().map(|f| f.derived_path.clone()).collect();
    assert_eq!(drv.inputs, named);

    let read = InputLines::of(&drv, &store_dir).unwrap();
    assert_eq!(read.iter().count(), files.len());
    for file in &files {
        assert!(read.iter().any(|f| f == file));
    }
    drv.inputs.remove(&made);
    assert!(InputLines::of(&drv, &store_dir).is_err());
}

/// What the store does not hold yet is asked again; what it holds is not.
#[test]
fn a_store_directory_is_known_once_it_is_there() {
    let root = std::env::temp_dir().join(format!("nn-store-tree-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let store_dir = StoreDir::new(&root).unwrap();
    let path = root.join("fixs6b76qaj5m5h3xbyjzkgwlqcd5480-a");
    let input = SingleDerivedPath::Opaque(store_dir.parse(path.to_str().unwrap()).unwrap());
    let file = DerivedFile::new(input.clone(), "a".into(), None);
    assert!(!file.is_store_tree(&store_dir));
    std::fs::create_dir(&path).unwrap();
    assert!(file.is_store_tree(&store_dir));
    std::fs::remove_dir(&path).unwrap();
    assert!(file.is_store_tree(&store_dir));
    std::fs::write(&path, "").unwrap();
    let plain = DerivedFile::new(input, "a".into(), None);
    assert!(!plain.is_store_tree(&store_dir));
    std::fs::remove_dir_all(&root).unwrap();
}

/// Files are in the order of their records, whichever bytes of the hash tell
/// them apart.
#[test]
fn files_are_ordered_as_their_records() {
    let digits = b"0123456789abcdfghijklmnpqrsvwxyz";
    let mut hashes = vec!["0".repeat(32), "z".repeat(32)];
    for at in 0..32 {
        for digit in [digits[1], digits[16], digits[31]] {
            let mut hash = vec![b'0'; 32];
            hash[at] = digit;
            // The first letter holds two bits.
            if at > 0 || digit == digits[1] {
                hashes.push(String::from_utf8(hash).unwrap());
            }
        }
    }
    let mut paths = Vec::new();
    for hash in &hashes {
        let source = SingleDerivedPath::Opaque(format!("{hash}-a.drv").parse().unwrap());
        let made = |of: &SingleDerivedPath, output: &str| SingleDerivedPath::Built {
            drv_path: std::sync::Arc::new(of.clone()),
            output: output.parse().unwrap(),
        };
        let first = made(&source, "out");
        paths.extend([made(&first, "out"), made(&source, "dev"), first, source]);
    }
    for a in &paths {
        for b in &paths {
            assert!(place_of(a).cmp(&place_of(b)).then(a.cmp(b)) == a.cmp(b));
        }
    }
    let file = |path: &SingleDerivedPath| DerivedFile::new(path.clone(), "a".into(), None);
    let mut files: Vec<_> = paths.iter().map(file).collect();
    files.sort();
    paths.sort();
    assert!(files.iter().map(|f| &f.derived_path).eq(&paths));
    // A file that is changed is put where it belongs then.
    let mut moved = files[0].clone();
    moved.derived_path = files[9].derived_path.clone();
    assert!(moved.cmp(&files[8]) == paths[9].cmp(&paths[8]));

    // Outputs that share their step's path or have a copy of it, at two build
    // paths, each twice: once as the same record and once as another.
    let mut mixed = Vec::new();
    for path in paths.iter().rev().step_by(3) {
        let step = std::sync::Arc::new(path.clone());
        for output in ["out", "dev", "out-1", "lib"] {
            for drv_path in [step.clone(), std::sync::Arc::new(path.clone())] {
                let output = output.parse().unwrap();
                let made = SingleDerivedPath::Built { drv_path, output };
                let at = |place: &str| DerivedFile::new(made.clone(), place.into(), None);
                mixed.extend([at("b/a"), at("a")]);
                mixed.push(mixed[mixed.len() - 2].clone());
            }
        }
    }
    let mut want: Vec<_> = mixed.iter().map(|f| (**f).clone()).collect();
    want.sort();
    want.dedup();
    assert_eq!(want.len(), mixed.len() / 3);
    made_first_each_once(&mut mixed);
    assert!(mixed.iter().map(|f| &**f).eq(&want));

    // Where no two share a path, what steps make is a list that does not
    // depend on the rest nor on the order they came in.
    let mut apart = mixed.clone();
    apart.splice(3..3, ["x", "y", "z"].map(|name| self::file(name, name)));
    for (n, f) in apart.iter_mut().enumerate() {
        f.build_path = format!("at/{n}").into();
    }
    want = apart.iter().map(|f| (**f).clone()).collect();
    want.sort();
    let made = want.partition_point(|f| matches!(f.derived_path, SingleDerivedPath::Built { .. }));
    apart.reverse();
    made_first_each_once(&mut apart);
    assert!(0 < made && made < want.len());
    assert!(apart[..made].iter().map(|f| &**f).eq(&want[..made]));
    apart.sort();
    assert!(apart.iter().map(|f| &**f).eq(&want));
}

#[test]
fn paths_differ_only_where_no_two_can_be_one() {
    let differ = |paths: &[&str]| {
        let files: Vec<_> = paths.iter().map(|p| file("a", p)).collect();
        paths_differ(files.iter())
    };
    assert!(differ(&[]));
    assert!(differ(&["a.h", "b/a.h", "../a.h", "../../a.h"]));
    assert!(!differ(&["a.h", "b.h", "a.h"]));
    for odd in ["./a.h", "b/../a.h", "b//a.h", "a.h/"] {
        assert!(!differ(&["a.h", odd]), "{odd}");
    }
}

#[test]
fn a_path_is_the_same_by_its_bytes_as_by_its_names() {
    let paths = [
        "", ".", "..", "/", "a", "a/", "a/.", "./a", "a//b", "a/b", "a/./b", "a/b/", "a/b/.",
        "a/b/..", "/a/b", "a/x.h", "a/x.hh", "b/x.h", "a/x.", "a/x..",
    ];
    for a in paths.map(Path::new) {
        for b in paths.map(Path::new) {
            assert_eq!(same_path(a, b), a == b, "{a:?} {b:?}");
        }
    }
}
