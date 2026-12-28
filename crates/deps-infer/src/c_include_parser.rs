use crate::gcc_include_parser::{self, IncludeDirs};
use crate::kept_scans;
use crate::last_name::{under, LastName};
use crate::real_path::{real_path, real_path_of_no_link};
use anyhow::{anyhow, Result};
use regex::Regex;
use rustc_hash::FxHashMap as HashMap;
use std::borrow::{Borrow, Cow};
use std::hash::Hash;

use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, RwLock};

pub fn retrieve_c_includes(
    cmdline: &str,
    files: impl IntoIterator<Item = impl AsRef<Path>>,
    virtual_paths: Option<&dyn Files>,
) -> Result<Vec<PathBuf>> {
    let scan = retrieve_c_includes_checked(cmdline, files, virtual_paths)?;
    Ok(scan.includes.iter().map(|p| p.to_path_buf()).collect())
}

/// What one walk of a translation unit's include graph found.
///
/// `dotdot_dirs` is not a list of inputs and must not be treated as one: it
/// names directories the compiler WALKS THROUGH to reach an input, which a
/// sandbox materializing only declared files does not otherwise have.
pub struct Scan {
    pub includes: Vec<&'static Path>,
    /// The answer of `seed_dotdot_dirs` for the files the walk began at.
    pub dotdot_dirs: Vec<PathBuf>,
    /// The scan knows it could not expand something, so its answer is a
    /// lower bound rather than the set.
    pub incomplete: bool,
    /// Macros that `#include MACRO` lines are taken for dead by. No file of the
    /// walk defines MACRO as anything an include could name, and the line stands
    /// in a branch compiled only where MACRO is defined (NSPR's prtypes.h), or
    /// where another macro is that no file defines at all: qemu's osdep.h has
    /// `#include CONFIG_TARGET` under `#ifdef COMPILING_PER_TARGET`. Each sent
    /// every compile that reached the header to the preprocessor.
    pub dead_uses: Vec<String>,
    /// Macros that `#include MACRO` lines were resolved through, each with a
    /// value: every definition the compile can see is a quoted path, in a
    /// file of the walk or on the command line, and the walk declared the
    /// file each value names. A macro also defined as anything else an
    /// include could name (`<a.h>`, another macro), or named by a flag the
    /// walk does not read, is not listed, though the walk used its quoted
    /// values all the same.
    pub path_uses: Vec<(String, String)>,
    /// Each file the walk read, as the walk came to it, with what it read
    /// there: a caller that goes over the same files again has their
    /// directives without asking the filesystem whether each has changed
    /// since the walk, a moment ago, asked.
    pub scans: Vec<(&'static Path, Parse)>,
    /// Which of `includes` the build makes, by their places there in order,
    /// each with where it is read from.
    pub made: Vec<(usize, PathBuf)>,
    /// How many of `includes` are the files the walk began at. They lead it.
    pub seeds: usize,
    /// Whether an include directory of the command may be spelled with a `..`
    /// that a path from the root would keep.
    pub dirs_climb: bool,
}

impl Scan {
    /// Whether each of `includes` has its place in `scans`. One that is not
    /// written yet, or is the same file by another name, has none.
    pub fn read_all(&self) -> bool {
        self.scans.len() == self.includes.len()
    }
}

/// The flags the compiler wrapper adds to every compile. Read once: the
/// wrapper's variables do not change while a build is driven, and each reading
/// copies the whole environment.
pub fn wrapper_flags() -> &'static str {
    static FLAGS: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    FLAGS.get_or_init(|| {
        std::env::vars_os()
            .filter(|(k, _)| is_wrapper_flag_variable(&k.to_string_lossy()))
            .map(|(_, v)| v.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join(" ")
    })
}

/// Whether the compiler wrapper reads compile flags from this variable.
pub fn is_wrapper_flag_variable(name: &str) -> bool {
    name.starts_with("NIX_CFLAGS_COMPILE")
}

/// The same walk, plus whether the scan KNOWS it is incomplete.
///
/// The bool is true when some translation unit carries an `#include` this
/// parser cannot resolve - a function-like macro call, a concatenation - or
/// a plain macro use that no file in the walk ever defined. The caller is
/// expected to fall back to the preprocessor for that TU. Returning it
/// separately keeps the fast path fast: nothing extra runs for the
/// overwhelming majority of translation units, where the scan is exact.
pub fn retrieve_c_includes_checked(
    cmdline: &str,
    files: impl IntoIterator<Item = impl AsRef<Path>>,
    virtual_paths: Option<&dyn Files>,
) -> Result<Scan> {
    retrieve_c_includes_in(cmdline, &[], files, virtual_paths.map(Made::from))
}

/// `retrieve_c_includes_checked` for a caller that says where the build is, and
/// what the compiler's wrapper adds after the command's own words.
pub fn retrieve_c_includes_in(
    cmdline: &str,
    added: &[String],
    files: impl IntoIterator<Item = impl AsRef<Path>>,
    virtual_paths: Option<Made>,
) -> Result<Scan> {
    // Split once: every question below is about the same words.
    let words = gcc_include_parser::words(cmdline)?;
    let words = || words.iter().chain(added);
    let includes = gcc_include_parser::include_dirs_in(words());
    let defines = cmdline_path_defines(words());
    let mut scan = bfs_parse_includes_with_defines(files, &includes, virtual_paths, defines)?;
    // A name the walk took for undefined may still be defined where it does
    // not look: in flags the compiler wrapper adds, in a response file, or in
    // a forced header that is not there yet and so was not among `files`.
    // Asked of whole words: qemu passes `-Wno-missing-include-dirs`.
    let reads_unseen = || {
        words().flat_map(|w| w.split(',')).any(|w| {
            ["@", "-include", "-imacros"]
                .iter()
                .any(|f| w.starts_with(f))
        })
    };
    let in_wrapper_flags = |name: &str| wrapper_flags().contains(name);
    if scan
        .dead_uses
        .iter()
        .any(|name| cmdline.contains(name.as_str()) || in_wrapper_flags(name))
        || (!scan.dead_uses.is_empty() && reads_unseen())
    {
        scan.incomplete = true;
    }
    // A word of the command line that holds the name anywhere but in
    // `-DNAME="path"` (`-DNAME=<a.h>`, a bare body, `-UNAME`, a longer name)
    // may give it a value the walk did not read.
    let quoted_on_cmdline = |name: &str| {
        words().filter(|w| w.contains(name)).all(|w| {
            w.strip_prefix("-D")
                .and_then(|d| d.strip_prefix(name))
                .and_then(|v| v.strip_prefix("=\""))
                .and_then(|v| v.strip_suffix('"'))
                .is_some_and(|v| !v.is_empty() && !v.contains('"'))
        })
    };
    if !scan.path_uses.is_empty() {
        let unseen = reads_unseen();
        scan.path_uses
            .retain(|(name, _)| !unseen && quoted_on_cmdline(name) && !in_wrapper_flags(name));
    }
    Ok(scan)
}

/// Object-like macros the COMMAND LINE defines to a string literal.
///
/// A GENERATED HEADER NAMED ONLY BY A `-D` VALUE IS UNREACHABLE BY ANY READ
/// OF THE SOURCES, and the preprocessor fallback cannot save it. qemu 10.x
/// compiles every emulator TU with `-DCONFIG_TARGET="i386-softmmu-config-target.h"`
/// and the source says `#include CONFIG_TARGET`; the file name exists as a
/// macro value and appears as a literal in no file. The walk records the use
/// and finds no define, so it reports itself incomplete, and the fallback
/// preprocesses the TU on the OUTER tree, where the generating edge has not
/// run yet: gcc prints `<command-line>: fatal error: ...: No such file or
/// directory`, the driver keeps the scan's answer by design, and the task
/// dies on the same sentence in a sandbox that holds no such file.
///
/// The command line is the third place a path-shaped define can live, next
/// to the same-file and cross-file forms this walk already resolves, and it
/// is handed to the walk exactly as those are: as a define whose uses resolve
/// through the includer's directory and the include dirs, against the virtual
/// map, so a not-yet-written header is DECLARED rather than read. Both
/// spellings the shell hands gcc are accepted, `-DX="a.h"` after shell
/// quoting and `-D X=...` split across two arguments; a define whose body is
/// not one quoted literal is not path shaped and is left to the preprocessor.
fn cmdline_path_defines<'a>(args: impl IntoIterator<Item = &'a String>) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut args = args.into_iter();
    while let Some(a) = args.next() {
        let body: Option<&str> = if let Some(rest) = a.strip_prefix("-D") {
            if rest.is_empty() {
                args.next().map(|s| s.as_str())
            } else {
                Some(rest)
            }
        } else {
            None
        };
        let Some(body) = body else { continue };
        let Some((name, val)) = body.split_once('=') else {
            continue;
        };
        if name.is_empty()
            || name.contains('(')
            || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            continue;
        }
        // THE SHELL SPLIT ALREADY ATE THE QUOTES. `-DX="a.h"` reaches gcc
        // as the single argument `X=a.h`, and that is what shell_words hands
        // back too, so the body of a string-literal define is bare here. A
        // body that still opens and closes with a quote came through an
        // escaped spelling (`\"a.h\"` in a build.ninja) and is unwrapped
        // the same way. What makes it path shaped is that gcc will
        // stringify it as one literal; a body carrying whitespace, a
        // remaining quote, or nothing at all is not one and is left to the
        // preprocessor.
        let val = val.trim();
        let val = val
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .unwrap_or(val);
        if val.is_empty() || val.contains(char::is_whitespace) || val.contains('"') {
            continue;
        }
        out.push((name.to_string(), val.to_string()));
    }
    out
}

/// Recursively collect all dependencies using BFS. The tests call this
/// form; production always arrives with the command line's defines.
#[cfg(test)]
fn bfs_parse_includes(
    files: Vec<PathBuf>,
    include_dirs: &[PathBuf],
    virtual_paths: Option<&dyn Files>,
) -> Result<Scan> {
    let virtual_paths = virtual_paths.map(Made::from);
    let include_dirs = IncludeDirs {
        dirs: include_dirs.to_vec(),
        quoted_only: 0,
    };
    bfs_parse_includes_with_defines(files, &include_dirs, virtual_paths, Vec::new())
}

fn bfs_parse_includes_with_defines(
    files: impl IntoIterator<Item = impl AsRef<Path>>,
    include_dirs: &IncludeDirs,
    virtual_paths: Option<Made>,
    cmdline_defines: Vec<(String, String)>,
) -> Result<Scan> {
    // Set by any file carrying a directive this parser cannot expand.
    let mut incomplete = false;
    let known = Dirs::of(&include_dirs.dirs, include_dirs.quoted_only);
    let include_dirs = &*include_dirs.dirs;
    let mut seen = Seen::begin();
    let mut dotdot_dirs: Vec<PathBuf> = Vec::new();
    // Every file come to, in order; those from `batch` on wait to be read.
    let mut result: Vec<&'static Reached> = Vec::new();
    let mut batch: Vec<&'static Reached> = Vec::new();
    let mut next: Vec<&'static Reached> = Vec::new();
    // CROSS-FILE COMPUTED INCLUDES. Defines accumulate over the whole walk
    // and uses wait until their macro appears - preprocessing order is not
    // modeled, which can only OVER-declare (harmless: an extra input), never
    // under-declare relative to the old behavior of dropping the use.
    // Name -> every value seen this TU, because a use resolves against
    // ALL of them (guarded defaults vs root overrides; over-declaration is
    // the safe direction). Uses are kept for the whole walk so a value
    // arriving after the use still resolves; `resolved` dedups the pairs.
    let mut tu_defines: rustc_hash::FxHashMap<&str, Vec<&str>> = Default::default();
    // The command line's defines are in force before any file is read, so
    // they seed the map; a same-name define in a file is a second candidate
    // and both are declared, the walk's usual over-declaring polarity.
    for (k, v) in &cmdline_defines {
        let vals = tu_defines.entry(k).or_default();
        if !vals.contains(&v.as_str()) {
            vals.push(v);
        }
    }
    let mut pending_uses: Vec<(&'static Path, &'static str)> = Vec::new();
    let mut macro_aliases: Vec<&'static (String, String)> = Vec::new();
    // Each file's scan, and how many of them `tu_defines` has the defines of:
    // none until a file uses a macro, which few walks meet.
    let mut scans: Vec<(&'static Path, Parse)> = Vec::new();
    let mut defined = 0;
    let mut resolved: rustc_hash::FxHashSet<(&Path, &str, &str)> = Default::default();
    let virtual_paths = virtual_paths.map(VirtualPaths::new);
    let virtual_paths = virtual_paths.as_ref();

    for file in files {
        let file = reached(file.as_ref());
        if seen.first(file.id) {
            batch.push(file);
            result.push(file);
        }
    }

    // The first batch is the files the walk was given.
    let given = result.len();
    let mut seeds = true;

    // Level by level until one is empty.
    while !batch.is_empty() {
        // Every file of a level is looked for before the first one that could
        // not be read is reported: a later file that is not there wins.
        let mut failed = None;
        for &file in &batch {
            // The canonical path is where the CONTENT is read (a virtual or
            // symlinked file resolves to its real bytes); the path AS QUEUED
            // is where the compiler stands when it resolves the file's quoted
            // includes, so resolution must run from the spelled parent. nspr,
            // 2026-08-23: canonicalizing before the scan collapsed
            // dist/include/nspr/prtypes.h (a symlink) to its source location,
            // so its "obsolete/protypes.h" was declared only at the source
            // spelling and the sandbox compile died at the dist one.
            let read = file
                .content(virtual_paths)
                .map_err(|e| anyhow!("{:?}", e))?
                .ok_or_else(|| {
                    anyhow!("Required file not found {}", file.path.to_string_lossy())
                })?;
            if failed.is_some() {
                continue;
            }
            // Most units are read for one compile, and what they resolve to is
            // not worth keeping; a header is reached by many. A generated one
            // is an input of each compile that waits for it, and is kept from
            // the second walk on: the 705 compiles of qemu-img resolved 37,133
            // units.
            let keep = !(seeds && file.unit)
                || (file.given).swap(true, std::sync::atomic::Ordering::Relaxed);
            let source =
                match resolve_includes(read, file, include_dirs, &known, virtual_paths, keep) {
                    Ok(source) => source,
                    Err(e) => {
                        failed = Some(e);
                        continue;
                    }
                };
            // A generated seed is read here from its built copy, which
            // `seed_dotdot_dirs` does not open: the driver asks for that
            // one's climbs apart, and adds only what no input supplies.
            if seeds
                && !source.dotdot_dirs.is_empty()
                && !(is_declared_virtual(&file.path, virtual_paths.map(|v| v.made))
                    && meta(&file.path).is_none())
            {
                for dir in source.dotdot_dirs.iter() {
                    if !dotdot_dirs.contains(dir) {
                        dotdot_dirs.push(dir.clone());
                    }
                }
            }
            for &(id, include) in source.includes.iter() {
                if seen.first(id) {
                    next.push(include);
                    result.push(include);
                }
            }
            // A preprocessed Fortran source needs the file its line markers
            // name, which no include directive mentions.
            for origin in fortran_pp_origins(&read.path, file) {
                let origin = reached(&origin);
                if seen.first(origin.id) {
                    next.push(origin);
                    result.push(origin);
                }
            }
            let Some(scan) = source.scan else { continue };
            if !source.plain {
                incomplete |= !scan.computed_unresolvable.is_empty();
                macro_aliases.extend(scan.macro_aliases.iter());
                if let Some(dir) = file.path.parent() {
                    pending_uses.extend(scan.macro_uses.iter().map(|u| (dir, u.as_str())));
                }
            }
            scans.push((&file.path, scan));
        }
        if let Some(e) = failed {
            return Err(e);
        }

        seeds = false;
        batch.clear();
        std::mem::swap(&mut batch, &mut next);
        if pending_uses.is_empty() && macro_aliases.is_empty() {
            continue;
        }

        for (_, scan) in &scans[defined..] {
            for (k, v) in &scan.path_defines {
                let vals = tu_defines.entry(k).or_default();
                if !vals.contains(&v.as_str()) {
                    vals.push(v);
                }
            }
        }
        defined = scans.len();

        // One level a batch: a longer chain left at the end is incomplete.
        for (name, of) in &macro_aliases {
            for v in tu_defines.get(of.as_str()).cloned().unwrap_or_default() {
                let vals = tu_defines.entry(name).or_default();
                if !vals.contains(&v) {
                    vals.push(v);
                }
            }
        }

        // Resolve any use whose macro is now defined, exactly as a quoted
        // directive from its includer: includer dir first, include dirs
        // after. Unresolved uses stay pending for a later batch's defines;
        // one never defined stays undeclared, and the task then fails
        // loudly, which is the old behavior.
        for &(dir, name) in pending_uses.iter() {
            let Some(vals) = tu_defines.get(name) else {
                continue;
            };
            for &val in vals {
                let key = (dir, name, val);
                if resolved.contains(&key) {
                    continue;
                }
                let tail = Path::new(val);
                // The spelled declaration must join the HEAD THAT RESOLVED,
                // not the use's includer dir: libpng's mips_init.c names
                // "contrib/mips-msa/linux.c", which resolves through -I.
                // (the build root), and joining the includer dir instead
                // fabricated mips/contrib/... - a path that exists nowhere
                // and hard-failed the upload (2026-08-23).
                let map = virtual_paths.and_then(|v| v.for_tail(tail));
                let hit = try_resolve(dir, tail, map).map(|p| (dir, p)).or_else(|| {
                    resolve_first(include_dirs, &known, tail, map).map(|(i, p)| (i.as_path(), p))
                });
                if let Some((head, p)) = hit {
                    resolved.insert(key);
                    let spelled = without_climbs(&head.join(tail), &p);
                    if spelled != p && spelled.is_relative() {
                        let spelled = reached(&spelled);
                        if seen.first(spelled.id) {
                            result.push(spelled);
                        }
                    }
                    let p = reached(&p);
                    if seen.first(p.id) {
                        batch.push(p);
                        result.push(p);
                    }
                }
            }
        }
    }

    // A use whose macro no file ever defined is the OTHER way the scan can
    // be wrong, and it had the same silent ending: the loop above simply
    // skips it. It is the same verdict - this walk cannot say what that
    // directive names - so it takes the same fallback, unless the directive
    // is one the compiler cannot reach (`Scan::dead_uses`).
    let holds = |defines: fn(&ScanResult) -> &[u64], name: &str| {
        let hash = name_hash(name);
        scans
            .iter()
            .any(|(_, s)| defines(s).binary_search(&hash).is_ok())
    };
    let mut dead_uses: Vec<String> = Vec::new();
    let mut path_uses: Vec<(String, String)> = Vec::new();
    for (_, name) in pending_uses {
        if let Some(vals) = tu_defines.get(name) {
            if !path_uses.iter().any(|(n, _)| *n == name) && !holds(|s| &s.other_defines, name) {
                path_uses.extend(vals.iter().map(|v| (name.to_string(), v.to_string())));
            }
            continue;
        }
        if dead_uses.iter().any(|n| n == name) {
            continue;
        }
        // Each place the include stands in outside a branch of its own macro,
        // by the macros its branches need, and one undefined macro for each.
        let mut places: Vec<&[String]> = Vec::new();
        for (of, needed) in scans.iter().flat_map(|(_, s)| &s.live_uses) {
            if of == name && !places.contains(&needed.as_slice()) {
                places.push(needed);
            }
        }
        let undefined: Option<Vec<String>> = places
            .iter()
            .map(|needed| {
                needed
                    .iter()
                    .find(|m| !may_be_predefined(m) && !holds(|s| &s.all_defines, m))
                    .cloned()
            })
            .collect();
        match undefined.filter(|_| !holds(|s| &s.other_defines, name)) {
            Some(needed) => {
                dead_uses.push(name.to_string());
                dead_uses.extend(needed);
            }
            None => incomplete = true,
        }
    }

    let made = virtual_paths.map(|v| {
        let of = |(i, r): (usize, &&'static Reached)| Some((i, v.made_at(r)?.path.to_path_buf()));
        result.iter().enumerate().filter_map(of).collect()
    });
    Ok(Scan {
        includes: result.iter().map(|r| &*r.path).collect(),
        made: made.unwrap_or_default(),
        dotdot_dirs,
        incomplete,
        dead_uses,
        path_uses,
        scans,
        seeds: given,
        dirs_climb: include_dirs.iter().any(|d| {
            let mut dir = path_bytes(d);
            while let Some(rest) = dir.strip_prefix(b"../") {
                dir = rest;
            }
            dir != b".." && memchr::memmem::find(dir, b"..").is_some()
        }),
    })
}

/// A path a walk has come to, kept once for the life of the process: a walk
/// then compares, collects and returns paths without hashing or copying them.
/// A unit reaches several hundred, nearly all of them reached before.
#[derive(Debug)]
struct Reached {
    id: u32,
    path: Box<Path>,
    /// `name_id` of its last component.
    name: u32,
    /// Whether it is named as a source and not as a header.
    unit: bool,
    /// Whether a walk has been given it as such.
    given: std::sync::atomic::AtomicBool,
    /// Whether it is named as CMake names preprocessed Fortran.
    preprocessed: bool,
    /// `canonicalize_cached` without a map, once asked.
    disk: std::sync::OnceLock<Option<&'static Reached>>,
    /// Where the map last asked reads it from, with that map's
    /// `VirtualPaths::group_of` its name. One compile's map mostly answers as
    /// the one before.
    made: std::sync::Mutex<(u64, Option<&'static Reached>)>,
}

static REACHED: LazyLock<RwLock<rustc_hash::FxHashMap<&'static [u8], &'static Reached>>> =
    LazyLock::new(Default::default);

fn is_unit(path: &Path) -> bool {
    path.last_ext()
        .and_then(|e| e.to_str())
        .is_some_and(|e| ["c", "cc", "cpp", "cxx", "C", "m", "mm", "S", "s"].contains(&e))
}

fn reached(path: &Path) -> &'static Reached {
    if let Some(known) = REACHED.read().unwrap().get(path_bytes(path)) {
        return known;
    }
    let name = name_id(path);
    let unit = is_unit(path);
    let mut all = REACHED.write().unwrap();
    if let Some(known) = all.get(path_bytes(path)) {
        return known;
    }
    let new: &'static Reached = Box::leak(Box::new(Reached {
        id: u32::try_from(all.len()).expect("fewer than 2^32 paths"),
        path: path.into(),
        name,
        unit,
        given: Default::default(),
        preprocessed: path
            .last_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.contains("-pp.")),
        disk: Default::default(),
        made: Default::default(),
    }));
    all.insert(path_bytes(&new.path), new);
    new
}

impl Reached {
    /// What `canonicalize_cached` answers for the path under the map.
    fn content(
        &'static self,
        virtual_paths: Option<&VirtualPaths>,
    ) -> Result<Option<&'static Reached>, std::io::Error> {
        if let Some(v) = virtual_paths {
            if let Some(made) = v.made_at(self) {
                return Ok(virtual_hit(&made.path).then_some(made));
            }
            let map = v.for_name(self.name);
            if let Some(answer) = map.and_then(|map| normalized_answer(&self.path, map)) {
                return Ok(answer.map(|p| reached(&p)));
            }
        }
        if let Some(known) = self.disk.get() {
            return Ok(*known);
        }
        // Mostly it leads to itself.
        let disk = probe_disk(&self.path)?.map(|p| match same_text(&p, &self.path) {
            true => self,
            false => reached(&p),
        });
        Ok(*self.disk.get_or_init(|| disk))
    }
}

/// The names paths end in, each with a number from 1.
static NAMES: LazyLock<RwLock<rustc_hash::FxHashMap<Box<[u8]>, u32>>> =
    LazyLock::new(Default::default);

/// The number of the path's last component, 0 for a path that ends in none.
pub fn name_id(path: &Path) -> u32 {
    let Some(name) = path.last_name().map(|n| n.as_encoded_bytes()) else {
        return 0;
    };
    if let Some(id) = NAMES.read().unwrap().get(name) {
        return *id;
    }
    let mut names = NAMES.write().unwrap();
    let next = u32::try_from(names.len() + 1).expect("fewer than 2^32 names");
    *names.entry(name.into()).or_insert(next)
}

/// Which paths one walk has come to: a mark for each `Reached::id`, kept by
/// the thread from walk to walk, with a new mark for each.
struct Seen {
    mark: u32,
    marks: Vec<u32>,
}

thread_local! {
    static SEEN: std::cell::Cell<Option<(u32, Vec<u32>)>> = const { std::cell::Cell::new(None) };
}

impl Seen {
    fn begin() -> Seen {
        let (mark, mut marks) = SEEN.take().unwrap_or_default();
        let mark = mark.checked_add(1).unwrap_or_else(|| {
            marks.clear();
            1
        });
        Seen { mark, marks }
    }

    /// Whether the walk had not come to the path of this id.
    fn first(&mut self, id: u32) -> bool {
        let at = id as usize;
        if at >= self.marks.len() {
            self.marks.resize((at + 1).next_power_of_two(), 0);
        }
        std::mem::replace(&mut self.marks[at], self.mark) != self.mark
    }
}

impl Drop for Seen {
    fn drop(&mut self) {
        SEEN.set(Some((self.mark, std::mem::take(&mut self.marks))));
    }
}

#[derive(Debug)]
pub struct SourceWithIncludes {
    pub path: PathBuf,
    pub includes: Vec<PathBuf>,
    /// Directories a `..` SPELLING has to walk through, which is not the
    /// same question as which files are inputs. See `dotdot_prefixes`.
    pub dotdot_dirs: Arc<[PathBuf]>,
    /// None for a generated file that is not written yet.
    pub scan: Option<Parse>,
}

// Upstream PR 56 (obsidiansystems, open since 2026-07-23, no maintainer
// comment as of 2026-08-20). Adopted here rather than reinvented: a directive
// that pulls a file into the translation unit is a build INPUT, and one this
// driver did not infer is a missing input - the same failure shape as the
// eight input classes this fork already fixes, arriving through a directive
// nobody has hit yet. Cheaper to carry the upstream spelling now than to
// rediscover it as a ninth class from a resolved-derivation error.
// `#import` is Objective-C's include-once spelling (also a deprecated GCC
// extension in C); it pulls in a file exactly as `#include` does.
static INCLUDE_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r##"^\s*#\s*(include_next|include|embed|import)(?:\s|/\*.*?\*/)*(["<])([^">]*)[">]"##,
    )
    .unwrap()
});

