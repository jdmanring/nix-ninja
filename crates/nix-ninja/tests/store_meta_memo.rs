//! The scanner reads a store path's metadata once per process.
//!
//! `deps_infer::c_include_parser::meta_under` keeps a successful read of a
//! registered store object (under the prefix, mtime 1 s), asks again for
//! anything outside the prefix or still being written under it (the
//! derivation's own outputs, excluded by path and by mtime), and never keeps
//! a miss, since a store path absent now can become valid later in the run.
//! It lives here rather than beside its subject because deps-infer is inside
//! `nix-ninja-task`'s `src` allowlist, so a test file there re-keys every
//! banked compile when it changes.

use deps_infer::c_include_parser::{
    file_key, meta_under, outside_stands, standing, standing_for, MetaCache,
};
use deps_infer::real_path::real_path;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, UNIX_EPOCH};

/// The process environment is global and `temp_dir` reads it: every test
/// here holds this while it runs.
static ENV_LOCK: Mutex<()> = Mutex::new(());

/// Give `p` the mtime Nix gives every valid store object.
fn as_store_object(p: &Path) {
    std::fs::File::open(p)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_secs(1))
        .unwrap();
}

/// A registered store object (mtime 1 s) is kept: the file is deleted after
/// the first read and the second still answers. A path under the prefix with
/// a real mtime, and any path outside it, is read every time. A miss is not
/// kept, so a path that appears later is found. A path under one of the
/// derivation's own outputs is read every time even at mtime 1. Dropping the
/// prefix test, the output test, the cache or the mtime rule each fails one
/// assertion.
#[test]
fn store_metadata_is_read_once_and_only_on_success() {
    let _env = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let d = std::env::temp_dir().join(format!("nn-storemeta-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let store = d.join("store");
    let tree = d.join("tree");
    std::fs::create_dir_all(&store).unwrap();
    std::fs::create_dir_all(&tree).unwrap();
    let prefix = format!("{}/", store.display());
    // The derivation's own output is under the store and can be rewritten
    // while the process lives, even at mtime 1 (`cp -p`, `tar --mtime=@1`).
    let out = store.join("own-output");
    let cache = MetaCache::new(vec![out.clone()]);

    let kept = store.join("kept.h");
    std::fs::write(&kept, "x").unwrap();
    as_store_object(&kept);
    let first = meta_under(&kept, &prefix, &cache).expect("present");
    assert!(!first.is_dir);
    std::fs::remove_file(&kept).unwrap();
    assert_eq!(
        meta_under(&kept, &prefix, &cache),
        Some(first),
        "a store path is asked once"
    );

    let writing = store.join("writing.h");
    std::fs::write(&writing, "x").unwrap();
    assert!(meta_under(&writing, &prefix, &cache).is_some());
    std::fs::remove_file(&writing).unwrap();
    assert_eq!(
        meta_under(&writing, &prefix, &cache),
        None,
        "a store path still being written is asked every time"
    );

    std::fs::create_dir_all(&out).unwrap();
    let own = out.join("gen.h");
    std::fs::write(&own, "x").unwrap();
    as_store_object(&own);
    assert_eq!(meta_under(&own, &prefix, &cache).map(|m| m.len), Some(1));
    std::fs::write(&own, "xyz").unwrap();
    as_store_object(&own);
    assert_eq!(
        meta_under(&own, &prefix, &cache).map(|m| m.len),
        Some(3),
        "the derivation's own output is asked every time, even at mtime 1"
    );

    let live = tree.join("live.h");
    std::fs::write(&live, "x").unwrap();
    // Stamped like a store object, so only the prefix test keeps it out.
    as_store_object(&live);
    assert!(meta_under(&live, &prefix, &cache).is_some());
    std::fs::remove_file(&live).unwrap();
    assert_eq!(
        meta_under(&live, &prefix, &cache),
        None,
        "a path outside the prefix is asked every time"
    );

    let later = store.join("later.h");
    assert_eq!(meta_under(&later, &prefix, &cache), None);
    std::fs::create_dir(&later).unwrap();
    as_store_object(&later);
    assert!(
        meta_under(&later, &prefix, &cache).is_some_and(|m| m.is_dir),
        "a miss is not kept, and a directory reads as one"
    );

    let _ = std::fs::remove_dir_all(&d);
}

/// Under `__structuredAttrs` no output name is an environment variable; the
/// names are the keys of `outputs` in the attrs file. Reading `$outputs`
/// alone left only `out` writable, so a scan of `$lib` or `$dev` kept a
/// stale answer for a file the build was still writing.
#[test]
fn own_outputs_come_from_the_attrs_file_under_structured_attrs() {
    let _env = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    use deps_infer::c_include_parser::own_output_paths;
    let d = std::env::temp_dir().join(format!("nn-ownout-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let f = d.join(".attrs.json");
    std::fs::write(&f, br#"{"outputs":{"out":"/o","lib":"/l","dev":"/d"}}"#).unwrap();
    std::env::remove_var("outputs");
    std::env::set_var("NIX_ATTRS_JSON_FILE", &f);
    std::env::set_var("out", "/nix/store/00000000000000000000000000000000-x");
    std::env::set_var("lib", "/nix/store/11111111111111111111111111111111-x-lib");
    std::env::set_var("dev", "/build/not-a-store-path");
    let mut got = own_output_paths();
    got.sort();
    std::env::remove_var("NIX_ATTRS_JSON_FILE");
    std::fs::remove_dir_all(&d).ok();
    assert_eq!(
        got,
        vec![
            Path::new("/nix/store/00000000000000000000000000000000-x"),
            Path::new("/nix/store/11111111111111111111111111111111-x-lib"),
        ],
        "every output the attrs file names, store paths only"
    );
}

/// A file whose time is before 1970 is there: its kind is answered, and only
/// its key is not, so nothing read from it is kept. Reading such a file as
/// absent dropped it from the files a compile's discovery starts from.
#[test]
fn a_file_dated_before_1970_is_still_a_file() {
    use deps_infer::c_include_parser::{file_key, is_dir_once};
    let _env = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let d = std::env::temp_dir().join(format!("nn-oldtime-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("sub")).unwrap();
    let old = d.join("old.h");
    std::fs::write(&old, "x").unwrap();
    let before = UNIX_EPOCH - Duration::from_secs(3600);
    for p in [&old, &d.join("sub")] {
        std::fs::File::open(p)
            .unwrap()
            .set_modified(before)
            .unwrap();
    }
    assert_eq!(std::fs::metadata(&old).unwrap().modified().unwrap(), before);
    assert_eq!(is_dir_once(&old), Some(false));
    assert_eq!(is_dir_once(&d.join("sub")), Some(true));
    assert_eq!(file_key(&old), None);
    assert_eq!(is_dir_once(&d.join("absent")), None);
    let _ = std::fs::remove_dir_all(&d);
}

/// Under a `OneLook` a path outside the store is asked once on that thread:
/// a file that appears after the first question stays absent for it, another
/// thread sees the file at once, and the answers go with the guard.
#[test]
fn a_discovery_asks_about_a_path_outside_the_store_once() {
    use deps_infer::c_include_parser::{file_key, OneLook};
    let _env = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("nn-onelook-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let late = dir.join("late.h");
    let grows = dir.join("grows.h");
    std::fs::write(&grows, "a").unwrap();
    {
        let _outer = OneLook::begin();
        assert_eq!(file_key(&late), None);
        assert_eq!(file_key(&grows).map(|k| k.0), Some(1));
        std::fs::write(&late, "x").unwrap();
        std::fs::write(&grows, "abc").unwrap();
        {
            // One made inside another neither restarts nor ends it.
            let _inner = OneLook::begin();
            assert_eq!(file_key(&late), None);
        }
        assert_eq!(file_key(&late), None, "the first answer is repeated");
        assert_eq!(file_key(&grows).map(|k| k.0), Some(1));
        let (late, grows) = (late.clone(), grows.clone());
        std::thread::spawn(move || {
            assert!(file_key(&late).is_some(), "another thread asks for itself");
            assert_eq!(file_key(&grows).map(|k| k.0), Some(3));
        })
        .join()
        .unwrap();
    }
    assert!(
        file_key(&late).is_some(),
        "asked again once the guard is gone"
    );
    assert_eq!(file_key(&grows).map(|k| k.0), Some(3));
    let _ = std::fs::remove_dir_all(&dir);
}

/// While what lies outside the build directory stands, a file there is read
/// once, one in the build directory every time, and one not there yet is
/// found when it comes. Ending it drops what was kept, and a new period keeps
/// nothing of the one before.
#[test]
fn a_file_outside_the_build_directory_is_read_once_while_it_stands() {
    let _env = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let d = std::env::temp_dir().join(format!("nn-outside-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let build = d.join("src/build");
    std::fs::create_dir_all(&build).unwrap();
    let [source, dotted, made, late, installed] = [
        "src/a.h",
        "src/build/../a.h",
        "src/build/b.h",
        "src/c.h",
        "out/include/d.h",
    ]
    .map(|p| d.join(p));
    let outputs = [d.join("out").to_str().unwrap().to_string()];
    let len = |p: &Path| file_key(p).map(|(len, _)| len);
    let write = |n: usize| {
        for p in [&source, &made] {
            std::fs::write(p, "x".repeat(n)).unwrap();
        }
    };
    write(1);
    assert_eq!((standing(), len(&source)), (None, Some(1)));
    write(2);
    assert_eq!(len(&source), Some(2), "nothing is kept before it begins");

    outside_stands(Some(&build), &outputs);
    let first = standing().expect("a period runs");
    assert_eq!(standing_for(&source), Some(first));
    assert_eq!(standing_for(&dotted), Some(first));
    assert_eq!(standing_for(&made), None);
    assert_eq!(standing_for(&installed), None, "copied there during a run");
    assert_eq!(standing_for(Path::new("b.h")), None);
    assert_eq!(standing_for(Path::new("../a.h")), Some(first));
    assert_eq!(standing_for(Path::new("../build/b.h")), None);
    assert_eq!(
        [len(&source), len(&made), len(&late)],
        [Some(2), Some(2), None]
    );
    write(3);
    std::fs::write(&late, "x").unwrap();
    assert_eq!(
        [len(&source), len(&made), len(&late)],
        [Some(2), Some(3), Some(1)]
    );

    outside_stands(None, &[]);
    assert_eq!((standing(), standing_for(&source)), (None, None));
    assert_eq!(len(&source), Some(3), "what was kept is dropped");
    outside_stands(Some(&build), &outputs);
    assert_ne!(standing(), Some(first));
    write(4);
    assert_eq!(len(&source), Some(4), "a new period begins empty");
    outside_stands(None, &[]);
    let _ = std::fs::remove_dir_all(&d);
}

/// A link outside the build directory that leads to a file in it, or through a
/// directory in it, is no file that stands: a step may write the file.
#[test]
fn a_link_from_outside_to_a_made_file_is_read_every_time() {
    let _env = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let d = std::env::temp_dir().join(format!("nn-outside-link-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let build = d.join("build");
    for dir in ["build/gen", "src/sub", "elsewhere"] {
        std::fs::create_dir_all(d.join(dir)).unwrap();
    }
    let link = |to: &str, at: &str| std::os::unix::fs::symlink(to, d.join(at)).unwrap();
    link("../build/gen.sh", "src/file.sh");
    link("../build/gen", "src/dir");
    link("../build", "src/sub/up");
    link("../elsewhere/plain.sh", "src/plain.sh");
    link("elsewhere", "other");
    // The build directory by another name is the same place.
    link("build", "by-link");
    let made = [
        "src/file.sh",
        "src/dir/x.sh",
        "by-link/gen.sh",
        "build/gen.sh",
    ];
    let stand = ["src/plain.sh", "other/plain.sh", "elsewhere/plain.sh"];
    let write = |n: usize| {
        for p in ["build/gen.sh", "build/gen/x.sh", "elsewhere/plain.sh"] {
            std::fs::write(d.join(p), "x".repeat(n)).unwrap();
        }
    };
    let len = |p: &str| file_key(&d.join(p)).map(|(len, _)| len);
    for given in ["build", "by-link"] {
        write(1);
        outside_stands(Some(&d.join(given)), &[]);
        assert!(made.iter().chain(&stand).all(|p| len(p) == Some(1)));
        write(2);
        for p in made {
            assert_eq!(len(p), Some(2), "{p} from {given}");
        }
        for p in stand {
            assert_eq!(len(p), Some(1), "{p} from {given}");
        }
        outside_stands(None, &[]);
    }
    assert_eq!(standing_for(&build), None);

    // Every spelling leads where the library says, asked twice.
    outside_stands(Some(&build), &[]);
    let spelled = [
        "src/file.sh",
        "src/dir/x.sh",
        "src/dir/../gen.sh",
        "src/sub/../plain.sh",
        "src/sub/up/gen/x.sh",
        "src/./plain.sh",
        "src//sub",
        "src/sub/",
        "elsewhere/plain.sh/",
        "elsewhere/plain.sh/..",
        "elsewhere/plain.sh/x",
        "elsewhere/plain.sh/../plain.sh",
        "elsewhere/absent",
        "absent/../src",
        "src/sub/.",
        "..",
        "",
    ];
    for p in spelled.iter().chain(&spelled) {
        let p = d.join(p);
        assert_eq!(
            real_path(&p).map_err(|e| e.kind()),
            std::fs::canonicalize(&p).map_err(|e| e.kind()),
            "{}",
            p.display()
        );
    }
    for p in [
        "",
        ".",
        "..",
        "../nix-ninja/src/task.rs",
        "src/../src",
        "src",
        "/",
        "absent",
    ] {
        let (ours, theirs) = (real_path(Path::new(p)), std::fs::canonicalize(p));
        assert_eq!(
            ours.map_err(|e| e.kind()),
            theirs.map_err(|e| e.kind()),
            "{p}"
        );
    }
    // Of every path of up to four names, in both kinds of place.
    link("../elsewhere", "src/rel");
    link("absent", "src/broken");
    link("ring", "src/ring");
    link("sub/", "src/slash");
    link("sub/up/../src/rel/plain.sh", "src/far");
    link(d.join("src/rel").to_str().unwrap(), "src/abs");
    link("/", "src/root");
    let names = [
        "src", "rel", "abs", "far", "broken", "ring", "slash", "root", "sub", "up", "plain.sh",
        "..", ".",
    ];
    let mut paths = vec![d.join("src"), build.clone()];
    let mut from = 0;
    for _ in 0..4 {
        let to = paths.len();
        for at in from..to {
            // Nothing is below what is not there.
            if std::fs::symlink_metadata(&paths[at]).is_ok() {
                paths.extend(names.map(|n| paths[at].join(n)));
            }
        }
        from = to;
    }
    assert!(paths.len() > 2_000, "{}", paths.len());
    for p in &paths {
        assert_eq!(
            real_path(p).map_err(|e| e.kind()),
            std::fs::canonicalize(p).map_err(|e| e.kind()),
            "{}",
            p.display()
        );
    }
    // A directory that stands may be replaced once nothing does.
    outside_stands(None, &[]);
    std::fs::rename(d.join("elsewhere"), d.join("moved")).unwrap();
    link("moved", "elsewhere");
    let p = d.join("elsewhere/plain.sh");
    assert_eq!(real_path(&p).unwrap(), std::fs::canonicalize(&p).unwrap());
    let _ = std::fs::remove_dir_all(&d);
}
