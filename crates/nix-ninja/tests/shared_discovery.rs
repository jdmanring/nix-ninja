//! What discovery found for one compile is what it finds for the next with the
//! same flags and the same generated files. In a file of its own: the period
//! in which files outside the build directory stand is the process's.

use deps_infer::c_include_parser::outside_stands;
use nix_ninja::made_inputs::{shared_flags, DeferMiss, Discovered, MadeInputs, Stands};
use rustc_hash::FxHashMap as HashMap;
use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};

#[test]
fn an_answer_is_given_again_while_what_it_read_stands() {
    let dir = std::env::temp_dir().join(format!("nn-shared-{}", std::process::id()));
    let build = dir.join("build");
    fs::create_dir_all(&build).unwrap();
    let write = |path: &Path, text: &str| {
        fs::write(path, text).unwrap();
        path.to_path_buf()
    };
    let config = write(&build.join("config.h"), "a");
    let source = write(&dir.join("a.h"), "a");
    let made_file = build.join("gen.h");
    let store = Path::new("/nix/store");

    let inputs = || {
        let paths = [(made_file.clone(), store.join("absent"))];
        MadeInputs::from(HashMap::from_iter(paths))
    };
    let made = inputs();
    let read = [
        config.clone(),
        source.clone(),
        made_file.clone(),
        store.join("x/b.h"),
    ];
    let asked = Cell::new(0);
    let find = |read: &[PathBuf], defer: Option<DeferMiss>| {
        asked.set(asked.get() + 1);
        let read = read.iter().map(PathBuf::as_path);
        let found = Discovered {
            dotdot_dirs: vec![asked.get().to_string().into()],
            stands: Stands::of(read, store, &made.paths).filter(|_| defer.is_none()),
            ..Default::default()
        };
        Ok((found, defer))
    };
    // The answer comes with the number of the search that gave it.
    let ask = |of: &MadeInputs, cmd: &str, trees: &[PathBuf], index, read: &[PathBuf]| {
        let (found, _) = of
            .answer(shared_flags(cmd), trees, index, || find(read, None))
            .unwrap();
        found.dotdot_dirs[0]
            .to_str()
            .unwrap()
            .parse::<u32>()
            .unwrap()
    };
    let a = "cc -Iinc -MF a.o.d -o a.o -c ../a.c";
    let b = "cc -Iinc -MF b.o.d -o b.o -c ../b.c";

    // While nothing stands, each asks.
    assert_eq!(ask(&made, a, &[], None, &read), 1);
    assert_eq!(ask(&made, b, &[], None, &read), 2);

    outside_stands(Some(&build), &[]);
    assert_eq!(ask(&made, a, &[], None, &read), 3);
    assert_eq!(ask(&made, b, &[], None, &read), 3);
    // Each thing the answer rests on.
    assert_eq!(
        ask(&made, "cc -Iother -o b.o -c ../b.c", &[], None, &read),
        4
    );
    assert_eq!(ask(&made, b, &["include/M".into()], None, &read), 5);
    assert_eq!(ask(&made, b, &[], Some(1), &read), 6);
    assert_eq!(ask(&inputs(), b, &[], None, &read), 7);
    assert_eq!(ask(&made, a, &[], None, &read), 3);
    // A file of the build directory is asked about again.
    write(&config, "longer");
    assert_eq!(ask(&made, a, &[], None, &read), 8);
    assert_eq!(ask(&made, b, &[], None, &read), 8);
    // One that is not there yet leaves nothing to rest on, nor does a deferral.
    let absent = [build.join("later.h")];
    let c = "cc -Ic -o c.o -c ../c.c";
    assert_eq!(ask(&made, c, &[], None, &absent), 9);
    assert_eq!(ask(&made, c, &[], None, &absent), 10);
    let miss = DeferMiss {
        fids: Vec::new(),
        header: "gen.h".into(),
        at: "gen.h".into(),
    };
    let deferred = made.answer(shared_flags(c), &[], None, || find(&read, Some(miss)));
    assert!(deferred.unwrap().1.is_some());
    assert_eq!(ask(&made, c, &[], None, &read), 12);

    // The period ends, and another begins.
    outside_stands(None, &[]);
    assert_eq!(ask(&made, b, &[], None, &read), 13);
    outside_stands(Some(&build), &[]);
    assert_eq!(ask(&made, b, &[], None, &read), 14);
    outside_stands(None, &[]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_flags_two_compiles_share_leave_out_their_own_files() {
    let shared = |a: &str, b: &str| shared_flags(a).is_some() && shared_flags(a) == shared_flags(b);
    let a = "cc -Iinc -DX=1 -MD -MQ a.o -MT a.o -MF a.o.d -o a.o -c ../a.c";
    assert!(shared(a, &a.replace("a.", "b.")));
    for other in ["-Iinc2 ", "-DX=2 ", "-isystem inc ", "-include c.h "] {
        assert!(!shared(a, &a.replace("-Iinc ", other)), "{other}");
    }
    // The order is part of them, and so is a file that no flag introduces.
    assert!(!shared("cc -Ia -Ib -c a.c", "cc -Ib -Ia -c a.c"));
    assert!(!shared("cc -c -o a.o a.c", "cc -c -o b.o b.c"));
    for odd in ["cc -o 'a b.o' -c a.c", "cc -o a\\ b.o -c a.c", "cc -o  a.o"] {
        assert_eq!(shared_flags(odd), None, "{odd}");
    }
}