/// What `INCLUDE_REGEX` matches in `line`: whether it is `#include_next`,
/// whether the name is quoted, and the name. Compiling the expression took a
/// sixth of the instructions of a process that builds one compile, so it is
/// left to the line only it can answer: one with a comment that has to run on
/// past its first end.
fn include_directive(line: &str) -> Option<(bool, bool, &str)> {
    let rest = line.trim_start().strip_prefix('#')?.trim_start();
    let next = rest.starts_with("include_next");
    let mut rest = ["include_next", "include", "embed", "import"]
        .iter()
        .find_map(|word| rest.strip_prefix(word))?
        .trim_start();
    let mut comment = false;
    while let Some((_, after)) = rest.strip_prefix("/*").and_then(|c| c.split_once("*/")) {
        comment = true;
        rest = after.trim_start();
    }
    let name = rest.strip_prefix(['"', '<']);
    match name.and_then(|name| Some(&name[..name.find(['"', '>'])?])) {
        Some(name) if !comment => Some((next, rest.starts_with('"'), name)),
        None if !comment => None,
        _ => {
            let c = INCLUDE_REGEX.captures(line)?;
            let quoted = &c[2] == "\"";
            Some((next, quoted, c.get(3)?.as_str()))
        }
    }
}

/// nasm/yasm spell an include `%include "name"` - always quoted, with any of
/// nasm's three quote characters, and resolved through the includer's
/// directory and then -I dirs, same as a quoted C include. The C regex is anchored on `#`, so .asm sources scanned as
/// zero includes and their x86inc.asm-style helpers were never uploaded:
/// libvmaf's cpuid.asm died `unable to open include file` with the file
/// sitting in the source tree (tenth class, 2026-08-23).
fn nasm_include(line: &str) -> Option<&str> {
    const QUOTES: [char; 3] = ['"', '\'', '`'];
    let rest = line.trim_start().strip_prefix('%')?.trim_start();
    let rest = rest.strip_prefix("include")?;
    let name = rest.trim_start().strip_prefix(QUOTES)?;
    (rest.starts_with(char::is_whitespace)).then_some(&name[..name.find(QUOTES)?])
}

/// One `#include`/`#embed` directive as written, before resolution.
/// `quoted` is true for `"name"`, false for `<name>`. `next` is
/// `#include_next`, whose search goes on after the directory its own file was
/// found in.
#[derive(Clone, Debug, PartialEq)]
pub struct Directive {
    pub quoted: bool,
    pub next: bool,
    pub name: PathBuf,
}

// The DIRECTIVES of a file depend on its CONTENT alone; resolving them to
// paths depends on the include-dir set, which differs per translation unit.
// Splitting the two is clang-scan-deps' "minimized source" idea: the scan is
// cached content-keyed and shared across every TU, and only the cheap
// resolution re-runs per TU.
//
// Why it is worth having here: the BFS `visited` set is PER CALL, so a header
// included by N translation units was opened, read line by line and regex
// matched N times. On this graph N reaches the thousands for the common Qt
// and Chromium headers, and `discover` measured 3612 s of a 5199 s dyn phase.
//
// Validated by (mtime, size) so an edited header is re-scanned. Generated
// headers are written once by a task and then read, so they validate
// correctly rather than being pinned to a pre-generation read.
//
// DEFER(a person edits sources under a running driver): key on a content
// hash instead. A same-SIZE edit landing inside the filesystem's mtime
// granularity is invisible to this key, and the stale entry then pins a
// dependency set the file no longer has - silent, and in the direction that
// stops tracking a header rather than over-tracking one. It costs nothing
// for the build-from-a-store-checkout case this runs in, where sources do
// not change under the driver; it is exactly the case a developer editing
// in place would hit. The hash is one read per unique header, which a miss
// already pays, so the upgrade is cheap whenever that consumer appears.
// Raised by the specification session, addendum 730.
/// One file's scan: its include/embed directives, plus the raw material for
/// CROSS-FILE computed includes. `path_defines` are object-like macros whose
/// whole body is one string literal (path-shaped by construction);
/// `macro_uses` are `#include MACRO` tokens with no same-file define. The
/// same-file case resolves inside the scan (fftw); the cross-file case can
/// only resolve at the translation-unit walk, which sees every file's
/// defines (lzo: lzo1b_c.ch includes LZO_SEARCH_MATCH_INCLUDE_FILE, defined
/// in a config header two files away, 2026-08-23).
#[derive(Debug)]
pub struct ScanResult {
    pub directives: Vec<Directive>,
    /// `name_id` of each directive's name, in their order.
    names: Box<[u32]>,
    /// Whether the text holds a word that has the assembler read a file. Asked
    /// of a source, whose compile is then looked at, and not of a header.
    pub assembler_files: Option<bool>,
    /// Whether a name among `directives` holds `..`.
    pub climbs: bool,
    /// Each object-like macro whose whole value is one quoted or angled name:
    /// the macro, the name, and whether it is angled. In file order.
    pub arms: Vec<(String, String, bool)>,
    pub path_defines: Vec<(String, String)>,
    pub macro_uses: Vec<String>,
    /// The `macro_uses` this file defines as another macro, with that macro.
    pub macro_aliases: Vec<(String, String)>,
    /// The `macro_uses` that do not stand in a branch compiled only where the
    /// same macro is defined, each with the macros its branches do need.
    pub live_uses: Vec<(String, Vec<String>)>,
    /// `name_hash` of each macro defined to something an include could name
    /// that `path_defines` does not hold (`<a.h>`, another macro), sorted. A
    /// hash and not the name: a generated header defines tens of thousands.
    pub other_defines: Arc<[u64]>,
    /// `name_hash` of every macro defined, sorted.
    pub all_defines: Arc<[u64]>,
    /// `#include` tokens this parser can NEVER resolve: function-like macro
    /// calls and concatenations, which need real macro expansion. Recorded
    /// rather than dropped, because a scan that cannot say it is incomplete
    /// is indistinguishable from one that found everything, and the caller
    /// then declares an input set it has no reason to trust. cmake's kwsys
    /// is the measured case: `#include KWSYS_HEADER(Directory.hxx)` with
    /// `-DKWSYS_NAMESPACE=cmsys`, resolvable only by the preprocessor.
    pub computed_unresolvable: Vec<String>,
}

impl ScanResult {
    /// The scan of a header that holds these `directives` and nothing else.
    pub(crate) fn of(directives: Vec<Directive>) -> Self {
        ScanResult {
            names: directives.iter().map(|d| name_id(&d.name)).collect(),
            climbs: directives.iter().any(|d| holds_dotdot(&d.name)),
            directives,
            assembler_files: None,
            arms: Vec::new(),
            path_defines: Vec::new(),
            macro_uses: Vec::new(),
            macro_aliases: Vec::new(),
            live_uses: Vec::new(),
            other_defines: Default::default(),
            all_defines: Default::default(),
            computed_unresolvable: Vec::new(),
        }
    }

    /// Whether an include in it, or a macro it defines, has a name that ends in
    /// one of `names`, each a `name_id`.
    pub fn names_one_of(&self, names: &[u32]) -> bool {
        let values = self.path_defines.iter().map(|(_, value)| value);
        let mut values = values.chain(self.arms.iter().map(|(_, value, _)| value));
        self.names.iter().any(|name| names.contains(name))
            || values.any(|value| names.contains(&name_id(Path::new(value))))
    }
}

/// A file's parse, for the life of the process. Nearly all are kept that long
/// by the memo below in any case, and walks on every thread hand the same few
/// hundred on: a count of its holders would be one line of memory all write.
pub type Parse = &'static Arc<ScanResult>;

type DirectiveCache = Arc<RwLock<rustc_hash::FxHashMap<PathKey, (u64, u128, Parse)>>>;
static DIRECTIVE_CACHE: LazyLock<DirectiveCache> = LazyLock::new(Default::default);

pub static SCAN_HITS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static SCAN_MISSES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Headers whose scan an earlier driver of the build had left (`kept_scans`).
pub static SCAN_KEPT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// (hits, misses) for the shared directive scan cache.
pub fn scan_stats() -> (u64, u64) {
    use std::sync::atomic::Ordering::Relaxed;
    (SCAN_HITS.load(Relaxed), SCAN_MISSES.load(Relaxed))
}

/// What the scanner asks of a path's metadata: directory, length, mtime.
/// Public for `crates/nix-ninja/tests/store_meta_memo.rs` only.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Meta {
    pub is_dir: bool,
    pub len: u64,
    /// Nanoseconds since 1970, or nothing for a time before it or one the
    /// filesystem does not give: the file is there all the same, and a
    /// question about its kind must not read it as absent.
    pub mtime: Option<u128>,
    /// The device and the inode.
    pub file: (u64, u64),
}

/// `None` only where nothing is at `path`, links followed.
fn read_meta(path: &Path) -> Option<Meta> {
    Some(meta_of(&std::fs::metadata(path).ok()?))
}

pub fn meta_of(md: &std::fs::Metadata) -> Meta {
    use std::os::unix::fs::MetadataExt as _;
    let mtime = md
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos());
    Meta {
        is_dir: md.is_dir(),
        len: md.len(),
        mtime,
        file: (md.dev(), md.ino()),
    }
}

/// A path's bytes to what the filesystem said of it.
type Looked = rustc_hash::FxHashMap<Box<[u8]>, Option<Meta>>;

thread_local! {
    /// What the discovery running on this thread has been told about paths
    /// outside the store: `None` while none runs.
    static LOOKED: std::cell::RefCell<Option<Looked>> = const { std::cell::RefCell::new(None) };
}

/// While one lives, this thread asks about a path outside the store once and
/// repeats the answer, an absent path's included.
///
/// One compile's discovery asked about each generated header it declares
/// fourteen times (its kind as a seed, its key before each read, its kind
/// again as the answer of the virtual map), and each time the answer was
/// that it is not there yet: 1.3 of the 1.8 million questions in a drive of
/// qemu's `qemu-img` repeated one the same thread had asked. A discovery
/// writes nothing it then asks about, and what another thread places while
/// it runs was seen by some of its questions and not by others before; it
/// is now seen by all or by none.
///
/// The one made first on a thread owns the answers and drops them with
/// itself; one made while it lives changes nothing.
#[must_use]
pub struct OneLook(bool);

impl OneLook {
    pub fn begin() -> OneLook {
        LOOKED.with(|l| {
            let mut l = l.borrow_mut();
            let first = l.is_none();
            if first {
                *l = Some(Default::default());
            }
            OneLook(first)
        })
    }
}

impl Drop for OneLook {
    fn drop(&mut self) {
        if self.0 {
            LOOKED.with(|l| *l.borrow_mut() = None);
        }
    }
}

/// `read_meta`, or what it answered for `path` earlier under this thread's
/// `OneLook`.
fn looked(path: &Path) -> Option<Meta> {
    LOOKED.with(|l| {
        let mut l = l.borrow_mut();
        let Some(seen) = l.as_mut() else {
            return kept_outside(path);
        };
        if let Some(m) = seen.get(path_bytes(path)) {
            return *m;
        }
        let m = kept_outside(path);
        seen.insert(path_bytes(path).into(), m);
        m
    })
}

/// What the filesystem said of files outside the build directory, kept while
/// nothing this process runs can change one.
#[derive(Default)]
struct Outside {
    build_dir: PathBuf,
    /// Where the driver writes while steps run: the build directory and the
    /// package's own outputs.
    written: Vec<PathBuf>,
    /// By each spelling that was asked for and by the real path.
    kept: rustc_hash::FxHashMap<PathKey, Found>,
}

/// What is at a path, and its real path.
#[derive(Clone)]
struct Found {
    meta: Meta,
    real: Arc<Path>,
}

static OUTSIDE: LazyLock<RwLock<Outside>> = LazyLock::new(Default::default);

/// Which period of `outside_stands` runs, or 0 while none does.
static STANDING: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// From here on a file outside `build_dir`, the working directory, and
/// `outputs`, the package's own, is asked about once; with `None`, every time
/// again, whatever was kept.
///
/// A step runs in a sandbox, and this driver writes in three places: the build
/// directory, the package's outputs, where a step's file that belongs there is
/// copied as soon as it is built, and wherever a command it runs itself
/// writes. The caller ends the period before the first such command. A source
/// file edited while the build runs may be read as it was; the run is recorded
/// as begun before the edit, and no memo kept for a later run holds a file
/// that changed since (`resolve_cache::settled`), so the next builds it again.
pub fn outside_stands(build_dir: Option<&Path>, outputs: &[String]) {
    let outputs = outputs.iter().map(PathBuf::from);
    begin_period(
        build_dir,
        build_dir.map(Path::to_path_buf).into_iter().chain(outputs),
    );
}

/// `outside_stands`, and the build directory stands too, for a driver that
/// has one step to build and so writes there only after the last question: it
/// ends the period before it places the step's file. On the compiler route
/// the whole source tree is in the build directory, and each header was asked
/// about twenty times. What other processes of the build write meanwhile is
/// theirs to order, as it is for the compiler itself.
pub fn all_stands(build_dir: &Path, outputs: &[String]) {
    begin_period(Some(build_dir), outputs.iter().map(PathBuf::from));
    ONE_STEP.store(true, std::sync::atomic::Ordering::Relaxed);
}

static ONE_STEP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the driver has one step to build (`all_stands`). What is only kept
/// for another step to ask for is of no use to it.
pub fn is_one_step() -> bool {
    ONE_STEP.load(std::sync::atomic::Ordering::Relaxed)
}

/// Begins a period with this working directory, or with none ends the last.
fn begin_period(build_dir: Option<&Path>, written: impl Iterator<Item = PathBuf>) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static PERIODS: AtomicU64 = AtomicU64::new(0);
    let mut outside = OUTSIDE.write().unwrap();
    outside.kept.clear();
    let period = match build_dir {
        Some(b) => {
            outside.build_dir = b.to_path_buf();
            // As spelled, and where that leads.
            outside.written = written
                .flat_map(|dir| {
                    [
                        std::fs::canonicalize(&dir).ok(),
                        Some(lexical_normalize(&dir)),
                    ]
                })
                .flatten()
                .collect();
            PERIODS.fetch_add(1, Ordering::Relaxed) + 1
        }
        None => 0,
    };
    STANDING.store(period, Ordering::SeqCst);
}

/// The period that runs now, where what is read of `path` stands for the rest
/// of it: see `outside_stands`. Not where a link leads from outside to a file
/// the build makes, nor where nothing is there.
pub fn standing_for(path: &Path) -> Option<u64> {
    stands_as(path, real_path).map(|(period, _)| period)
}

/// `standing_for`, with the real path, which `real` finds.
fn stands_as(
    path: &Path,
    real: impl Fn(&Path) -> std::io::Result<PathBuf>,
) -> Option<(u64, PathBuf)> {
    let at = match path.is_absolute() {
        true => Cow::Borrowed(path),
        false => Cow::Owned(OUTSIDE.read().unwrap().build_dir.join(path)),
    };
    let period = spelled_outside(&at)?;
    let real = real(&at).ok()?;
    let stands = same_text(&real, &at) || spelled_outside(&real) == Some(period);
    stands.then_some((period, real))
}

/// Whether what the file at `path` was found to be stands for the period that
/// runs: true of every file outside that a walk read in it.
pub fn is_kept(path: &Path) -> bool {
    standing().is_some() && (OUTSIDE.read().unwrap().kept).contains_key(path_bytes(path))
}

/// The period that runs now, where `path` as it is spelled is outside the
/// places this driver writes in.
pub(crate) fn spelled_outside(path: &Path) -> Option<u64> {
    let period = standing()?;
    let outside = OUTSIDE.read().unwrap();
    if outside.written.is_empty() {
        return Some(period);
    }
    let at = match path.is_absolute() && is_lexically_normal(path) {
        true => Cow::Borrowed(path),
        false => Cow::Owned(normal_from(&outside.build_dir, path)),
    };
    let written = |dir: &PathBuf| under(&at, dir);
    (!outside.written.iter().any(written)).then_some(period)
}

/// The period that runs now, if one does.
pub fn standing() -> Option<u64> {
    Some(STANDING.load(std::sync::atomic::Ordering::SeqCst)).filter(|p| *p != 0)
}

/// Two spellings of one path are two texts.
pub(crate) fn same_text(a: &Path, b: &Path) -> bool {
    path_bytes(a) == path_bytes(b)
}

/// What the file at `path` is, by what a walk was told of it in the period
/// that runs, or else by the disk.
pub fn meta_standing(path: &Path) -> Option<Meta> {
    let kept = |found: &Found| found.meta;
    (standing().and_then(|_| was_found(path, kept))).or_else(|| read_meta(path))
}

fn was_found<T>(path: &Path, tell: impl Fn(&Found) -> T) -> Option<T> {
    OUTSIDE.read().unwrap().kept.get(path_bytes(path)).map(tell)
}

/// What is at `path` and its real path, where that was found in the period that
/// runs, which is given with it.
pub fn found_standing(path: &Path) -> Option<(u64, Meta, PathBuf)> {
    let period = standing()?;
    let outside = OUTSIDE.read().unwrap();
    let found = outside.kept.get(path_bytes(path))?;
    (standing() == Some(period)).then(|| (period, found.meta, found.real.to_path_buf()))
}

/// The real path of a file that was found in `period`, which runs.
pub(crate) fn found_real(path: &Path, period: Option<u64>) -> Option<PathBuf> {
    let outside = OUTSIDE.read().unwrap();
    let found = outside.kept.get(path_bytes(path))?;
    (standing() == period).then(|| found.real.to_path_buf())
}

fn kept_outside(path: &Path) -> Option<Meta> {
    find_outside(path).map(|(meta, _)| meta)
}

/// `kept_outside`, with the real path where it was looked for.
fn find_outside(path: &Path) -> Option<(Meta, Option<PathBuf>)> {
    if standing().is_none() {
        return Some((read_meta(path)?, None));
    }
    let kept = |found: &Found| (found.meta, Some(found.real.to_path_buf()));
    if let Some(found) = was_found(path, kept) {
        return Some(found);
    }
    let began = standing();
    // One question says both what is there and that it is no link.
    let md = std::fs::symlink_metadata(path).ok()?;
    let (m, stands) = match md.is_symlink() {
        true => (read_meta(path)?, stands_as(path, real_path)),
        false => (meta_of(&md), stands_as(path, real_path_of_no_link)),
    };
    if let Some((period, real)) = stands {
        let mut outside = OUTSIDE.write().unwrap();
        // One that ended while the file was read keeps nothing.
        if standing() == Some(period) && began == Some(period) {
            // Asked for by its own name too: a walk reads each file by it.
            let found = Found {
                meta: m,
                real: Arc::from(real.as_path()),
            };
            if !same_text(&real, path) {
                let spelled = PathKey(Arc::from(path));
                outside.kept.insert(spelled, found.clone());
            }
            outside.kept.insert(PathKey(found.real.clone()), found);
        }
        return Some((m, Some(real)));
    }
    Some((m, None))
}

const STORE_PREFIX: &str = "/nix/store/";

/// The metadata kept for one store, with the directories under it that can
/// still change. The list belongs to the memo, so no answer kept under one
/// list can be read back under another.
#[doc(hidden)]
#[derive(Default)]
pub struct MetaCache {
    writable: Vec<PathBuf>,
    kept: RwLock<rustc_hash::FxHashMap<PathKey, Meta>>,
}

impl MetaCache {
    pub fn new(writable: Vec<PathBuf>) -> Self {
        Self {
            writable,
            kept: Default::default(),
        }
    }

    /// Whether the answer for `path` is kept, and so stands for good.
    fn keeps(&self, path: &Path) -> bool {
        self.kept.read().unwrap().contains_key(path_bytes(path))
    }
}

static STORE_META: LazyLock<MetaCache> = LazyLock::new(|| MetaCache::new(own_output_paths()));

/// Metadata for `path`, read once per process when it lies under `prefix`.
///
/// A valid store path never changes (a garbage collection can remove one,
/// which fails loudly at the task that needs it, never silently here), and
/// the nested driver asked the same
/// realised headers again for every unit: statx was 34% of a QtWebEngineCore
/// driver's samples, is_dir alone 20% (perf on the live round, 2026-12-05).
/// Only a successful read is kept: a store path that does not exist yet can
/// become valid later in the run, and must be asked again. Anything outside
/// the prefix is asked every time, since the build dir changes under the run,
/// and so is anything under the memo's writable directories: the derivation's
/// own outputs, the one part of the store this process can see change (an
/// inner recursive-nix build writes its outputs in its own sandbox and they
/// appear complete).
#[doc(hidden)]
pub fn meta_under(path: &Path, prefix: &str, cache: &MetaCache) -> Option<Meta> {
    if !path_bytes(path).starts_with(prefix.as_bytes()) {
        return looked(path);
    }
    // The kept answer is asked for first. A path under a writable directory
    // is never kept, so a hit says it is under none, and comparing each path
    // with every output by component was 4.9% of a driver's time on qemu-img.
    if let Some(m) = cache.kept.read().unwrap().get(path_bytes(path)) {
        return Some(*m);
    }
    let m = read_meta(path)?;
    if cache.writable.iter().any(|w| path.starts_with(w)) {
        return Some(m);
    }
    // A SECOND GUARD: Nix stamps every valid store object with mtime 1 s, so
    // a store path carrying a real time is not a registered object, whatever
    // `writable` missed, and is asked again every time.
    if m.mtime == Some(STORE_MTIME_NS) {
        cache
            .kept
            .write()
            .unwrap()
            .insert(PathKey(Arc::from(path)), m);
    }
    Some(m)
}

/// The mtime Nix gives every valid store object: 1 s past the epoch.
const STORE_MTIME_NS: u128 = 1_000_000_000;

/// The outer derivation's output NAMES. A plain derivation exports them as
/// the `outputs` variable; under `__structuredAttrs` no attribute is an
/// environment variable and the names are the keys of `outputs` in the
/// file `NIX_ATTRS_JSON_FILE` names. Reading only the variable left a
/// structured-attrs build with `out` alone: `$lib` and `$dev` were never
/// rewritten to placeholders, so every task of a multi-output package keyed
/// on them, and the self-rpath naming `$lib` was neither dropped nor
/// rewritten (brotli on the consumer's route, 2026-09-04). Each output's
/// PATH is its own variable in both modes.
///
/// The file is read once. It holds every attribute of the package, 22 KB in
/// the middle of 58, and this is asked for each file added to the store:
/// 722,062 times in one build of qemu 11.1.2.
pub fn builder_output_names() -> Vec<String> {
    static READ: RwLock<Option<(std::ffi::OsString, Vec<String>)>> = RwLock::new(None);
    if let Ok(v) = std::env::var("outputs") {
        return v.split_whitespace().map(str::to_string).collect();
    }
    let Some(file) = std::env::var_os("NIX_ATTRS_JSON_FILE") else {
        return vec!["out".to_string()];
    };
    if let Some((_, names)) = READ.read().unwrap().as_ref().filter(|(f, _)| *f == file) {
        return names.clone();
    }
    if let Some(names) = std::fs::read(&file)
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| {
            v.get("outputs")?
                .as_object()
                .map(|o| o.keys().cloned().collect::<Vec<_>>())
        })
    {
        *READ.write().unwrap() = Some((file, names.clone()));
        return names;
    }
    vec!["out".to_string()]
}

/// The derivation's own output paths, from the builder environment: each
/// name `builder_output_names` reads names an output path. Outside a build
/// the list is empty, and nothing under the store is writable.
#[doc(hidden)]
pub fn own_output_paths() -> Vec<PathBuf> {
    builder_output_names()
        .into_iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from)
        .filter(|p| path_bytes(p).starts_with(STORE_PREFIX.as_bytes()))
        .collect()
}

fn meta(path: &Path) -> Option<Meta> {
    meta_under(path, STORE_PREFIX, &STORE_META)
}

/// Whether `path` is a directory, following links: `None` when nothing is
/// there. A store path is asked once.
///
/// `Some(false)` is anything else that is there, so it stands for "a regular
/// file" only where nothing but files, directories and links can be: the
/// content of a store object, which is what its callers that mean a file
/// hand it.
pub fn is_dir_once(path: &Path) -> Option<bool> {
    meta(path).map(|m| m.is_dir)
}

/// `is_file`, asked once of a path that stands: true too of what is neither a
/// file nor a directory, which no source tree or store object holds.
pub fn is_file_once(path: &Path) -> bool {
    is_dir_once(path) == Some(false)
}

/// A file's size and modification time, the key a cached parse of it is kept
/// under: nothing for a file with no usable time, whose parse is then not
/// kept. A store path is asked once.
pub fn file_key(path: &Path) -> Option<(u64, u128)> {
    meta(path).and_then(Meta::key)
}

/// Whether the file at `path` was found to be a store object's, which the
/// first `file_key` of it answers for from then on.
pub fn never_changes(path: &Path) -> bool {
    path_bytes(path).starts_with(STORE_PREFIX.as_bytes())
        && STORE_META
            .kept
            .read()
            .unwrap()
            .contains_key(path_bytes(path))
}

impl Meta {
    /// The size and the time, by which a file is known to be as it was.
    pub fn key(self) -> Option<(u64, u128)> {
        Some((self.len, self.mtime?))
    }
}

/// Strip `#\s*<kw>\s+` from a directive line, returning the trimmed rest.
/// The main INCLUDE_REGEX tolerates whitespace after the `#` and so must
/// this scanner: lzo writes `#  define LZO_SEARCH_MATCH_INCLUDE_FILE ...`
/// and `#  include LZO_SEARCH_MATCH_INCLUDE_FILE` (two spaces), which the
/// glued-literal `strip_prefix("#define ")` missed while the ordinary
/// include regex matched fine - so only the computed-include half went
/// blind, and the task died on the undeclared header (2026-08-23).
fn directive_rest<'a>(line: &'a str, kw: &str) -> Option<&'a str> {
    let s = line.trim_start().strip_prefix('#')?.trim_start();
    let rest = s.strip_prefix(kw)?;
    if rest.starts_with(char::is_whitespace) {
        Some(rest.trim_start())
    } else {
        None
    }
}

/// `rest` up to a `/*` or `//` comment outside a string literal, trimmed.
/// qemu 11.1.2 writes `#include CONFIG_DEVICES /* CONFIG_TDX */`: read
/// whole, the token was not a macro name, so the use was never resolved
/// against the command line's `-D` and every TU reaching `tdx.h` alone
/// lacked `x86_64-softmmu-config-devices.h` (B at `ad9c4b4`, tasks
/// `79dcnxq6`, kvm apic and tdvf-hob). A string literal keeps a `//`
/// inside it (`"http://..."`).
fn without_trailing_comment(rest: &str) -> &str {
    let b = rest.as_bytes();
    let mut in_str = false;
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'\\' if in_str => i += 1,
            b'"' => in_str = !in_str,
            b'/' if !in_str && matches!(b.get(i + 1), Some(b'*' | b'/')) => {
                return rest[..i].trim_end();
            }
            _ => {}
        }
        i += 1;
    }
    rest.trim_end()
}

