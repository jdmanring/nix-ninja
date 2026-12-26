//! The manifest read ahead is the one a run would read itself, or none.
use super::{load_file, Manifest, ManifestAhead};
use std::path::{Path, PathBuf};

fn tree(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("nn-ahead-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(
        d.join("rules.ninja"),
        "rule cc\n  command = cc $in -o $out\n",
    )
    .unwrap();
    let text = format!(
        "include {}\nbuild a.o b.o: cc a.c | dd\n  dyndep = dd\nbuild all: phony a.o\ndefault all\n",
        d.join("rules.ninja").display()
    );
    std::fs::write(d.join("build.ninja"), text).unwrap();
    d
}

fn name(d: &Path) -> String {
    d.join("build.ninja").display().to_string()
}

#[test]
fn a_manifest_read_ahead_is_the_manifest() {
    let d = tree("same");
    let read = ManifestAhead::start(&name(&d)).unwrap().take().unwrap();
    let now = load_file(&name(&d)).unwrap();
    let edges = |g: &n2::graph::Graph| {
        let edge = |b| format!("{:?}", (&g.builds[b].cmdline, g.builds[b].outs()));
        g.builds.all_ids().map(edge).collect::<Vec<_>>()
    };
    assert_eq!(edges(&read.loader.graph), edges(&now.graph));
    assert_eq!(read.loader.default, now.default);
    let bound = read.bindings.unwrap();
    assert_eq!(bound.values().collect::<Vec<_>>(), ["dd"]);
    assert_eq!(read.read.len(), 2, "the manifest and the file it includes");
    std::fs::remove_dir_all(&d).unwrap();
}

/// What a later pass puts back can be any file of the chain, under the same
/// name, length and time.
#[test]
fn a_manifest_that_changed_since_is_read_again() {
    for file in ["build.ninja", "rules.ninja"] {
        let d = tree("moved");
        let read = Manifest::read(&name(&d)).unwrap();
        assert!(read.stands());
        let at = d.join(file);
        let time = std::fs::metadata(&at).unwrap().modified().unwrap();
        let text = std::fs::read(&at).unwrap();
        std::fs::rename(&at, d.join("aside")).unwrap();
        std::fs::write(&at, text).unwrap();
        let f = std::fs::File::options().write(true).open(&at).unwrap();
        f.set_modified(time).unwrap();
        assert!(!read.stands(), "{file} was replaced");
        std::fs::remove_file(&at).unwrap();
        assert!(!read.stands(), "{file} is gone");
        std::fs::remove_dir_all(&d).unwrap();
    }
}

/// The run then reads it itself, and reports what is wrong with it.
#[test]
fn a_manifest_that_does_not_read_is_not_handed_over() {
    let d = tree("bad");
    std::fs::remove_file(d.join("rules.ninja")).unwrap();
    assert!(ManifestAhead::start(&name(&d)).unwrap().take().is_none());
    std::fs::remove_dir_all(&d).unwrap();
}
