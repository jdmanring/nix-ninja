use crate::c_include_parser::{is_lexically_normal, lexical_normalize};
use crate::last_name::under;
use crate::real_path::real_dir_kept;
use anyhow::{anyhow, Result};
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The directories a command line has its includes searched in, in the order
/// gcc searches them, which is not the order they are written in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IncludeDirs {
    /// Those of `-iquote`, `-I`, `-isystem` and `-idirafter`, in this order.
    pub dirs: Vec<PathBuf>,
    /// How many of them are of `-iquote`, where only a quoted name is
    /// searched.
    pub quoted_only: usize,
}

impl IncludeDirs {
    /// Where a name is searched, after the includer's own directory.
    pub fn searched(&self, quoted: bool) -> &[PathBuf] {
        &self.dirs[if quoted { 0 } else { self.quoted_only }..]
    }
}

/// Parse include directories from a gcc cmdline.
pub fn parse_include_dirs(cmdline: &str) -> Result<IncludeDirs> {
    Ok(include_dirs_in(&words(cmdline)?))
}

/// `parse_include_dirs` with each directory as `place` has it, which is how
/// two spellings of one are compared.
pub fn include_dirs_placed(
    cmdline: &str,
    place: impl Fn(PathBuf) -> PathBuf,
) -> Result<IncludeDirs> {
    Ok(dirs_placed(&words(cmdline)?, place))
}

/// Split the command line respecting quotes and escapes.
pub(crate) fn words(cmdline: &str) -> Result<Arc<Vec<String>>> {
    crate::words::command_words(cmdline).map_err(|e| anyhow!("Invalid command line syntax: {}", e))
}

/// `parse_include_dirs` of a command line already in words.
pub fn include_dirs_in(args: &[String]) -> IncludeDirs {
    dirs_placed(args, |dir| dir)
}

fn dirs_placed(args: &[String], place: impl Fn(PathBuf) -> PathBuf) -> IncludeDirs {
    // THE ORDER IS THE CONTRACT, not just the set. This list is the
    // scanner's search order for resolving an include to ONE file, and
    // two gcc rules bit when it diverged from the compiler's own order
    // (gcc-16's build-libiberty, 2026-08-24): -idirafter directories are
    // searched AFTER every -I directory, not at their argv position; and
    // a -I directory that also appears as -isystem/-idirafter is IGNORED
    // at its -I position and searched at the system position instead
    // (gcc docs, "If a standard system include directory ... is also
    // specified with -I, the -I option is ignored"). nixpkgs' cc-wrapper
    // produces exactly that shape - the libc include dir as an early -I
    // and again as -idirafter - so without the demotion the scanner
    // resolved glibc's OLD obstack.h where gcc itself resolves the
    // project's, declared the wrong dependency, and the task compiled
    // against a header the real build never sees.
    //
    // The kinds are searched one after the other, whatever order they are
    // written in, and a directory of the first two that is of the last two as
    // well has no place among the first: asked of gcc 16.2.0.
    const KINDS: [&str; 4] = ["-iquote", "-I", "-isystem", "-idirafter"];
    let mut of_kind: [Vec<PathBuf>; 4] = Default::default();
    let mut i = 0;

    while i < args.len() {
        let arg = &args[i];

        // Case 1: -Idir (no space)
        if arg.starts_with("-I") && arg.len() > 2 && !arg[2..].starts_with('=') {
            of_kind[1].push(place(arg[2..].into()));
        }
        // Case 2: -I dir (with space)
        else if arg == "-I" && i + 1 < args.len() {
            of_kind[1].push(place(args[i + 1].as_str().into()));
            i += 1; // Skip the next argument as we've consumed it
        }
        // Case 3: -I=dir (with equals sign)
        else if let Some(stripped) = arg.strip_prefix("-I=") {
            of_kind[1].push(place(stripped.into()));
        }
        // -iquote, -isystem, -idirafter: gcc's other include-dir flags,
        // attached or separate. -iquote is where skarnet builds put their
        // GENERATED headers (s6-linux-init: `-iquote src/include-local`
        // holding initctl.h and defaults.h), and a flag this parser does
        // not read is a directory the scanner cannot resolve through - the
        // header exists, gcc finds it, and the task never receives it
        // (eighth class, 2026-08-23).
        else if let Some((kind, rest)) = [0, 2, 3]
            .iter()
            .find_map(|&k| Some((k, arg.strip_prefix(KINDS[k])?)))
        {
            if !rest.is_empty() {
                of_kind[kind].push(place(rest.into()));
            } else if i + 1 < args.len() {
                i += 1;
                of_kind[kind].push(place(args[i].as_str().into()));
            }
        }

        i += 1;
    }

    let [mut quote, mut plain, system, after] = of_kind;
    if !(quote.is_empty() && plain.is_empty()) {
        // The few of the last two kinds, each compared as its bytes: every
        // compile asks this, of dozens of directories.
        let late: Vec<_> = system
            .iter()
            .chain(&after)
            .map(|d| where_it_is(d))
            .collect();
        if !late.is_empty() {
            let is_early = |d: &PathBuf| {
                let at = where_it_is(d);
                !late.iter().any(|l| l.as_os_str() == at.as_os_str())
            };
            quote.retain(is_early);
            plain.retain(is_early);
        }
    }
    let quoted_only = quote.len();
    let mut dirs = quote;
    for kind in [plain, system, after] {
        dirs.extend(kind);
    }
    IncludeDirs { dirs, quoted_only }
}