/// `raw`, with the lines a trailing backslash joins to it when it opens a
/// directive: `#include \` may name its file on the line below. Other lines
/// are left alone, since only a directive is read.
fn directive_line<'a>(raw: &'a [u8], rest: &mut impl Iterator<Item = &'a [u8]>) -> Cow<'a, [u8]> {
    fn continued(l: &[u8]) -> Option<&[u8]> {
        l.strip_suffix(b"\r").unwrap_or(l).strip_suffix(b"\\")
    }
    let Some(head) = continued(raw).filter(|h| h.trim_ascii_start().starts_with(b"#")) else {
        return Cow::Borrowed(raw);
    };
    let mut line = head.to_vec();
    for next in rest {
        match continued(next) {
            Some(part) => line.extend_from_slice(part),
            None => {
                line.extend_from_slice(next);
                break;
            }
        }
    }
    Cow::Owned(line)
}

/// The lines of a file that can be directives, each from the sign that opens
/// it to its end: a line whose first character that is not a blank is `#` or
/// `%` (nasm's sign, and `%:` spells `#`). A byte outside ASCII may be a
/// blank too (`\s` in the patterns below), so a line that leads with one is
/// given whole.
///
/// The compiler takes comments out first, so `/* c */ #include "a.h"` is a
/// directive, and so is one after the end of a comment opened above: a line
/// is also given from the `#` or `%:` that follows a `*/`. Code before that
/// comment makes it no directive, and it is given all the same: a header
/// declared for nothing costs a lookup, and one missed fails the compile.
///
/// The file is searched for the signs, not read line by line: most lines
/// hold neither, and qemu's sources are 89 MiB.
struct DirectiveLines<'a> {
    data: &'a [u8],
    /// Where the search goes on.
    pos: usize,
    /// The start of the line `pos` is in.
    line: usize,
}

impl<'a> DirectiveLines<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            line: 0,
        }
    }

    /// From `from` to the end of its line, moving on to the next line.
    fn rest_of_line(&mut self, from: usize) -> &'a [u8] {
        let end = memchr::memchr(b'\n', &self.data[from..]).map_or(self.data.len(), |i| from + i);
        self.pos = (end + 1).min(self.data.len());
        self.line = self.pos;
        &self.data[from..end]
    }

    /// The whole lines after the one last given, for a directive that a
    /// backslash continues. A line taken here is not searched again.
    fn following(&mut self) -> impl Iterator<Item = &'a [u8]> + '_ {
        std::iter::from_fn(move || {
            (self.pos < self.data.len()).then(|| self.rest_of_line(self.pos))
        })
    }
}

impl<'a> Iterator for DirectiveLines<'a> {
    type Item = &'a [u8];

    fn next(&mut self) -> Option<&'a [u8]> {
        loop {
            let at = self.pos + memchr::memchr2(b'#', b'%', &self.data[self.pos..])?;
            if let Some(newline) = memchr::memrchr(b'\n', &self.data[self.pos..at]) {
                self.line = self.pos + newline + 1;
            }
            let before = &self.data[self.line..at];
            let from = match before.iter().find(|b| !matches!(b, b' ' | b'\t'..=b'\r')) {
                None => at,
                Some(b) if !b.is_ascii() => self.line,
                Some(_)
                    if after_hash(&self.data[at..]).is_some()
                        && before.trim_ascii_end().ends_with(b"*/") =>
                {
                    at
                }
                Some(_) => {
                    self.pos = at + 1;
                    continue;
                }
            };
            return Some(self.rest_of_line(from));
        }
    }
}

/// What follows the `#` that opens a directive, or None for a line that is
/// not one. `%:` is the digraph for `#`.
pub fn after_hash(line: &[u8]) -> Option<&[u8]> {
    let line = line.trim_ascii_start();
    line.strip_prefix(b"#").or_else(|| line.strip_prefix(b"%:"))
}

/// `line` with a leading `%:` written as the `#` it spells, which is what
/// the patterns and the readers of a directive look for.
fn hash_spelled(line: Cow<'_, str>) -> Cow<'_, str> {
    match line.strip_prefix("%:") {
        Some(rest) => Cow::Owned(format!("#{rest}")),
        None => line,
    }
}

fn name_hash(name: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = rustc_hash::FxHasher::default();
    name.hash(&mut h);
    h.finish()
}

/// The conditional groups open at a line, each as the macro its current branch
/// needs defined and the one its later branches do. Only a condition that is a
/// single `defined` test is read; any other says nothing (None), which keeps an
/// include inside it live.
#[derive(Default)]
struct Branches(Vec<(Option<String>, Option<String>)>);

impl Branches {
    fn read(&mut self, line: &str) {
        // Not `directive_rest`, which wants a space: `#else`, `#if!defined(X)`.
        let Some(directive) = line.trim_start().strip_prefix('#').map(str::trim_start) else {
            return;
        };
        let end = directive
            .find(|c: char| !c.is_ascii_alphabetic())
            .unwrap_or(directive.len());
        let (word, rest) = directive.split_at(end);
        let rest = without_trailing_comment(rest).trim();
        let name = |s: &str| {
            let word = !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
            word.then(|| s.to_string())
        };
        match word {
            "ifdef" => self.0.push((name(rest), None)),
            "ifndef" => self.0.push((None, name(rest))),
            "if" => {
                let (not, test) = match rest.strip_prefix('!') {
                    Some(test) => (true, test.trim_start()),
                    None => (false, rest),
                };
                let x = test.strip_prefix("defined").and_then(|r| {
                    let r = r.trim();
                    name(match r.strip_prefix('(') {
                        Some(inner) => inner.strip_suffix(')')?.trim(),
                        None => r,
                    })
                });
                self.0.push(if not { (None, x) } else { (x, None) });
            }
            "else" | "elif" | "elifdef" | "elifndef" => {
                if let Some((now, later)) = self.0.last_mut() {
                    *now = later.clone();
                }
            }
            "endif" => {
                self.0.pop();
            }
            _ => {}
        }
    }

    /// The macros without any of which this line is not compiled.
    fn required(&self) -> impl Iterator<Item = &String> {
        self.0.iter().filter_map(|(now, _)| now.as_ref())
    }
}

/// Whether a compiler may define this name itself. Asked of gcc 16 and clang
/// 22 over 21 targets and their languages: names with a leading underscore,
/// one word (`linux`, `i386`, `WIN32`), and OpenCL's and Objective-C's own.
fn may_be_predefined(name: &str) -> bool {
    name.starts_with('_')
        || !name.contains('_')
        || ["cl_", "cles_", "CL_", "CLK_", "OBJC_", "LANGUAGE_"]
            .iter()
            .any(|p| name.starts_with(p))
}

/// What follows `#define`, where it gives a macro one quoted or angled name
/// and nothing else: `A_H "x.h"` in mesa's generated headers, `__CLC_BODY
/// <x.inc>` in libclc's. A macro with parameters is no include's spelling.
fn macro_arm(define: &str) -> Option<(String, String, bool)> {
    let (name, val) = define.split_once(char::is_whitespace)?;
    let val = val.trim();
    if name.contains('(') || val.len() < 3 {
        return None;
    }
    let angled = val.starts_with('<') && val.ends_with('>');
    (angled || (val.starts_with('"') && val.ends_with('"')))
        .then(|| (name.into(), val[1..val.len() - 1].into(), angled))
}

/// Parse a file's include directives, memoized across translation units.
pub fn scan_directives(path: &Path) -> Result<Arc<ScanResult>> {
    // Nothing to open where one look has found that nothing is there.
    let meta = meta(path).ok_or_else(|| unread(path, std::io::ErrorKind::NotFound.into()))?;
    scan_directives_keyed(path, meta.key()).cloned()
}

fn unread(path: &Path, e: std::io::Error) -> anyhow::Error {
    anyhow!("Failed to read file {}: {e}", path.display())
}

/// The text of files the scan has read, for the one reader that asks for it
/// after: None until `keep_texts`.
static TEXTS: std::sync::Mutex<Option<Texts>> = std::sync::Mutex::new(None);

#[derive(Default)]
struct Texts {
    of: rustc_hash::FxHashMap<PathKey, ((u64, u128), Vec<u8>)>,
    bytes: usize,
}

/// From here on what the scan reads of a file is held for `take_text`.
pub fn keep_texts() {
    TEXTS.lock().unwrap().get_or_insert_with(Default::default);
}

/// What the scan read of the file at `path` when its `file_key` was `key`,
/// once.
pub fn take_text(path: &Path, key: (u64, u128)) -> Option<Vec<u8>> {
    let mut texts = TEXTS.lock().unwrap();
    let texts = texts.as_mut()?;
    let (of, text) = texts.of.remove(path_bytes(path))?;
    texts.bytes -= text.len();
    (of == key).then_some(text)
}

/// Holds `text`, and drops all of them first where they come to too much:
/// most are asked for within the step that read them.
fn keep_text(path: &Path, key: Option<(u64, u128)>, text: Vec<u8>) {
    const MOST: usize = 64 << 20;
    let mut texts = TEXTS.lock().unwrap();
    let (Some(texts), Some(key)) = (texts.as_mut(), key) else {
        return;
    };
    if texts.bytes + text.len() > MOST {
        *texts = Default::default();
    }
    texts.bytes += text.len();
    if let Some((_, old)) = texts.of.insert(PathKey(Arc::from(path)), (key, text)) {
        texts.bytes -= old.len();
    }
}

/// Whether `.incbin` or `.include` stands anywhere in `data`: one search for
/// how both begin.
fn names_assembler_file(data: &[u8]) -> bool {
    static BEGINS: std::sync::LazyLock<memchr::memmem::Finder<'static>> =
        std::sync::LazyLock::new(|| memchr::memmem::Finder::new(".inc"));
    BEGINS.find_iter(data).any(|at| {
        let rest = &data[at + 4..];
        rest.starts_with(b"bin") || rest.starts_with(b"lude")
    })
}

/// `std::fs::read` of a file that was just `len` long: it is not asked how
/// long it is, nor for more once that much came and no more.
fn read_as_long_as(path: &Path, len: Option<u64>) -> std::io::Result<Vec<u8>> {
    use std::io::Read as _;
    let Some(len) = len.and_then(|len| usize::try_from(len).ok()) else {
        return std::fs::read(path);
    };
    let mut file = std::fs::File::open(path)?;
    let mut text = vec![0; len + 1];
    let read = file.read(&mut text)?;
    text.truncate(read);
    if read != len {
        file.read_to_end(&mut text)?;
    }
    Ok(text)
}

/// Whether `path` is known to be its own real path.
fn is_real(path: &Path) -> bool {
    path.is_absolute() && real_path(path).is_ok_and(|real| same_text(&real, path))
}

/// `scan_directives` for a caller that has asked `file_key` already.
fn scan_directives_keyed(path: &Path, key: Option<(u64, u128)>) -> Result<Parse> {
    use std::sync::atomic::Ordering::Relaxed;

    if let Some((len, mtime)) = key {
        if let Ok(cache) = DIRECTIVE_CACHE.read() {
            if let Some((l, m, dirs)) = cache.get(path_bytes(path)) {
                if *l == len && *m == mtime {
                    SCAN_HITS.fetch_add(1, Relaxed);
                    return Ok(dirs);
                }
            }
        }
    }

    let keep = |parse: Parse| {
        if let (Some((len, mtime)), Ok(mut cache)) = (key, DIRECTIVE_CACHE.write()) {
            cache.insert(PathKey(Arc::from(path)), (len, mtime, parse));
        }
    };
    // A step's own source is named from the build directory by one reader, by
    // its whole path by another, with a climb in it by a third.
    if key.is_some() && (path.is_relative() || holds_dotdot(path)) {
        let real = real_path(path).ok().filter(|real| real != path);
        if let Some(Ok(parse)) = real.map(|real| scan_directives_keyed(&real, key)) {
            keep(parse);
            return Ok(parse);
        }
    }

    // A source is compiled once, and its scan is of no use to another driver.
    let shared = key.filter(|_| !is_unit(path) && is_real(path));
    if let Some(found) = shared.and_then(|key| kept_scans::find(path, key)) {
        let parse: Parse = Box::leak(Box::new(Arc::new(found)));
        SCAN_KEPT.fetch_add(1, Relaxed);
        keep(parse);
        return Ok(parse);
    }

    // BYTES, NOT lines(): BufReader::lines errors on the first line that
    // is not valid UTF-8, and the old `Err(_) => break` ABANDONED the rest
    // of the file - a comment said "skip" while the code said stop. groff's
    // lbp.cpp is ISO-8859 (an accented author name on LINE 2), so the scan
    // saw zero of its includes, the task shipped with only the TU, and the
    // compile died on <config.h> (2026-08-23, seventh class). Directives
    // are ASCII; a lossy per-line decode preserves every one of them and
    // mangles only the prose the scanner never reads.
    let text = read_as_long_as(path, key.map(|(len, _)| len)).map_err(|e| unread(path, e))?;
    // gcc passes over a byte order mark, so a directive may follow it on the
    // first line: qttools 6.11.2's litehtml opens `num_cvt.cpp` with one and
    // `#include "num_cvt.h"`, and undeclared it failed the compile.
    let data = text.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&text);
    let mut directives = Vec::new();
    // EVERY ARM'S VALUE, NOT THE LAST ONE. A macro defined once per
    // `#if DETECT_ARCH_*` arm keeps one candidate per arm, in file order.
    // This map held a single String, so the LAST `#define` silently replaced
    // the earlier ones and only that arm could ever be declared: mesa 25.x
    // defines `_GLAPI_ENTRY_ARCH_TLS_H` three times in `glapi_priv.h`, the
    // ppc64le arm is checked in and the x86 arm the compiler takes is
    // generated, so the scan declared the header for another architecture
    // and the task died on the one gcc asked for (consumer round
    // 20260920-040429, `glapi/entry_x86_tls.h: No such file or directory`).
    // The walk already over-declares deliberately - an extra input is
    // harmless, a missing one kills the task - so keeping every arm is the
    // shape it wants.
    let mut macro_paths: rustc_hash::FxHashMap<String, Vec<String>> = Default::default();
    let mut macro_uses: Vec<String> = Vec::new();
    let mut live_uses: Vec<(String, Vec<String>)> = Vec::new();
    let mut other_defines: Vec<u64> = Vec::new();
    let mut all_defines: Vec<u64> = Vec::new();
    let mut branches = Branches::default();
    let mut computed_unresolvable: Vec<String> = Vec::new();
    let mut arms: Vec<(String, String, bool)> = Vec::new();
    let mut lines = DirectiveLines::new(data);
    while let Some(raw) = lines.next() {
        let spliced = directive_line(raw, &mut lines.following());
        let line = hash_spelled(String::from_utf8_lossy(&spliced));
        let line = line.as_ref();
        branches.read(line);
        if let Some((next, quoted, name)) = include_directive(line) {
            directives.push(Directive {
                quoted,
                next,
                name: PathBuf::from(name),
            });
            continue;
        }
        if let Some(name) = nasm_include(line) {
            directives.push(Directive {
                quoted: true,
                next: false,
                name: PathBuf::from(name),
            });
            continue;
        }
        // A COMPUTED INCLUDE THROUGH A SAME-FILE MACRO:
        //   #define SIMD_HEADER "simd-support/simd-sse2.h"
        //   #include SIMD_HEADER
        // The regex above sees neither, the header is never declared, and
        // the task dies "No such file or directory" (fftw, every SIMD
        // codelet, 2026-08-23). Only the one-file, string-literal form is
        // resolved - the general case is the preprocessor, which is not
        // this parser's job; an unresolved computed include still fails
        // loudly in the task, never silently.
        if let Some(rest) = directive_rest(line, "define") {
            arms.extend(macro_arm(rest));
            let mut it = without_trailing_comment(rest).splitn(2, char::is_whitespace);
            let name = it.next();
            if let Some(name) = name.and_then(|n| n.split('(').next()) {
                all_defines.push(name_hash(name));
            }
            if let (Some(name), Some(val)) = (name, it.next()) {
                let val = val.trim();
                if val.len() > 2
                    && val.starts_with('"')
                    && val.ends_with('"')
                    && !name.contains('(')
                {
                    let vals = macro_paths.entry(name.to_string()).or_default();
                    let v = val[1..val.len() - 1].to_string();
                    if !vals.contains(&v) {
                        vals.push(v);
                    }
                } else if val.starts_with(|c: char| {
                    c.is_ascii_alphabetic() || matches!(c, '_' | '<' | '"' | '/')
                }) {
                    other_defines.push(name_hash(name));
                }
            }
            continue;
        }
        if let Some(rest) = directive_rest(line, "include") {
            let token = without_trailing_comment(rest);
            if let Some(paths) = macro_paths.get(token) {
                // One directive per arm, so a checked-in arm and a generated
                // arm both reach the walk and resolution decides.
                for path in paths {
                    directives.push(Directive {
                        quoted: true,
                        next: false,
                        name: PathBuf::from(path),
                    });
                }
                // AND still a use for the walk. A same-file define is often
                // a GUARDED DEFAULT (#if !defined ... #define ... "x.ch")
                // that the TU's root file overrides two files up, so the
                // same-file value alone under-declares exactly the header
                // the preprocessor picks (lzo, third failure, 2026-08-23).
                // The walk over-declares both candidates; an extra input is
                // harmless, a missing one kills the task.
                if token.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                    macro_uses.push(token.to_string());
                    live_uses.push((token.to_string(), Vec::new()));
                }
            } else if !token.is_empty()
                && token.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            {
                // A macro token with no same-file define: recorded for the
                // per-TU walk, where another file's define may resolve it.
                macro_uses.push(token.to_string());
                if !branches.required().any(|m| m == token) {
                    live_uses.push((token.to_string(), branches.required().cloned().collect()));
                }
            } else if !token.is_empty() {
                // ANYTHING ELSE IS BEYOND THIS PARSER, AND SAYING SO IS THE
                // POINT. A function-like call or a concatenation needs macro
                // expansion with the command line's -D set. Dropping it
                // silently is what let cmake's kwsys reach a task with no
                // cmsys/ headers declared; recording it lets the caller
                // fall back to the preprocessor for this TU alone.
                computed_unresolvable.push(token.to_string());
            }
        }
    }

    // lttng: `#define LTTNG_UST_TRACEPOINT_INCLUDE TRACEPOINT_INCLUDE`, and
    // the file that includes the first is told the second by its includer.
    // Few files include a macro, so only those are read for it.
    let macro_aliases = if macro_uses.is_empty() {
        Vec::new()
    } else {
        DirectiveLines::new(data)
            .filter_map(|raw| {
                let line = hash_spelled(String::from_utf8_lossy(raw));
                let define = without_trailing_comment(directive_rest(&line, "define")?);
                let (name, val) = define.split_once(char::is_whitespace)?;
                let val = val.trim();
                let is_macro = val.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
                (is_macro && macro_uses.iter().any(|u| u == name))
                    .then(|| (name.to_string(), val.to_string()))
            })
            .collect()
    };
    other_defines.sort_unstable();
    other_defines.dedup();
    all_defines.sort_unstable();
    all_defines.dedup();
    let directives: Parse = Box::leak(Box::new(Arc::new(ScanResult {
        arms,
        assembler_files: is_unit(path).then(|| names_assembler_file(data)),
        path_defines: macro_paths
            .into_iter()
            .flat_map(|(k, vs)| vs.into_iter().map(move |v| (k.clone(), v)))
            .collect(),
        macro_uses,
        macro_aliases,
        live_uses,
        other_defines: other_defines.into(),
        all_defines: all_defines.into(),
        computed_unresolvable,
        ..ScanResult::of(directives)
    })));
    SCAN_MISSES.fetch_add(1, Relaxed);
    if let Some(key) = shared {
        kept_scans::keep(path, key, directives);
    }
    keep(directives);
    keep_text(path, key, text);
    Ok(directives)
}

/// Given a C-like source, try to resolve includes.
///
/// Includes are generally of the form `#include <name>` or `#include "name"`.
/// Also, C23 `#embed` resolves quoted names the same way.
/// Is this path one the caller declared as a build-dir file that may not
/// exist yet? `virtual_paths` is built as build_path -> build_path, so a
/// queued include can match either side; both are checked rather than
/// assuming the identity mapping, which is the caller's choice and not this
/// module's contract. Linear over the values only on a read failure, which
/// is rare by construction.
pub fn is_declared_virtual<'a>(path: &Path, virtual_paths: Option<impl Into<Made<'a>>>) -> bool {
    let Some(vp) = virtual_paths.map(Into::into) else {
        return false;
    };
    // KEY LOOKUP ONLY. The caller builds this map as build_path -> build_path
    // and `canonicalize_cached` returns the VALUE for a key hit, so the path
    // the BFS queues is literally a key here. A `values().any()` fallback
    // looked defensive and was an O(V) scan over the same map whose pairwise
    // scanning was once measured at 25% of driver CPU - see
    // canonicalize_cached. Defensive code on a hot map is not free.
    vp.get(path).is_some()
}

/// The original source a preprocessed Fortran file was made from.
///
/// A COMPILER OPENS A FILE THE GRAPH NEVER DECLARED. CMake compiles Fortran in
/// two edges: one preprocesses `x.f` into `x.f-pp.f`, and a second compiles the
/// `-pp.f` with `-fpreprocessed`. Only the `-pp.f` is declared on that second
/// edge, because under ordinary ninja the original is simply still on disk.
/// gfortran follows the `# 1 "x.f"` line markers back to it and dies
/// `Fatal Error: ...: No such file or directory` when it is absent, which is
/// what a sandbox that materializes only declared inputs gives it.
///
/// Measured on liblapack 2026-08-31, whose ILP64 variant GENERATES its sources
/// into the build directory, so the file is not merely undeclared here but
/// absent until another task writes it.
///
/// Scoped to CMake's `-pp.` spelling rather than applied to every file: line
/// markers appear in any preprocessed output, and treating them as
/// dependencies everywhere would declare the whole system include set of any
/// preprocessed C this scanner is ever handed.
fn fortran_pp_origins(path: &Path, spelled: &Reached) -> Vec<PathBuf> {
    if !spelled.preprocessed {
        return Vec::new();
    }
    let spelled = &*spelled.path;
    let Ok(text) = std::fs::read(path) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = Vec::new();
    for line in String::from_utf8_lossy(&text).lines() {
        let Some(rest) = line.strip_prefix("# ") else {
            continue;
        };
        // `# <lineno> "<file>"`, and the line number is what separates a
        // marker from a comment that happens to start with a hash.
        let mut parts = rest.splitn(2, ' ');
        if parts.next().is_none_or(|n| n.parse::<u64>().is_err()) {
            continue;
        }
        let Some(quoted) = parts.next() else { continue };
        let Some(name) = quoted
            .strip_prefix('"')
            .and_then(|q| q.split('"').next())
            .filter(|n| !n.is_empty())
        else {
            continue;
        };
        // `<built-in>` and `<command-line>` are the preprocessor naming
        // itself, not files. Queuing one makes the scan demand a path that
        // cannot exist, which fails the edge rather than the lookup.
        if name.starts_with('<') {
            continue;
        }
        let candidate = PathBuf::from(name);
        // The marker names the `-pp.f` itself as well as its origin; the
        // scanner is being asked what ELSE this file needs.
        if candidate == spelled || candidate == path {
            continue;
        }
        if !out.contains(&candidate) {
            out.push(candidate);
        }
    }
    out
}

