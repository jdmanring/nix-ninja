//! What CMake's install scripts copy out of the build tree.
//!
//! A custom target may write a file and declare nothing: ninja leaves it on
//! the shared filesystem, `install(FILES)` finds it there, and a task, which
//! keeps its declared outputs, loses it. The install script is the one place
//! that names such a file, and configure writes it before anything is built.
//! 24 configured packages hold 105 such files that exactly one command names:
//! lz4's and zstd's links, freerdp's man pages, shaderc's `.pc` files,
//! compiler-rt's `.syms` lists, Qt's `.prl` files and KCMUtils' desktop files.

use crate::task::{cd_into, cmake_call_bodies, in_build_dir};
use deps_infer::last_name::LastName;
use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};
use std::collections::BTreeMap;
use std::hash::Hash;
use std::path::{Path, PathBuf};

/// The build-tree paths the scripts copy, relative to the build dir.
#[derive(Default)]
pub struct Sources {
    /// `install(FILES)` and `install(PROGRAMS)`, the OPTIONAL ones left out:
    /// CMake skips those when they are absent.
    files: HashSet<PathBuf>,
    dirs: HashSet<PathBuf>,
    /// Those of `dirs` that may be absent.
    optional: HashSet<PathBuf>,
    /// Each path something is copied to, as the script spells it, with what is.
    copies: Vec<(PathBuf, PathBuf)>,
}

/// Follows the `include(".../cmake_install.cmake")` of every subdirectory.
/// Empty for a build CMake did not configure.
pub fn sources(build_dir: &Path) -> Sources {
    let mut out = Sources::default();
    let mut seen = HashSet::default();
    let mut todo = vec![build_dir.join("cmake_install.cmake")];
    while let Some(script) = todo.pop() {
        if !seen.insert(script.clone()) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&script) else {
            continue;
        };
        let words = |name: &str| {
            cmake_call_bodies(&text, name)
                .into_iter()
                .filter_map(|b| deps_infer::words::split(&b).ok())
                .collect::<Vec<_>>()
        };
        todo.extend(
            words("include")
                .into_iter()
                .filter_map(|w| w.into_iter().next())
                .filter(|p| p.ends_with("/cmake_install.cmake"))
                .map(PathBuf::from),
        );
        for call in words("file") {
            if call.first().map(String::as_str) != Some("INSTALL") {
                continue;
            }
            let at = |word: &str| call.iter().position(|w| w == word);
            let (Some(kind), Some(files)) = (at("TYPE").and_then(|i| call.get(i + 1)), at("FILES"))
            else {
                continue;
            };
            let into = match kind.as_str() {
                "FILE" | "PROGRAM" if at("OPTIONAL").is_none() => &mut out.files,
                "DIRECTORY" => &mut out.dirs,
                _ => continue,
            };
            let dest = at("DESTINATION").and_then(|i| call.get(i + 1));
            let rename = at("RENAME").and_then(|i| call.get(i + 1));
            for p in call[files + 1..].iter().filter(|p| p.starts_with('/')) {
                let Some(from) = in_build_dir(Path::new(p), build_dir) else {
                    continue;
                };
                // `dir/` is what the directory holds, `dir` the directory.
                let name = match rename {
                    Some(name) => Path::new(name),
                    None if p.ends_with('/') => Path::new(""),
                    None => Path::new(from.last_name().unwrap_or_default()),
                };
                if let Some(dest) = dest {
                    out.copies.push((Path::new(dest).join(name), from.clone()));
                }
                into.insert(from.clone());
                if at("OPTIONAL").is_some() {
                    out.optional.insert(from);
                }
            }
        }
    }
    out
}

/// The build-tree paths a command names: a word that is an absolute path or
/// follows `=` as one, and a bare word against the directory in effect. A
/// relative value after `=` is a setting that can match by accident:
/// curl-impersonate passes `-DCMAKE_INSTALL_LIBDIR=lib`.
fn named_paths(cmdline: &str, build_dir: &Path) -> HashSet<PathBuf> {
    let words = deps_infer::words::split(cmdline).unwrap_or_default();
    let mut cwd = build_dir.to_path_buf();
    let mut out = HashSet::default();
    for (i, w) in words.iter().enumerate() {
        if i > 0 && words[i - 1] == "cd" {
            cwd = cd_into(&cwd, Path::new(w));
            continue;
        }
        let path = match w.split_once('=') {
            Some((_, value)) if value.starts_with('/') => value,
            Some(_) => continue,
            None if w.starts_with('-') => continue,
            None => w,
        };
        out.extend(in_build_dir(&cwd.join(path), build_dir));
    }
    out
}

