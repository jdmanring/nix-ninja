//! The links to directories a compile's files are reached through.
//!
//! A step's sandbox holds the files it is given at the places they are given
//! for. A header at `a/linc/x.h`, where `a/linc` is a link to `inc`, made a
//! directory `a/linc` beside `inc`, and gcc reads those otherwise than the
//! tree they are taken from: it searches both where it had left out the second
//! as the first again, so an `#include_next` finds another file, and a climb
//! out of `a/linc` ends in `a`. So the step is given the link, and each file at
//! its place below what the link names.
//!
//! A header can be a link itself, and have any name. gcc takes the real path of
//! one it finds through a system directory where that is shorter than the name
//! it was found by, and looks for what the header includes beside it. So the
//! step is given the header where it really is, and the link.

use crate::derived::{DerivedFile, InputLines};
use crate::relative_from::relative_from;
use crate::task::same_project_tree;
use deps_infer::last_name::under;
use deps_infer::real_path::{holds_no_link, is_link, is_spelled_real, real_dir_kept, real_path};
use harmonia_store_derivation::derivation::Derivation;
use harmonia_store_derivation::derived_path::SingleDerivedPath;
use nix_ninja_task::derived_file::{header_like, split_encoded_list, ENCODED_LIST_SEP};
use rustc_hash::{FxHashMap, FxHashSet};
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
                    if self.ours(&at) && self.ours(&to) && to.is_dir() {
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

    fn ours(&self, path: &Path) -> bool {
        same_project_tree(&self.build_dir, path) && !path.starts_with(self.store_dir)
    }

    /// Where the file at `path`, from the working directory, really is, if a
    /// link of this tree is there and leads to another file of it, and what
    /// such a link says.
    fn linked_file(&self, path: &Path) -> Option<(PathBuf, PathBuf)> {
        let at = self.build_dir.join(path);
        if is_link(&at) != Some(true) {
            return None;
        }
        let real = real_path(&at).ok()?;
        (self.ours(&at) && self.ours(&real) && real.is_file()).then_some(())?;
        let says = relative_from(&real, &real_path(at.parent()?).ok()?)?;
        // Ends the list of links, or a link in it, where it is in a name.
        let written = [path, &says].map(Path::to_string_lossy);
        let plain = |p: &str| !p.contains(['=', ' ']) && !p.contains(ENCODED_LIST_SEP);
        (written.iter().all(|p| plain(p))).then_some((self.relative(&real)?, says))
    }

    fn relative(&self, path: &Path) -> Option<PathBuf> {
        relative_from(path, &self.build_dir)
    }
}

const LINKS: &[u8] = b"NIX_NINJA_ALIASES";

/// Leaves a narrowed compile, of the links the build directory had, those it
/// may open: one whose name `cmdline` holds or is a part of a name in
/// `spelled`, which are all the names its files include, and one that such a
/// link leads through. Every compile of qemu carried 97, to `.gdbinit`,
/// `Makefile` and the like, and its step made each of them.
///
/// The links its files are reached through are given by `keep_dir_links`.
pub fn keep_named_links(drv: &mut Derivation, cmdline: &str, spelled: &[impl AsRef<Path>]) {
    let Some(had) = drv.env.get(LINKS) else {
        return;
    };
    let had = String::from_utf8_lossy(had).into_owned();
    let name = |link: &str| link.rfind('/').map_or(0, |slash| slash + 1);
    let links: Vec<(&str, &[u8], &str)> = split_encoded_list(&had)
        .filter_map(|pair| Some((pair, pair.split_once('=')?)))
        .map(|(pair, (link, to))| (pair, &link.as_bytes()[name(link)..], to))
        .collect();
    // Told from nearly every other name by its first byte and its length.
    let mut firsts = [0u64; 256];
    let bit = |name: &[u8]| 1u64 << name.len().min(63);
    for (_, name, _) in &links {
        firsts[usize::from(*name.first().unwrap_or(&0))] |= bit(name);
    }
    let mut wanted: FxHashSet<&[u8]> = FxHashSet::default();
    fn parts(path: &[u8]) -> impl Iterator<Item = &[u8]> {
        path.split(|b| *b == b'/').filter(|part| !part.is_empty())
    }
    let spelled = spelled.iter().map(|p| p.as_ref().as_os_str().as_bytes());
    let named = spelled.flat_map(parts);
    wanted.extend(named.filter(|part| firsts[usize::from(part[0])] & bit(part) != 0));
    // The two bytes most names begin with are nowhere in the command.
    let mut pairs = [0u64; 1024];
    let at = |two: &[u8]| usize::from(two[0]) << 8 | usize::from(two[1]);
    for two in cmdline.as_bytes().windows(2) {
        pairs[at(two) / 64] |= 1 << (at(two) % 64);
    }
    let holds = |name: &[u8]| {
        let begins = |two| pairs[at(two) / 64] & 1 << (at(two) % 64) != 0;
        name.get(..2).is_none_or(begins) && memchr::memmem::find(cmdline.as_bytes(), name).is_some()
    };
    let mut left = links;
    let mut kept: Vec<&str> = Vec::new();
    let mut held = left
        .iter()
        .map(|(_, name, _)| holds(name))
        .collect::<Vec<_>>()
        .into_iter();
    loop {
        let before = kept.len();
        left.retain(|(pair, name, to)| {
            let stays = held.next() == Some(true) || wanted.contains(name);
            if stays {
                kept.push(pair);
                wanted.extend(parts(to.as_bytes()));
            }
            !stays
        });
        if kept.len() == before {
            break;
        }
    }
    if left.is_empty() {
        return;
    }
    if !kept.is_empty() {
        let in_order = split_encoded_list(&had).filter(|pair| kept.contains(pair));
        let in_order: Vec<&str> = in_order.collect();
        let kept = in_order.join(ENCODED_LIST_SEP).into_bytes();
        drv.env.insert(LINKS.into(), kept.into());
        return;
    }
    drv.env.remove(LINKS);
    let as_file: &[u8] = b"passAsFile";
    if let Some(names) = drv.env.get(as_file) {
        let names = String::from_utf8_lossy(names).replace(" NIX_NINJA_ALIASES", "");
        drv.env.insert(as_file.into(), names.into_bytes().into());
    }
}