/// What a file's directives resolve to under one list of include dirs. An
/// answer is the disk's, which the search keeps for the life of the process
/// (`PairCache`), or the virtual map's, which `made` pins, so asking again
/// gives the same while the file is as it was read.
#[derive(Debug)]
struct Resolved {
    /// Where its text was read, and the `file_key` it then had.
    read: &'static Reached,
    key: Option<(u64, u128)>,
    /// The `VirtualPaths::group_of` of each directive the map can answer, in
    /// order. One number at another directive would be the same name again.
    made: Vec<u64>,
    /// Each with its id, which is all most walks ask of it: that they have
    /// come to it already.
    includes: Box<[(u32, &'static Reached)]>,
    dotdot_dirs: Arc<[PathBuf]>,
    /// None for a declared file that is not written yet.
    scan: Option<Parse>,
    /// Whether the scan has nothing to say of macros in includes.
    plain: bool,
    /// The period (`outside_stands`) in which the key was found to hold, or
    /// `ALWAYS` for a file of the store: it holds for the rest of it.
    held: std::sync::atomic::AtomicU64,
    /// The file's answers under the same list for other maps.
    next: Option<Arc<Resolved>>,
}

const ALWAYS: u64 = u64::MAX;

impl Resolved {
    /// The answer and those after it.
    fn answers(first: Option<&Arc<Resolved>>) -> impl Iterator<Item = &Resolved> {
        std::iter::successors(first, |r| r.next.as_ref()).map(|r| &**r)
    }

    /// Whether the file still has the key it was read under.
    fn holds(&self) -> bool {
        use std::sync::atomic::Ordering::Relaxed;
        let held = self.held.load(Relaxed);
        if held == ALWAYS || (held != 0 && standing() == Some(held)) {
            return true;
        }
        let path = &self.read.path;
        if self.key.is_none() || meta(path).and_then(Meta::key) != self.key {
            return false;
        }
        if STORE_META.keeps(path) {
            self.held.store(ALWAYS, Relaxed);
        } else if let Some(period) = standing_for(path) {
            self.held.store(period, Relaxed);
        }
        true
    }
}

/// The answers under one list of dirs, by the `Reached::id` of the file as it
/// was reached.
type Answers = rustc_hash::FxHashMap<u32, Arc<Resolved>>;

type AnswersOfLists = rustc_hash::FxHashMap<u32, Arc<RwLock<Arc<Answers>>>>;

/// The answers of each list of dirs by the list's number. 5,545 compiles of
/// qemu search 437 different lists, so a header was resolved again for each
/// compile that reached it with the same list. A walk takes the whole of its
/// list's once and reads it without a lock, and adds what it found at its end.
static RESOLVED: LazyLock<RwLock<AnswersOfLists>> = LazyLock::new(Default::default);

/// How many answers `RESOLVED` holds before it is emptied and begun again:
/// some hundred MB of them, where a graph of tens of thousands of compiles
/// with their own lists would keep adding.
const RESOLVED_CAP: usize = 100_000;
/// How many answers one file keeps under one list before they are begun again:
/// discovery and narrowing each have their own maps.
const RESOLVED_PER_FILE: usize = 8;
static RESOLVED_N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[cfg(test)]
thread_local! {
    /// How often this thread was answered by `RESOLVED`.
    static RESOLVED_HITS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Adds what a walk found to its list's answers.
fn keep_resolved(list: u32, found: Vec<(u32, Arc<Resolved>)>) {
    use std::sync::atomic::Ordering::Relaxed;
    if RESOLVED_N.fetch_add(found.len(), Relaxed) + found.len() > RESOLVED_CAP {
        RESOLVED_N.store(found.len(), Relaxed);
        RESOLVED.write().unwrap().clear();
    }
    let known = RESOLVED.read().unwrap().get(&list).cloned();
    let of_list =
        known.unwrap_or_else(|| RESOLVED.write().unwrap().entry(list).or_default().clone());
    let mut of_list = of_list.write().unwrap();
    let of_list = Arc::make_mut(&mut *of_list);
    for (id, mut answer) in found {
        let mut next = of_list.remove(&id);
        let kept = || Resolved::answers(next.as_ref());
        let same = |a: &Resolved| a.read.id == answer.read.id;
        if kept().any(|a| same(a) && a.key == answer.key && a.made == answer.made) {
            of_list.insert(id, next.expect("it holds that answer"));
            continue;
        }
        if kept().count() >= RESOLVED_PER_FILE || kept().any(|a| same(a) && a.key != answer.key) {
            next = None;
        }
        Arc::get_mut(&mut answer)
            .expect("the walk that made it is over")
            .next = next;
        of_list.insert(id, answer);
    }
}

/// An answer the walk found kept, or one just made.
enum Source<'k> {
    Kept(&'k Resolved),
    New(Arc<Resolved>),
}

impl std::ops::Deref for Source<'_> {
    type Target = Resolved;
    fn deref(&self) -> &Resolved {
        match self {
            Source::Kept(r) => r,
            Source::New(r) => r,
        }
    }
}

/// Probes that failed with an I/O error: the search took them for misses and
/// kept nothing, so neither does `RESOLVED`.
static PROBE_ERRORS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// `resolve_includes` by paths, for a caller that walks no further.
///
/// `known` is `Dirs::of(include_dirs)`, taken once by a walk that reads many
/// files against one list, or `Dirs::none()`.
pub fn extract_includes(
    path: &Path,
    spelled: &Path,
    include_dirs: &[PathBuf],
    known: &Dirs,
    virtual_paths: Option<&VirtualPaths>,
) -> Result<SourceWithIncludes> {
    let (read, file) = (reached(path), reached(spelled));
    let source = resolve_includes(read, file, include_dirs, known, virtual_paths, true)?;
    Ok(SourceWithIncludes {
        path: spelled.to_path_buf(),
        includes: source
            .includes
            .iter()
            .map(|(_, r)| r.path.to_path_buf())
            .collect(),
        dotdot_dirs: source.dotdot_dirs.clone(),
        scan: source.scan,
    })
}

/// What the directives of the file reached as `file` and read at `read`
/// resolve to. An answer is added to the list's own where `keep` is set.
fn resolve_includes<'k>(
    read: &'static Reached,
    file: &'static Reached,
    include_dirs: &[PathBuf],
    known: &'k Dirs,
    virtual_paths: Option<&VirtualPaths>,
    keep: bool,
) -> Result<Source<'k>> {
    let kept = known.kept.get(&file.id);
    if let Some(r) = Resolved::answers(kept).find(|r| {
        r.read.id == read.id
            && r.scan.is_some_and(|s| {
                made_of(s, virtual_paths, |n, g| r.made.get(n) == Some(&g)) == Some(r.made.len())
            })
            && r.holds()
    }) {
        known.hits.set(known.hits.get() + 1);
        #[cfg(test)]
        RESOLVED_HITS.with(|n| n.set(n.get() + 1));
        return Ok(Source::Kept(r));
    }
    let (path, spelled) = (&*read.path, &*file.path);
    // A GENERATED HEADER IS RESOLVABLE BEFORE IT EXISTS, AND SCANNING IT
    // IS WHAT KILLED THE FIRST REAL PACKAGE TO CARRY ONE. `virtual_paths`
    // deliberately resolves a declared-but-absent build-dir file so the
    // include is DECLARED; canonicalize_cached returns it with no existence
    // check, the BFS queues it like any other header, and this read then
    // died `No such file or directory`, failing the whole task derivation.
    // Measured 2026-08-30 driving `example-nix`: meson generates
    // `src/nix/nix.p/unpack-channel.nix.gen.hh` with a CUSTOM_COMMAND and
    // declares it ORDER-ONLY (`||`) on every compile edge in `src/nix`, so
    // `#include "unpack-channel.nix.gen.hh"` resolves through `-I` to a
    // path nothing has written yet. This is failure class 3 (libvmaf's
    // `vcs_version.h`) and class 4 (liblapack's `VerifyFortran.h`) reaching
    // a package that actually builds.
    //
    // A file the caller declared virtual contributes NO directives rather
    // than an error. That under-declares whatever the generated header
    // itself includes, and the static pass cannot do better - the bytes do
    // not exist yet to be read.
    //
    // WHAT COVERS THAT UNDER-DECLARATION, PRECISELY, because an earlier
    // version of this comment overclaimed it. `discover_c_includes` has
    // exactly two callers: `build_task_derivation` (this static pass) and
    // `discover_dynamic_dependencies` (inside the sandbox, where the
    // producing edge has run and the file is real). The second only happens
    // for an edge whose `deps = gcc` - `handle_derivation_result` builds
    // `built_inputs` under that test alone - so:
    //
    //   deps = gcc          the dynamic pass re-runs discovery and recovers
    //                       whatever this skipped. Covered.
    //   depfile, no deps    NO dynamic derivation is emitted, so nothing
    //                       re-runs. Not covered, and the failure is LOUD:
    //                       the task dies in the sandbox on the missing
    //                       include rather than shipping a wrong artifact.
    //
    // The loud half is acceptable and the silent half does not exist, which
    // is the property that matters. Saying "covered by design" of both was
    // wrong.
    //
    // GATED ON THE FILE BEING DECLARED VIRTUAL, never on the read failing.
    // A source that is simply missing is a real defect and must still fail
    // loudly; swallowing every NotFound here would turn every genuinely
    // absent header into a silently under-declared task, which is the
    // failure shape this whole module exists to prevent.
    //
    // Asked before the read and not after it fails: the first pass meets
    // every generated header of every compile here, and each paid for an
    // open that failed and an error written out and thrown away.
    // One question for both: the file's key, and whether anything is there.
    let there = meta(path);
    let key = there.and_then(Meta::key);
    if there.is_none() && is_declared_virtual(path, virtual_paths.map(|v| v.made)) {
        return Ok(Source::New(Arc::new(Resolved {
            read,
            key,
            made: Vec::new(),
            includes: Box::new([]),
            dotdot_dirs: Arc::new([]),
            scan: None,
            plain: true,
            held: Default::default(),
            next: None,
        })));
    }
    let scan = scan_directives_keyed(path, key)?;
    let errors = PROBE_ERRORS.load(std::sync::atomic::Ordering::Relaxed);
    // Quoted includes resolve from where the file was REACHED (spelled),
    // which differs from the canonical parent when the file was reached
    // through a symlink; see the caller.
    let parent_dir = spelled.parent().unwrap_or_else(|| path.parent().unwrap());
    let mut result: Vec<&'static Reached> = Vec::new();

    // A HEADER REACHED THROUGH A SYMLINKED DIRECTORY IS DECLARED TWICE: at
    // its canonical path, which is what the cache and dedup key on, and at
    // the path AS SPELLED by the include dir plus the directive, which is
    // what the compiler will open inside the task sandbox. The sandbox
    // reproduces files, not the symlinks between them: alsa-lib's make runs
    // `ln -s ../include include/alsa` and its headers say
    // `#include <alsa/sound/type_compat.h>`; canonical alone put the file
    // at include/sound/type_compat.h and the compile died "No such file"
    // (2026-08-23, the first make package through the compiler drop-in).
    // A store-path spelling is not added: symlinks inside a store object
    // are the store's own business and the object is mounted whole. Any
    // other absolute spelling is kept, because the compiler drop-in keeps
    // its `-I` absolute under the exact mirror (`/build/<src>/build/include`)
    // and the spelled path is still the one the compiler opens: rdma-core
    // links every public header into build/include and its compiles died
    // `ccan/str.h: No such file` when only relative spellings were kept
    // (configuration B, 2026-09-05; the same command with a relativized
    // `-I` on configuration A carried both spellings).
    let mut dotdot_dirs: Vec<PathBuf> = Vec::new();
    {
        let mut push_both = |head: &Path, tail: &Path, canonical: PathBuf| {
            let raw = head.join(tail);
            // THE DIRECTORIES THE COMPILER WALKS THROUGH, which no input
            // names. Recorded from the RAW join, before normalization
            // collapses the `..` that makes them necessary.
            for dir in dotdot_prefixes(&raw) {
                if !dotdot_dirs.contains(&dir) {
                    dotdot_dirs.push(dir);
                }
            }
            // Nearly every include joins to a path with nothing to remove
            // and resolves to that same path: the bytes say so without a
            // walk of either. A difference in bytes is still asked of the
            // paths, which read `a//b` and `a/b` as one.
            let spelled = if is_lexically_normal(&raw) {
                raw
            } else {
                without_climbs(&raw, &canonical)
            };
            if path_bytes(&spelled) != path_bytes(&canonical)
                && (spelled.is_absolute() != canonical.is_absolute() || spelled != canonical)
                && !spelled.starts_with("/nix/store")
            {
                result.push(reached(&spelled));
                // The step declares a file by its path from the working
                // directory, so where both names say one place, one says it.
                // The other was walked again, to the same files.
                if crate::real_path::is_spelled_real(&spelled, &canonical) {
                    return;
                }
            }
            result.push(reached(&canonical));
        };
        for (d, &name) in scan.directives.iter().zip(&scan.names) {
            let map = virtual_paths.and_then(|v| v.for_name(name));
            if d.next {
                // The search goes on after the directory this file was found
                // in, or starts over when it was found beside its includer.
                // Which one happened is not known here, so every directory's
                // copy is declared.
                for i in include_dirs {
                    if let Some(p) = try_resolve(i, &d.name, map) {
                        push_both(i, &d.name, p);
                    }
                }
                continue;
            }
            if d.quoted {
                if let Some(p) = try_resolve(parent_dir, &d.name, map) {
                    push_both(parent_dir, &d.name, p);
                    continue;
                }
            }
            let from = if d.quoted { 0 } else { known.quoted_only };
            if let Some((i, p)) = resolve_first(&include_dirs[from..], known, &d.name, map) {
                push_both(i, &d.name, p);
            }
        }
    }

    let mut made = Vec::new();
    let kept_under = key.and(known.list).filter(|_| keep).and_then(|_| {
        made_of(scan, virtual_paths, |_, group| {
            made.push(group);
            true
        })
    });
    // What the build has yet to write may turn out to be a directory, which
    // is no header, so an answer that names such a file is not kept.
    let written = |v: &VirtualPaths| {
        let mut names = scan.names.iter();
        names.all(|&n| v.group(n).all(|(_, made)| meta(made).is_some()))
    };
    let answer = Arc::new(Resolved {
        read,
        key,
        includes: result.into_iter().map(|r| (r.id, r)).collect(),
        dotdot_dirs: dotdot_dirs.into(),
        scan: Some(scan),
        plain: scan.computed_unresolvable.is_empty()
            && scan.macro_aliases.is_empty()
            && scan.macro_uses.is_empty(),
        held: Default::default(),
        next: None,
        made,
    });
    if kept_under.is_some()
        && errors == PROBE_ERRORS.load(std::sync::atomic::Ordering::Relaxed)
        && (answer.made.is_empty() || virtual_paths.is_some_and(written))
    {
        known.found.borrow_mut().push((file.id, answer.clone()));
    }
    Ok(Source::New(answer))
}

/// Gives `group` the `VirtualPaths::group_of` of each directive the map can
/// answer, with its place among them, while it returns true. How many there
/// are, or None where it stopped or a number does not say what the map answers.
fn made_of(
    scan: &ScanResult,
    virtual_paths: Option<&VirtualPaths>,
    mut group: impl FnMut(usize, u64) -> bool,
) -> Option<usize> {
    let mut n = 0;
    if let Some(v) = virtual_paths {
        for &name in &scan.names {
            match v.group_of(name)? {
                0 => {}
                g if group(n, g) => n += 1,
                _ => return None,
            }
        }
    }
    Some(n)
}

/// Directories a `..` include SPELLING in one of these files has to walk
/// through, so a caller materializing only declared inputs can create them.
///
/// SEEDS ONLY, not the whole include graph. The shape this exists for is a
/// generated one-line source, and this is called on the path whose whole
/// purpose is skipping a full walk. A nested header spelling a `..` include
/// is not covered, and no package has shown one.
///
/// Resolution failures are skipped rather than reported: a directory that
/// cannot be derived leaves the caller exactly where it was, while refusing
/// here would fail a build over a diagnostic aid.
///
/// A walk over the same files answers this as it goes (`Scan::dotdot_dirs`);
/// this is for a caller whose dependency list came from a depfile instead.
pub fn seed_dotdot_dirs(
    cmdline: &str,
    files: &[PathBuf],
    virtual_paths: Option<&dyn Files>,
) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let Ok(include_dirs) = gcc_include_parser::parse_include_dirs(cmdline) else {
        return out;
    };
    let files: Vec<(&Path, &Path)> = files.iter().map(|f| (&**f, &**f)).collect();
    for d in dotdot_dirs_of_each(&include_dirs, &files, virtual_paths)
        .iter()
        .flat_map(|dirs| dirs.iter())
    {
        if !out.contains(d) {
            out.push(d.clone());
        }
    }
    out
}

/// `seed_dotdot_dirs` for each file by itself, in the order given: where it is
/// in the build, and what is there, which for one a step makes is elsewhere.
pub fn dotdot_dirs_of_each(
    IncludeDirs { dirs, quoted_only }: &IncludeDirs,
    files: &[(&Path, &Path)],
    virtual_paths: Option<&dyn Files>,
) -> Vec<Arc<[PathBuf]>> {
    let none = || Arc::from([]);
    let virtual_paths = virtual_paths.map(VirtualPaths::unscreened);
    let dirs_climb = dirs.iter().any(|d| holds_dotdot(d));
    let known = std::cell::LazyCell::new(|| Dirs::of(dirs, *quoted_only));
    let climbs_of = |f: &Path, read: &Path| {
        // A climb is spelled in a directory or in the directive joined to it:
        // where neither has one there is nothing to resolve.
        let climbs = || {
            scan_directives(read).is_ok_and(|s| s.directives.iter().any(|d| holds_dotdot(&d.name)))
        };
        if !dirs_climb && !holds_dotdot(f) && !climbs() {
            return none();
        }
        resolve_includes(
            reached(read),
            reached(f),
            dirs,
            &known,
            virtual_paths.as_ref(),
            true,
        )
        .map_or_else(|_| none(), |source| source.dotdot_dirs.clone())
    };
    files.iter().map(|(f, read)| climbs_of(f, read)).collect()
}

/// Whether two dots stand together in `p`: true of every path with a `..`
/// component, and of a few without.
pub fn holds_dotdot(p: &Path) -> bool {
    path_bytes(p).windows(2).any(|w| w == b"..")
}

/// The directories a `..` spelling has to ENTER, none if it has no `..`.
///
/// A path like `/build/source/kernel/x86_64/../generic/impl.c` is resolved by
/// the kernel component by component, so `kernel/x86_64` must EXIST as a
/// directory even though nothing is read from it. Inside a task sandbox only
/// declared inputs are materialized, so a sibling directory that contributes
/// no input is absent and the open fails ENOENT - naming the whole dotdot
/// path, which reads as the included file being missing when the file is
/// present at its resolved location.
///
/// openblas spells 2,602 of its kernels this way: cmake writes a one-line
/// `.c` into the build tree whose only content is
/// `#include "<src>/kernel/x86_64/../generic/imatcopy_ct.c"`.
///
/// `a/../b/../c.h` enters `a` and `b`. A climb out of a link goes on from
/// where the link leads. A leading `..` enters nothing that could be missing,
/// and a path that begins with one is not answered: its caller makes it
/// absolute, or takes the climbs off.
pub fn dotdot_prefixes(raw: &Path) -> Vec<PathBuf> {
    use std::path::Component;
    let mut entered = Vec::new();
    // Asked of every include of every compile, and nearly none holds a `..`.
    if !holds_dotdot(raw) || raw.starts_with("..") {
        return entered;
    }
    let mut at = PathBuf::new();
    let mut named = false;
    for part in raw.components() {
        if part != Component::ParentDir {
            at.push(part);
            named = true;
            continue;
        }
        if std::mem::take(&mut named) && at.file_name().is_some() {
            entered.push(at.clone());
        }
        if crate::real_path::is_link(&at) == Some(true) {
            if let Ok(to) = real_path(&at) {
                at = to;
            }
        }
        if !at.pop() {
            break;
        }
    }
    entered
}

#[cfg(test)]
mod virtual_lookup_agreement_tests {
    use super::{canonicalize_cached, is_declared_virtual};
    use rustc_hash::FxHashMap as HashMap;
    use std::path::{Path, PathBuf};

    /// One map asked with the build directory answers every path as a map
    /// holding each entry under both names would, and tells its groups from
    /// those of the same map asked without one.
    #[test]
    fn a_path_in_the_build_directory_finds_its_relative_name() {
        let dir = Path::new("/b/d");
        let keys = ["x.h", "g/x.h", "../x.h", "/s/x.h", "/b/d/abs/x.h", "g/.h"];
        let map: HashMap<PathBuf, PathBuf> = keys
            .iter()
            .enumerate()
            .map(|(i, k)| (PathBuf::from(k), PathBuf::from(format!("/made/{i}"))))
            .collect();
        let both: HashMap<PathBuf, PathBuf> = map
            .iter()
            .flat_map(|(k, v)| [(dir.join(k), v.clone()), (k.clone(), v.clone())])
            .collect();
        let made = super::Made::within(&map, dir);
        let pieces = [
            "/b/d", "/b", "/s", "/", "//", "/./", "..", ".", "g", "abs", "x.h", ".h",
        ];
        let mut asked = vec![String::new()];
        let mut hits = 0;
        for _ in 0..5 {
            asked = asked
                .iter()
                .flat_map(|a| pieces.map(|p| format!("{a}{p}")))
                .collect();
            for p in asked.iter().map(Path::new) {
                assert_eq!(made.get(p), both.get(p).map(PathBuf::as_path), "{p:?}");
                hits += usize::from(made.get(p).is_some());
            }
        }
        assert!(hits > 100, "{hits}");
        let name = super::name_id(Path::new("x.h"));
        let group = |v: super::VirtualPaths| v.group_of(name).unwrap();
        let elsewhere = super::Made::within(&map, Path::new("/e"));
        let groups = [
            group(super::VirtualPaths::new(&map)),
            group(super::VirtualPaths::new(made)),
            group(super::VirtualPaths::new(elsewhere)),
        ];
        assert!(groups[0] != groups[1] && groups[1] != groups[2] && groups[0] != groups[2]);
        assert_eq!(groups[1], group(super::VirtualPaths::new(made)));

        // A map that keeps its names is one group with one that does not.
        struct Kept<'a>(&'a HashMap<PathBuf, PathBuf>, super::Names);
        impl super::Files for Kept<'_> {
            fn get(&self, path: &Path) -> Option<&Path> {
                super::Files::get(self.0, path)
            }
            fn entries<'a>(&'a self) -> Box<dyn Iterator<Item = (&'a Path, &'a Path)> + 'a> {
                self.0.entries()
            }
            fn names(&self) -> Option<&super::Names> {
                Some(&self.1)
            }
        }
        let kept = Kept(&map, super::Names::of(&map));
        for (dir, number) in [(dir, groups[1]), (Path::new("/e"), groups[2])] {
            let v = super::VirtualPaths::new(super::Made::within(&kept, dir));
            assert_eq!(v.group_of(name), Some(number));
            let mut held: Vec<_> = v.group(name).map(|(key, _)| key).collect();
            held.sort();
            let ours = ["/b/d/abs/x.h", "/s/x.h", "../x.h", "g/x.h", "x.h"];
            assert_eq!(held, ours.map(Path::new));
            assert_eq!(v.group_of(super::name_id(Path::new("y.h"))), Some(0));
        }

        // What a path remembers of one map is not told of another.
        let one = |at: &str| HashMap::from_iter([(PathBuf::from("g/x.h"), PathBuf::from(at))]);
        let (first, second) = (one("/s/1/x.h"), one("/s/2/x.h"));
        let ways = [
            super::Made::within(&first, dir),
            super::Made::within(&second, dir),
            super::Made::within(&first, Path::new("/e")),
            super::Made::from(&second),
        ];
        for made in ways.iter().chain(ways.iter().rev()) {
            let v = super::VirtualPaths::new(*made);
            for path in ["g/x.h", "/b/d/g/x.h", "/e/g/x.h", "h/x.h", "g/y.h"].map(Path::new) {
                let at = v.made_at(super::reached(path)).map(|r| &*r.path);
                assert_eq!(at, made.get(path), "{path:?}");
            }
        }
    }

    /// THE TWO LOOKUPS DISAGREE ON WHAT THEY ARE ASKED AND AGREE ON WHAT IS
    /// RETURNED, and only the second is load-bearing.
    ///
    /// `canonicalize_cached` probes the map verbatim and then lexically
    /// normalized; `is_declared_virtual` probes verbatim only. A `.` spelling
    /// is not the case that separates them - Rust's `Path` equality compares
    /// COMPONENTS and skips `CurDir`, so `gen/./version.h` and
    /// `gen/version.h` are already the same key. Only `..` survives into the
    /// component list and therefore only `..` can miss.
    ///
    /// It is safe because everything downstream asks about the path the
    /// resolver RETURNED rather than the one it was given. This pins that
    /// property, so a caller that ever passes the probe instead fails here
    /// rather than in a package.
    #[test]
    fn a_dotdot_spelling_resolves_to_a_path_the_skip_check_recognises() {
        let declared = PathBuf::from("gen/version.h");
        let vp: HashMap<PathBuf, PathBuf> =
            HashMap::from_iter([(declared.clone(), declared.clone())]);

        let probe = PathBuf::from("gen/sub/../version.h");
        let resolved = canonicalize_cached(probe.clone(), Some(&vp))
            .expect("the normalized probe must resolve")
            .expect("a declared virtual path resolves without existing");

        // The resolver answers with the DECLARED spelling, which is the one
        // the upload filter recognizes.
        assert_eq!(resolved, declared);
        assert!(is_declared_virtual(&resolved, Some(&vp)));

        // The PROBE is not a key, which is the asymmetry. Asking with it
        // would declare a header and then try to upload a file that never
        // existed - the shape of svt-av1's canonicalize failure.
        assert!(
            !is_declared_virtual(&probe, Some(&vp)),
            "the asymmetry is gone; the resolver's second probe is now redundant"
        );
    }

    /// WHICH SPELLINGS ARE EVEN DIFFERENT, measured rather than assumed,
    /// because the answer is position-dependent and the wrong half of it
    /// makes the map look broken when it is not.
    ///
    /// Rust normalizes an INTERIOR `.` away in `Path`'s component-wise
    /// equality and PRESERVES a LEADING one, and never touches `..`:
    ///
    /// ```text
    /// gen/./x.h      == gen/x.h    true
    /// ./x.h          == x.h        false
    /// gen/sub/../x.h == gen/x.h    false
    /// ```
    ///
    /// So the map's verbatim probe already answers for an interior dot, and
    /// the resolver's second, normalizing probe earns its keep only for a
    /// LEADING dot and for `..`. A test that used an interior dot would show
    /// the two lookups agreeing and prove nothing.
    #[test]
    fn only_a_leading_dot_and_dotdot_are_different_keys() {
        let vp: HashMap<PathBuf, PathBuf> =
            HashMap::from_iter([(PathBuf::from("gen/x.h"), PathBuf::from("gen/x.h"))]);
        assert!(is_declared_virtual(Path::new("gen/./x.h"), Some(&vp)));
        assert!(!is_declared_virtual(Path::new("gen/sub/../x.h"), Some(&vp)));

        let root: HashMap<PathBuf, PathBuf> =
            HashMap::from_iter([(PathBuf::from("x.h"), PathBuf::from("x.h"))]);
        assert!(
            !is_declared_virtual(Path::new("./x.h"), Some(&root)),
            "a leading dot is a different key, which is why a header at the \
             build root with -I. needed the normalizing probe"
        );
    }

    /// A path the map does not hold, in any spelling, must not resolve
    /// virtually at all - otherwise a genuinely missing header would be
    /// declared instead of failing loudly.
    #[test]
    fn an_undeclared_path_does_not_resolve_virtually() {
        let vp: HashMap<PathBuf, PathBuf> = HashMap::from_iter([(
            PathBuf::from("gen/version.h"),
            PathBuf::from("gen/version.h"),
        )]);
        let got = canonicalize_cached(PathBuf::from("gen/other.h"), Some(&vp)).unwrap();
        assert!(
            got.is_none(),
            "an undeclared absent header must not resolve"
        );
        assert!(!is_declared_virtual(Path::new("gen/other.h"), Some(&vp)));
    }

    /// THE FILE-NAME SCREEN MUST NEVER SKIP A HIT. A key named `x.h` is found
    /// through the second include dir, verbatim and through a `..` spelling
    /// that only the normalized probe matches; a name no key ends in skips
    /// the map; a spelling with no file name always asks it.
    #[test]
    fn the_file_name_screen_keeps_every_virtual_hit() {
        let vp: HashMap<PathBuf, PathBuf> = HashMap::from_iter([(
            PathBuf::from("nn-screen-gen/x.h"),
            PathBuf::from("nn-screen-gen/x.h"),
        )]);
        let v = super::VirtualPaths::new(&vp);
        let heads = [
            PathBuf::from("nn-screen-nowhere"),
            PathBuf::from("nn-screen-gen"),
        ];
        for tail in ["x.h", "sub/../x.h"] {
            let got = super::resolve_first(
                &heads,
                &super::Dirs::none(),
                Path::new(tail),
                v.for_tail(Path::new(tail)),
            );
            assert_eq!(
                got,
                Some((&heads[1], PathBuf::from("nn-screen-gen/x.h"))),
                "{tail} must resolve virtually through the second dir"
            );
        }
        // `-I.` joins to `./nn-screen-gen/x.h`, a key only normalizing finds.
        let dot = [PathBuf::from(".")];
        assert_eq!(
            super::resolve_first(
                &dot,
                &super::Dirs::none(),
                Path::new("nn-screen-gen/x.h"),
                v.for_tail(Path::new("nn-screen-gen/x.h"))
            ),
            Some((&dot[0], PathBuf::from("nn-screen-gen/x.h")))
        );
        assert!(v.for_tail(Path::new("y.h")).is_none());
        assert!(v.for_tail(Path::new("sub/..")).is_some());
    }
}