/// For each command, the files it is taken to write: files the install copies
/// that no edge declares and configure did not leave (`held` answers for
/// both), named by this command and by no other. Two commands naming one file
/// do not say which writes it: zstd copies `zstd.1` with a command that names
/// only its source and links to it with two that name the copy.
///
/// And the directories it copies: the one command known to write in it, if it
/// names it, or the one that names it where no command is known to and nothing
/// was left there. `within` answers who writes something in a directory, each
/// command once, and whether configure left something. That a step names an
/// OPTIONAL one does not say that it writes there. One inside another that the
/// command is given comes with it. breeze-gtk 6.8.4 declares two files of a
/// theme, `build_theme.sh -t <build>/Breeze-Dark` writes all of it, and the
/// install took the directory with the two.
/// DEFER(a package whose installed directory lacks files that a step wrote):
/// where several commands write in one and name it, as two `protoc` runs can,
/// only what they declare is installed, and a line says so. Each one's tree
/// would hold what the others had written when it ran, and a step that reads
/// one of them would be given whichever ended first. A command that does not
/// name the directory it writes in is not known by it.
pub fn undeclared_writers<'a, K: Copy + Eq + Hash>(
    commands: impl Iterator<Item = (K, &'a str)>,
    build_dir: &Path,
    held: impl Fn(&Path) -> bool,
    within: impl Fn(&Path) -> (Vec<K>, bool),
) -> HashMap<K, Vec<PathBuf>> {
    let Sources {
        files,
        mut dirs,
        optional,
        ..
    } = sources(build_dir);
    // The build directory itself is every command's.
    dirs.retain(|d| !d.as_os_str().is_empty() && !files.contains(d));
    let mut wanted: HashSet<PathBuf> = files.union(&dirs).cloned().collect();
    wanted.retain(|p| !held(p));
    let mut out: HashMap<K, Vec<PathBuf>> = HashMap::default();
    if wanted.is_empty() {
        return out;
    }
    let names: HashSet<String> = wanted
        .iter()
        .filter_map(|p| Some(regex::escape(p.last_name()?.to_str()?)))
        .collect();
    // A pattern can be too large to compile, and then every command is split.
    let names = regex::Regex::new(&Vec::from_iter(names).join("|")).ok();
    let mut by_path: BTreeMap<PathBuf, Vec<K>> = BTreeMap::new();
    for (key, cmdline) in commands {
        // Splitting is the cost, and few commands name an installed file.
        if names.as_ref().is_some_and(|n| !n.is_match(cmdline)) {
            continue;
        }
        for p in named_paths(cmdline, build_dir) {
            if wanted.contains(&p) {
                by_path.entry(p).or_default().push(key);
            }
        }
    }
    for (path, keys) in by_path {
        let (writers, left) = match dirs.contains(&path) {
            true => within(&path),
            false => (Vec::new(), false),
        };
        let writer = match writers[..] {
            [] if !left && !optional.contains(&path) => &keys[..],
            [_] => &writers,
            _ => &[],
        };
        let several = writers.iter().filter(|w| keys.contains(w)).count();
        if several > 1 {
            eprintln!(
                "nix-ninja: the install copies {}, which {several} steps name and write in; \
                 a file there that none of them declares is not installed",
                path.display()
            );
        }
        let [key] = writer else { continue };
        if !keys.contains(key) {
            continue;
        }
        let given: &mut Vec<PathBuf> = out.entry(*key).or_default();
        // In order, a directory comes before what is in it.
        if !given.iter().any(|g| path.starts_with(g)) {
            given.push(path);
        }
    }
    out
}

/// Gives the files that the install copies to one path times two seconds apart,
/// and returns how many it set. CMake leaves an installed file as it is where
/// the next one for its place is less than a second older or newer, and all
/// that is placed is of one moment: breeze-icons 6.33.0 installs its light icons
/// to where the dark ones go and those over them, and 1,892 stayed light.
/// Back in time, since a file of the future is out of date to every reader.
pub fn set_apart(sources: &Sources, build_dir: &Path) -> std::io::Result<usize> {
    let mut by_dest: HashMap<&Path, Vec<&Path>> = HashMap::default();
    for (dest, from) in &sources.copies {
        let all = by_dest.entry(dest).or_default();
        if !all.contains(&from.as_path()) {
            all.push(from);
        }
    }
    let mut set = 0;
    for all in by_dest.values().filter(|all| all.len() > 1) {
        for (i, from) in all.iter().enumerate().skip(1) {
            for e in walkdir::WalkDir::new(build_dir.join(from)) {
                let e = e?;
                let below = e.path().strip_prefix(build_dir.join(from));
                let below = below.unwrap_or(Path::new(""));
                let there = |first: &&Path| {
                    let path = build_dir.join(first);
                    // Joining nothing would end a file's path in a slash.
                    let path = match below.as_os_str().is_empty() {
                        true => path,
                        false => path.join(below),
                    };
                    path.metadata().ok()?.modified().ok()
                };
                if !e.file_type().is_file() {
                    continue;
                }
                let earliest = all[..i].iter().filter_map(there).min();
                if let Some(time) = earliest {
                    let time = time - std::time::Duration::from_secs(2);
                    std::fs::File::open(e.path())?.set_modified(time)?;
                    set += 1;
                }
            }
        }
    }
    Ok(set)
}