/// What two names of one directory have in common, as gcc compares them by
/// what is there. A store path is its own name.
fn where_it_is(dir: &Path) -> Cow<'_, Path> {
    if !under(dir, Path::new("/nix/store")) {
        if let Some(real) = real_dir_kept(dir) {
            return real;
        }
    }
    match is_lexically_normal(dir) {
        true => dir.into(),
        false => lexical_normalize(dir).into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_include_dirs(cmdline: &str) -> Result<Vec<PathBuf>> {
        super::parse_include_dirs(cmdline).map(|d| d.dirs)
    }

    /// Each answer is gcc 16.2.0's, which of `q`, `i`, `s` and `a` it takes
    /// `x.h` from.
    #[test]
    fn the_kinds_are_searched_in_gccs_order() {
        let d = std::env::temp_dir().join(format!("nn-dir-order-{}", std::process::id()));
        std::fs::create_dir_all(d.join("s")).unwrap();
        std::os::unix::fs::symlink("s", d.join("ls")).unwrap();
        let first = |flags: &str| {
            let flags = flags.replace("@", &format!("{}/", d.display()));
            let dirs = super::parse_include_dirs(&format!("gcc {flags} -c x.c")).unwrap();
            let last = |dirs: &[PathBuf]| {
                let name = dirs[0].file_name().unwrap();
                name.to_str().unwrap().to_string()
            };
            [false, true].map(|quoted| last(dirs.searched(quoted)))
        };
        for (flags, angle, quoted) in [
            ("-isystem @s -I @i", "i", "i"),
            ("-idirafter @a -isystem @s", "s", "s"),
            ("-iquote @q -isystem @s", "s", "q"),
            ("-isystem @s -iquote @q", "s", "q"),
            ("-I @s -I @i -isystem @s", "i", "i"),
            ("-I @./s -I @i -isystem @s/", "i", "i"),
            ("-I @ls -I @i -isystem @s", "i", "i"),
            ("-iquote @s -I @i -isystem @s", "i", "i"),
            ("-I @a -isystem @s -idirafter @a", "s", "s"),
            ("-isystem @a -isystem @s -idirafter @a", "a", "a"),
            ("-I @i -I @s -I @i", "i", "i"),
        ] {
            assert_eq!(first(flags), [angle, quoted], "{flags}");
        }
        std::fs::remove_dir_all(&d).unwrap();
    }

    // Helper function to convert string slices to PathBufs
    fn paths(dirs: &[&str]) -> Vec<PathBuf> {
        dirs.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn iquote_isystem_idirafter_are_include_dirs() {
        // s6-linux-init's real shape: generated headers reachable only
        // through -iquote. Attached and separate forms both count.
        assert_eq!(
            parse_include_dirs("gcc -iquote src/include-local -Isrc/include -c x.c").unwrap(),
            paths(&["src/include-local", "src/include"])
        );
        assert_eq!(
            parse_include_dirs("gcc -isystem/opt/inc -idirafter late -c x.c").unwrap(),
            paths(&["/opt/inc", "late"])
        );
    }

    #[test]
    fn idirafter_sorts_last_and_demotes_its_early_i_twin() {
        // nixpkgs cc-wrapper's real shape on gcc's own build: the libc
        // include dir appears BOTH as an early -I and as -idirafter. gcc
        // ignores the -I occurrence and searches the dir last; a scanner
        // that honors the argv position resolves the libc's obstack.h
        // where gcc resolves the project's (gcc-16 build-libiberty,
        // 2026-08-24). The parse must put the twin at the END only.
        assert_eq!(
            parse_include_dirs(
                "gcc -c -I/libc/include -B/libc/lib -idirafter /libc/include -I. -I../include x.c"
            )
            .unwrap(),
            paths(&[".", "../include", "/libc/include"])
        );
        // A plain -idirafter with no twin still sorts after every -I.
        assert_eq!(
            parse_include_dirs("gcc -idirafter late -Iearly -c x.c").unwrap(),
            paths(&["early", "late"])
        );
    }

    #[test]
    fn test_basic_cases() {
        assert_eq!(
            parse_include_dirs("g++ -Idir1 file.cpp").unwrap(),
            paths(&["dir1"])
        );
        assert_eq!(
            parse_include_dirs("g++ -I dir2 file.cpp").unwrap(),
            paths(&["dir2"])
        );
        assert_eq!(
            parse_include_dirs("g++ -I=dir3 file.cpp").unwrap(),
            paths(&["dir3"])
        );
    }

    #[test]
    fn test_multiple_includes() {
        assert_eq!(
            parse_include_dirs("g++ -Idir1 -Idir2 -I dir3 file.cpp").unwrap(),
            paths(&["dir1", "dir2", "dir3"])
        );
    }

    #[test]
    fn test_paths_with_spaces() {
        assert_eq!(
            parse_include_dirs("g++ -I\"dir with spaces\" file.cpp").unwrap(),
            paths(&["dir with spaces"])
        );
        assert_eq!(
            parse_include_dirs("g++ -I 'dir with spaces' file.cpp").unwrap(),
            paths(&["dir with spaces"])
        );
        assert_eq!(
            parse_include_dirs("g++ -I=dir\\ with\\ spaces file.cpp").unwrap(),
            paths(&["dir with spaces"])
        );
    }

    #[test]
    fn test_multiple_spaces() {
        assert_eq!(
            parse_include_dirs("g++ -I   dir4 file.cpp").unwrap(),
            paths(&["dir4"])
        );
    }

    #[test]
    fn test_mixed_with_other_options() {
        assert_eq!(
            parse_include_dirs("g++ -Wall -Wextra -O2 -Idir1 -I dir2 -I=dir3 -c file.cpp").unwrap(),
            paths(&["dir1", "dir2", "dir3"])
        );
    }

    #[test]
    fn test_absolute_paths() {
        assert_eq!(
            parse_include_dirs("g++ -I/usr/include -I /opt/include file.cpp").unwrap(),
            paths(&["/usr/include", "/opt/include"])
        );
    }

    #[test]
    fn test_relative_paths() {
        assert_eq!(
            parse_include_dirs("g++ -I../include -I ./local/include file.cpp").unwrap(),
            paths(&["../include", "./local/include"])
        );
    }

    #[test]
    fn test_paths_with_special_chars() {
        assert_eq!(
            parse_include_dirs("g++ -I/path/to/my-includes -I=/path/to/your_includes file.cpp")
                .unwrap(),
            paths(&["/path/to/my-includes", "/path/to/your_includes"])
        );
    }

    #[test]
    fn test_invalid_syntax() {
        // Test with unmatched quotes
        assert!(parse_include_dirs("g++ -I\"unclosed quote file.cpp").is_err());
    }
}