#[cfg(test)]
mod dotdot_prefixes_tests {
    use super::dotdot_prefixes;
    use std::path::{Path, PathBuf};

    #[test]
    fn each_directory_climbed_out_of_is_entered() {
        for (raw, entered) in [
            // openblas: nothing is read from `kernel/x86_64`.
            (
                "/b/src/kernel/x86_64/../generic/impl.c",
                &["/b/src/kernel/x86_64"][..],
            ),
            ("/b/src/kernel/impl.c", &[]),
            ("a/b/../c/../d.h", &["a/b", "a/c"]),
            ("/a/b/../../c/../d.h", &["/a/b", "/c"]),
            // The empty path would be the current directory.
            ("../include/x.h", &[]),
            ("a/../../x.h", &["a"]),
        ] {
            let entered: Vec<PathBuf> = entered.iter().map(PathBuf::from).collect();
            assert_eq!(dotdot_prefixes(Path::new(raw)), entered, "{raw}");
        }
    }

    #[test]
    fn a_climb_out_of_a_link_goes_on_from_where_it_leads() {
        let top = std::env::temp_dir().join(format!("nn-climb-link-{}", std::process::id()));
        std::fs::create_dir_all(top.join("a")).unwrap();
        std::fs::create_dir_all(top.join("far/inc")).unwrap();
        let top = std::fs::canonicalize(top).unwrap();
        std::os::unix::fs::symlink("../far/inc", top.join("a/linc")).unwrap();
        let entered = dotdot_prefixes(&top.join("a/linc/../sub/../x.h"));
        std::fs::remove_dir_all(&top).unwrap();
        assert_eq!(entered, [top.join("a/linc"), top.join("far/sub")]);
    }
}

/// Whether `lexical_normalize` would hand `p` back byte for byte: no
/// component is `.` or `..`, no separator is doubled and none ends it. A
/// name that only begins with a dot is taken for one that might, and goes
/// the long way.
pub(crate) fn is_lexically_normal(p: &Path) -> bool {
    are_normal(path_bytes(p))
}

/// `dir.join(path)` in its normal form, for a `dir` that is in its own.
fn normal_from(dir: &Path, path: &Path) -> PathBuf {
    let (dir, below) = climbed(dir, path);
    let joined = dir.join(below);
    match is_lexically_normal(&joined) {
        true => joined,
        false => lexical_normalize(&joined),
    }
}

/// What follows the climb `path` begins with.
pub fn past_climb(path: &[u8]) -> Option<&[u8]> {
    past(b"../", path)
}

/// `path` after `step`. After `..//` it would read as an absolute path, and is
/// left as it is.
fn past<'a>(step: &[u8], path: &'a [u8]) -> Option<&'a [u8]> {
    let below = path.strip_prefix(step)?;
    (!below.starts_with(b"/")).then_some(below)
}

/// `dir` and `path` without the climbs `path` begins with, as far as `dir`
/// has directories to leave.
pub(crate) fn climbed<'a>(mut dir: &'a Path, mut path: &'a Path) -> (&'a Path, &'a Path) {
    use std::os::unix::ffi::OsStrExt as _;
    while let (Some(below), Some(above)) = (past_climb(path_bytes(path)), dir.parent()) {
        (dir, path) = (above, Path::new(std::ffi::OsStr::from_bytes(below)));
    }
    (dir, path)
}

fn are_normal(b: &[u8]) -> bool {
    b.is_empty() || are_plain(b)
}

/// Whether taking `p` apart and putting it together again gives the same
/// bytes: no component is empty, `.` or `..`, and no slash ends it.
pub fn is_plain(p: &Path) -> bool {
    are_plain(path_bytes(p))
}

fn are_plain(b: &[u8]) -> bool {
    // Every pair is asked, with no way out early: the compiler then asks them
    // sixteen at a time, and nearly every path needs no more.
    let parted = b.windows(2).fold(false, |found, w| {
        found | (w[0] == b'/') & ((w[1] == b'/') | (w[1] == b'.'))
    });
    if !parted && b.first().is_some_and(|c| *c != b'.') {
        return b.last() != Some(&b'/');
    }
    // A name such as `.libs` is as good as another.
    let goes = |name: &[u8]| matches!(name, b"" | b"." | b"..");
    let mut names = b.strip_prefix(b"/").unwrap_or(b).split(|c| *c == b'/');
    !names.any(goes)
}

/// Remove `.` and collapse `a/..` components without touching the
/// filesystem, so a symlink in the path is NOT followed - that is the point.
pub(crate) fn lexical_normalize(p: &Path) -> PathBuf {
    use std::os::unix::ffi::OsStrExt as _;
    // Nearly every path is spelled so already, but for a `./` of an `-I.` and
    // climbs it begins with.
    let mut from = path_bytes(p);
    while let Some(rest) = past(b"./", from) {
        from = rest;
    }
    let mut below = from;
    while let Some(rest) = past_climb(below) {
        below = rest;
    }
    if !below.is_empty() && are_normal(below) {
        return Path::new(std::ffi::OsStr::from_bytes(from)).to_path_buf();
    }
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                let last_is_parent = out
                    .components()
                    .next_back()
                    .is_some_and(|c| c == std::path::Component::ParentDir);
                if last_is_parent || !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other),
        }
    }
    out
}

/// `raw`, which leads to the file `real`, without a climb in it. One out of a
/// link goes to the directory above what the link names, which is not the one
/// above the link. That place is given only where the file is found there: one
/// the build has yet to make is known by its lexical path alone.
fn without_climbs(raw: &Path, real: &Path) -> PathBuf {
    let lexical = lexical_normalize(raw);
    let leads = |p: &Path| real_path(p).is_ok_and(|p| p == real);
    if dotdot_after_a_name(&lexical, raw) && !leads(&lexical) {
        if let (Some(dir), Some(name)) = (raw.parent(), raw.file_name()) {
            let there = real_path(dir).map(|dir| dir.join(name));
            if let Some(there) = there.ok().filter(|there| leads(there)) {
                return there;
            }
        }
    }
    lexical
}

/// Whether `raw`, spelled `lexical` without them, has a climb that takes a
/// name away again.
fn dotdot_after_a_name(lexical: &Path, raw: &Path) -> bool {
    let climbs = |p: &Path| {
        p.components()
            .filter(|c| *c == std::path::Component::ParentDir)
            .count()
    };
    holds_dotdot(raw) && climbs(raw) != climbs(lexical)
}

/// `head.join(tail)` resolved as `canonicalize_cached` resolves it, memoized
/// by the PAIR rather than by the joined path.
///
/// The include search probes every include dir for every spelling, so the
/// joined-path cache held one owned path per (dir, spelling) pair, misses
/// included: about 138 bytes an entry measured on a fixture whose keys were
/// 48 bytes, and a translation-unit set whose `-I` lists differ meets most of
/// dirs x spellings. Interning both halves stores each path once and each
/// pair as twelve bytes. Answers are the same function of the same probe;
/// only a probe that fails with an I/O error is left uncached, as before.
fn try_resolve(head: &Path, tail: &Path, virtual_paths: Option<Made>) -> Option<PathBuf> {
    resolve_first(&[head], &Dirs::none(), tail, virtual_paths).map(|(_, p)| p)
}

/// The first of `heads` under which `tail` resolves, with what it resolves
/// to: `try_resolve` over each head in order.
///
/// One include is searched against every include dir, so the memo's read
/// lock and the spelling's id are taken once for the list rather than once
/// per dir, the disk's answers are memoized under one write lock when the
/// search ends, and the joined candidate is built only for a question that
/// needs it (the virtual map, or a memo miss) in one reused buffer. Per dir
/// the answer is unchanged: the virtual map first, then the memo, then the
/// disk.
///
/// `known` is `Dirs::of` the same `heads`, or of a list they are all but the
/// first of, or `Dirs::none()`. A dir's id in
/// the memo is then read from it: finding the id hashes the dir's whole
/// path, and it was found again for every dir of every include. A block that
/// has answered for this spelling is asked once and not dir by dir: a
/// compile searched through the compiler wrapper's directories has a hundred
/// of them, and a name none holds was looked up in every one for each file
/// that includes it. A block's answer is the disk's alone, so it is read and
/// kept only for a spelling the virtual map cannot hold (`virtual_paths` is
/// then None: `VirtualPaths::for_tail`), and kept only when every probe before
/// the answer succeeded.
fn resolve_first<'h, H: AsRef<Path>>(
    heads: &'h [H],
    known: &Dirs,
    tail: &Path,
    virtual_paths: Option<Made>,
) -> Option<(&'h H, PathBuf)> {
    let blocks: &[u32] = if virtual_paths.is_none() {
        &known.blocks
    } else {
        &[]
    };
    let split = heads.len() - blocks.len() * BLOCK;
    let before = known.ids.len().saturating_sub(heads.len());
    let mut joined = PathBuf::new();
    let join = |buf: &mut PathBuf, head: &Path| {
        buf.clear();
        buf.push(head);
        buf.push(tail);
    };
    let mut cache = Some(PAIR_CACHE.read().unwrap());
    let mut t = cache.as_ref().and_then(|c| c.id(tail));
    let mut probed: Vec<(&Path, Option<PathBuf>)> = Vec::new();
    let mut learned: Vec<(u32, Option<(u32, PathBuf)>)> = Vec::new();
    let mut by_name: Vec<(&Path, PathBuf)> = Vec::new();
    let mut found = None;
    let spans = std::iter::once((None, 0..split)).chain(
        blocks
            .iter()
            .enumerate()
            .map(|(k, &b)| (Some(b), split + k * BLOCK..split + (k + 1) * BLOCK)),
    );
    for (block, span) in spans {
        if let Some(b) = block {
            let c = cache.get_or_insert_with(|| PAIR_CACHE.read().unwrap());
            if t.is_none() {
                t = c.id(tail);
            }
            if let Some(&(at, v)) = t.and_then(|t| c.firsts.get(&(b, t))) {
                #[cfg(test)]
                BLOCK_ANSWERS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if v == PAIR_MISS {
                    continue;
                }
                found = Some((
                    &heads[span.start + at as usize],
                    c.names[v as usize].to_path_buf(),
                ));
                break;
            }
        }
        let mut sure = true;
        let mut hit = None;
        for (at, head) in heads[span.clone()].iter().map(AsRef::as_ref).enumerate() {
            if virtual_paths.is_some() {
                join(&mut joined, head);
                if let Some(answer) = virtual_answer(&joined, virtual_paths) {
                    match answer {
                        Some(p) => {
                            hit = Some((at, p));
                            break;
                        }
                        None => continue,
                    }
                }
            }
            let c = cache.get_or_insert_with(|| PAIR_CACHE.read().unwrap());
            if t.is_none() {
                t = c.id(tail);
            }
            let h = known.ids.get(before + span.start + at).copied();
            if let (Some(h), Some(t)) = (h.or_else(|| c.id(head)), t) {
                if let Some(&v) = c.pairs.get(&(h, t)) {
                    if v == PAIR_MISS {
                        continue;
                    }
                    hit = Some((at, c.names[v as usize].to_path_buf()));
                    break;
                }
            }
            cache = None;
            if crate::listed_dirs::lacks(head, tail) {
                probed.push((head, None));
                continue;
            }
            join(&mut joined, head);
            let Ok(result) = probe_there(&joined) else {
                PROBE_ERRORS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                sure = false;
                continue;
            };
            if result.is_none() {
                match probe_by_name(&joined) {
                    Ok(None) => {}
                    Ok(Some(p)) => by_name.push((head, p)),
                    Err(_) => {
                        PROBE_ERRORS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        sure = false;
                    }
                }
            }
            let got = result.clone();
            probed.push((head, result));
            if let Some(p) = got {
                hit = Some((at, p));
                break;
            }
        }
        if let (Some(b), true) = (block, sure) {
            learned.push((b, hit.as_ref().map(|(at, p)| (*at as u32, p.clone()))));
        }
        if let Some((at, p)) = hit {
            found = Some((&heads[span.start + at], p));
            break;
        }
    }
    drop(cache);
    if !probed.is_empty() || !learned.is_empty() {
        let mut w = PAIR_CACHE.write().unwrap();
        let t = w.intern(tail);
        for (head, result) in probed {
            let h = w.intern(head);
            let v = result.as_deref().map_or(PAIR_MISS, |p| w.intern(p));
            w.pairs.insert((h, t), v);
        }
        for (b, first) in learned {
            let v = first.map_or((PAIR_MISS, PAIR_MISS), |(at, p)| (at, w.intern(&p)));
            w.firsts.insert((b, t), v);
        }
        for (head, p) in by_name {
            let (h, v) = (w.intern(head), w.intern(&p));
            w.by_name.insert((h, t), v);
        }
    }
    // Only where no directory has it: gcc goes on to the next one where a
    // directory lacks what the name climbs out of.
    if found.is_none() {
        let c = PAIR_CACHE.read().unwrap();
        if let Some(t) = c.id(tail).filter(|_| !c.by_name.is_empty()) {
            found = heads.iter().find_map(|head| {
                let v = c.by_name.get(&(c.id(head.as_ref())?, t))?;
                Some((head, c.names[*v as usize].to_path_buf()))
            });
        }
    }
    found
}

/// How many include dirs one remembered answer covers.
const BLOCK: usize = 32;

/// What a walk learns of its include dirs before it reads a file: each
/// dir's id in the include-search memo, in order, and the blocks that end
/// the list (`dir_blocks`).
pub struct Dirs {
    ids: Vec<u32>,
    blocks: Vec<u32>,
    /// `IncludeDirs::quoted_only`. No block holds one of these.
    quoted_only: usize,
    /// The list's own number, by its dirs' ids in order and `quoted_only`: what a file's
    /// resolved includes are kept under (`RESOLVED`).
    list: Option<u32>,
    /// The list's answers as they were when the walk began, and those it adds
    /// when it ends.
    kept: Arc<Answers>,
    found: std::cell::RefCell<Vec<(u32, Arc<Resolved>)>>,
    /// Files answered from `kept`: each is a parse not asked for again.
    hits: std::cell::Cell<u64>,
}

impl Drop for Dirs {
    fn drop(&mut self) {
        SCAN_HITS.fetch_add(self.hits.get(), std::sync::atomic::Ordering::Relaxed);
        let found = self.found.take();
        if let Some(list) = self.list.filter(|_| !found.is_empty()) {
            keep_resolved(list, found);
        }
    }
}

impl Dirs {
    /// For a caller that asks about a file or two: every id is looked up as
    /// it is needed and no block answers.
    pub fn none() -> Dirs {
        Dirs {
            ids: Vec::new(),
            blocks: Vec::new(),
            quoted_only: 0,
            list: None,
            kept: Default::default(),
            found: Default::default(),
            hits: Default::default(),
        }
    }

    pub fn of(heads: &[PathBuf], quoted_only: usize) -> Dirs {
        let known: Option<Vec<u32>> = {
            let c = PAIR_CACHE.read().unwrap();
            heads.iter().map(|h| c.id(h)).collect()
        };
        let ids = known.unwrap_or_else(|| {
            let mut w = PAIR_CACHE.write().unwrap();
            heads.iter().map(|h| w.intern(h)).collect()
        });
        let mut key = Cow::Borrowed(&*ids);
        if quoted_only != 0 {
            // No dir has the first of these for its id.
            key.to_mut().extend([u32::MAX, quoted_only as u32]);
        }
        let known = PAIR_CACHE.read().unwrap().lists.get(&*key).copied();
        let list = known.unwrap_or_else(|| {
            let mut w = PAIR_CACHE.write().unwrap();
            let next = u32::try_from(w.lists.len()).expect("fewer than 2^32 lists of dirs");
            *w.lists.entry((&*key).into()).or_insert(next)
        });
        let of_list = RESOLVED.read().unwrap().get(&list).cloned();
        Dirs {
            blocks: dir_blocks(&ids[quoted_only..]),
            quoted_only,
            ids,
            list: Some(list),
            kept: of_list.map_or_else(Default::default, |l| l.read().unwrap().clone()),
            found: Default::default(),
            hits: Default::default(),
        }
    }
}

/// How often a block answered for all its dirs, for the tests.
#[cfg(test)]
static BLOCK_ANSWERS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The ids of the whole blocks of `BLOCK` dirs that END `heads`, in order:
/// nothing for a shorter list. `heads` are the dirs' own ids. Counted from the end because that is where
/// lists agree: each compile's own `-I` dirs come first and differ, and the
/// directories every compile of a package is given follow them, so their
/// blocks are the same blocks for all of them. A block is its dirs in order.
fn dir_blocks(heads: &[u32]) -> Vec<u32> {
    let n = heads.len() / BLOCK;
    if n == 0 {
        return Vec::new();
    }
    let chunks = || heads[heads.len() - n * BLOCK..].chunks(BLOCK);
    {
        let c = PAIR_CACHE.read().unwrap();
        let known: Option<Vec<u32>> = chunks().map(|b| c.blocks.get(b).copied()).collect();
        if let Some(known) = known {
            return known;
        }
    }
    let mut w = PAIR_CACHE.write().unwrap();
    chunks()
        .map(|b| {
            let next = u32::try_from(w.blocks.len()).expect("fewer than 2^32 blocks of dirs");
            *w.blocks.entry(b.into()).or_insert(next)
        })
        .collect()
}

/// The files a build makes, by the path each is declared under, with where it
/// is read from. Given the build directory, one declared by a relative path is
/// found by its absolute name in there too.
#[derive(Clone, Copy)]
pub struct Made<'a> {
    map: &'a dyn Files,
    build_dir: Option<&'a Path>,
}

/// Paths that files are declared under, each with where the file is read from.
pub trait Files: Sync {
    fn get(&self, path: &Path) -> Option<&Path>;
    /// Each path with where its file is, in no order but the same each time.
    fn entries<'a>(&'a self) -> Box<dyn Iterator<Item = (&'a Path, &'a Path)> + 'a>;
    /// `Names::of` this, where it is kept.
    fn names(&self) -> Option<&Names> {
        None
    }
}

impl Files for HashMap<PathBuf, PathBuf> {
    fn get(&self, path: &Path) -> Option<&Path> {
        HashMap::get(self, path).map(PathBuf::as_path)
    }

    fn entries<'a>(&'a self) -> Box<dyn Iterator<Item = (&'a Path, &'a Path)> + 'a> {
        Box::new(self.iter().map(|(path, at)| (path.as_path(), at.as_path())))
    }
}

impl<'a> From<&'a dyn Files> for Made<'a> {
    fn from(map: &'a dyn Files) -> Self {
        let build_dir = None;
        Made { map, build_dir }
    }
}

impl<'a> From<&'a HashMap<PathBuf, PathBuf>> for Made<'a> {
    fn from(map: &'a HashMap<PathBuf, PathBuf>) -> Self {
        Made::from(map as &dyn Files)
    }
}

impl<'a> Made<'a> {
    /// A key that starts with `.` answers for its relative spelling alone: a
    /// graph's paths do not.
    pub fn within(map: &'a dyn Files, build_dir: &'a Path) -> Self {
        let build_dir = Some(build_dir);
        Made { map, build_dir }
    }

    pub fn get(&self, path: &Path) -> Option<&'a Path> {
        self.map.get(path).or_else(|| {
            let dir = self.build_dir.filter(|dir| under(path, dir))?;
            self.map.get(path.strip_prefix(dir).ok()?)
        })
    }
}

/// The caller's virtual map with the file names its keys end in.
///
/// The include search asks the map about every include dir for every
/// include, and the map hashes the whole joined path with SipHash: 47% of
/// the search's samples on a probe with a 5,000-entry map. A key equals a
/// candidate only if their last components are equal, and normalizing a
/// candidate keeps a last component that is a name, so a spelling whose
/// file name ends no key cannot hit under any include dir.
///
/// Building the set hashes every key, so it pays only where one map serves a
/// whole scan. `unscreened` is for a caller asking about a file or two: the
/// driver's climb pass calls `seed_dotdot_dirs` once per reached header with
/// the task's whole input map, and a set per call cost more than every
/// lookup it saved. A map that many walks are given keeps its own.
pub struct VirtualPaths<'a> {
    made: Made<'a>,
    names: Option<std::borrow::Cow<'a, Names>>,
    /// The map's entries, once one is asked for by its place.
    entries: std::cell::OnceCell<Vec<(&'a Path, &'a Path)>>,
    /// What the build directory adds to the number of each group.
    dir: u64,
}

/// The names the keys of a map end in, which stand while the map is as it is.
#[derive(Clone, Default)]
pub struct Names {
    groups: rustc_hash::FxHashMap<u32, Group>,
    /// A bit for each of `groups`: a walk asks of every include of every file
    /// it comes to, and nearly none names an entry.
    held: Vec<u64>,
}

/// The entries of the map whose keys end in one name, by their places in
/// `Files::entries`.
#[derive(Clone)]
struct Group {
    first: u32,
    more: Vec<u32>,
    /// Its number, from 1, once asked for.
    number: std::sync::OnceLock<u32>,
}

/// The number of every distinct group a `VirtualPaths` was asked for, by the
/// bytes of its entries.
static GROUPS: LazyLock<RwLock<rustc_hash::FxHashMap<Box<[u8]>, u32>>> =
    LazyLock::new(Default::default);

impl Names {
    pub fn of(map: &dyn Files) -> Self {
        let entries = map.entries();
        let mut names = Names::default();
        names.groups.reserve(entries.size_hint().0);
        let mut add = |name: u32, at: u32| {
            use std::collections::hash_map::Entry;
            let word = name as usize / 64;
            if word >= names.held.len() {
                names.held.resize(word + 1, 0);
            }
            names.held[word] |= 1 << (name % 64);
            match names.groups.entry(name) {
                Entry::Occupied(mut o) => o.get_mut().more.push(at),
                Entry::Vacant(v) => {
                    v.insert(Group {
                        first: at,
                        more: Vec::new(),
                        number: Default::default(),
                    });
                }
            }
        };
        let mut new = Vec::new();
        {
            let known = NAMES.read().unwrap();
            for ((key, _), at) in entries.zip(0..) {
                match key.last_name().map(|n| known.get(n.as_encoded_bytes())) {
                    Some(Some(&name)) => add(name, at),
                    Some(None) => new.push((key, at)),
                    None => {}
                }
            }
        }
        for (key, at) in new {
            add(name_id(key), at);
        }
        names
    }

    /// Whether a key ends in the name.
    fn holds(&self, name: u32) -> bool {
        let word = self.held.get(name as usize / 64);
        word.is_some_and(|w| w >> (name % 64) & 1 != 0)
    }
}

impl<'a> VirtualPaths<'a> {
    pub fn new(made: impl Into<Made<'a>>) -> Self {
        use std::borrow::Cow;
        let made = made.into();
        let names =
            (made.map.names()).map_or_else(|| Cow::Owned(Names::of(made.map)), Cow::Borrowed);
        Self {
            made,
            names: Some(names),
            entries: Default::default(),
            dir: (made.build_dir).map_or(0, |dir| (u64::from(reached(dir).id) + 1) << 32),
        }
    }

    pub fn unscreened(made: impl Into<Made<'a>>) -> Self {
        Self {
            made: made.into(),
            names: None,
            entries: Default::default(),
            dir: 0,
        }
    }

    /// The map, or None when no key can equal any head joined with `tail`.
    /// A spelling with no file name (`..`, `.`) always asks the map.
    fn for_tail(&self, tail: &Path) -> Option<Made<'a>> {
        self.for_name(name_id(tail))
    }

    /// `for_tail` of a path whose `name_id` this is.
    fn for_name(&self, name: u32) -> Option<Made<'a>> {
        let asks = name == 0 || self.names.as_ref().is_none_or(|names| names.holds(name));
        asks.then_some(self.made)
    }

    /// The entries whose keys end in the name.
    fn group(&self, name: u32) -> impl Iterator<Item = (&'a Path, &'a Path)> + '_ {
        let group = self
            .names
            .as_ref()
            .and_then(|names| names.groups.get(&name));
        group.into_iter().flat_map(|g| {
            let entries = self
                .entries
                .get_or_init(|| self.made.map.entries().collect());
            (std::iter::once(&g.first).chain(&g.more)).map(|&at| entries[at as usize])
        })
    }

    /// A number that is the same in two maps only where `group` is and the
    /// build directory, which says which of a file's names it answers for: 0
    /// where the group is empty, and None where it does not say what the map
    /// answers.
    fn group_of(&self, name: u32) -> Option<u64> {
        let names = self.names.as_ref().filter(|_| name != 0)?;
        if !names.holds(name) {
            return Some(0);
        }
        let number = names.groups[&name].number.get_or_init(|| {
            let mut entries: Vec<_> = self.group(name).collect();
            entries.sort();
            let mut bytes = Vec::new();
            for (key, made) in entries {
                for p in [key, made] {
                    bytes.extend_from_slice(path_bytes(p));
                    bytes.push(0);
                }
            }
            let known = GROUPS.read().unwrap().get(&*bytes).copied();
            known.unwrap_or_else(|| {
                let mut groups = GROUPS.write().unwrap();
                let next = u32::try_from(groups.len() + 1).expect("fewer than 2^32 groups");
                *groups.entry(bytes.into()).or_insert(next)
            })
        });
        Some(self.dir | u64::from(*number))
    }

    /// `Made::get` of the path. The map is asked again only where the entries
    /// of the path's name are not those of the last map asked.
    fn made_at(&self, of: &'static Reached) -> Option<&'static Reached> {
        let ask = || self.made.get(&of.path).map(reached);
        match self.group_of(of.name) {
            None => ask(),
            Some(0) => None,
            Some(group) => {
                let mut last = of.made.lock().unwrap();
                if last.0 != group {
                    *last = (group, ask());
                }
                last.1
            }
        }
    }
}

/// Value of a cached pair that resolved to nothing.
const PAIR_MISS: u32 = u32::MAX;