/// The directories the install copies that hold no file. `install(DIRECTORY)`
/// succeeds on one, so files lost from it are lost in silence.
pub fn empty_directories(sources: &Sources, build_dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = sources
        .dirs
        .iter()
        .filter(|d| {
            let abs = build_dir.join(d);
            abs.is_dir()
                && !walkdir::WalkDir::new(&abs)
                    .into_iter()
                    .any(|e| e.map_or(true, |e| !e.file_type().is_dir()))
        })
        .cloned()
        .collect();
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn tree(name: &str) -> PathBuf {
        let bd = std::env::temp_dir().join(format!("nn-install-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&bd);
        fs::create_dir_all(bd.join("sub/locale/fr")).unwrap();
        fs::write(
            bd.join("cmake_install.cmake"),
            format!(
                "if(NOT CMAKE_INSTALL_LOCAL_ONLY)\n  include(\"{b}/sub/cmake_install.cmake\")\nendif()\n",
                b = bd.display()
            ),
        )
        .unwrap();
        fs::write(
            bd.join("sub/cmake_install.cmake"),
            format!(
                "  file(INSTALL DESTINATION \"${{CMAKE_INSTALL_PREFIX}}/share\" TYPE FILE FILES \"{b}/sub/kcm a.desktop\")\n\
                 file(INSTALL DESTINATION \"/x\" TYPE FILE RENAME \"y\" FILES\n    \"{b}/sub/tool.1\"\n    \"{b}/a.pc\"\n    \"/src/README\"\n    )\n\
                 file(INSTALL DESTINATION \"/x\" TYPE FILE OPTIONAL FILES \"{b}/sub/maybe\")\n\
                 file(INSTALL DESTINATION \"/x\" TYPE SHARED_LIBRARY FILES \"{b}/libz.so\")\n\
                 file(INSTALL DESTINATION \"/x\" TYPE DIRECTORY FILES \"{b}/sub/locale\")\n",
                b = bd.display()
            ),
        )
        .unwrap();
        bd
    }

    #[test]
    fn one_command_naming_an_installed_file_writes_it() {
        let bd = tree("writer");
        let b = bd.display();
        let gen = format!("cd {b}/sub && /x/gen /s/a.json \"{b}/sub/kcm a.desktop\"");
        let pc = format!("cd {b} && cmake -DOUT={b}/a.pc -P /s/pc.cmake");
        // A copy that names only its source, and two links to the copy.
        let copy = format!("cd {b}/sub && cmake -E copy /s/tool.1 .");
        let link = |n: &str| format!("cd {b}/sub && cmake -E create_symlink tool.1 {n}.1");
        let others = format!("/x/gen {b}/sub/maybe {b}/libz.so");
        let cmds = [gen, pc, copy, link("a"), link("b"), others];
        let run = |held: &dyn Fn(&Path) -> bool| {
            undeclared_writers(
                cmds.iter().enumerate().map(|(i, c)| (i, c.as_str())),
                &bd,
                held,
                |_| (Vec::new(), false),
            )
        };
        assert_eq!(
            run(&|_| false),
            HashMap::from_iter([
                (0, vec![PathBuf::from("sub/kcm a.desktop")]),
                (1, vec![PathBuf::from("a.pc")]),
            ])
        );
        // An edge declares it, or configure left it.
        let got = run(&|p| p == Path::new("a.pc"));
        assert_eq!(got.keys().collect::<Vec<_>>(), [&0]);
        // A relative setting that happens to spell an installed path.
        assert!(!named_paths("cmake -DNAME=a.pc", &bd).contains(Path::new("a.pc")));
        fs::remove_dir_all(&bd).unwrap();
    }

    #[test]
    fn a_command_naming_an_installed_directory_fills_it() {
        let bd = tree("filler");
        let b = bd.display();
        let run = |cmds: &[String], writers: &[usize], left: bool| {
            let cmds = cmds.iter().enumerate().map(|(i, c)| (i, c.as_str()));
            let within = |_: &Path| (writers.to_vec(), left);
            let mut got: Vec<usize> = undeclared_writers(cmds, &bd, |_| false, within)
                .into_iter()
                .map(|(key, paths)| {
                    assert_eq!(paths, [PathBuf::from("sub/locale")]);
                    key
                })
                .collect();
            got.sort();
            got
        };
        let theme = format!("cd /s && {b}/theme.sh -t {b}/sub/locale");
        let one = [theme.clone()];
        assert_eq!(run(&one, &[], false), [0]);
        assert_eq!(run(&one, &[0], true), [0]);
        // It only reads what configure or another step put there.
        assert!(run(&one, &[], true).is_empty());
        assert!(run(&one, &[7], false).is_empty());
        let two = [theme.clone(), theme];
        assert_eq!(run(&two, &[1], false), [1]);
        assert!(run(&two, &[0, 1], false).is_empty());
        assert!(run(&two, &[], false).is_empty());
        let script = format!(
            "file(INSTALL DESTINATION \"/x\" TYPE DIRECTORY FILES \"{b}/sub\" \"{b}/sub/locale\")\n"
        );
        fs::write(bd.join("cmake_install.cmake"), script).unwrap();
        let both = format!("/x/gen {b}/sub/locale {b}/sub");
        let within = |_: &Path| (Vec::new(), false);
        let got = undeclared_writers([(0, both.as_str())].into_iter(), &bd, |_| false, within);
        assert_eq!(got[&0], [PathBuf::from("sub")]);
        // The step can leave it out.
        let script = format!(
            "file(INSTALL DESTINATION \"/x\" TYPE DIRECTORY OPTIONAL FILES \"{b}/sub/locale\")\n"
        );
        fs::write(bd.join("cmake_install.cmake"), script).unwrap();
        assert!(run(&one, &[], false).is_empty());
        assert_eq!(run(&one, &[0], false), [0]);
        // Every command can name the build directory, installed or not.
        let script = format!("file(INSTALL DESTINATION \"/x\" TYPE DIRECTORY FILES \"{b}/\")\n");
        fs::write(bd.join("cmake_install.cmake"), script).unwrap();
        assert!(run(&[format!("/x/gen {b}")], &[], false).is_empty());
        fs::remove_dir_all(&bd).unwrap();
    }

    #[test]
    fn what_is_installed_over_another_file_has_another_time() {
        let bd = std::env::temp_dir().join(format!("nn-install-over-{}", std::process::id()));
        let _ = fs::remove_dir_all(&bd);
        for dir in ["light/a", "dark/a", "third/a", "own"] {
            fs::create_dir_all(bd.join(dir)).unwrap();
            fs::write(bd.join(dir).join("i.svg"), dir).unwrap();
        }
        fs::write(bd.join("dark/only"), "").unwrap();
        for f in ["x.conf", "y.conf"] {
            fs::write(bd.join(f), "").unwrap();
        }
        let b = bd.display();
        let script = format!(
            "file(INSTALL DESTINATION \"/i/\" TYPE DIRECTORY FILES \"{b}/light/\")\n\
             file(INSTALL DESTINATION \"/i\" TYPE DIRECTORY FILES \"{b}/dark/\")\n\
             file(INSTALL DESTINATION \"/i\" TYPE DIRECTORY FILES \"{b}/third/\" \"{b}/own\")\n\
             file(INSTALL DESTINATION \"/e\" TYPE FILE FILES \"{b}/x.conf\")\n\
             file(INSTALL DESTINATION \"/e\" TYPE FILE RENAME \"x.conf\" FILES \"{b}/y.conf\")\n"
        );
        fs::write(bd.join("cmake_install.cmake"), script).unwrap();
        let time = |p: &str| fs::metadata(bd.join(p)).unwrap().modified().unwrap();
        let untouched = ["light/a/i.svg", "own/i.svg", "dark/only", "x.conf"];
        let before = untouched.map(time);
        assert_eq!(set_apart(&sources(&bd), &bd).unwrap(), 3);
        assert_eq!(untouched.map(time), before);
        let two = std::time::Duration::from_secs(2);
        assert_eq!(time("dark/a/i.svg"), time("light/a/i.svg") - two);
        assert_eq!(time("third/a/i.svg"), time("dark/a/i.svg") - two);
        assert_eq!(time("y.conf"), time("x.conf") - two);
        fs::remove_dir_all(&bd).unwrap();
    }

    #[test]
    fn an_installed_directory_without_a_file_is_reported() {
        let bd = tree("empty");
        let empty = || empty_directories(&sources(&bd), &bd);
        assert_eq!(empty(), [PathBuf::from("sub/locale")]);
        fs::write(bd.join("sub/locale/fr/a.mo"), "").unwrap();
        assert!(empty().is_empty());
        // Not a CMake build.
        fs::remove_file(bd.join("cmake_install.cmake")).unwrap();
        assert!(sources(&bd).files.is_empty());
        fs::remove_dir_all(&bd).unwrap();
    }
}
