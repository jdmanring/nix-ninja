//! The links to directories a compile's files are reached through.
//!
//! A step's sandbox holds the files it is given at the places they are given
//! for. A header at `a/linc/x.h`, where `a/linc` is a link to `inc`, made a
//! directory `a/linc` beside `inc`, and gcc reads those otherwise than the
//! tree they are taken from: it searches both where it had left out the second
//! as the first again, so an `#include_next` finds another file, and a climb
//! out of `a/linc` ends in `a`. So the step is given the link, and each file at
//! its place below what the link names.

use crate::derived::{DerivedFile, InputLines};
use crate::relative_from::relative_from;
use crate::task::same_project_tree;
use deps_infer::last_name::under;
use deps_infer::real_path::{is_link, is_spelled_real, real_dir_kept, real_path};
use harmonia_store_derivation::derivation::Derivation;
use nix_ninja_task::derived_file::{split_encoded_list, ENCODED_LIST_SEP};
use rustc_hash::FxHashMap;
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt as _;
use std::path::{Component, Path, PathBuf};

/// The links found, and what they name, for one working directory.
struct Links<'a> {
    build_dir: PathBuf,
    store_dir: &'a Path,
    found: BTreeMap<PathBuf, PathBuf>,
}

impl Links<'_> {
    /// Where the directory `dir` is, from the working directory, and whether a
    /// link of this tree leads there.
    fn place(&mut self, dir: &Path) -> Option<(PathBuf, bool)> {
        if dir.is_absolute() {
            return None;
        }
        if self.is_place(dir) {
            return Some((dir.into(), false));
        }
        let ours =
            |p: &Path| same_project_tree(&self.build_dir, p) && !p.starts_with(self.store_dir);
        let mut at = self.build_dir.clone();
        let mut linked = false;
        for part in dir.components() {
            match part {
                Component::ParentDir => {
                    at.pop();
                }
                Component::Normal(name) => {
                    at.push(name);
                    if is_link(&at) != Some(true) {
                        continue;
                    }
                    let Ok(to) = real_path(&at) else { continue };
                    if ours(&at) && ours(&to) && to.is_dir() {
                        self.found.insert(at, to.clone());
                        at = to;
                        linked = true;
                    }
                }
                _ => {}
            }
        }
        Some((self.relative(&at)?, linked))
    }

    /// Whether `dir` is known to be its own place, as nearly every one is: no
    /// link leads there, and it climbs out of no directory it goes back into.
    fn is_place(&self, dir: &Path) -> bool {
        let climbs = dir.components().take_while(|c| *c == Component::ParentDir);
        let back =
            (climbs.count().checked_sub(1)).and_then(|above| self.build_dir.ancestors().nth(above));
        real_dir_kept(dir).is_some_and(|real| {
            is_spelled_real(dir, &real) && !back.is_some_and(|back| under(&real, back))
        })
    }

    fn relative(&self, path: &Path) -> Option<PathBuf> {
        relative_from(path, &self.build_dir)
    }
}

/// Gives the step of `drv` the links its files and its include directories are
/// reached through, and the files of `lines` below them at their own places,
/// each by the one name it has from the working directory.
pub fn keep_dir_links(drv: &mut Derivation, lines: &mut InputLines, build_dir: &Path) {
    const LINKS: &[u8] = b"NIX_NINJA_ALIASES";
    const LISTS: [(&[u8], &str); 2] = [
        (b"NIX_NINJA_MAKE_DIRS", ENCODED_LIST_SEP),
        (b"NIX_NINJA_MKDIRS", " "),
    ];
    let mut links = Links {
        build_dir: real_path(build_dir).unwrap_or_else(|_| build_dir.into()),
        store_dir: lines.store_dir().as_ref(),
        found: BTreeMap::new(),
    };
    // By the directory's bytes: a compile has hundreds of files in a few.
    let mut places: FxHashMap<&[u8], Option<PathBuf>> = FxHashMap::default();
    let mut moved: Vec<(DerivedFile, PathBuf)> = Vec::new();
    for file in lines.iter() {
        let path = file.build_path.as_os_str().as_bytes();
        let Some(slash) = memchr::memrchr(b'/', path) else {
            continue;
        };
        let (dir, name) = (&path[..slash], OsStr::from_bytes(&path[slash + 1..]));
        // `../src/x.h` is `x.h` to a compile that runs in `src`, and is given
        // once whichever of them it was reached by.
        let dir_place = || {
            let place = links.place(Path::new(OsStr::from_bytes(dir)))?.0;
            (place.as_os_str().as_bytes() != dir).then_some(place)
        };
        if let Some(place) = places.entry(dir).or_insert_with(dir_place) {
            moved.push((file.clone(), place.join(name)));
        }
    }
    let text = |drv: &Derivation, key: &[u8]| {
        let value = drv.env.get(key);
        value.map(|v| String::from_utf8_lossy(v).into_owned())
    };
    let mut lists: Vec<Vec<String>> = Vec::new();
    for (key, sep) in LISTS {
        let mut dirs: Vec<String> = Vec::new();
        for dir in text(drv, key).unwrap_or_default().split(sep) {
            let place = links.place(Path::new(dir)).filter(|(_, linked)| *linked);
            let dir = place.map_or(dir.into(), |(p, _)| p.to_string_lossy().into_owned());
            if !dir.is_empty() && !dirs.contains(&dir) {
                dirs.push(dir);
            }
        }
        lists.push(dirs);
    }
    for (file, place) in moved {
        lines.remove(&file);
        lines.insert(&DerivedFile::new(
            file.derived_path.clone(),
            place,
            file.rel_path.clone(),
        ));
    }
    if links.found.is_empty() {
        return;
    }
    let had = text(drv, LINKS).unwrap_or_default();
    let mut pairs: Vec<String> = split_encoded_list(&had).map(str::to_string).collect();
    for (link, to) in &links.found {
        let target = link.parent().and_then(|dir| relative_from(to, dir));
        let (Some(at), Some(target), Some(to)) = (links.relative(link), target, links.relative(to))
        else {
            continue;
        };
        let pair = format!("{}={}", at.display(), target.display());
        if !pairs.contains(&pair) {
            pairs.push(pair);
        }
        // A link is climbed out of only where what it names is there.
        let to = to.to_string_lossy().into_owned();
        if !to.is_empty() && !lists[0].contains(&to) {
            lists[0].push(to);
        }
    }
    let mut set = |key: &[u8], value: String| {
        if !value.is_empty() {
            drv.env
                .insert(key.to_vec().into(), value.into_bytes().into());
        }
    };
    set(LINKS, pairs.join(ENCODED_LIST_SEP));
    for ((key, sep), dirs) in LISTS.iter().zip(lists) {
        set(key, dirs.join(sep));
    }
}