/// Interned paths and the (head, tail) -> result map over their ids.
#[derive(Default)]
struct PairCache {
    ids: rustc_hash::FxHashMap<PathKey, u32>,
    names: Vec<Arc<Path>>,
    pairs: rustc_hash::FxHashMap<(u32, u32), u32>,
    /// Those of the pairs with nothing there that have something where the
    /// climbs are taken from the text (`probe_by_name`), which are few.
    by_name: rustc_hash::FxHashMap<(u32, u32), u32>,
    /// Each block of include dirs a walk has searched, by its dirs' ids.
    blocks: rustc_hash::FxHashMap<Box<[u32]>, u32>,
    /// Each whole list a walk has searched, by its dirs' ids.
    lists: rustc_hash::FxHashMap<Box<[u32]>, u32>,
    /// (block, tail) -> the place in the block of the first dir the tail
    /// resolves under, with the result: `PAIR_MISS` twice for none.
    firsts: rustc_hash::FxHashMap<(u32, u32), (u32, u32)>,
}

/// An interned path hashed and compared as its bytes.
///
/// `Path`'s own Hash walks the path separator by separator so that `a//b`
/// and `a/b` agree, and it was the largest frame of the include search. Two
/// spellings of one directory now intern apart, which costs a duplicate
/// entry and changes no answer: each pair's value is the disk's answer for
/// the joined path, the same for either spelling.
struct PathKey(Arc<Path>);

fn path_bytes(p: &Path) -> &[u8] {
    p.as_os_str().as_encoded_bytes()
}

impl std::hash::Hash for PathKey {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        path_bytes(&self.0).hash(state)
    }
}

impl PartialEq for PathKey {
    fn eq(&self, other: &Self) -> bool {
        path_bytes(&self.0) == path_bytes(&other.0)
    }
}

impl Eq for PathKey {}

impl Borrow<[u8]> for PathKey {
    fn borrow(&self) -> &[u8] {
        path_bytes(&self.0)
    }
}

impl PairCache {
    fn id(&self, p: &Path) -> Option<u32> {
        self.ids.get(path_bytes(p)).copied()
    }

    fn intern(&mut self, p: &Path) -> u32 {
        if let Some(id) = self.id(p) {
            return id;
        }
        let id = u32::try_from(self.names.len())
            .ok()
            .filter(|&id| id != PAIR_MISS)
            .expect("fewer than 2^32 - 1 distinct include paths");
        let arc: Arc<Path> = Arc::from(p);
        self.names.push(arc.clone());
        self.ids.insert(PathKey(arc), id);
        id
    }
}

static PAIR_CACHE: LazyLock<RwLock<PairCache>> = LazyLock::new(Default::default);

/// `(pairs, interned paths, interned path bytes)` held by the include-search
/// memo, for the driver's progress tick: its size is a function of the
/// graph's include dirs, and a memo whose size is never printed is a claim
/// nobody can check. A block's answer for a spelling counts as a pair.
pub fn include_search_cache_stats() -> (u64, u64, u64) {
    let cache = PAIR_CACHE.read().unwrap();
    let bytes = cache.names.iter().map(|p| p.as_os_str().len() as u64).sum();
    let pairs = cache.pairs.len() + cache.firsts.len();
    (pairs as u64, cache.names.len() as u64, bytes)
}

// FxHash rather than SipHash: keys are long PathBufs probed a few times per
// include per include-dir, and hashing was 32% of driver CPU on the
// qtwebengine graph. Not DoS-facing - every key is a build-local path.
type PathCache = Arc<RwLock<rustc_hash::FxHashMap<PathBuf, Option<PathBuf>>>>;
static PATH_CACHE: LazyLock<PathCache> = LazyLock::new(Default::default);

pub fn canonicalize_cached<P>(
    path: P,
    virtual_paths: Option<&dyn Files>,
) -> Result<Option<PathBuf>, std::io::Error>
where
    P: AsRef<Path>,
    PathBuf: Borrow<P>,
    P: Hash + Eq,
{
    if let Some(answer) = virtual_answer(path.as_ref(), virtual_paths.map(Made::from)) {
        return Ok(answer);
    }
    {
        let cache = PATH_CACHE.read().unwrap();
        if let Some(cached) = cache.get(&path) {
            return Ok(cached.clone());
        }
    }
    let result = probe_disk(path.as_ref())?;
    let mut cache = PATH_CACHE.write().unwrap();
    cache.insert(path.as_ref().to_path_buf(), result.clone());
    Ok(result)
}

/// The virtual map's answer for `key`, or None when the map has none and the
/// disk must be asked. `Some(None)` is an answer: a declared directory.
fn virtual_answer(key: &Path, virtual_paths: Option<Made>) -> Option<Option<PathBuf>> {
    // Check virtual paths first if provided. Keyed lookup, not a pairwise
    // scan: PathBuf's Hash agrees with the Eq the scan used, and the map
    // grows with every materialized output, so the scan made each include
    // lookup O(V) - measured 25% of driver CPU in Components::next_back at
    // task 10,500 of the qtwebengine graph, the superlinear resolve climb.
    let virtual_paths = virtual_paths?;
    if let Some(actual_path) = virtual_paths.get(key) {
        return Some(virtual_hit(actual_path).then(|| actual_path.to_path_buf()));
    }
    normalized_answer(key, virtual_paths)
}

/// A VIRTUAL HIT BYPASSES THE DIRECTORY GUARD OF `probe_there`, so it is asked
/// of each. The guard at the filesystem lookup refuses a directory so the
/// include search falls through as the compiler's does; a path answered
/// from the virtual map never reaches it. A materialized store output
/// whose interior is a directory therefore resolved, and the walk read
/// it: `Is a directory (os error 21)`, 189 task failures over rdma-core
/// and llvm-tblgen in one round. Filtering the seed set in the driver
/// covers the route where the directory is also a seed; a source naming
/// the directory in an include still arrives here, which is why the
/// refusal belongs at the resolution point rather than only at the seed.
fn virtual_hit(actual_path: &Path) -> bool {
    !meta(actual_path).is_some_and(|m| m.is_dir)
}

/// `virtual_answer` for a key the map does not have as it is spelled.
fn normalized_answer(key: &Path, virtual_paths: Made) -> Option<Option<PathBuf>> {
    // THE KEY IS A SPELLING AND THE MAP HOLDS GRAPH PATHS, so probing it
    // verbatim asks a question the map cannot answer. `#include
    // "../config.h"` from a compile edge in `coregrind` arrives here as
    // `<dir>/coregrind/../config.h` while the graph declares
    // `<dir>/config.h`; the lookup misses and the header is then scanned
    // off a disk the build has not written it to yet. `./x` against a
    // declared `x` misses the same way, which is what made the
    // generated-header example resolve nothing while still passing.
    //
    // Lexical rather than `canonicalize`: the header does not exist yet,
    // so the filesystem cannot normalize it, and this is a map key rather
    // than a path anything opens.
    //
    // Second probe, not first: the verbatim hit is the common case and
    // already keyed, so a normalized path is built only when it misses.
    // Path's Eq and Hash compare components, which already drop interior
    // `.` and repeated `/`, so normalizing changes the key only when a
    // `.` or `..` component survives; otherwise this would allocate to
    // ask the map the question it just answered. Either component starts
    // the path or follows a `/`, so a key with neither byte pair is
    // passed over without walking its components. The climbs a path begins
    // with stay as they are.
    let mut bytes = path_bytes(key);
    while let Some(rest) = bytes.strip_prefix(b"../") {
        bytes = rest;
    }
    let may_change = (bytes.starts_with(b".") || memchr::memmem::find(bytes, b"/.").is_some())
        && key.components().any(|c| {
            matches!(
                c,
                std::path::Component::CurDir | std::path::Component::ParentDir
            )
        });
    let normalized = may_change.then(|| lexical_normalize(key))?;
    if normalized == key {
        return None;
    }
    let actual_path = virtual_paths.get(&normalized)?;
    Some(virtual_hit(actual_path).then(|| actual_path.to_path_buf()))
}

/// The filesystem's answer for an include candidate, uncached.
fn probe_disk(path: &Path) -> Result<Option<PathBuf>, std::io::Error> {
    match probe_there(path)? {
        Some(found) => Ok(Some(found)),
        None => probe_by_name(path),
    }
}

/// The real path of the file at `path`, if one is there.
fn probe_there(path: &Path) -> Result<Option<PathBuf>, std::io::Error> {
    // A DIRECTORY IS NOT A HEADER, AND `exists()` SAYS YES TO ONE. gcc
    // skips a directory found on the include path and keeps searching;
    // this returned it as the resolved include, the BFS queued it, and
    // scan_directives' fs::read died EISDIR:
    //     Failed to read file /build/source/webrtc/rtc_base/memory: Is a
    //     directory (os error 21)
    // webrtc-audio-processing 1.3 and 2.1, every compile edge in the
    // graph: `#include <memory>` against an include dir holding a
    // `memory/` subdirectory (`modules/audio_processing/utility` the
    // same way). Same shape as the directory-output defect fixed in
    // patchelf.rs, and the same remedy - refusing here, at the single
    // resolution point, lets the search fall through to the next include
    // dir exactly as the compiler does.
    // Asked where the walk will ask again before it reads the file.
    let there = match path_bytes(path).starts_with(STORE_PREFIX.as_bytes()) {
        true => meta_under(path, STORE_PREFIX, &STORE_META).map(|md| (md, None)),
        false => find_outside(path),
    };
    let real = |real: Option<PathBuf>| real.map_or_else(|| real_path(path), Ok);
    there
        .filter(|(md, _)| !md.is_dir)
        .map(|(_, r)| real(r))
        .transpose()
}

