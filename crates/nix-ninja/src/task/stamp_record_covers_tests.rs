use super::*;
use harmonia_store_path::StorePath;

// `hash` tells two values for one build path apart.
fn df(hash: char, name: &str) -> DerivedFile {
    DerivedFile {
        derived_path: SingleDerivedPath::Opaque(
            StorePath::from_bytes(format!("{}-{name}", hash.to_string().repeat(32)).as_bytes())
                .expect("fixture store path"),
        ),
        build_path: PathBuf::from(name),
        rel_path: None,
    }
}

fn rec(files: Vec<DerivedFile>, covers: &[usize]) -> StampRecord {
    StampRecord {
        files: files.into_iter().map(std::sync::Arc::new).collect(),
        covers: std::sync::Arc::new(covers.iter().map(|u| FileId::from(*u)).collect()),
    }
}

// Records down a chain hold the same files; each must point at one copy.
#[test]
fn interning_an_equal_file_returns_the_held_copy() {
    let mut set = std::collections::BTreeSet::new();
    let first = intern_derived_file(&mut set, df('0', "a"));
    let again = intern_derived_file(&mut set, df('0', "a"));
    let other = intern_derived_file(&mut set, df('1', "a"));
    assert!(
        std::sync::Arc::ptr_eq(&first, &again),
        "an equal file got a second copy"
    );
    assert!(
        !std::sync::Arc::ptr_eq(&first, &other),
        "a different value shared a copy"
    );
    assert_eq!(set.len(), 2);
}

fn ids(v: &[usize]) -> rustc_hash::FxHashSet<FileId> {
    v.iter().map(|u| FileId::from(*u)).collect()
}

#[test]
fn a_contained_record_is_covered_with_what_it_covers() {
    let mut records = HashMap::default();
    records.insert(FileId::from(2), rec(vec![df('0', "a"), df('0', "b")], &[3]));
    let record = vec![df('0', "b"), df('0', "c"), df('0', "a")];
    let got = stamp_record_covers(&record, vec![FileId::from(2)], &records);
    assert_eq!(got, ids(&[2, 3]));
}

#[test]
fn a_path_the_record_lacks_is_not_covered() {
    let mut records = HashMap::default();
    records.insert(FileId::from(2), rec(vec![df('0', "a"), df('0', "b")], &[]));
    let got = stamp_record_covers(&[df('0', "a")], vec![FileId::from(2)], &records);
    assert!(got.is_empty(), "{got:?}");
}

// Paths decide: once the path is present a merge writes nothing for it,
// whichever value is there.
#[test]
fn a_different_value_for_a_held_path_still_covers() {
    let mut records = HashMap::default();
    records.insert(FileId::from(2), rec(vec![df('0', "a")], &[]));
    let got = stamp_record_covers(&[df('1', "a")], vec![FileId::from(2)], &records);
    assert_eq!(got, ids(&[2]));
}

#[test]
fn an_unrecorded_merge_is_skipped() {
    let records = HashMap::default();
    let got = stamp_record_covers(&[df('0', "a")], vec![FileId::from(9)], &records);
    assert!(got.is_empty(), "{got:?}");
}

// A chain U (1) inside D (2), D covering U, and an unrelated S (3):
// skipping gives exactly the map a merge of every record gives.
#[test]
fn skipping_a_covered_record_leaves_the_input_set_unchanged() {
    let u = rec(vec![df('0', "a.h"), df('0', "b.ts")], &[]);
    let d = rec(vec![df('1', "a.h"), df('0', "b.ts"), df('0', "c.h")], &[1]);
    let s = rec(vec![df('0', "d.js"), df('2', "a.h")], &[]);
    for gcc in [false, true] {
        let mut naive = rustc_hash::FxHashMap::default();
        for r in [&d, &u, &s] {
            for f in r.files.iter() {
                if gcc && !header_like(&f.build_path) {
                    continue;
                }
                naive
                    .entry(f.build_path.clone())
                    .or_insert_with(|| (**f).clone());
            }
        }
        let (mut set, mut covered) = (Default::default(), Default::default());
        let merged: Vec<bool> = [(2, &d), (1, &u), (3, &s)]
            .into_iter()
            .map(|(id, r)| merge_stamp_record(&mut set, &mut covered, FileId::from(id), r, gcc))
            .collect();
        assert_eq!(merged, [true, false, true], "gcc={gcc}");
        assert!(set == naive, "gcc={gcc}: the skip changed the input set");
    }
}

// Placement control: D claims to cover a U holding a path D lacks, so
// the skip shows in the result only if it fires.
#[test]
fn the_skip_fires_only_after_the_covering_record() {
    let u = rec(vec![df('0', "x.ts")], &[]);
    let d = rec(vec![df('0', "y.ts")], &[1]);
    let run = |order: [(usize, &StampRecord); 2]| {
        let (mut set, mut covered) = (Default::default(), Default::default());
        for (id, r) in order {
            merge_stamp_record(&mut set, &mut covered, FileId::from(id), r, false);
        }
        set.contains_key(Path::new("x.ts"))
    };
    assert!(!run([(2, &d), (1, &u)]));
    assert!(run([(1, &u), (2, &d)]));
}