#[cfg(test)]
mod tests {
    use super::keep_dir_links;
    use crate::derived::{DerivedFile, InputLines};
    use harmonia_store_derivation::derivation::Derivation;
    use harmonia_store_derivation::derived_path::SingleDerivedPath;
    use harmonia_store_path::StoreDir;
    use std::path::Path;

    #[test]
    fn a_link_is_given_and_what_is_below_it_is_at_its_own_place() {
        let top = std::env::temp_dir().join(format!("nn-dir-links-{}", std::process::id()));
        for d in ["b", "inc/sub", "a", "plain"] {
            std::fs::create_dir_all(top.join(d)).unwrap();
        }
        let link = |to: &str, at: &str| std::os::unix::fs::symlink(to, top.join(at)).unwrap();
        link("../inc", "a/linc");
        link(top.join("inc").to_str().unwrap(), "whole");
        link("/usr", "host");
        let store = StoreDir::new(Path::new("/nix/store")).unwrap();
        let object = |name: &str, place: &str| {
            let path = format!("/nix/store/7d34cd6g6q3jmldxb6z4q8pysy4sq1c8-{name}");
            let path = SingleDerivedPath::Opaque(store.parse(&path).unwrap());
            DerivedFile::new(path, place.into(), None)
        };
        let given = |files: &[DerivedFile], dirs: &str| {
            let mut drv = Derivation::new("step".parse().unwrap(), "x".into(), "/b".into());
            let key = &b"NIX_NINJA_MAKE_DIRS"[..];
            drv.env
                .insert(key.into(), dirs.to_string().into_bytes().into());
            let mut lines = InputLines::new(files, &store);
            keep_dir_links(&mut drv, &mut lines, &top.join("b"));
            let mut places: Vec<String> = (lines.iter())
                .map(|f| f.build_path.display().to_string())
                .collect();
            places.sort();
            let text = |key: &[u8]| {
                let value = drv.env.get(key).map(|v| String::from_utf8(v.to_vec()));
                value.map(|v| v.unwrap())
            };
            (places, text(b"NIX_NINJA_ALIASES"), text(key).unwrap())
        };

        // Files of the same content by both names are one file.
        let through = [
            object("x.h", "../a/linc/x.h"),
            object("x.h", "../inc/x.h"),
            object("y.h", "../whole/sub/y.h"),
            object("u.c", "u.c"),
        ];
        let (places, links, dirs) = given(&through, "../a/linc\n../plain");
        assert_eq!(places, ["../inc/sub/y.h", "../inc/x.h", "u.c"]);
        assert_eq!(links.unwrap(), "../a/linc=../inc\n../whole=inc");
        assert_eq!(dirs, "../inc\n../plain");

        // A climb goes out of what a link names; the link is found by the
        // directory alone.
        let (places, links, dirs) = given(&[object("u.c", "u.c")], "../a/linc/../plain");
        assert_eq!((places.len(), dirs.as_str()), (1, "../plain\n../inc"));
        assert_eq!(links.unwrap(), "../a/linc=../inc");

        // The working directory by its own name is no other place.
        let twice = [object("x.h", "../b/x.h"), object("x.h", "x.h")];
        assert_eq!(
            given(&twice, "../b"),
            (vec!["x.h".into()], None, "../b".into())
        );

        // No link, and one that leads out of the tree: nothing changes.
        let plain = [object("z.h", "../plain/z.h"), object("h.h", "../host/h.h")];
        let (places, links, dirs) = given(&plain, "../plain\n../plain");
        assert_eq!(places, ["../host/h.h", "../plain/z.h"]);
        assert_eq!((links, dirs.as_str()), (None, "../plain\n../plain"));
        std::fs::remove_dir_all(&top).unwrap();
    }
}
