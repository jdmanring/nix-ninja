//! Where a build's PATH has its tools, kept for the build's other drivers.
//!
//! On the compiler route each compile is a driver of its own, and each asked
//! for the same dozen tools in every directory of the same PATH. The first
//! one to look a name up leaves the answer beside the NAR stamps, in
//! `$NIX_BUILD_TOP` and for their reasons (`resolve_cache::cache_homes`).
//! Only an answer that stands while PATH does is given to `keep`
//! (`task::stays_on_path`), and a file is read only for the PATH and store
//! its first line names.

use harmonia_store_path::{StoreDir, StorePath};
use rustc_hash::FxHashMap as HashMap;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

/// Each name looked up: its store path, or None for one no directory has.
pub type Found = HashMap<String, Option<StorePath>>;

fn first_line(store_dir: &StoreDir, path: &str) -> String {
    format!("nix-ninja-path v1 {store_dir} {path}")
}

/// The file for this PATH, and its first line. None outside a build, where
/// nothing is to be kept, or for a PATH that is no single line of text.
fn home(store_dir: &StoreDir, path: &OsStr, top: Option<&Path>) -> Option<(PathBuf, String)> {
    let one_line = memchr::memchr2(b'\n', b'\t', path.as_bytes()).is_none();
    let path = path.to_str().filter(|_| one_line)?;
    let first = first_line(store_dir, path);
    let hash = crate::ninja_state::rapidhash(first.as_bytes());
    Some((top?.join(format!(".nix-ninja-path-{hash:016x}.v1")), first))
}

fn read_from(home: &(PathBuf, String), store_dir: &StoreDir) -> Option<Found> {
    let text = std::fs::read_to_string(&home.0).ok()?;
    let lines = text.strip_prefix(&home.1)?.strip_prefix('\n')?;
    let mut found = Found::default();
    // A line without its end is still being written.
    for line in lines.split_inclusive('\n') {
        let Some((name, at)) = line.strip_suffix('\n').and_then(|l| l.split_once('\t')) else {
            continue;
        };
        let at = match at {
            "" => None,
            at => match store_dir.parse(at) {
                Ok(at) => Some(at),
                Err(_) => continue,
            },
        };
        found.insert(name.to_string(), at);
    }
    Some(found)
}

/// What earlier drivers of this build found on `path`.
pub fn read(store_dir: &StoreDir, path: &OsStr) -> Found {
    home(
        store_dir,
        path,
        crate::resolve_cache::shared_home().as_deref(),
    )
    .and_then(|home| read_from(&home, store_dir))
    .unwrap_or_default()
}

/// Leaves one answer for the drivers after this one. Best effort: without it
/// they look for themselves.
pub fn keep(store_dir: &StoreDir, path: &OsStr, name: &str, at: Option<&StorePath>) {
    if name.contains(['\n', '\t']) {
        return;
    }
    if let Some((file, first)) = home(
        store_dir,
        path,
        crate::resolve_cache::shared_home().as_deref(),
    ) {
        let _ = crate::resolve_cache::append_lines(&file, &first, [line(store_dir, name, at)]);
    }
}

fn line(store_dir: &StoreDir, name: &str, at: Option<&StorePath>) -> String {
    let at = at.map_or(String::new(), |at| store_dir.display(at).to_string());
    format!("{name}\t{at}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_driver_reads_what_this_one_found() {
        let top = std::env::temp_dir().join(format!("nn-found-on-path-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&top);
        std::fs::create_dir_all(&top).unwrap();
        let store: StoreDir = "/nix/store".parse().unwrap();
        let cc = "/nix/store/00000000000000000000000000000000-cc";
        let at: StorePath = store.parse(cc).unwrap();
        let of = |path: &str| home(&store, OsStr::new(path), Some(&top)).unwrap();
        let here = of("/nix/store/a/bin");
        assert_eq!(read_from(&here, &store), None);
        let lines = [
            line(&store, "cc", Some(&at)),
            line(&store, "xxd", None),
            "bad\t/etc".into(),
        ];
        crate::resolve_cache::append_lines(&here.0, &here.1, lines).unwrap();
        // Another driver began the file at the same time, and a third is
        // still writing.
        let mut text = std::fs::read_to_string(&here.0).unwrap();
        text.push_str(&format!("{}\nsed\t{cc}", here.1));
        std::fs::write(&here.0, text).unwrap();
        let found = read_from(&here, &store).unwrap();
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(found["cc"], Some(at));
        assert_eq!(found["xxd"], None);

        // Another PATH has another file, and a file that names another PATH
        // answers nothing.
        let other = of("/nix/store/b/bin");
        assert_ne!(other.0, here.0);
        assert_eq!(read_from(&(here.0, other.1), &store), None);
        // Nothing is kept outside a build, nor for a PATH with a line end.
        assert!(home(&store, OsStr::new("/nix/store/a/bin"), None).is_none());
        assert!(home(&store, OsStr::new("/a\n/b"), Some(&top)).is_none());
        std::fs::remove_dir_all(&top).unwrap();
    }
}
