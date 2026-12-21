use super::output_supersedes;
use n2::graph::BuildId;

/// The producing edge's own output wins its node; an edge finishing with
/// a file some other edge produces, or no edge produces, keeps the first
/// registration; an edited tree always supersedes.
#[test]
fn the_producing_edge_owns_its_node() {
    let edge = BuildId::from(7usize);
    let other = BuildId::from(9usize);
    assert!(output_supersedes(false, Some(edge), edge));
    assert!(!output_supersedes(false, Some(other), edge));
    assert!(!output_supersedes(false, None, edge));
    assert!(output_supersedes(true, None, edge));
}

/// curl-impersonate's `deps/install`: two install steps that never read
/// the tree both survive; a step that started from a tree replaces it;
/// an upload of the configure-time copy never survives.
#[test]
fn independent_writers_of_one_tree_all_survive() {
    use super::tree_heads_after;
    use harmonia_store_derivation::derived_path::SingleDerivedPath;
    use harmonia_store_path::StoreDir;
    use nix_ninja_task::derived_file::DerivedFile;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    let store = StoreDir::new(Path::new("/nix/store")).unwrap();
    let tree = PathBuf::from("deps/install");
    let built = |hash: &str| DerivedFile {
        derived_path: SingleDerivedPath::Built {
            drv_path: Arc::new(SingleDerivedPath::Opaque(
                store
                    .parse(&format!("/nix/store/{hash}-ninja-build.drv"))
                    .unwrap(),
            )),
            output: "deps-install".parse().unwrap(),
        },
        build_path: tree.clone(),
        rel_path: None,
    };
    let ssl = built("95s00phgrda36g09s74vcc9qs3fppm7c");
    let zstd = built("caia63n1jh7d05nkq8mr30392vv3q170");
    let ngtcp2 = built("8islvvjzfmqjk1i02bmzxvm2x49wfq6j");
    let upload = DerivedFile {
        derived_path: SingleDerivedPath::Opaque(
            store
                .parse("/nix/store/jzri5yi7305fyf0fminf8lijnflnznjz-install")
                .unwrap(),
        ),
        build_path: tree.clone(),
        rel_path: None,
    };

    // zstd finishes after boringssl and read nothing of it: both stay.
    let kept = tree_heads_after(Some(ssl.clone()), vec![], &zstd, &[]);
    assert!(kept == vec![ssl.clone()]);
    // ngtcp2 finishes third: the earlier two stay beside it.
    let kept = tree_heads_after(Some(zstd.clone()), kept, &ngtcp2, &[]);
    assert!(kept == vec![zstd.clone(), ssl.clone()]);
    // A step that edited zstd's tree in place contains it: only it goes.
    let kept = tree_heads_after(
        Some(ngtcp2.clone()),
        kept,
        &upload,
        std::slice::from_ref(&zstd),
    );
    assert!(kept == vec![ngtcp2.clone(), ssl.clone()]);
    // The configure-time upload is never a writer of its own.
    assert!(tree_heads_after(Some(upload.clone()), vec![], &ssl, &[]).is_empty());

    // A reader takes a tree at a multi-writer path only from a writer
    // it reaches, by carrying one of that writer's own outputs. ngtcp2's
    // tree is the registration (it finished last); boringssl's and
    // zstd's are siblings.
    let mut siblings = std::collections::HashMap::new();
    siblings.insert(tree.clone(), vec![ssl.clone(), zstd.clone()]);
    let mut outs = std::collections::BTreeMap::new();
    let stamp = |n: &str| PathBuf::from(format!("{n}-prefix/src/{n}-stamp/{n}-install"));
    outs.insert(ssl.clone(), vec![stamp("boringssl")]);
    outs.insert(zstd.clone(), vec![stamp("zstd")]);
    outs.insert(ngtcp2.clone(), vec![stamp("ngtcp2")]);
    let input = |p: PathBuf| DerivedFile {
        build_path: p,
        ..upload.clone()
    };
    let has = |v: &[DerivedFile], d: &DerivedFile| v.iter().any(|x| x == d);
    // Depends on boringssl and ngtcp2: both trees, not zstd's.
    let (got, multi) = super::reached_tree_inputs(
        vec![
            ngtcp2.clone(),
            input(stamp("boringssl")),
            input(stamp("ngtcp2")),
        ],
        &siblings,
        &outs,
    );
    assert!(multi && has(&got, &ssl) && has(&got, &ngtcp2) && !has(&got, &zstd));
    // Depends on boringssl alone: ngtcp2 finished last by timing, and
    // its registration is dropped rather than carried.
    let (got, multi) = super::reached_tree_inputs(
        vec![ngtcp2.clone(), input(stamp("boringssl"))],
        &siblings,
        &outs,
    );
    assert!(multi && has(&got, &ssl) && !has(&got, &ngtcp2) && !has(&got, &zstd));
    // Reaches no sibling: the inputs are left exactly as they were.
    let (got, multi) = super::reached_tree_inputs(vec![ngtcp2.clone()], &siblings, &outs);
    assert!(!multi && got == vec![ngtcp2.clone()]);

    // nixpkgs' pre-built libidn2 sits in the same directory before the
    // build: a task carrying a written tree there carries it too; a file
    // outside every carried tree, one the inputs already carry, and a
    // task carrying only an upload at the path get nothing.
    let walked = |p: &str| input(PathBuf::from(p));
    let idn2 = walked("deps/install/lib/libidn2.a");
    let elsewhere = walked("deps/installer/x.a");
    let have = walked("deps/install/include/idn2.h");
    let all = [idn2.clone(), elsewhere.clone(), have.clone()];
    let got = super::files_left_in_trees(&[ngtcp2.clone(), have.clone()], all.iter(), &outs);
    assert!(got == vec![idn2.clone()]);
    assert!(
        super::files_left_in_trees(std::slice::from_ref(&upload), all.iter(), &outs).is_empty()
    );
}
