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
struct Sources {
    /// `install(FILES)` and `install(PROGRAMS)`, the OPTIONAL ones left out:
    /// CMake skips those when they are absent.
    files: HashSet<PathBuf>,
    dirs: HashSet<PathBuf>,
}

/// Follows the `include(".../cmake_install.cmake")` of every subdirectory.
/// Empty for a build CMake did not configure.
fn sources(build_dir: &Path) -> Sources {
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
            into.extend(
                call[files + 1..]
                    .iter()
                    .filter(|p| p.starts_with('/'))
                    .filter_map(|p| in_build_dir(Path::new(p), build_dir)),
            );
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
pub fn undeclared_writers<'a, K: Copy + Eq + Hash>(
    commands: impl Iterator<Item = (K, &'a str)>,
    build_dir: &Path,
    held: impl Fn(&Path) -> bool,
) -> HashMap<K, Vec<PathBuf>> {
    let mut wanted = sources(build_dir).files;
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
        if let [key] = keys[..] {
            out.entry(key).or_default().push(path);
        }
    }
    out
}

/// The directories the install copies that hold no file. `install(DIRECTORY)`
/// succeeds on one, so files lost from it are lost in silence.
pub fn empty_directories(build_dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = sources(build_dir)
        .dirs
        .into_iter()
        .filter(|d| {
            let abs = build_dir.join(d);
            abs.is_dir()
                && !walkdir::WalkDir::new(&abs)
                    .into_iter()
                    .any(|e| e.map_or(true, |e| !e.file_type().is_dir()))
        })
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
    fn an_installed_directory_without_a_file_is_reported() {
        let bd = tree("empty");
        assert_eq!(empty_directories(&bd), [PathBuf::from("sub/locale")]);
        fs::write(bd.join("sub/locale/fr/a.mo"), "").unwrap();
        assert!(empty_directories(&bd).is_empty());
        // Not a CMake build.
        fs::remove_file(bd.join("cmake_install.cmake")).unwrap();
        assert!(sources(&bd).files.is_empty());
        fs::remove_dir_all(&bd).unwrap();
    }
}