/// Gives the step of `drv` the links its files and its include directories are
/// reached through, and the files of `lines` below them at their own places,
/// each by the one name it has from the working directory.
pub fn keep_dir_links(drv: &mut Derivation, lines: &mut InputLines, build_dir: &Path) {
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
    // Its place, if that is another, and whether a file there can be a link.
    let mut places: FxHashMap<&[u8], (Option<PathBuf>, bool)> = FxHashMap::default();
    let mut moved: Vec<(DerivedFile, PathBuf)> = Vec::new();
    let mut headers = Vec::new();
    for file in lines.iter() {
        let path = file.build_path.as_os_str().as_bytes();
        let (dir, name) = match memchr::memrchr(b'/', path) {
            Some(slash) => (&path[..slash], &path[slash + 1..]),
            None => (&b""[..], path),
        };
        // `../src/x.h` is `x.h` to a compile that runs in `src`, and is given
        // once whichever of them it was reached by.
        let dir_place = || {
            let as_given = Path::new(OsStr::from_bytes(dir));
            let place = links.place(as_given).map(|(place, _)| place);
            let place = place.filter(|place| place.as_os_str().as_bytes() != dir);
            let at = links.build_dir.join(place.as_deref().unwrap_or(as_given));
            (place, !holds_no_link(&at))
        };
        let (place, can_be_link) = places.entry(dir).or_insert_with(dir_place);
        let place = place.as_ref().map(|p| p.join(OsStr::from_bytes(name)));
        // What a step makes is no link of the tree.
        if *can_be_link && matches!(file.derived_path, SingleDerivedPath::Opaque(_)) {
            let at = place.as_ref().unwrap_or(&file.build_path);
            if let Some(linked) = links.linked_file(at) {
                let (derived, rel) = (file.derived_path.clone(), file.rel_path.clone());
                headers.push((DerivedFile::new(derived, at.clone(), rel), linked));
            }
        }
        if let Some(place) = place {
            moved.push((file.clone(), place));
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
    if links.found.is_empty() && headers.is_empty() {
        return;
    }
    // The lines come in the order of a hash table, which is another one where
    // they were put in differently.
    headers.sort_by(|(a, _), (b, _)| a.build_path.cmp(&b.build_path));
    let had = text(drv, LINKS).unwrap_or_default();
    let mut pairs: Vec<String> = split_encoded_list(&had).map(str::to_string).collect();
    for (file, (real, says)) in headers {
        if header_like(&file.build_path) && !header_like(&real) {
            // `Discovered::odd_header`: no include has this name.
            drv.env
                .insert(b"NIX_NINJA_COPY_INPUTS"[..].into(), b"1"[..].into());
        }
        // One told before may lead to another link, which the step has not.
        let link = format!("{}=", file.build_path.display());
        pairs.retain(|pair| !pair.starts_with(&link));
        pairs.push(format!("{link}{}", says.display()));
        lines.remove(&file);
        lines.insert(&DerivedFile::new(
            file.derived_path.clone(),
            real,
            file.rel_path.clone(),
        ));
    }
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
    use super::{keep_dir_links, keep_named_links, ENCODED_LIST_SEP, LINKS};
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
        let given_with = |had: &str, files: &[DerivedFile], dirs: &str| {
            let mut drv = Derivation::new("step".parse().unwrap(), "x".into(), "/b".into());
            if !had.is_empty() {
                let had = had.to_string().into_bytes().into();
                drv.env.insert(b"NIX_NINJA_ALIASES"[..].into(), had);
            }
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
        let given = |files: &[DerivedFile], dirs: &str| given_with("", files, dirs);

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

        // A file that is a link, by whatever steps and of whatever name, is
        // where it leads. One that leads out of the tree stays.
        for file in ["inc/sub/r.h", "b/own.h", "inc/r"] {
            std::fs::write(top.join(file), "").unwrap();
        }
        link("../inc/sub/r.h", "plain/l.h");
        link(top.join("plain/l.h").to_str().unwrap(), "plain/again.h");
        link("../b/own.h", "plain/home.h");
        link("/etc/hostname", "plain/host.h");
        link("../inc/r", "plain/List");
        let names = ["l.h", "again.h", "home.h", "host.h", "List"];
        let linked = names.map(|name| object(name, &format!("../plain/{name}")));
        let (places, links, _) = given(&linked, "../plain");
        assert_eq!(
            places,
            [
                "../inc/r",
                "../inc/sub/r.h",
                "../inc/sub/r.h",
                "../plain/host.h",
                "own.h"
            ]
        );
        assert_eq!(
            links.unwrap(),
            "../plain/List=../inc/r\n../plain/again.h=../inc/sub/r.h\n../plain/home.h=../b/own.h\n../plain/l.h=../inc/sub/r.h"
        );
        // A header that leads to a file of an odd name has the step copy.
        let copies = |to: &str| {
            let name = format!("{to}.h");
            link(&format!("../inc/{to}"), &format!("plain/{name}"));
            let mut drv = Derivation::new("step".parse().unwrap(), "x".into(), "/b".into());
            let file = object(&name, &format!("../plain/{name}"));
            let mut lines = InputLines::new(&[file], &store);
            keep_dir_links(&mut drv, &mut lines, &top.join("b"));
            drv.env.contains_key(&b"NIX_NINJA_COPY_INPUTS"[..])
        };
        assert_eq!(["r", "x.h"].map(copies), [true, false]);
        // In one order, however many there are and in whatever order they came.
        for n in 0..40 {
            link("../inc/sub/r.h", &format!("plain/n{n}.h"));
        }
        let name = |n: usize| format!("n{n}.h");
        let many = |ns: Vec<usize>| {
            let file = |n: &usize| object(&name(*n), &format!("../plain/{}", name(*n)));
            let files: Vec<_> = ns.iter().map(file).collect();
            given(&files, "../plain").1.unwrap()
        };
        let links = many((0..40).collect());
        assert!(links.lines().is_sorted() && links.lines().count() == 40);
        assert_eq!(links, many((0..40).rev().collect()));

        // What was told of it before is not told beside that.
        let again = [object("again.h", "../plain/again.h")];
        let had = "../plain/again.h=l.h\n../plain/again.hh=l.h";
        let (_, links, _) = given_with(had, &again, "../plain");
        assert_eq!(
            links.unwrap(),
            "../plain/again.hh=l.h\n../plain/again.h=../inc/sub/r.h"
        );

        // No link, and one that leads out of the tree: nothing changes.
        let plain = [object("z.h", "../plain/z.h"), object("h.h", "../host/h.h")];
        let (places, links, dirs) = given(&plain, "../plain\n../plain");
        assert_eq!(places, ["../host/h.h", "../plain/z.h"]);
        assert_eq!((links, dirs.as_str()), (None, "../plain\n../plain"));
        std::fs::remove_dir_all(&top).unwrap();
    }

    /// A link stays by a name in an include, by one in the command, and where
    /// one that stays leads through it, however long the way.
    #[test]
    fn a_narrowed_compile_keeps_the_links_it_may_open() {
        let all = [
            ".gdbinit=../.gdbinit",
            "Makefile=../Makefile",
            // After it in the way, and before it here.
            "a-third=../far",
            "first=second/inner",
            "linux-headers/asm=../../linux-headers/asm-x86",
            "pyvenv/lib64=lib",
            "second=a-third",
            "unit.c=../src/unit.c",
        ];
        let left = |cmdline: &str, spelled: &[&str]| {
            let mut drv = Derivation::new("step".parse().unwrap(), "x".into(), "/b".into());
            let mut set = |key: &[u8], value: String| {
                drv.env
                    .insert(key.to_vec().into(), value.into_bytes().into());
            };
            set(LINKS, all.join(ENCODED_LIST_SEP));
            set(b"passAsFile", "NIX_NINJA_INPUTS NIX_NINJA_ALIASES".into());
            keep_named_links(&mut drv, cmdline, spelled);
            let text = |key: &[u8]| {
                let value = drv.env.get(key);
                value.map_or(String::new(), |v| String::from_utf8_lossy(v).into())
            };
            let named = text(b"passAsFile").contains("ALIASES");
            assert_eq!(named, drv.env.contains_key(LINKS));
            text(LINKS)
        };
        let some = |at: &[usize]| {
            let some: Vec<&str> = at.iter().map(|i| all[*i]).collect();
            some.join(ENCODED_LIST_SEP)
        };
        let cc = "gcc -c x.c";
        assert_eq!(left(cc, &["stdio.h", "Makefiles", "akefile", "q/z.h"]), "");
        assert_eq!(left(cc, &["asm/types.h", "a.h"]), some(&[4]));
        assert_eq!(left(cc, &["a/../first/x.h"]), some(&[2, 3, 6]));
        assert_eq!(left("gcc -c unit.c", &["a.h"]), some(&[7]));
        let names = ["Makefile", ".gdbinit", "lib64", "asm", "first", "unit.c"];
        assert_eq!(left(cc, &names), all.join(ENCODED_LIST_SEP));
    }
}
