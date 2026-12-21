use super::{named_dirs_to_create, plan_build_dir_walk, Scratch};

/// A LINK A HOOK CHANGES BETWEEN PHASES is followed as configure left
/// it: replaced by a directory, retargeted, or a directory replaced by a
/// link, every spelling through it answers as on the first pass.
#[test]
fn a_link_changed_between_phases_is_followed_as_configure_left_it() {
    let d = Scratch::new(format!("nn-mkdirs-relink-{}", std::process::id()));
    let bd = d.join("build");
    for p in ["real/inner", "gen/x"] {
        std::fs::create_dir_all(bd.join(p)).unwrap();
    }
    std::os::unix::fs::symlink("real/inner", bd.join("deep")).unwrap();
    std::os::unix::fs::symlink("real", bd.join("alias")).unwrap();
    std::os::unix::fs::symlink("later", bd.join("dangle")).unwrap();
    let cmd = "cc -Ideep/../inner -Ialias/inner -Ialias/x -Ireal/inner -Ireal/x \
                   -Idangle/sub -Idangle/../gen -c a.c -o a.o";
    let first = named_dirs_to_create(cmd, &bd, None);
    let record = plan_build_dir_walk(&bd, None, |_| false).unwrap().seen;
    std::fs::remove_file(bd.join("deep")).unwrap();
    std::fs::create_dir_all(bd.join("deep")).unwrap();
    std::fs::remove_file(bd.join("alias")).unwrap();
    std::os::unix::fs::symlink("gen", bd.join("alias")).unwrap();
    std::fs::rename(bd.join("real"), bd.join("moved")).unwrap();
    std::os::unix::fs::symlink("gen", bd.join("real")).unwrap();
    // The dangling link's target appears.
    std::fs::create_dir_all(bd.join("later/sub")).unwrap();
    assert_eq!(named_dirs_to_create(cmd, &bd, Some(&record)), first);
}

/// A BUILD DIR REACHED THROUGH A SYMLINK climbs from where it really is,
/// as the kernel does: `../build/sub` from `blink -> x/build` is the
/// tree's own `sub`, which a hook made between phases.
#[test]
fn a_climb_from_a_linked_build_dir_starts_where_it_really_is() {
    let d = Scratch::new(format!("nn-mkdirs-blink-{}", std::process::id()));
    std::fs::create_dir_all(d.join("x/build")).unwrap();
    std::os::unix::fs::symlink("x/build", d.join("blink")).unwrap();
    let bd = d.join("blink");
    let cmd = "cc -I../build/sub -c a.c -o a.o";
    let first = named_dirs_to_create(cmd, &bd, None);
    let record = plan_build_dir_walk(&bd, None, |_| false).unwrap().seen;
    std::fs::create_dir_all(d.join("x/build/sub")).unwrap();
    assert_eq!(named_dirs_to_create(cmd, &bd, Some(&record)), first);
}