/// `probe_there` where the climbs of `path` lead by its text.
///
/// A `..` CLIMB THROUGH A DIRECTORY THAT IS NOT ON THIS DISK. The kernel
/// resolves `..` physically, so every component before it must exist
/// here; the compiler in the task sandbox walks real directories that the
/// task materialized, where the climb lands at its LEXICAL target. qtbase
/// 6.11.2, XcbQpaPrivate's mocs_compilation.cpp: AUTOMOC writes
/// `#include "../../../../../../../src/.../qxcbglintegrationplugin.h"`
/// into `XcbQpaPrivate_autogen/MVTLVZ3TR3/moc_*.cpp`, a directory that
/// exists only inside the realised autogen output, so the physical probe
/// missed, the header went undeclared, and the sandbox compile died on
/// it. Asked only after the physical probe misses, so a symlinked
/// component that the physical walk resolves keeps its answer.
///
/// Not in a run of one step, which nothing is made for: what is not there
/// is not there for the compiler.
fn probe_by_name(path: &Path) -> Result<Option<PathBuf>, std::io::Error> {
    if is_one_step() || !holds_dotdot(path) {
        return Ok(None);
    }
    let lexical = lexical_normalize(path);
    match lexical == path {
        true => Ok(None),
        false => probe_there(&lexical),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    /// Both counter-touching tests take this: the scan counters are global,
    /// so two scanning tests in parallel see each other's increments.
    static SCAN_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// One scratch directory per test, UNIQUE PER RUN. Twelve fixtures here
    /// were named by pid alone and cleared with a blind `remove_dir_all`:
    /// 730 leftovers on disk against a `pid_max` of 32768, so names recur
    /// and the clear's failure cannot report. A pid, a monotonic clock and a
    /// counter never recur; `create_dir` fails loudly if they ever do.
    struct Scratch(std::path::PathBuf);
    impl Scratch {
        fn new(tag: &str) -> Self {
            static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let p =
                std::env::temp_dir().join(format!("nn-{tag}-{}-{nanos}-{n}", std::process::id()));
            std::fs::create_dir(&p).unwrap();
            Scratch(p)
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            // Litter, never a collision: the next run gets a fresh name.
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The scan counters are global; a test that asserts on them while
    /// holding this lock and FAILS poisons it, and every later taker died
    /// on the poison rather than on itself: nine cascades from one root,
    /// reproduced at load 36. Recover the guard, so a red arm is the arm.
    pub(crate) fn scan_lock() -> std::sync::MutexGuard<'static, ()> {
        SCAN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A file read under one name is not read again under another that leads
    /// to it, and neither name keeps what the file held before an edit.
    #[test]
    fn a_file_is_parsed_once_whatever_it_is_called() {
        let _guard = SCAN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let scratch = Scratch::new("one-parse");
        let d = std::fs::canonicalize(&scratch.0).unwrap();
        std::fs::create_dir_all(d.join("build")).unwrap();
        std::os::unix::fs::symlink("a.c", d.join("link.c")).unwrap();
        let names = ["build/../a.c", "a.c", "build/../link.c"].map(|n| d.join(n));
        let mut held: Vec<Arc<super::ScanResult>> = Vec::new();
        for text in ["#include \"x.h\"\n", "#include \"longer.h\"\n"] {
            std::fs::write(d.join("a.c"), text).unwrap();
            let parses = names.each_ref().map(|n| super::scan_directives(n).unwrap());
            assert!(parses.iter().all(|p| Arc::ptr_eq(p, &parses[0])));
            assert_eq!(parses[0].directives.len(), 1);
            assert!(held.iter().all(|h| !Arc::ptr_eq(h, &parses[0])));
            held.push(parses[0].clone());
        }
        let gone = d.join("build/../gone.c");
        let error = super::scan_directives(&gone).unwrap_err().to_string();
        assert!(error.contains("build/../gone.c"), "{error}");
    }

    /// A MISS IS REMEMBERED PER DIR, NOT PER INCLUDE. The second search of
    /// one spelling reads the first dir's miss from the memo and must still
    /// go on to the dir that holds the header; a first search alone never
    /// reads the memo back.
    #[test]
    fn a_remembered_miss_moves_on_to_the_next_dir() {
        let scratch = Scratch::new("nn-memo-miss");
        let d = scratch.0.clone();
        std::fs::create_dir_all(d.join("a")).unwrap();
        std::fs::create_dir_all(d.join("b")).unwrap();
        std::fs::write(d.join("b/x.h"), "").unwrap();
        let heads = [d.join("a"), d.join("b")];
        let want = std::fs::canonicalize(d.join("b/x.h")).unwrap();
        for pass in ["first", "second"] {
            assert_eq!(
                super::resolve_first(&heads, &super::Dirs::none(), Path::new("x.h"), None),
                Some((&heads[1], want.clone())),
                "{pass} search"
            );
        }
    }

    /// A DIR'S ID IS ITS OWN, IN A BLOCK TOO. Forty dirs, the file in the
    /// twelfth: its place in the block is 3, and the fourth dir of the list
    /// has already answered that it does not hold the name. Reading the id
    /// at the place in the block would take that answer for the twelfth.
    #[test]
    fn a_dir_in_a_block_is_looked_up_under_its_own_id() {
        let scratch = Scratch::new("nn-dir-ids");
        let d = scratch.0.clone();
        let heads: Vec<PathBuf> = (0..40).map(|i| d.join(format!("d{i:02}"))).collect();
        for h in &heads {
            std::fs::create_dir(h).unwrap();
        }
        std::fs::write(heads[11].join("own.h"), "").unwrap();
        let name = Path::new("own.h");
        assert_eq!(
            super::resolve_first(&heads[..8], &super::Dirs::none(), name, None),
            None,
            "the first eight do not hold it, and now say so from the memo"
        );
        assert_eq!(
            super::resolve_first(&heads, &super::Dirs::of(&heads, 0), name, None),
            Some((
                &heads[11],
                std::fs::canonicalize(heads[11].join("own.h")).unwrap()
            )),
        );
    }

    /// A BLOCK OF DIRS ANSWERS ONCE FOR A SPELLING, and only where the dirs
    /// one by one would give the same answer. Forty dirs: eight searched one
    /// by one, then one block of thirty-two. The first search of a spelling
    /// walks the block and the second reads its answer, a hit or a miss; a
    /// spelling found before the block never asks it; the same dirs in
    /// another order are another block; a spelling the virtual map can hold
    /// is searched dir by dir whatever the block remembers; and the walk
    /// hands its blocks down. One test, since the counter is the process's.
    #[test]
    fn a_block_of_dirs_answers_once_for_a_spelling() {
        use std::sync::atomic::Ordering::Relaxed;
        // The walk below parses files, and another test counts parses.
        let _scan = scan_lock();
        let scratch = Scratch::new("nn-blocks");
        let d = scratch.0.clone();
        let heads: Vec<PathBuf> = (0..40).map(|i| d.join(format!("d{i:02}"))).collect();
        for h in &heads {
            std::fs::create_dir(h).unwrap();
        }
        for (at, name) in [
            (3, "early.h"),
            (37, "late.h"),
            (10, "twice.h"),
            (30, "twice.h"),
        ] {
            std::fs::write(heads[at].join(name), "").unwrap();
        }
        std::fs::write(heads[38].join("walk.h"), "").unwrap();
        let canon = |at: usize, name: &str| std::fs::canonicalize(heads[at].join(name)).unwrap();
        let blocks = super::dir_blocks(&super::Dirs::of(&heads, 0).ids);
        let known = super::Dirs::of(&heads, 0);
        assert_eq!(blocks.len(), 1, "one whole block ends forty dirs");
        assert_eq!(
            super::dir_blocks(&super::Dirs::of(&heads, 0).ids),
            blocks,
            "the same dirs are the same block"
        );
        assert!(super::dir_blocks(&super::Dirs::of(&heads[..31], 0).ids).is_empty());
        let answers = || super::BLOCK_ANSWERS.load(Relaxed);

        let n = answers();
        for (pass, asked) in [("first", 0), ("second", 1)] {
            assert_eq!(
                super::resolve_first(&heads, &known, Path::new("late.h"), None),
                Some((&heads[37], canon(37, "late.h"))),
                "{pass} search"
            );
            assert_eq!(
                answers() - n,
                asked,
                "{pass} search of a spelling the block holds"
            );
        }
        let n = answers();
        for (pass, asked) in [("first", 0), ("second", 1)] {
            assert_eq!(
                super::resolve_first(&heads, &known, Path::new("absent.h"), None),
                None
            );
            assert_eq!(
                answers() - n,
                asked,
                "{pass} search of a spelling no dir holds"
            );
        }
        let n = answers();
        for _ in 0..2 {
            assert_eq!(
                super::resolve_first(&heads, &known, Path::new("early.h"), None),
                Some((&heads[3], canon(3, "early.h")))
            );
        }
        assert_eq!(
            answers(),
            n,
            "a spelling found before the block never asks it"
        );

        // The same dirs with the block's order turned round.
        let mut turned = heads.clone();
        turned[8..].reverse();
        let turned_blocks = super::dir_blocks(&super::Dirs::of(&turned, 0).ids);
        assert_ne!(turned_blocks, blocks, "a block is its dirs in order");
        for _ in 0..2 {
            assert_eq!(
                super::resolve_first(&heads, &known, Path::new("twice.h"), None),
                Some((&heads[10], canon(10, "twice.h")))
            );
            assert_eq!(
                super::resolve_first(
                    &turned,
                    &super::Dirs::of(&turned, 0),
                    Path::new("twice.h"),
                    None
                ),
                Some((&heads[30], canon(30, "twice.h")))
            );
        }

        // The block remembers d37 for late.h; a build's own file of that
        // name under an earlier dir is the virtual map's to answer.
        let made = d.join("made.h");
        std::fs::write(&made, "").unwrap();
        let vp = HashMap::from_iter([(heads[20].join("late.h"), made.clone())]);
        let v = super::VirtualPaths::new(&vp);
        assert_eq!(
            super::resolve_first(
                &heads,
                &known,
                Path::new("late.h"),
                v.for_tail(Path::new("late.h"))
            ),
            Some((&heads[20], made))
        );

        // Two files of one walk include the same header: the second asks
        // the block, which only a walk that took its blocks can do.
        std::fs::write(d.join("a.c"), "#include \"one.h\"\n#include <walk.h>\n").unwrap();
        std::fs::write(d.join("one.h"), "#include <walk.h>\n").unwrap();
        let n = answers();
        let scan = super::bfs_parse_includes(vec![d.join("a.c")], &heads, None).unwrap();
        assert!(
            scan.includes.contains(&&*canon(38, "walk.h")),
            "{:?}",
            scan.includes
        );
        assert!(answers() > n, "the walk asked a block");
    }

    /// A VIRTUAL HIT THAT IS A DIRECTORY IS NO HEADER, and the search goes
    /// on to the next dir as the compiler's does (`virtual_hit`).
    #[test]
    fn a_virtual_directory_falls_through_to_the_next_dir() {
        let scratch = Scratch::new("nn-virt-dir");
        let d = scratch.0.clone();
        std::fs::create_dir_all(d.join("a/x.h")).unwrap();
        std::fs::create_dir_all(d.join("b")).unwrap();
        std::fs::write(d.join("b/x.h"), "").unwrap();
        let vp = HashMap::from_iter([(d.join("a/x.h"), d.join("a/x.h"))]);
        let v = super::VirtualPaths::new(&vp);
        let heads = [d.join("a"), d.join("b")];
        let want = std::fs::canonicalize(d.join("b/x.h")).unwrap();
        assert_eq!(
            super::resolve_first(
                &heads,
                &super::Dirs::none(),
                Path::new("x.h"),
                v.for_tail(Path::new("x.h"))
            ),
            Some((&heads[1], want))
        );
    }

    #[test]
    fn function_like_computed_include_reports_the_scan_incomplete() {
        // cmake's kwsys, 2026-08-24: kwsysPrivate.h defines
        //   #define KWSYS_HEADER1(x) <x>
        //   #define KWSYS_HEADER(x)  KWSYS_HEADER1(KWSYS_NAMESPACE/x)
        // and every source writes `#include KWSYS_HEADER(Directory.hxx)`,
        // with KWSYS_NAMESPACE=cmsys arriving as -D on the command line.
        // No textual parser resolves that. What it must NOT do is stay
        // silent: the driver declared the task's inputs from a scan that
        // had quietly dropped the directive, and every kwsys TU died on a
        // missing cmsys/ header.
        let _g = scan_lock();
        let _scratch = Scratch::new("nnkw");
        let d = _scratch.0.clone();
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(
            d.join("kwsysPrivate.h"),
            "#define KWSYS_HEADER1(x) <x>\n\
             #define KWSYS_HEADER(x) KWSYS_HEADER1(KWSYS_NAMESPACE/x)\n",
        )
        .unwrap();
        std::fs::write(
            d.join("Directory.cxx"),
            "#include \"kwsysPrivate.h\"\n#include KWSYS_HEADER(Directory.hxx)\n",
        )
        .unwrap();
        let incomplete = bfs_parse_includes(vec![d.join("Directory.cxx")], &[], None)
            .unwrap()
            .incomplete;
        assert!(
            incomplete,
            "a function-like computed include must report the scan incomplete, \
             or the driver declares inputs it has no reason to trust"
        );

        // THE NEGATIVE CONTROL, and it is the half that keeps this cheap.
        // The fallback runs a real preprocessor, so a detector that fired on
        // ordinary sources would pay that per object and hand back exactly
        // the time per-TU derivations exist to save. An everyday file with
        // plain quoted and angled includes must come back complete.
        std::fs::write(d.join("plain.h"), "\n").unwrap();
        std::fs::write(
            d.join("plain.c"),
            "#include <stdio.h>\n#include \"plain.h\"\n",
        )
        .unwrap();
        let Scan {
            includes: got2,
            incomplete: incomplete2,
            ..
        } = bfs_parse_includes(vec![d.join("plain.c")], &[], None).unwrap();
        assert!(
            !incomplete2,
            "an ordinary source must NOT trigger the preprocessor fallback: {got2:?}"
        );
    }

    /// qemu's shape: the header's name exists only as a `-D` value, and the
    /// header itself is GENERATED, so it is declared virtual and absent.
    #[test]
    fn computed_include_through_a_cmdline_define_is_declared() {
        let _g = scan_lock();
        let _scratch = Scratch::new("nn-cmdline-define");
        let d = _scratch.0.clone();
        std::fs::write(d.join("cpu.c"), "#include CONFIG_TARGET\n").unwrap();
        let gen = d.join("i386-softmmu-config-target.h");
        // NOT WRITTEN: the generating edge has not run. Only the virtual
        // map can answer for it, which is the half the preprocessor
        // fallback cannot take.
        let mut vp = HashMap::default();
        vp.insert(gen.clone(), gen.clone());
        let cmd = format!(
            "gcc -I{} -DCONFIG_TARGET=\"i386-softmmu-config-target.h\" -c cpu.c",
            d.display()
        );
        let Scan {
            includes,
            incomplete,
            ..
        } = retrieve_c_includes_checked(&cmd, vec![d.join("cpu.c")], Some(&vp)).unwrap();
        assert!(
            includes.contains(&&*gen),
            "the -D-named generated header must be declared: {includes:?}"
        );
        assert!(
            !incomplete,
            "with the define read off the command line the scan is complete"
        );

        // THE SPLIT SPELLING, `-D NAME=...` as two arguments.
        let cmd2 = format!(
            "gcc -I{} -D CONFIG_TARGET=\"i386-softmmu-config-target.h\" -c cpu.c",
            d.display()
        );
        let mut vp2 = HashMap::default();
        vp2.insert(gen.clone(), gen.clone());
        let got2 = retrieve_c_includes_checked(&cmd2, vec![d.join("cpu.c")], Some(&vp2)).unwrap();
        assert!(got2.includes.contains(&&*gen), "{:?}", got2.includes);

        // NEGATIVE CONTROL: with no -D the use is undefined and the scan
        // must still say so, or the fallback that covers every other
        // computed include stops firing.
        let cmd3 = format!("gcc -I{} -c cpu.c", d.display());
        let mut vp3 = HashMap::default();
        vp3.insert(gen.clone(), gen.clone());
        let got3 = retrieve_c_includes_checked(&cmd3, vec![d.join("cpu.c")], Some(&vp3)).unwrap();
        assert!(!got3.includes.contains(&&*gen));
        assert!(
            got3.incomplete,
            "an undefined macro use is still incomplete"
        );

        // A define with no body, a function-like define, and a body that is
        // not one token are not path shaped. `FOO=1` IS read, and that is
        // fine: a use of it resolves against a file named `1` that does not
        // exist and declares nothing, the same as any macro whose value is
        // not a header.
        assert_eq!(
            cmdline_path_defines(
                &shell_words::split("gcc -DBAR -DF(x)=q.h -DTWO='a b' -c a.c").unwrap()
            ),
            Vec::<(String, String)>::new()
        );
        // The shell strips the quotes before gcc sees them; an escaped
        // spelling keeps them and is unwrapped.
        assert_eq!(
            cmdline_path_defines(
                &shell_words::split("gcc -DX=\"a.h\" -DY='\"b.h\"' -c a.c").unwrap()
            ),
            vec![
                ("X".to_string(), "a.h".to_string()),
                ("Y".to_string(), "b.h".to_string())
            ]
        );
    }

    /// qemu 11.1.2's `target/i386/kvm/tdx.h`: `#include CONFIG_DEVICES /*
    /// CONFIG_TDX */`, the name supplied by `-DCONFIG_DEVICES=...`. A TU
    /// reaching only this spelling lacked the header (B at `ad9c4b4`).
    #[test]
    fn a_computed_include_followed_by_a_comment_is_resolved() {
        let _g = scan_lock();
        let _scratch = Scratch::new("nn-comment-tail");
        let d = _scratch.0.clone();
        std::fs::write(d.join("apic.c"), "#include \"tdx.h\"\n").unwrap();
        std::fs::write(
            d.join("tdx.h"),
            "#include CONFIG_DEVICES /* CONFIG_TDX */\n#include LOCAL // a note\n\
             #define LOCAL \"local.h\" /* the same-file form */\n",
        )
        .unwrap();
        let gen = d.join("x86_64-softmmu-config-devices.h");
        let local = d.join("local.h");
        std::fs::write(&local, "").unwrap();
        let mut vp = HashMap::default();
        vp.insert(gen.clone(), gen.clone());
        let cmd = format!(
            "gcc -I{} '-DCONFIG_DEVICES=\"x86_64-softmmu-config-devices.h\"' -c apic.c",
            d.display()
        );
        let Scan {
            includes,
            incomplete,
            ..
        } = retrieve_c_includes_checked(&cmd, vec![d.join("apic.c")], Some(&vp)).unwrap();
        assert!(includes.contains(&&*gen), "{includes:?}");
        assert!(includes.contains(&&*local), "{includes:?}");
        assert!(!incomplete, "a commented macro include is a resolvable one");

        // What is not a comment stays: a `//` inside a string literal, and
        // a function-like token, which still asks for the preprocessor.
        assert_eq!(
            without_trailing_comment("URL \"http://x/y.h\" // n"),
            "URL \"http://x/y.h\""
        );
        assert_eq!(
            without_trailing_comment("N \"a\\\"//b\" // n"),
            "N \"a\\\"//b\""
        );
        std::fs::write(d.join("f.c"), "#include KWSYS_HEADER(D.hxx) /* n */\n").unwrap();
        let got = retrieve_c_includes_checked(
            &format!("gcc -I{} -c f.c", d.display()),
            vec![d.join("f.c")],
            None,
        )
        .unwrap();
        assert!(
            got.incomplete,
            "a function-like token is still beyond the scan"
        );
    }

    #[test]
    fn computed_include_through_cross_file_define_is_declared() {
        // lzo, 2026-08-23: lzo1b_c.ch writes `#include
        // LZO_SEARCH_MATCH_INCLUDE_FILE` and the define lives in a config
        // header the same TU includes earlier. Same-file resolution cannot
        // see it; the walk-level table must.
        let _g = scan_lock();
        let _scratch = Scratch::new("nnxf");
        let d = _scratch.0.clone();
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("config.h"), "#define SM_FILE \"sm_impl.h\"\n").unwrap();
        std::fs::write(d.join("body.h"), "#include SM_FILE\n").unwrap();
        std::fs::write(d.join("sm_impl.h"), "\n").unwrap();
        std::fs::write(
            d.join("main.c"),
            "#include \"config.h\"\n#include \"body.h\"\n",
        )
        .unwrap();
        let got = bfs_parse_includes(vec![d.join("main.c")], &[], None)
            .unwrap()
            .includes;
        assert!(
            got.iter().any(|p| p.ends_with("sm_impl.h")),
            "cross-file computed include not declared: {:?}",
            got
        );
        // The negative control: a use whose macro is never defined stays
        // undeclared rather than inventing a path.
        std::fs::write(d.join("main2.c"), "#include NEVER_DEFINED\n").unwrap();
        let got2 = bfs_parse_includes(vec![d.join("main2.c")], &[], None)
            .unwrap()
            .includes;
        assert_eq!(got2.len(), 1, "only the source itself: {:?}", got2);
    }

    #[test]
    fn guarded_default_declares_both_candidate_headers() {
        // lzo's third failure, 2026-08-23: lzo1_99.c defines
        // LZO_CODE_MATCH_INCLUDE_FILE "lzo1_cm.ch", then includes a .ch
        // that carries a guarded default for the same macro and the
        // `#include MACRO`. The same-file resolution alone declares only
        // the default; the preprocessor picks the root's value. Both must
        // be declared.
        let _g = scan_lock();
        let _scratch = Scratch::new("nn-gd");
        let d = _scratch.0.clone();
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(
            d.join("root.c"),
            "#define CM_FILE \"root_cm.ch\"\n#include \"body.ch\"\n",
        )
        .unwrap();
        std::fs::write(
            d.join("body.ch"),
            "#if !defined(CM_FILE)\n#  define CM_FILE \"body_cm.ch\"\n#endif\n#  include CM_FILE\n",
        )
        .unwrap();
        std::fs::write(d.join("root_cm.ch"), "\n").unwrap();
        std::fs::write(d.join("body_cm.ch"), "\n").unwrap();
        let got = bfs_parse_includes(vec![d.join("root.c")], &[], None)
            .unwrap()
            .includes;
        let names: Vec<String> = got
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        assert!(
            names.iter().any(|n| n.ends_with("root_cm.ch")),
            "root override missing: {names:?}"
        );
        assert!(
            names.iter().any(|n| n.ends_with("body_cm.ch")),
            "guarded default missing: {names:?}"
        );
    }

    #[test]
    fn computed_include_resolving_through_include_dir_keeps_that_head() {
        // libpng mips_init.c: the computed include's value resolves via
        // -I. (build root), not the includer's own dir; joining the
        // includer dir fabricated mips/contrib/... which exists nowhere.
        let _g = scan_lock();
        let _scratch = Scratch::new("nn-head");
        let d = _scratch.0.clone();
        std::fs::create_dir_all(d.join("contrib")).unwrap();
        std::fs::create_dir_all(d.join("mips")).unwrap();
        std::fs::write(d.join("contrib/x.c"), "\n").unwrap();
        std::fs::write(
            d.join("mips/init.c"),
            "#define F \"contrib/x.c\"\n#include F\n",
        )
        .unwrap();
        let got = bfs_parse_includes(vec![d.join("mips/init.c")], std::slice::from_ref(&d), None)
            .unwrap()
            .includes;
        let names: Vec<String> = got
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        assert!(
            names.iter().any(|n| n.ends_with("contrib/x.c")),
            "{names:?}"
        );
        assert!(
            !names.iter().any(|n| n.contains("mips/contrib")),
            "fabricated spelling declared: {names:?}"
        );
    }

    /// The directives gcc 16 and clang 21 read and a line-anchored pattern
    /// does not: a comment before the name, and a splice inside the keyword
    /// or before the name. A `#define` body ending the file in a splice must
    /// not run past the end, and an ordinary line's backslash joins nothing.
    #[test]
    fn a_spliced_or_commented_directive_is_scanned() {
        let _g = scan_lock();
        let _scratch = Scratch::new("nn-spliced");
        let d = _scratch.0.clone();
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("t.c");
        std::fs::write(
            &f,
            "#include /*c*/ \"a.h\"\n#inc\\\nlude <b.h>\r\n#include \\\r\n  <c.h>\n\
             // x \\\n#include \"d.h\"\n#define E \\\n  \"e.h\"\n#include E\n#define F \\",
        )
        .unwrap();
        let names: Vec<_> = scan_directives(&f)
            .unwrap()
            .directives
            .iter()
            .map(|d| (d.quoted, d.name.to_str().unwrap().to_string()))
            .collect();
        let want = [
            (true, "a.h"),
            (false, "b.h"),
            (false, "c.h"),
            (true, "d.h"),
            (true, "e.h"),
        ];
        assert_eq!(names, want.map(|(q, n)| (q, n.to_string())));
    }

    /// `#include_next` reaches the header its own file shadows, also through
    /// a subdirectory name. `q/n.h` is found beside its includer although
    /// `-I q` is last, and gcc then reads `a/n.h`: a search that went on after
    /// `q` would miss it. A plain include still stops at the first.
    #[test]
    fn include_next_declares_the_header_it_shadows() {
        let _g = scan_lock();
        let _scratch = Scratch::new("nn-include-next");
        let d = _scratch.0.clone();
        std::fs::create_dir_all(&d).unwrap();
        for s in ["a/sys", "b/sys", "q"] {
            std::fs::create_dir_all(d.join(s)).unwrap();
        }
        let w = |p: &str, t: &str| std::fs::write(d.join(p), t).unwrap();
        w("a/x.h", "#include_next <x.h>\n");
        w("b/x.h", "int real;\n");
        w("a/sys/s.h", "# include_next <sys/s.h>\n");
        w("b/sys/s.h", "int s;\n");
        w("q/n.h", "#include_next \"n.h\"\n");
        w("a/n.h", "int n;\n");
        w("a/p.h", "int p;\n");
        w("b/p.h", "int never;\n");
        w(
            "t.c",
            "#include <p.h>\n#include <x.h>\n#include <sys/s.h>\n#include \"q/n.h\"\n",
        );
        let root = std::fs::canonicalize(&d).unwrap();
        let cmd = format!("gcc -I{0}/a -I{0}/b -I{0}/q -c {0}/t.c -o t.o", d.display());
        let got = retrieve_c_includes(&cmd, vec![root.join("t.c")], None).unwrap();
        let has = |p: &str| got.contains(&root.join(p));
        for p in ["a/x.h", "b/x.h", "a/sys/s.h", "b/sys/s.h", "q/n.h", "a/n.h"] {
            assert!(has(p), "{p} is read and not declared: {got:?}");
        }
        assert!(
            !has("b/p.h"),
            "a plain include went on past the header it found"
        );
    }

    #[test]
    fn nasm_percent_include_is_scanned() {
        // `scan_stats` is a pair of GLOBAL counters and the directive cache is
        // global too, so a test that parses without this lock is counted by
        // whichever test is reading those counters at the time. That is the
        // whole of the intermittent "parsed exactly once: left 2".
        let _g = scan_lock();
        let _scratch = Scratch::new("nn-nasm");
        let dir = _scratch.0.clone();
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("cpuid.asm");
        std::fs::write(&src, b"; x86 helpers\n%include \"ext/x86/x86inc.asm\"\n%include\t\"config.asm\"\n%include 'one.asm'\n%include `two.asm`\ncglobal cpu_cpuid\n").unwrap();
        let scan = scan_directives(&src).unwrap();
        let names: Vec<_> = scan.directives.iter().map(|d| d.name.clone()).collect();
        assert_eq!(
            names,
            vec![
                PathBuf::from("ext/x86/x86inc.asm"),
                PathBuf::from("config.asm"),
                PathBuf::from("one.asm"),
                PathBuf::from("two.asm"),
            ]
        );
        assert!(scan.directives.iter().all(|d| d.quoted));
    }

    #[test]
    fn non_utf8_line_does_not_end_the_scan() {
        // `scan_stats` is a pair of GLOBAL counters and the directive cache is
        // global too, so a test that parses without this lock is counted by
        // whichever test is reading those counters at the time. That is the
        // whole of the intermittent "parsed exactly once: left 2".
        let _g = scan_lock();
        // groff's lbp.cpp: an ISO-8859 byte in a comment on line 2, every
        // include after it. The old lines()-based loop broke at the bad
        // byte and declared ZERO includes; the task then died on the first
        // missing header. The scan must survive the byte and keep every
        // directive that follows it.
        let _scratch = Scratch::new("nn-8859");
        let dir = _scratch.0.clone();
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("lbp.cpp");
        let mut body = b"/*\n   Written by Francisco Andr\xe9s Verd\xfa\n*/\n".to_vec();
        body.extend_from_slice(b"#include <config.h>\n#include \"lbp.h\"\n");
        std::fs::write(&src, body).unwrap();
        let scan = scan_directives(&src).unwrap();
        let names: Vec<_> = scan.directives.iter().map(|d| d.name.clone()).collect();
        assert_eq!(
            names,
            vec![PathBuf::from("config.h"), PathBuf::from("lbp.h")]
        );
        assert!(!scan.directives[0].quoted);
        assert!(scan.directives[1].quoted);
    }

    #[test]
    fn directive_with_space_after_hash_still_scans() {
        // lzo again, 2026-08-23: it spells the pair `#  define` and
        // `#  include`. The first fix matched the glued literal only, so
        // lzo failed a second time on the identical symptom with the fix
        // for it already shipped. Same fixture, indented spelling.
        let _g = scan_lock();
        let _scratch = Scratch::new("nn-sp-test");
        let f = _scratch.0.join("t.c");
        std::fs::write(&f, "#  define SM_INC \"sm2_impl.h\"\n#  include SM_INC\n").unwrap();
        let dirs = super::scan_directives(&f).unwrap();
        let names: Vec<String> = dirs
            .directives
            .iter()
            .map(|d| d.name.to_string_lossy().into_owned())
            .collect();
        assert!(names.contains(&"sm2_impl.h".to_string()), "{names:?}");
        // `#definexyz` must not parse as a define.
        assert!(super::directive_rest("#definexyz A \"b.h\"", "define").is_none());
    }

    #[test]
    fn symlinked_include_dir_declares_nested_quoted_include_at_both_spellings() {
        // nspr, 2026-08-23: dist/include/nspr/prtypes.h is a symlink to
        // pr/include/prtypes.h, which includes "obsolete/protypes.h";
        // dist/include/nspr/obsolete/protypes.h is also a symlink. The
        // compiler resolves the nested quoted include at the SPELLED
        // location, so the scan must declare it there too, not only at
        // the canonical source spelling.
        let _g = scan_lock();
        let _scratch = Scratch::new("nn-nspr");
        let d = _scratch.0.clone();
        for sub in ["pr/include/obsolete", "dist/include/nspr/obsolete", "lib"] {
            std::fs::create_dir_all(d.join(sub)).unwrap();
        }
        std::fs::write(
            d.join("pr/include/prtypes.h"),
            "#include \"obsolete/protypes.h\"\n",
        )
        .unwrap();
        std::fs::write(d.join("pr/include/obsolete/protypes.h"), "\n").unwrap();
        std::os::unix::fs::symlink(
            "../../../pr/include/prtypes.h",
            d.join("dist/include/nspr/prtypes.h"),
        )
        .unwrap();
        std::os::unix::fs::symlink(
            "../../../../pr/include/obsolete/protypes.h",
            d.join("dist/include/nspr/obsolete/protypes.h"),
        )
        .unwrap();
        std::fs::write(d.join("lib/strlen.c"), "#include \"prtypes.h\"\n").unwrap();
        // Relative paths, as the real cmdline spells them
        // (-I../../../dist/include/nspr from lib/libc/src): the spelled
        // declaration is gated on is_relative, so an absolute fixture
        // tests a different branch than the defect lives in.
        let prev = std::env::current_dir().unwrap();
        std::env::set_current_dir(d.join("lib")).unwrap();
        let got = bfs_parse_includes(
            vec![PathBuf::from("strlen.c")],
            &[PathBuf::from("../dist/include/nspr")],
            None,
        );
        std::env::set_current_dir(prev).unwrap();
        let got = got.unwrap().includes;
        let names: Vec<String> = got
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        assert!(
            names
                .iter()
                .any(|n| n.contains("dist/include/nspr/obsolete/protypes.h")),
            "nested quoted include missing its spelled location: {names:?}"
        );
    }

    #[test]
    fn absolute_include_dir_over_a_link_declares_the_spelled_path() {
        // rdma-core on the compiler drop-in, configuration B, 2026-09-05:
        // CMake links build/include/ccan/str.h to the source tree
        // ABSOLUTELY and the command carries `-I/build/source/build/include`
        // verbatim under the exact mirror. The spelled path is what the
        // compiler opens in the sandbox; keeping only relative spellings
        // dropped it and the compile died `ccan/str.h: No such file`.
        let _g = scan_lock();
        let _scratch = Scratch::new("nn-abs-link");
        let d = _scratch.0.clone();
        for sub in ["ccan", "build/include/ccan"] {
            std::fs::create_dir_all(d.join(sub)).unwrap();
        }
        std::fs::write(d.join("ccan/str.h"), "\n").unwrap();
        std::os::unix::fs::symlink(d.join("ccan/str.h"), d.join("build/include/ccan/str.h"))
            .unwrap();
        std::fs::write(d.join("ccan/str.c"), "#include <ccan/str.h>\n").unwrap();
        let got = bfs_parse_includes(vec![d.join("ccan/str.c")], &[d.join("build/include")], None)
            .unwrap()
            .includes;
        assert!(
            got.contains(&&*d.join("build/include/ccan/str.h")),
            "absolute spelled path missing: {got:?}"
        );
    }

    #[test]
    fn computed_include_through_same_file_define_is_declared() {
        let _g = scan_lock();
        let _scratch = Scratch::new("nn-ci-test");
        let f = _scratch.0.join("t.c");
        std::fs::write(&f, "#define SIMD_HEADER \"simd-support/simd-sse2.h\"\n#include SIMD_HEADER\n#include <math.h>\n#define FN(x) \"not-a-path\"\n#include UNKNOWN_MACRO\n").unwrap();
        let dirs = super::scan_directives(&f).unwrap();
        let names: Vec<String> = dirs
            .directives
            .iter()
            .map(|d| d.name.to_string_lossy().into_owned())
            .collect();
        assert!(
            names.contains(&"simd-support/simd-sse2.h".to_string()),
            "{names:?}"
        );
        assert!(names.contains(&"math.h".to_string()));
        assert!(!names.iter().any(|n| n.contains("not-a-path")));
        assert_eq!(names.len(), 2);
    }

    /// The compiler takes comments out before it looks for directives, and
    /// reads `%:` as `#`. `g.h` is no directive to the compiler and is read
    /// all the same; a `#` that no comment's end stands before is not.
    #[test]
    fn a_directive_after_a_comment_or_spelled_with_a_digraph_is_read() {
        let _g = scan_lock();
        let _scratch = Scratch::new("nn-ci-test");
        let f = _scratch.0.join("t.c");
        std::fs::write(
            &f,
            "/* c */ #include \"a.h\"\n\
             /* one */ /* two */\t# include <b.h>\n\
             /* opened\n   here */ #include \"c.h\"\n\
             /* opened\n */#include \"c2.h\"\n\
             int y; /* c */ #include \"g.h\"\n\
             %:include \"d.h\"\n\
             \t%: include <e.h>\n\
             /* c */ %:define M \"f.h\"\n\
             %:include M\n\
             int x; /* c */ int z; #include \"no1.h\"\n\
             char *s = \"#include <no4.h>\";\n\
             /* never closed #include \"no2.h\"\n\
             int w = a */ b; int v; #include \"no3.h\"\n",
        )
        .unwrap();
        let dirs = super::scan_directives(&f).unwrap();
        let mut names: Vec<String> = dirs
            .directives
            .iter()
            .map(|d| d.name.to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(
            names,
            ["a.h", "b.h", "c.h", "c2.h", "d.h", "e.h", "f.h", "g.h"]
        );
    }

    /// The short cut is taken only for a path the long way hands back byte
    /// for byte, and is refused for each shape the long way changes.
    #[test]
    fn a_path_called_normal_is_one_normalizing_leaves_alone() {
        use super::{is_lexically_normal, lexical_normalize, path_bytes};
        use std::path::Path;
        for p in [
            "/a/b/c.h",
            "a/b.h",
            "x.h",
            "/nix/store/h-n/include/a.h",
            "a.b/c..d/e.h",
            "a/.hidden/b.h",
            "/a/..b/...",
            ".hidden/b.h",
            "",
        ] {
            assert!(is_lexically_normal(Path::new(p)), "{p}");
            assert_eq!(
                path_bytes(&lexical_normalize(Path::new(p))),
                p.as_bytes(),
                "{p}"
            );
        }
        for p in [
            "a/./b.h", "a/../b.h", "./a.h", "../a.h", "a//b.h", "a/b/", "a/.", "a/..", "/", "//a",
            ".a/", "/.", "/..", ".", "..",
        ] {
            assert!(!is_lexically_normal(Path::new(p)), "{p}");
        }
    }

    /// Also where the file is not as long as it was said to be.
    #[test]
    fn a_file_of_a_known_length_is_read_whole() {
        let at = std::env::temp_dir().join(format!("nn-as-long-{}", std::process::id()));
        for text in ["", "a", "0123456789"] {
            std::fs::write(&at, text).unwrap();
            for len in [
                None,
                Some(0),
                Some(1),
                Some(9),
                Some(10),
                Some(11),
                Some(99),
            ] {
                let read = super::read_as_long_as(&at, len).unwrap();
                assert_eq!(read, text.as_bytes(), "{len:?}");
            }
        }
        std::fs::remove_file(&at).unwrap();
        assert!(super::read_as_long_as(&at, Some(1)).is_err());
    }

    #[test]
    fn an_assembler_file_is_named_by_either_word() {
        for (text, named) in [
            (".incbin \"a\"", true),
            ("x.inc .inc.include", true),
            ("#include \"a.inc\"", false),
            (".inc", false),
            (".incbi", false),
            ("", false),
        ] {
            assert_eq!(
                super::names_assembler_file(text.as_bytes()),
                named,
                "{text}"
            );
        }
    }

    #[test]
    fn lexical_normalize_keeps_symlinks_and_leading_parents() {
        use super::lexical_normalize;
        use std::path::PathBuf;
        assert_eq!(
            lexical_normalize(&PathBuf::from("../../include/./alsa/sound/x.h")),
            PathBuf::from("../../include/alsa/sound/x.h")
        );
        assert_eq!(
            lexical_normalize(&PathBuf::from("a/b/../c.h")),
            PathBuf::from("a/c.h")
        );
        // As they are spelled, not only as they compare.
        for (p, to) in [
            ("../../a/b.h", "/x/a/b.h"),
            ("../a/../b", "/x/y/b"),
            ("..//a", "/x/y/a"),
            ("a", "/x/y/z/a"),
            ("/a", "/a"),
            ("..", "/x/y"),
        ] {
            let from = super::normal_from(Path::new("/x/y/z"), Path::new(p));
            assert_eq!(from.as_os_str(), to, "{p}");
        }
        for (p, to) in [
            ("a/b.h", "a/b.h"),
            ("/a/b.h", "/a/b.h"),
            ("../../a", "../../a"),
            ("..", ".."),
            ("../", ".."),
            ("../..", "../.."),
            ("..//a", "../a"),
            (".//a", "a"),
            ("././../a/b", "../a/b"),
            ("./", ""),
            ("../..//a", "../../a"),
            ("a//b/", "a/b"),
            ("./a", "a"),
            ("../.a/b", "../.a/b"),
            ("/", "/"),
            ("/..", "/.."),
            ("", ""),
        ] {
            assert_eq!(lexical_normalize(Path::new(p)).as_os_str(), to, "{p}");
        }
        assert_eq!(
            lexical_normalize(&PathBuf::from("../a/../../c.h")),
            PathBuf::from("../../c.h")
        );
    }

    use super::*;

    // The virtual-path check moved from a pairwise Path == scan to a keyed
    // HashMap get. Those are equivalent only because PathBuf hashes over the
    // same components its Eq compares, which is what makes "a/./b" find an
    // entry keyed "a/b". This pins that: a differently spelled probe must
    // still hit, and a genuinely different path must miss.
    #[test]
    fn virtual_path_lookup_matches_scan_semantics() {
        let mut vp = HashMap::default();
        vp.insert(PathBuf::from("gen/a/b.h"), PathBuf::from("/store/x-b.h"));
        let hit = canonicalize_cached(PathBuf::from("gen/./a/b.h"), Some(&vp)).unwrap();
        assert_eq!(hit, Some(PathBuf::from("/store/x-b.h")));
        let miss = canonicalize_cached(PathBuf::from("gen/a/c.h"), Some(&vp)).unwrap();
        assert_eq!(miss, None);
    }

    /// A MISS SATISFIED BY ENOENT PROVES NOTHING ABOUT THE MAP: the arm
    /// above's miss is `None` whether the map was consulted or not, because
    /// nothing at that path exists on disk. Here the missed path EXISTS, so
    /// the only correct answer is its canonical disk path - a map that
    /// over-matched (answering `c.h` from the `b.h` entry) and a map that
    /// swallowed every probe both fail this.
    #[test]
    fn a_map_miss_falls_through_to_the_disk() {
        let _scratch = Scratch::new("vmiss");
        let root = _scratch.0.clone();
        std::fs::create_dir_all(root.join("gen/a")).unwrap();
        std::fs::write(root.join("gen/a/c.h"), b"on disk").unwrap();
        let mut vp = HashMap::default();
        vp.insert(root.join("gen/a/b.h"), PathBuf::from("/store/x-b.h"));

        let hit = canonicalize_cached(root.join("gen/a/b.h"), Some(&vp)).unwrap();
        assert_eq!(
            hit,
            Some(PathBuf::from("/store/x-b.h")),
            "absent on disk, answered by the map"
        );
        let miss = canonicalize_cached(root.join("gen/a/c.h"), Some(&vp)).unwrap();
        assert_eq!(
            miss,
            Some(root.join("gen/a/c.h").canonicalize().unwrap()),
            "not in the map, answered by the disk"
        );
    }

    /// Every line of up to five of these pieces after a directive's start, and
    /// of up to four from the beginning, reads as the expressions read it.
    #[test]
    fn a_directive_reads_as_the_expressions_read_it() {
        let nasm = Regex::new(r#"^\s*%\s*include\s+["'`]([^"'`]*)["'`]"#).unwrap();
        fn lines(line: &mut String, pieces: &[&str], left: usize, ask: &mut impl FnMut(&str)) {
            ask(line);
            for piece in pieces.iter().filter(|_| left > 0) {
                let len = line.len();
                line.push_str(piece);
                lines(line, pieces, left - 1, ask);
                line.truncate(len);
            }
        }
        let (mut asked, mut found) = (0, 0);
        let mut ask = |line: &str| {
            let want = INCLUDE_REGEX.captures(line);
            let want = want.as_ref().map(|c| {
                let name = c.get(3).unwrap().as_str();
                (&c[1] == "include_next", &c[2] == "\"", name)
            });
            assert_eq!(include_directive(line), want, "{line:?}");
            let want = nasm.captures(line).map(|c| c.get(1).unwrap().as_str());
            assert_eq!(nasm_include(line), want, "{line:?}");
            asked += 1;
            found += usize::from(include_directive(line).is_some());
        };
        let gap = ["/*", "*/", " ", "\"", "<", ">", "a.h", "\n", "/"];
        lines(&mut "#include".into(), &gap, 5, &mut ask);
        lines(&mut "\u{a0}# include_next".into(), &gap, 4, &mut ask);
        lines(
            &mut "% include".into(),
            &["\"", "'", "`", " ", "a", "\n"],
            5,
            &mut ask,
        );
        let start = [
            "#", "%", " ", "\t", "include", "_next", "import", "embed", "\"", "a>", "<", "/**/",
        ];
        lines(&mut String::new(), &start, 4, &mut ask);
        assert!(asked > 90_000 && found > 2_000, "{asked} {found}");
    }

    // Upstream PR 56 ships the regex widening with no test. An inference rule
    // with no test is how the eight input classes this fork carries were each
    // found the expensive way - as a resolved-derivation failure thousands of
    // tasks into a build - so the rule gets pinned on arrival.
    //
    // The negative cases are the point. `embed` must match only as a
    // PREPROCESSOR DIRECTIVE: widening `include` to `(?:include|embed)` puts a
    // very common English word in a pattern that scans every line of every
    // source file, and a false positive here does not fail loudly - it invents
    // an input, which resolves to a missing store path much later.
    #[test]
    fn include_regex_covers_embed_without_over_matching() {
        let captured = |line: &str| {
            include_directive(line).map(|(_, quoted, name)| {
                (
                    if quoted { "\"" } else { "<" }.to_string(),
                    name.to_string(),
                )
            })
        };

        // C23 #embed, both spellings, and the whitespace forms the regex allows
        assert_eq!(
            captured(r##"#embed "logo.png""##),
            Some(("\"".into(), "logo.png".into()))
        );
        assert_eq!(
            captured("  #  embed <data.bin>"),
            Some(("<".into(), "data.bin".into()))
        );
        // the directive it was widened from still works
        assert_eq!(
            captured(r##"#include "foo.h""##),
            Some(("\"".into(), "foo.h".into()))
        );
        // Objective-C's #import, both spellings
        assert_eq!(
            captured(r##"#import "Foo.h""##),
            Some(("\"".into(), "Foo.h".into()))
        );
        assert_eq!(
            captured("#import <Foundation/Foundation.h>"),
            Some(("<".into(), "Foundation/Foundation.h".into()))
        );
        // C++20 `import` is a declaration, not a directive, and `#important`
        // is not `#import`
        assert_eq!(captured("import <vector>;"), None);
        assert_eq!(captured(r##"#important "x.h""##), None);

        // NOT directives: a word in prose, an identifier, a member call, and a
        // string mentioning the directive. Each would fabricate an input.
        assert_eq!(captured("// we embed \"logo.png\" here"), None);
        assert_eq!(captured("embed \"logo.png\""), None);
        assert_eq!(captured("x.embed(\"logo.png\");"), None);
        assert_eq!(captured(r##"const char *s = "#embed \"a\"";"##), None);
    }

    /// gcc looks for `<sub/../x.h>` in the next directory where one has no
    /// `sub`. Where none has it, a step may still make it.
    #[test]
    fn a_climb_out_of_what_is_not_there_is_no_answer_while_another_dir_has_one() {
        let scratch = Scratch::new("nnclimb");
        let dirs = ["first", "second"].map(|d| scratch.0.join(d));
        for d in &dirs {
            std::fs::create_dir_all(d).unwrap();
            std::fs::write(d.join("x.h"), "").unwrap();
            std::fs::write(d.join("y.h"), "").unwrap();
        }
        std::fs::create_dir(dirs[1].join("sub")).unwrap();
        let real = std::fs::canonicalize(&scratch.0).unwrap();
        let known = super::Dirs::of(&dirs, 0);
        // The second time from what the first left.
        for _ in 0..2 {
            for (name, dir, file) in [
                ("sub/../x.h", 1, "second/x.h"),
                ("gone/../y.h", 0, "first/y.h"),
            ] {
                assert_eq!(
                    super::resolve_first(&dirs, &known, Path::new(name), None),
                    Some((&dirs[dir], real.join(file))),
                    "{name}"
                );
            }
            let none = super::resolve_first(&dirs, &known, Path::new("sub/../z.h"), None);
            assert_eq!(none, None);
        }
    }

    /// The scan cache must (a) actually hit across translation units, which
    /// is the whole point, and (b) NOTICE an edit, because a cache that never
    /// invalidates is worse than no cache: it pins a stale dependency set and
    /// the build silently stops tracking a header.
    #[test]
    fn directive_cache_hits_across_tus_and_invalidates_on_edit() {
        let _g = scan_lock();
        use std::io::Write;
        let _scratch = Scratch::new("nnscan");
        let dir = _scratch.0.clone();
        std::fs::create_dir_all(&dir).unwrap();
        let h = dir.join("shared.h");
        std::fs::File::create(&h)
            .unwrap()
            .write_all(b"#include \"a.h\"\n")
            .unwrap();

        let before = scan_stats();
        let first = scan_directives(&h).unwrap();
        assert_eq!(first.directives.len(), 1, "one directive parsed");
        assert_eq!(first.directives[0].name, PathBuf::from("a.h"));

        // Every later translation unit that reaches this header must hit.
        for _ in 0..5 {
            let again = scan_directives(&h).unwrap();
            assert_eq!(again.directives.len(), 1);
        }
        let after = scan_stats();
        assert_eq!(after.1 - before.1, 1, "parsed exactly once");
        assert_eq!(after.0 - before.0, 5, "five cross-TU hits");

        // An edit must be seen. Size differs here, and the guard also carries
        // mtime for a same-size edit.
        std::thread::sleep(std::time::Duration::from_millis(10));
        std::fs::File::create(&h)
            .unwrap()
            .write_all(b"#include \"a.h\"\n#include <b.h>\n")
            .unwrap();
        let edited = scan_directives(&h).unwrap();
        assert_eq!(
            edited.directives.len(),
            2,
            "edit was NOT seen - cache is pinning stale deps"
        );
        assert!(!edited.directives[1].quoted, "angle-bracket form preserved");
        assert_eq!(scan_stats().1 - after.1, 1, "the edit cost one re-parse");

        std::fs::remove_dir_all(&dir).ok();
    }

    /// UPSTREAM FAILURE CLASSES 3 AND 4, reproduced from the shape that
    /// killed `example-nix` on 2026-08-30 rather than from the issue text.
    ///
    /// A header that a CUSTOM_COMMAND generates during the build is
    /// resolvable through `virtual_paths` before it exists, so the BFS
    /// queues it and the scan reads it. It must contribute no directives
    /// instead of failing the task.
    #[test]
    fn a_declared_virtual_header_that_does_not_exist_yet_scans_as_empty() {
        let _g = scan_lock();
        let _scratch = Scratch::new("nnvirt");
        let d = _scratch.0.clone();
        std::fs::create_dir_all(&d).unwrap();
        let tu = d.join("nix-channel.cc");
        // Exactly nix's spelling: a quoted include of a .gen.hh that meson
        // writes during the build and declares order-only.
        std::fs::write(&tu, "#include \"unpack-channel.nix.gen.hh\"\n").unwrap();

        let generated = d.join("unpack-channel.nix.gen.hh");
        assert!(
            !generated.exists(),
            "the point of the test is that it is absent"
        );

        let mut virtual_paths = rustc_hash::FxHashMap::default();
        virtual_paths.insert(generated.clone(), generated.clone());

        // The includer resolves it and DECLARES it: that half must keep
        // working, or the generated header never reaches the sandbox.
        let virtual_paths = super::VirtualPaths::new(&virtual_paths);
        let includes = super::extract_includes(
            &tu,
            &tu,
            std::slice::from_ref(&d),
            &super::Dirs::none(),
            Some(&virtual_paths),
        )
        .unwrap()
        .includes;
        assert!(
            includes.contains(&generated),
            "the generated header must still be declared an input: {includes:?}"
        );

        // Scanning the absent file itself is the read that used to die.
        let nested = super::extract_includes(
            &generated,
            &generated,
            std::slice::from_ref(&d),
            &super::Dirs::none(),
            Some(&virtual_paths),
        )
        .unwrap();
        assert!(
            nested.includes.is_empty(),
            "a file with no bytes has no directives"
        );

        std::fs::remove_dir_all(&d).ok();
    }

    /// An include is declared a second time as spelled only where the
    /// spelling is another path than the one it resolved to. One that differs
    /// in bytes alone, a doubled separator here, is the same path and is
    /// declared once; one reached through `..` is declared in both forms.
    #[test]
    fn a_spelling_that_differs_only_in_bytes_is_declared_once() {
        let _g = scan_lock();
        let d = std::env::temp_dir().join(format!("nn-spelled-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("inc/sub")).unwrap();
        let tu = d.join("a.c");
        std::fs::write(&tu, "#include \"made.h\"\n#include \"sub/../up.h\"\n").unwrap();
        let doubled = PathBuf::from(format!("{}/inc//made.h", d.display()));
        let up = d.join("inc/up.h");
        let mut map = rustc_hash::FxHashMap::default();
        map.insert(d.join("inc/made.h"), doubled.clone());
        map.insert(d.join("inc/sub/../up.h"), up.clone());
        let virtual_paths = super::VirtualPaths::new(&map);
        let dirs = [d.join("inc")];
        let includes =
            super::extract_includes(&tu, &tu, &dirs, &super::Dirs::none(), Some(&virtual_paths))
                .unwrap()
                .includes;
        let bytes: Vec<&[u8]> = includes.iter().map(|p| path_bytes(p)).collect();
        assert_eq!(
            bytes,
            [path_bytes(&doubled), path_bytes(&up)],
            "made.h once as resolved; up.h spelled the way it resolved"
        );
        std::fs::remove_dir_all(&d).ok();
    }

    /// A DECLARED FILE THAT IS THERE IS READ, even one with no key to keep
    /// its parse under: only one that is absent has nothing to read. A
    /// generated header dated before 1970 has no key, and answering "nothing
    /// to read" for a missing key would drop what it includes.
    #[test]
    fn a_declared_file_with_no_key_is_still_read() {
        let _g = scan_lock();
        let scratch = Scratch::new("nn-declared-old");
        let d = scratch.0.clone();
        std::fs::create_dir_all(&d).unwrap();
        let made = d.join("made.h");
        std::fs::write(&made, "#include \"inner.h\"\n").unwrap();
        std::fs::write(d.join("inner.h"), "").unwrap();
        let before = std::time::UNIX_EPOCH - std::time::Duration::from_secs(3600);
        std::fs::File::open(&made)
            .unwrap()
            .set_modified(before)
            .unwrap();
        assert_eq!(super::file_key(&made), None, "the fixture has no key");
        let mut map = rustc_hash::FxHashMap::default();
        map.insert(made.clone(), made.clone());
        let declared = super::VirtualPaths::new(&map);
        let includes = super::extract_includes(
            &made,
            &made,
            std::slice::from_ref(&d),
            &super::Dirs::none(),
            Some(&declared),
        )
        .unwrap()
        .includes;
        assert_eq!(
            *includes,
            [std::fs::canonicalize(d.join("inner.h")).unwrap()]
        );
    }

    /// A unit that a second walk is given is kept as a header is, and read again
    /// once its text has changed.
    #[test]
    fn a_unit_many_walks_are_given_is_resolved_twice() {
        let _g = scan_lock();
        let scratch = Scratch::new("nn-given-unit");
        let d = std::fs::canonicalize(&scratch.0).unwrap();
        for f in ["a.h", "b.h"] {
            std::fs::write(d.join(f), "").unwrap();
        }
        let unit = d.join("made.c");
        let write = |text: &str, secs: u64| {
            std::fs::write(&unit, text).unwrap();
            let then = std::time::SystemTime::now() - std::time::Duration::from_secs(secs);
            let file = std::fs::File::options().write(true).open(&unit).unwrap();
            file.set_modified(then).unwrap();
        };
        let walk = || {
            let before = super::RESOLVED_HITS.with(|n| n.get());
            let dirs = std::slice::from_ref(&d);
            let scan = super::bfs_parse_includes(vec![unit.clone()], dirs, None).unwrap();
            let hits = super::RESOLVED_HITS.with(|n| n.get()) - before;
            (scan.includes[1..].to_vec(), hits)
        };
        let (a, b) = (d.join("a.h"), d.join("b.h"));
        write("#include \"a.h\"\n", 60);
        // The header counts from the second walk on, the unit from the third.
        for hits in [0, 1, 2, 2] {
            assert_eq!(walk(), (vec![&*a], hits));
        }
        write("#include \"b.h\"\n", 30);
        assert_eq!(walk(), (vec![&*b], 0));
        assert_eq!(walk(), (vec![&*b], 2));
    }

    /// What a file's includes resolve to is kept by the list of dirs and the
    /// place the file was reached at, and given again only where the search
    /// would find the same: not to another list, not through another place,
    /// not once the file's text has changed, and not where the build's own
    /// map may hold one of the names.
    #[test]
    fn a_files_includes_are_resolved_once_for_a_list_of_dirs() {
        let _g = scan_lock();
        let scratch = Scratch::new("nn-resolved");
        let d = std::fs::canonicalize(&scratch.0).unwrap();
        for sub in ["src", "one", "two", "else"] {
            std::fs::create_dir(d.join(sub)).unwrap();
        }
        for f in [
            "src/beside.h",
            "one/a.h",
            "two/a.h",
            "two/b.h",
            "else/beside.h",
        ] {
            std::fs::write(d.join(f), "").unwrap();
        }
        let unit = d.join("src/u.c");
        std::fs::write(&unit, "#include \"beside.h\"\n#include <a.h>\n").unwrap();
        let (one, two) = (
            vec![d.join("one"), d.join("two")],
            vec![d.join("two"), d.join("one")],
        );
        let ask = |dirs: &[PathBuf], spelled: &Path, map: Option<&super::VirtualPaths>| {
            let before = super::RESOLVED_HITS.with(|n| n.get());
            let known = super::Dirs::of(dirs, 0);
            let got = super::extract_includes(&unit, spelled, dirs, &known, map).unwrap();
            let hit = super::RESOLVED_HITS.with(|n| n.get()) - before;
            let names: Vec<String> = got
                .includes
                .iter()
                .map(|p| p.strip_prefix(&d).unwrap().display().to_string())
                .collect();
            (names.join(" "), hit)
        };
        let is = |names: &str, hit: u64| (names.to_string(), hit);

        assert_eq!(ask(&one, &unit, None), is("src/beside.h one/a.h", 0));
        assert_eq!(ask(&one, &unit, None), is("src/beside.h one/a.h", 1));
        assert_eq!(ask(&two, &unit, None), is("src/beside.h two/a.h", 0));
        let elsewhere = d.join("else/u.c");
        assert_eq!(ask(&one, &elsewhere, None), is("else/beside.h one/a.h", 0));
        assert_eq!(ask(&one, &unit, None), is("src/beside.h one/a.h", 1));

        // The build makes an a.h of its own, and then a file of another name.
        // What it makes is not there at first, and may become a directory.
        let made = |name: &str, to: &str| HashMap::from_iter([(d.join(name), d.join(to))]);
        let (same, other) = (made("one/a.h", "made.h"), made("one/z.h", "made.h"));
        let (same, other) = (
            super::VirtualPaths::new(&same),
            super::VirtualPaths::new(&other),
        );
        for _ in 0..2 {
            assert_eq!(
                ask(&one, &unit, Some(&same)),
                is("src/beside.h one/a.h made.h", 0)
            );
        }
        // Once it is there the answer is kept, for every map that makes an a.h
        // of the same files, in whatever order, and for no other.
        std::fs::write(d.join("made.h"), "").unwrap();
        std::fs::write(d.join("more.h"), "").unwrap();
        let both = [
            ("one/a.h", "made.h"),
            ("two/a.h", "more.h"),
            ("one/z.h", "z"),
        ];
        let both = both.map(|(name, to)| (d.join(name), d.join(to)));
        let two_of = HashMap::from_iter(both.clone());
        let turned = HashMap::from_iter(both.into_iter().rev());
        let elsewhere_made = made("one/a.h", "more.h");
        for (map, names, hits) in [
            (&made("one/a.h", "made.h"), "one/a.h made.h", [0, 1]),
            (&two_of, "one/a.h made.h", [0, 1]),
            (&turned, "one/a.h made.h", [1, 1]),
            (&elsewhere_made, "one/a.h more.h", [0, 1]),
            (&made("one/a.h", "made.h"), "one/a.h made.h", [1, 1]),
        ] {
            for hit in hits {
                assert_eq!(
                    ask(&one, &unit, Some(&super::VirtualPaths::new(map))),
                    is(&format!("src/beside.h {names}"), hit)
                );
            }
        }
        // A file asked about without the names says nothing of what it holds.
        assert_eq!(
            ask(&one, &unit, Some(&super::VirtualPaths::unscreened(&two_of))),
            is("src/beside.h one/a.h made.h", 0)
        );
        assert_eq!(ask(&one, &unit, None), is("src/beside.h one/a.h", 1));
        assert_eq!(
            ask(&one, &unit, Some(&other)),
            is("src/beside.h one/a.h", 1)
        );

        std::fs::write(&unit, "#include <b.h>\n").unwrap();
        assert_eq!(ask(&one, &unit, None), is("two/b.h", 0));
        assert_eq!(ask(&one, &unit, None), is("two/b.h", 1));
    }

    /// THE NEGATIVE CONTROL, and it is the half that matters: the fix must
    /// not turn every genuinely missing header into a silent empty scan.
    /// A file NOT declared virtual still fails loudly.
    #[test]
    fn a_missing_header_that_was_never_declared_virtual_still_fails() {
        let _g = scan_lock();
        let _scratch = Scratch::new("nnvirtneg");
        let d = _scratch.0.clone();
        std::fs::create_dir_all(&d).unwrap();
        let absent = d.join("not-generated-by-anything.h");
        assert!(!absent.exists());

        let empty = rustc_hash::FxHashMap::default();
        let empty = super::VirtualPaths::new(&empty);
        assert!(
            super::extract_includes(
                &absent,
                &absent,
                std::slice::from_ref(&d),
                &super::Dirs::none(),
                Some(&empty)
            )
            .is_err(),
            "an undeclared missing file must still be an error"
        );
        assert!(
            super::extract_includes(
                &absent,
                &absent,
                std::slice::from_ref(&d),
                &super::Dirs::none(),
                None
            )
            .is_err(),
            "and with no virtual map at all"
        );

        std::fs::remove_dir_all(&d).ok();
    }

    /// lttng's shape: the included macro names a second one, which the file
    /// that includes this one defines. Without that definition the scan says
    /// it is incomplete.
    #[test]
    fn an_include_of_a_macro_that_names_another_reads_the_others_file() {
        let _g = scan_lock();
        let d = std::env::temp_dir().join(format!("nn-macro-alias-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (tu, events, points) = (d.join("tu.c"), d.join("events.h"), d.join("points.h"));
        std::fs::write(
            &events,
            "#ifndef TP_EVENTS\n#define TP_EVENTS POINTS_FILE /* old name */\n#endif\n#include TP_EVENTS\n",
        )
        .unwrap();
        std::fs::write(&points, "").unwrap();
        let scan = |text: &str| {
            std::fs::write(&tu, text).unwrap();
            super::retrieve_c_includes_checked("gcc -c tu.c", vec![tu.clone()], None).unwrap()
        };
        let named = scan("#define POINTS_FILE \"points.h\"\n#include \"events.h\"\n");
        assert!(!named.incomplete);
        assert!(named.includes.contains(&&*points.canonicalize().unwrap()));
        assert!(scan("#include \"events.h\"\n/* POINTS_FILE left out */\n").incomplete);
        std::fs::remove_dir_all(&d).ok();
    }

    /// `Scan::path_uses` lists a macro only where every definition the
    /// compile can see is a quoted path, each with its value.
    #[test]
    fn a_macro_include_is_a_path_use_only_when_every_definition_is_a_quoted_path() {
        let _g = scan_lock();
        let d = std::env::temp_dir().join(format!("nn-path-use-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a.h"), "").unwrap();
        std::fs::write(d.join("b.h"), "").unwrap();
        let case = std::cell::Cell::new(0);
        let scan = |text: &str, flags: &str| {
            case.set(case.get() + 1);
            let src = d.join(format!("t{}.c", case.get()));
            std::fs::write(&src, text).unwrap();
            let cmd = format!("gcc {flags} -I{} -c {}", d.display(), src.display());
            retrieve_c_includes_checked(&cmd, vec![src], None)
                .unwrap()
                .path_uses
        };
        let pair = |v: &str| ("CFG_H".to_string(), v.to_string());
        let two_arms =
            "#ifdef X\n#define CFG_H \"a.h\"\n#else\n#define CFG_H \"b.h\"\n#endif\n#include CFG_H\n";
        assert_eq!(scan("#include CFG_H\n", "-DCFG_H='\"a.h\"'"), [pair("a.h")]);
        assert_eq!(
            scan("#define CFG_H \"a.h\"\n#include CFG_H\n", ""),
            [pair("a.h")]
        );
        assert_eq!(scan(two_arms, ""), [pair("a.h"), pair("b.h")]);
        for (text, flags) in [
            // Named by a flag the walk does not read.
            ("#define CFG_H \"a.h\"\n#include CFG_H\n", "-UCFG_H"),
            ("#include CFG_H\n", "-DCFG_H='\"a.h\"' -DCFG_H='<b.h>'"),
            ("#include CFG_H\n", "-DCFG_H=a.h"),
            ("#include CFG_H\n", "-DCFG_H='\"a.h\"' -DCFG_H_OLD=1"),
            // An arm that is not a quoted path.
            (
                "#ifdef X\n#define CFG_H \"a.h\"\n#else\n#define CFG_H <b.h>\n#endif\n#include CFG_H\n",
                "",
            ),
            // Through another macro.
            (
                "#define OTHER \"a.h\"\n#define CFG_H OTHER\n#include CFG_H\n",
                "",
            ),
            // In a branch not taken: dead, not resolved.
            ("#ifdef CFG_H\n#include CFG_H\n#endif\n", ""),
        ] {
            assert!(scan(text, flags).is_empty(), "{text} {flags}");
        }
        std::fs::remove_dir_all(&d).ok();
    }

    /// `#include MACRO` where nothing defines MACRO does not make a scan
    /// incomplete if the compiler cannot reach it, and does in every case
    /// where it could: outside a branch of its own macro or of another that
    /// nothing defines, or with the macro defined in a form this parser does
    /// not follow.
    #[test]
    fn an_include_of_a_macro_nothing_defines_is_dead_only_in_a_branch_not_taken() {
        let _g = scan_lock();
        let d = std::env::temp_dir().join(format!("nn-dead-use-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let case = std::cell::Cell::new(0);
        let scan = |text: &str, flags: &str| {
            case.set(case.get() + 1);
            let src = d.join(format!("t{}.c", case.get()));
            std::fs::write(&src, text).unwrap();
            let cmd = format!("gcc {flags} -I{} -c {}", d.display(), src.display());
            let scan = retrieve_c_includes_checked(&cmd, vec![src], None).unwrap();
            (scan.incomplete, scan.includes.len())
        };
        std::fs::write(d.join("cpu.h"), "").unwrap();
        let ifdef = "#ifdef CFG_H\n#include CFG_H\n#else\n#include \"cpu.h\"\n#endif\n";
        for dead in [
            ifdef,
            "#if defined(CFG_H)\n#include CFG_H\n#endif\n",
            "#if defined CFG_H /* set by the port */\n#include CFG_H\n#endif\n",
            "#ifndef CFG_H\n#include \"cpu.h\"\n#else\n#include CFG_H\n#endif\n",
            "#if !defined(CFG_H)\n#elif FOO\n#include CFG_H\n#endif\n",
            "#ifdef CFG_H\n#if FOO\n#endif\n#include CFG_H\n#endif\n",
            "#ifdef OTHER_SET\n#include CFG_H\n#endif\n",
            "#ifdef _GNU\n#if defined(OTHER_SET)\n#include CFG_H\n#endif\n#endif\n",
            "#ifdef OTHER_SET\n#include CFG_H\n#endif\n#ifdef CFG_H\n#include CFG_H\n#endif\n",
        ] {
            assert!(!scan(dead, "").0, "{dead}");
        }
        for live in [
            "#include CFG_H\n",
            "#ifdef OTHER\n#include CFG_H\n#endif\n",
            "#ifdef _OTHER\n#include CFG_H\n#endif\n",
            "#define OTHER_SET\n#ifdef OTHER_SET\n#include CFG_H\n#endif\n",
            "# define OTHER_SET(x) x\n#ifdef OTHER_SET\n#include CFG_H\n#endif\n",
            "#ifndef OTHER_SET\n#include CFG_H\n#endif\n",
            "#ifdef OTHER_SET\n#include CFG_H\n#endif\n#include CFG_H\n",
            "#ifdef OTHER_SET\n#include CFG_H\n#endif\n#if FOO\n#include CFG_H\n#endif\n",
            "#ifdef CFG_H\n#else\n#include CFG_H\n#endif\n",
            "#ifdef CFG_H\n#endif\n#include CFG_H\n",
            "#ifndef CFG_H\n#include CFG_H\n#endif\n",
            "#if defined(CFG_H) || FOO\n#include CFG_H\n#endif\n",
            "#ifdef CFG_H\n#include CFG_H\n#endif\n#include CFG_H\n",
        ] {
            assert!(scan(live, "").0, "{live}");
        }
        for define in ["<cpu.h>", "OTHER_H", "HDR(cpu)"] {
            let text = format!("#define CFG_H {define}\n{ifdef}");
            assert!(scan(&text, "").0, "{text}");
        }
        let other = "#ifdef OTHER_SET\n#include CFG_H\n#endif\n";
        for flags in ["-DOTHER_SET", "-DCFG_H", "@flags"] {
            assert!(scan(other, flags).0, "{flags}");
        }
        std::fs::write(d.join("sets.h"), "#define OTHER_SET 1\n").unwrap();
        assert!(scan(&format!("#include \"sets.h\"\n{other}"), "").0);
        assert!(scan(&format!("{other}#include \"sets.h\"\n"), "").0);
        // A number names no file; a command that names the macro might.
        assert!(!scan(&format!("#define CFG_H 1\n{ifdef}"), "").0);
        assert!(scan(ifdef, "-DCFG_H").0);
        for flags in [
            "@flags",
            "-include made-later.h",
            "-imacros made-later.h",
            "-includemade-later.h",
            "'-include' made-later.h",
            "-Wp,-include,made-later.h",
        ] {
            assert!(scan(ifdef, flags).0, "{flags}");
        }
        for flags in ["-Wno-missing-include-dirs", "-Ia@b"] {
            assert!(!scan(ifdef, flags).0, "{flags}");
            assert!(!scan(other, flags).0, "{flags}");
        }
        // Defined to a file, it is followed as before.
        assert_eq!(scan(ifdef, "'-DCFG_H=\"cpu.h\"'"), (false, 2));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