/// EVERY -I SPELLING ANSWERS ON A LATER PASS AS ON THE FIRST. Pass 1
/// asks the disk as configure left it; a later pass asks the record,
/// after a hook made directories between phases. Spellings of up to four
/// components over plain dirs, `.`, `..`, a relative link, an absolute
/// link, a link out of the tree, a link to the tree's parent and a
/// dangling link.
#[test]
fn every_include_spelling_answers_as_pass_one() {
    let d = std::env::temp_dir().join(format!("nn-landed-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let bd = d.join("build");
    for p in ["build/gen", "build/real/inner", "ext/gen", "ext/inner"] {
        std::fs::create_dir_all(d.join(p)).unwrap();
    }
    std::fs::write(bd.join("build.ninja"), "").unwrap();
    let ln = |t: &str, l: &str| std::os::unix::fs::symlink(t, bd.join(l)).unwrap();
    ln("real", "alias");
    ln(&bd.join("real").to_string_lossy(), "abslink");
    ln("../ext", "out");
    ln("..", "up");
    ln("nothing", "dangling");
    ln("real/inner", "deep");
    // A link OUTSIDE the tree that leads back into it.
    std::os::unix::fs::symlink(bd.join("real"), d.join("inlink")).unwrap();
    let words = [
        "gen", "real", "alias", "abslink", "out", "up", "dangling", "deep", "inner", "sub", "new",
        "..", ".", "build", "ext", "inlink",
    ];
    let mut spellings: Vec<String> = Vec::new();
    let mut cur: Vec<Vec<&str>> = vec![vec![]];
    for _ in 0..4 {
        let mut next = Vec::new();
        for s in &cur {
            for w in words {
                let mut t = s.clone();
                t.push(w);
                spellings.push(t.join("/"));
                next.push(t);
            }
        }
        cur = next;
    }
    let cmd = |s: &str| format!("cc -I{s} -c a.c -o a.o");
    let first: Vec<Vec<String>> = spellings
        .iter()
        .map(|s| named_dirs_to_create(&cmd(s), &bd, None))
        .collect();
    let record = plan_build_dir_walk(&bd, None, |_| false).unwrap().seen;
    // Between phases: a hook makes directories configure never left.
    for p in ["real/sub", "gen/new", "new", "real/inner/sub", "sub"] {
        std::fs::create_dir_all(bd.join(p)).unwrap();
    }
    let mut wrong = Vec::new();
    for (s, f) in spellings.iter().zip(&first) {
        let later = named_dirs_to_create(&cmd(s), &bd, Some(&record));
        if &later != f {
            wrong.push(format!("-I{s}: pass 1 {f:?}, later {later:?}"));
        }
    }
    let _ = std::fs::remove_dir_all(&d);
    eprintln!("{} of {} spellings differ", wrong.len(), spellings.len());
    for w in wrong.iter().take(25) {
        eprintln!("  {w}");
    }
    assert!(
        wrong.is_empty(),
        "{} spellings answer differently",
        wrong.len()
    );
}

/// glib's gio shape, with the source-tree directory POPULATED as the
/// package's is. Both spellings must be carried, and the emptiness of
/// neither is a term.
#[test]
fn both_spellings_of_a_subproject_are_carried_whatever_they_hold() {
    let d = Scratch::new(format!("nn-mkdirs-both-{}", std::process::id()));
    let bd = d.join("build");
    std::fs::create_dir_all(bd.join("subprojects/gvdb")).unwrap();
    std::fs::create_dir_all(d.join("subprojects/gvdb/gvdb")).unwrap();
    std::fs::write(d.join("subprojects/gvdb/gvdb/gvdb-reader.h"), "x").unwrap();
    let got = named_dirs_to_create(
        "gcc -Isubprojects/gvdb -I../subprojects/gvdb -c a.c -o a.o",
        &bd,
        None,
    );
    assert_eq!(got, vec!["subprojects/gvdb", "../subprojects/gvdb"]);
}

/// A record holding `dirs`, with the landing of each that is a link.
fn rec(bd: &std::path::Path, dirs: &[&str]) -> crate::configure_state::ConfigureState {
    let real = std::fs::canonicalize(bd).unwrap();
    crate::configure_state::ConfigureState {
        dirs: dirs.iter().map(|d| d.to_string()).collect(),
        links: dirs
            .iter()
            .filter(|d| bd.join(d).is_symlink())
            .map(|d| {
                let l = crate::configure_state::link_landing(&real, &bd.join(d));
                (d.to_string(), l)
            })
            .collect(),
        ..Default::default()
    }
}

/// A LATER PASS ASKS CONFIGURE'S RECORD, NOT THE DISK. `gen/sub` exists
/// because something wrote there after configure (placement, a hook);
/// carrying it would emit what the first pass did not. With no record
/// (the first pass) the disk answers and both are carried.
#[test]
fn a_later_pass_carries_only_directories_configure_made() {
    let d = Scratch::new(format!("nn-mkdirs-record-{}", std::process::id()));
    let bd = d.join("build");
    std::fs::create_dir_all(bd.join("gen/sub")).unwrap();
    let cmd = "gcc -Igen -Igen/sub -c a.c -o a.o";
    let configure = rec(&bd, &["gen"]);
    assert_eq!(
        named_dirs_to_create(cmd, &bd, Some(&configure)),
        vec!["gen"]
    );
    assert_eq!(named_dirs_to_create(cmd, &bd, None), vec!["gen", "gen/sub"]);
    // Meson's root-dir compile: `-I.` is the build dir itself, which the
    // record never names, and `./gen` is the record's `gen`. Both passes
    // carry both.
    let meson = "g++ -Ihello.p -I. -I./gen -I.. -c a.cc -o a.o";
    std::fs::create_dir_all(bd.join("hello.p")).unwrap();
    let configure = rec(&bd, &["gen", "hello.p"]);
    let first = named_dirs_to_create(meson, &bd, None);
    assert!(first.contains(&".".to_string()), "carried {first:?}");
    assert_eq!(named_dirs_to_create(meson, &bd, Some(&configure)), first);
    // Below a symlink configure left, the walk recorded nothing: the
    // disk answers, as it did on the first pass. A climb that lands back
    // in the build dir is asked of the record by where it lands.
    std::fs::create_dir_all(d.join("ext/sub")).unwrap();
    std::os::unix::fs::symlink("../ext", bd.join("link")).unwrap();
    let build_name = bd.file_name().unwrap().to_string_lossy().into_owned();
    let cmd =
        format!("cc -Ilink/sub -I../{build_name}/gen -I../{build_name}/gen/sub -c a.c -o a.o");
    let configure = rec(&bd, &["gen", "link"]);
    assert_eq!(
        named_dirs_to_create(&cmd, &bd, Some(&configure)),
        vec!["link/sub".to_string(), format!("../{build_name}/gen")]
    );
    // Below a link configure left that lands IN the tree, the record
    // answers for where it lands: `real/sub` made between phases (a
    // hook, a check run) is not carried through `alias`.
    std::fs::create_dir_all(bd.join("real")).unwrap();
    std::os::unix::fs::symlink("real", bd.join("alias")).unwrap();
    let configure = rec(&bd, &["gen", "link", "real", "alias"]);
    let cmd = "cc -Ialias/sub -Ialias -c a.c -o a.o";
    let first = named_dirs_to_create(cmd, &bd, None);
    assert_eq!(first, vec!["alias"]);
    std::fs::create_dir_all(bd.join("real/sub")).unwrap();
    assert_eq!(named_dirs_to_create(cmd, &bd, Some(&configure)), first);
    // A climb OUT OF the link: the kernel resolves `link/../gen` from the
    // link's target (`ext/gen`, absent), while the lexical spelling lands
    // on the build dir's own `gen`. Every pass answers as the first.
    let cmd = "cc -Ilink/../gen -c a.c -o a.o";
    assert_eq!(named_dirs_to_create(cmd, &bd, None), Vec::<String>::new());
    assert_eq!(
        named_dirs_to_create(cmd, &bd, Some(&configure)),
        Vec::<String>::new()
    );
    // Below a directory the walk skips, the record knows nothing and
    // the disk answers: `meson-private/..` is the build dir.
    std::fs::create_dir_all(bd.join("meson-private")).unwrap();
    let cmd = "cc -Imeson-private/../gen -c a.c -o a.o";
    let first = named_dirs_to_create(cmd, &bd, None);
    assert_eq!(first, vec!["meson-private/../gen"]);
    assert_eq!(named_dirs_to_create(cmd, &bd, Some(&configure)), first);
}

/// THE EXISTENCE GUARD. A directory no part of the tree holds is a typo
/// or a stale flag, and creating it turns a missing header into a silent
/// search miss rather than a diagnostic.
#[test]
fn a_directory_that_is_not_in_the_tree_is_not_created() {
    let d = Scratch::new(format!("nn-mkdirs-absent-{}", std::process::id()));
    let bd = d.join("build");
    std::fs::create_dir_all(&bd).unwrap();
    let got = named_dirs_to_create("gcc -Ino/such/dir -c a.c -o a.o", &bd, None);
    assert!(got.is_empty(), "carried {got:?}");
}

/// THE CONFINEMENT GUARD, with its own positive control beside it: a
/// sibling of the build directory is admitted and an escape is not, so a
/// mutant deleting the guard cannot pass by refusing everything.
///
/// THE CLIMB IS COUNTED FROM THE TREE, NOT WRITTEN AS A LITERAL. The
/// guard's floor is the build directory's FIRST component, so how many
/// `..` reach it is a property of where the scratch directory happens to
/// sit, and a literal is a statement about the caller's TMPDIR instead of
/// about the guard. Measured: with `TMPDIR=/tmp` (a build dir five
/// components deep) a literal `../../../..` is refused and this test
/// passed; under `nix develop`, whose TMPDIR is `/tmp/nix-shell.XXXX` and
/// therefore one component deeper, the same literal lands one component
/// inside the floor and is ADMITTED, and the test failed. It failed that
/// way in this tree while a run outside the dev shell reported it green.
///
/// What is asserted is the contract, and it holds at any depth: a climb
/// that reaches the floor is refused, and a climb that stops inside the
/// tree is admitted. Both spellings resolve to directories that EXIST, so
/// the refusal below is the guard's and not the existence filter's.
#[test]
fn an_escape_is_refused_while_a_sibling_is_admitted() {
    let d = Scratch::new(format!("nn-mkdirs-escape-{}", std::process::id()));
    let bd = d.join("a/b/build");
    std::fs::create_dir_all(&bd).unwrap();
    std::fs::create_dir_all(d.join("a/b/src")).unwrap();
    let depth = bd
        .components()
        .filter(|c| matches!(c, std::path::Component::Normal(_)))
        .count();
    assert!(depth >= 3, "the fixture needs a build dir to climb out of");

    // ONE STEP SHORT OF THE FLOOR: lands on the root, which exists and is
    // still refused, because popping the first component leaves the tree.
    let to_floor = vec![".."; depth - 1].join("/");
    assert!(
        bd.join(&to_floor).is_dir(),
        "the escape must EXIST, or the refusal below would be the \
             existence filter rather than the guard"
    );
    let got = named_dirs_to_create(
        &format!("gcc -I../src -I{to_floor} -c a.c -o a.o"),
        &bd,
        None,
    );
    assert_eq!(got, vec!["../src"], "a climb to the floor is an escape");

    // AND THE POSITIVE CONTROL: one step less stops inside the tree and is
    // admitted, so a mutant refusing every climb cannot pass by refusing
    // everything.
    let inside = vec![".."; depth - 2].join("/");
    let got = named_dirs_to_create(&format!("gcc -I{inside} -c a.c -o a.o"), &bd, None);
    assert_eq!(
        got,
        vec![inside.as_str()],
        "a climb that stays inside the tree is admitted"
    );
}
