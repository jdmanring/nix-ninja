//! Compile-input narrowing (ROADMAP item 10), opt-in.
//!
//! With `NIX_NINJA_NARROW_COMPILE_INPUTS=1` a compile on the local discovery
//! arm carries only the header-shaped inputs a walk ROOTED AT ITS
//! TRANSLATION UNIT reaches, plus every non-header input. That is the set
//! the scan-coverage and output-identity gates measured
//! (`local/probes/scangate`): every header the compiler read covered in
//! 1,494 of 1,494 sampled compiles, objects byte identical in every narrowed
//! compile measured. The discovery arm's own sets are NOT that set: it seeds
//! from every Built input, so its reach answers "files some generated input
//! includes" rather than what this unit pulls in.
//!
//! Unset, nothing here runs and no emitted derivation changes. Set, every
//! compile that narrows re-keys, which is why turning it on is a boundary
//! decision. A missing header can compile silently against another copy on
//! the include path (a store abseil), so every doubt keeps the task whole:
//! no single unit, a response file, a chained shell command, a precompiled
//! or forced header, a scan error, or an incomplete walk. A header that
//! includes a macro is such a doubt unless the walk has an answer for the
//! macro: every definition a quoted path, each file declared, or the line in
//! a branch the compile cannot take.

use crate::task::{encoded_build_path, normalize_build_path_lexical};
use deps_infer::c_include_parser::{after_hash, Made};
use deps_infer::last_name::{under, LastName};
use harmonia_store_derivation::derivation::Derivation;
use harmonia_store_derivation::derived_path::SingleDerivedPath;
use harmonia_store_path::{StoreDir, StorePath};
use nix_ninja_task::derived_file::{header_like, split_encoded_list, ENCODED_LIST_SEP};
use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, RwLock};

/// The switch. Part of the invocation record (`cli::invocation`), so a later
/// pass with it flipped reuses no derivation the other setting wrote.
pub const KNOB: &str = "NIX_NINJA_NARROW_COMPILE_INPUTS";

pub static NARROWED_TASKS: AtomicU64 = AtomicU64::new(0);
pub static DROPPED_INPUTS: AtomicU64 = AtomicU64::new(0);
pub static KEPT_WHOLE: AtomicU64 = AtomicU64::new(0);
/// Carried headers kept and walked because a reached file spells their name
/// and the walk had taken another file of it.
pub static SAME_NAME_KEPT: AtomicU64 = AtomicU64::new(0);
/// Headers walked because a directory the compiler wrapper adds holds a
/// name some reached file spells, and the walk had taken another file of it.
pub static WRAPPER_COPIES: AtomicU64 = AtomicU64::new(0);
/// Thread time in narrowing, in microseconds: all of it, and of it the
/// include walk, the reading of each reached file, and the rewrite.
static TOOK_US: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
const ALL: usize = 0;
const WALK: usize = 1;
const READ: usize = 2;
const REWRITE: usize = 3;

/// Adds the time since `since` to one of `TOOK_US`.
fn took(part: usize, since: std::time::Instant) {
    TOOK_US[part].fetch_add(since.elapsed().as_micros() as u64, Ordering::Relaxed);
}

/// Why a compile was kept whole, one counter per reason, printed beside the
/// total so a round says which rule keeps compiles whole.
const WHY: [&str; 16] = [
    "operator",
    "no -c",
    "flag",
    "unit",
    "forced include",
    "walk error",
    "walk incomplete",
    "__has_include",
    "include_next or import",
    "computed include",
    "spliced include",
    "comment at #",
    "trigraph",
    "module",
    "unreadable",
    "divergence",
];
static KEPT_WHY: [AtomicU64; 16] = [const { AtomicU64::new(0) }; 16];

fn keep_whole(why: &str, cmdline: &str, detail: &str) {
    debug_assert!(WHY.contains(&why), "keep-whole reason {why} is not in WHY");
    // Which step and why, where a round asks (`NIX_NINJA_DIAG`): the totals
    // say how many compiles a rule keeps whole and never which.
    if crate::task::diag_on() {
        // Both ends: a link or a generator shows at the head, a compile's
        // unit at the tail.
        let n = cmdline.chars().count();
        let head: String = cmdline.chars().take(120).collect();
        let tail: String = cmdline
            .chars()
            .skip(n.saturating_sub(200).max(120))
            .collect();
        let gap = if n > 320 { " ... " } else { "" };
        eprintln!("nix-ninja: narrowing kept whole ({why}{detail}): {head}{gap}{tail}");
    }
    KEPT_WHOLE.fetch_add(1, Ordering::Relaxed);
    if let Some(i) = WHY.iter().position(|w| *w == why) {
        KEPT_WHY[i].fetch_add(1, Ordering::Relaxed);
    }
}

pub fn enabled() -> bool {
    std::env::var(KNOB).as_deref() == Ok("1")
}

/// C and C++ only: Objective-C units are not narrowed.
const UNIT_EXTENSIONS: &[&str] = &["c", "cc", "cpp", "cxx", "c++", "C"];

/// Flags whose value is the NEXT argument, so the value is never read as a
/// source operand.
const TAKES_VALUE: &[&str] = &[
    "-o",
    "-I",
    "-D",
    "-U",
    "-x",
    "-MF",
    "-MT",
    "-MQ",
    "-isystem",
    "-iquote",
    "-idirafter",
    "-isysroot",
    "--sysroot",
    "-target",
    "-arch",
    "-Xclang",
    "-Xlinker",
    "-Xassembler",
    "-dumpbase",
    "-dumpdir",
    "-aux-info",
];

/// The one translation unit a compile names, or None where narrowing must
/// keep the task whole.
pub fn compile_unit(cmdline: &str) -> Option<PathBuf> {
    compile_roots(cmdline).ok().map(|(unit, _)| unit)
}

/// The unit and every file a separated `-include` forces before it, the
/// roots of the walk, or the reason the command is refused. A forced header
/// is a root, not a refusal: CMake's precompiled header is exactly that
/// (`-include .../cmake_pch.hxx` on every compile of a target, measured on
/// kcoreaddons 6.26, 52 of 60 compiles), and the compiler reads the header
/// as text whenever its `.gch` is not usable. The `.gch` is not header
/// shaped, so it always stays. `-imacros` in either spelling is refused.
fn compile_roots(cmdline: &str) -> Result<(PathBuf, Vec<PathBuf>), &'static str> {
    // On the RAW text: a shell operator glued to a word (`x.o;cmd`,
    // `2>log`) survives tokenizing as part of one argument.
    if cmdline.contains([';', '|', '&', '`', '>', '<', '\n']) || cmdline.contains("$(") {
        return Err("operator");
    }
    let args = deps_infer::words::split(cmdline).map_err(|_| "operator")?;
    if !args.iter().any(|a| a == "-c") {
        return Err("no -c");
    }
    // Every argument is tested, including the value after a flag that
    // takes one, so `-Xclang -include-pch` is refused here.
    let doubtful = |a: &String| {
        a.starts_with('@')
            || (a.starts_with("-include") && a != "-include")
            || a.starts_with("--include")
            || a.starts_with("-imacros")
            || a.starts_with("--imacros")
            || a.starts_with("-Wp,")
            || a == "-Xpreprocessor"
            || a.ends_with(".gch")
            || a.ends_with(".pch")
            // A module compile (a dyndep edge) reads a module interface the
            // walk does not model.
            || (a.starts_with("-f") && a.contains("module"))
            || a.contains("c++-module")
            || a.contains("header-unit")
            || a == "--precompile"
    };
    if args.iter().any(doubtful) {
        return Err("flag");
    }
    let mut units = Vec::new();
    let mut forced = Vec::new();
    let mut after_c = None;
    let mut it = args.iter().skip(1);
    while let Some(a) = it.next() {
        if a == "-include" {
            forced.push(PathBuf::from(it.next().ok_or("flag")?));
            continue;
        }
        if a == "-c" {
            // The operand that follows, read by the same walk that skips
            // flag values, so a `-c` that is itself a value is never taken.
            after_c = it.clone().next().map(PathBuf::from);
            continue;
        }
        if a.starts_with('-') {
            if TAKES_VALUE.contains(&a.as_str()) {
                it.next();
            }
            continue;
        }
        let ext = Path::new(a).last_ext().and_then(|e| e.to_str());
        if ext.is_some_and(|e| UNIT_EXTENSIONS.contains(&e)) {
            units.push(PathBuf::from(a));
        }
    }
    // THE OPERAND OF `-c` AND THE ONLY ONE: GN, CMake and meson all write
    // the unit directly after `-c`, and a second source-shaped operand
    // (a value of a flag this table does not know) means the command was
    // not read correctly.
    match (units.as_slice(), after_c) {
        ([one], Some(c)) if *one == c => Ok((c, forced)),
        _ => Err("unit"),
    }
}

/// Whether a file uses a directive the include walk does not model, so a
/// header it reaches could be missing from the walk's answer: a computed `#include`/`#embed` (a macro, whose
/// arms the walk reads only partly), any `__has_include`, or a C++ module
/// declaration or import, a `#` preceded or followed by a comment, or a
/// trigraph anywhere. `%:` is read as the `#` it spells. Also
/// three forms the scanner does read and this check keeps whole all the same:
/// `#include_next`, `#import`, and an include line a backslash continues.
pub fn unmodelled_directive(text: &[u8]) -> bool {
    unmodelled_kind(text, &[]).is_some()
}

/// `unmodelled_directive` naming the first kind found, as `WHY` spells it.
/// `settled` are the macros the walk has an answer for: an `#include` of one
/// alone on its line is not a computed include here. The walk either
/// declared the file every value names (`Scan::path_uses`) or found the line
/// in a branch the compile cannot take (`Scan::dead_uses`).
fn unmodelled_kind(text: &[u8], settled: &[&str]) -> Option<&'static str> {
    let spliced = &phase2(text);
    let asked = !has_include_asked(spliced, &[(HAS_INCLUDE, Asks::Word)]).unread;
    unmodelled_in(text, spliced, asked).kind(settled)
}

/// What keeps a compile whole in one file, apart from the compile: the
/// macros an `#include` of it names alone on its line, in order, up to the
/// first directive nothing can settle, and that directive's kind.
#[derive(Default)]
struct Unmodelled {
    settle: Vec<Vec<u8>>,
    then: Option<&'static str>,
}

impl Unmodelled {
    /// The first kind found, as `WHY` spells it, for a compile whose walk
    /// has an answer for each macro of `settled`.
    fn kind(&self, settled: &[&str]) -> Option<&'static str> {
        let open = |name: &Vec<u8>| !settled.iter().any(|s| s.as_bytes() == name.as_slice());
        if self.settle.iter().any(open) {
            Some("computed include")
        } else {
            self.then
        }
    }
}

/// What one line holds that the walk does not model.
enum Line<'a> {
    Kind(&'static str),
    /// `#include NAME` and nothing more: modelled where the walk settled
    /// `NAME`.
    IncludeOf(&'a [u8]),
}

/// `unmodelled_kind` for a file read once: `text` as it is on disk,
/// `spliced` the same after `phase2`, and `asked` whether every
/// `__has_include` in it could be read (`has_include_asked`).
fn unmodelled_in(raw: &[u8], text: &[u8], asked: bool) -> Unmodelled {
    let fixed = |kind| Unmodelled {
        settle: Vec::new(),
        then: Some(kind),
    };
    let spliced = || raw.split(|b| *b == b'\n').any(spliced_include);
    if memchr::memchr(b'\\', raw).is_some() && spliced() {
        return fixed("spliced include");
    }
    if !asked {
        return fixed("__has_include");
    }
    // `??=` spells `#` and `??/` a backslash where the compiler reads
    // trigraphs. The walk reads neither.
    if memchr::memmem::find_iter(text, b"??=").next().is_some()
        || memchr::memmem::find_iter(text, b"??/").next().is_some()
    {
        return fixed("trigraph");
    }
    // What a module's declaration opens with stands behind no `#`.
    let declares = |word: &[u8]| memchr::memmem::find(text, word).is_some();
    if declares(b"import") || declares(b"export") || declares(b"module") {
        unmodelled_line(text.split(|b| *b == b'\n'))
    } else {
        unmodelled_line(lines_with_hash(text))
    }
}

fn unmodelled_line<'a>(lines: impl Iterator<Item = &'a [u8]>) -> Unmodelled {
    let mut settle = Vec::new();
    for line in lines {
        match line_kind(line) {
            None => {}
            Some(Line::IncludeOf(name)) => settle.push(name.to_vec()),
            Some(Line::Kind(kind)) => {
                return Unmodelled {
                    settle,
                    then: Some(kind),
                }
            }
        }
    }
    Unmodelled { settle, then: None }
}

fn line_kind(line: &[u8]) -> Option<Line<'_>> {
    if line
        .windows(2)
        .enumerate()
        .any(|(i, w)| w == b"*/" && after_hash(&line[i + 2..]).is_some())
    {
        return Some(Line::Kind("comment at #"));
    }
    let line = line.trim_ascii_start();
    if let Some(d) = after_hash(line) {
        let d = d.trim_ascii_start();
        if d.starts_with(b"/") {
            return Some(Line::Kind("comment at #"));
        }
        if d.starts_with(b"include_next") || d.starts_with(b"import") {
            return Some(Line::Kind("include_next or import"));
        }
        for kw in [&b"include"[..], b"embed"] {
            if let Some(rest) = d.strip_prefix(kw) {
                let rest = rest.trim_ascii_start();
                if rest.starts_with(b"\"") || rest.starts_with(b"<") {
                    return None;
                }
                let name_len = rest
                    .iter()
                    .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_')
                    .count();
                let (name, after) = rest.split_at(name_len);
                let after = after.trim_ascii();
                let alone =
                    after.is_empty() || after.starts_with(b"/*") || after.starts_with(b"//");
                return Some(if kw == b"include" && alone {
                    Line::IncludeOf(name)
                } else {
                    Line::Kind("computed include")
                });
            }
        }
        return None;
    }
    (line.strip_prefix(b"import").is_some_and(|r| {
        r.starts_with(b" ")
            || r.starts_with(b"<")
            || r.starts_with(b"\"")
            || r.starts_with(b":")
    }) || line.starts_with(b"export module")
        || line.starts_with(b"export import")
        || line.starts_with(b"module;")
        // A name, a partition, the fragment's `;` or a comment follows
        // in a declaration. In C `module` is an identifier like any
        // other, and `module = f();` opens a line in seven nss sources.
        || line
            .strip_prefix(b"module ")
            .and_then(|r| r.trim_ascii_start().first())
            .is_some_and(|b| b.is_ascii_alphabetic() || b"_:;/".contains(b)))
    .then_some(Line::Kind("module"))
}

/// Drops from `NIX_NINJA_INPUTS` every header-shaped entry not in `reached`
/// (the unit is a source, never header shaped, so it always stays), and from `drv.inputs` every path that only
/// dropped entries name (a producer some kept entry still names stays).
/// Paths are compared absolute (relative ones joined onto `build_dir`),
/// lexically. Returns the count dropped, or, changing nothing, every
/// carried header the walk did not reach whose build path ENDS WITH one of
/// `spelled` (the include spellings written in the reached files): the
/// compiler may have taken that file where the walk took another of its
/// name, and what it includes in turn has not been walked.
pub fn narrow_to_reached(
    drv: &mut Derivation,
    store_dir: &StoreDir,
    build_dir: &Path,
    reached: &[impl AsRef<Path>],
    spelled: &[impl AsRef<Path>],
) -> Result<usize, Vec<PathBuf>> {
    let key: &[u8] = b"NIX_NINJA_INPUTS";
    let Some(raw) = drv
        .env
        .get(key)
        .and_then(|v| std::str::from_utf8(v).ok())
        .map(str::to_owned)
    else {
        return Ok(0);
    };
    // ONE ABSOLUTE FORM FOR BOTH SIDES: a header outside the build dir is
    // carried as `../src/s.h` and a walk through an absolute `-I` reports
    // `/build/source/src/s.h`; joining onto the build dir names both alike.
    // Compared by bytes, which is the same question once both are normal.
    let norm = |p: &Path| normalize_build_path_lexical(&build_dir.join(p)).into_os_string();
    let mut keep: rustc_hash::FxHashSet<std::borrow::Cow<std::ffi::OsStr>> = Default::default();
    keep.extend(reached.iter().map(AsRef::as_ref).map(|p| {
        if p.is_absolute() && crate::task::is_plain(p) {
            p.as_os_str().into()
        } else {
            norm(p).into()
        }
    }));
    let plain_dir = build_dir.is_absolute() && crate::task::is_plain(build_dir);
    let mut joined = PathBuf::new();
    let (kept, dropped): (Vec<&str>, Vec<&str>) = split_encoded_list(&raw).partition(|e| {
        let bp = Path::new(encoded_build_path(e));
        if !header_like(bp) {
            return true;
        }
        if plain_dir && crate::task::joined_by_text(build_dir, bp, &mut joined) {
            return keep.contains(joined.as_os_str());
        }
        keep.contains(norm(bp).as_os_str())
    });
    if dropped.is_empty() {
        return Ok(0);
    }
    // A path ends with a name only where their last components are the
    // same, so the names are looked up by it: every dropped entry against
    // every spelling was 3 ms a compile on qemu's `qemu-img`.
    let mut by_last: HashMap<&std::ffi::OsStr, Vec<&Path>> = HashMap::default();
    let mut no_last: Vec<&Path> = Vec::new();
    for sp in spelled.iter().map(AsRef::as_ref) {
        match sp.last_name() {
            Some(last) => by_last.entry(last).or_default().push(sp),
            None => no_last.push(sp),
        }
    }
    let same_name: Vec<PathBuf> = dropped
        .iter()
        .map(|e| PathBuf::from(encoded_build_path(e)))
        .filter(|bp| {
            bp.last_name()
                .and_then(|last| by_last.get(last))
                .into_iter()
                .flatten()
                .chain(&no_last)
                .any(|sp| bp.ends_with(sp))
        })
        .collect();
    if !same_name.is_empty() {
        return Err(same_name);
    }
    fn path_of<'a>(e: &&'a str) -> &'a str {
        e.split(':').next().unwrap_or("")
    }
    let still_named: HashSet<&str> = kept.iter().map(path_of).collect();
    // A store path is compared as one, so that only an input that is shown as
    // a placeholder has to be written out.
    let mut gone: HashSet<StorePath> = Default::default();
    let mut gone_placeholders: HashSet<&str> = Default::default();
    for p in dropped.iter().map(path_of) {
        if still_named.contains(p) {
            continue;
        }
        match store_dir.parse(p) {
            Ok(path) => {
                gone.insert(path);
            }
            Err(_) => {
                gone_placeholders.insert(p);
            }
        }
    }
    let mut shown = String::new();
    drv.inputs.retain(|dp| match dp {
        SingleDerivedPath::Opaque(path) => !gone.contains(path),
        _ if gone_placeholders.is_empty() => true,
        _ => {
            shown.clear();
            nix_ninja_task::derived_file::write_shown(&mut shown, store_dir, dp);
            !gone_placeholders.contains(shown.as_str())
        }
    });
    drv.env
        .insert(key.into(), kept.join(ENCODED_LIST_SEP).into_bytes().into());
    Ok(dropped.len())
}

/// Narrows one compile's derivation after discovery. `view` maps each
/// Built input's build path to its realised path, as the discovery walk
/// reads it. `also_keep` is what discovery itself added in this call (its
/// uploads include tree members and staged outer-output headers, which
/// need not sit on disk where the walk looks), and is never dropped. Every
/// doubt keeps the derivation whole and counts it.
pub fn narrow_compile(
    drv: &mut Derivation,
    cmdline: &str,
    build_dir: &Path,
    store_dir: &StoreDir,
    view: &HashMap<PathBuf, PathBuf>,
    also_keep: &[PathBuf],
    outer: &[String],
) {
    let began = std::time::Instant::now();
    narrow_compile_timed(drv, cmdline, build_dir, store_dir, view, also_keep, outer);
    took(ALL, began);
}

fn narrow_compile_timed(
    drv: &mut Derivation,
    cmdline: &str,
    build_dir: &Path,
    store_dir: &StoreDir,
    view: &HashMap<PathBuf, PathBuf>,
    also_keep: &[PathBuf],
    outer: &[String],
) {
    let (unit, forced) = match compile_roots(cmdline) {
        Ok(r) => r,
        Err(why) => return keep_whole(why, cmdline, ""),
    };
    // A macro the command line or the compiler wrapper defines to the word
    // is in no file the walk reads.
    let outside = [cmdline, wrapper_flags()];
    if outside.iter().any(|t| t.contains("__has_include")) {
        return keep_whole("__has_include", cmdline, ", the command line");
    }
    // THE VIEW UNDER BOTH SPELLINGS: it is keyed by relative build path, and
    // a walk through an absolute `-I` onto the build dir (CMake's form) asks
    // for `/build/.../gen/g.h`, missed it, and reported itself complete.
    let view = Made::within(view, build_dir);
    // GCC'S RESOLUTION, as discovery does it: the working directory, then
    // the `-I` chain (`forced_include_seeds`). A name it resolves nowhere,
    // or a duplicate, keeps the task whole: a root the walk lacks would let
    // its headers drop.
    let roots = crate::task::forced_include_seeds(cmdline, build_dir);
    if roots.len() != forced.len() {
        return keep_whole("forced include", cmdline, "");
    }
    // A CARRIED HEADER OF A SPELLED NAME THE WALK DID NOT REACH IS WALKED
    // TOO, and kept. Where a header exists twice under one name the
    // compiler may read either copy, and where a file only asks about a
    // name (`__has_include`) the walk reads nothing. Each such header
    // stays, with what it includes, and the walk is run again from them
    // until no carried header of a spelled name is left out. The headers
    // the walk has read are then closed under the names they spell, so a
    // header the compiler reaches from one of them is kept in whatever
    // order it searches. What discovery added in this call (`also_keep`)
    // is kept without being read here: discovery walked it. Every round
    // adds a header; a walk still adding them at the bound keeps the
    // compile whole.
    //
    // THE WALK SEARCHES THE WRAPPER'S DIRECTORIES TOO. The compiler does:
    // its wrapper adds an `-isystem` for every build input, and a header
    // found only there can include one of the package's own, which the
    // walk would otherwise never reach and the compile would lose. Where
    // one of those directories holds a name some reached file spells and
    // the walk took another file of that name, that copy is walked as
    // well, so the answer does not rest on the order the directories are
    // searched in or on which of the wrapper's variables this compiler
    // reads.
    let wrapper = wrapper_dirs();
    let walk_cmd = format!("{cmdline}{}", wrapper.flags);
    let mut same_name: Vec<PathBuf> = Vec::new();
    let mut copies: Vec<PathBuf> = Vec::new();
    for _ in 0..SAME_NAME_ROUNDS {
        let began = std::time::Instant::now();
        let scan = deps_infer::c_include_parser::retrieve_c_includes_in(
            &walk_cmd,
            std::iter::once(unit.clone())
                .chain(roots.iter().cloned())
                .chain(
                    same_name
                        .iter()
                        .map(|p| unstaged(p, build_dir, view, outer)),
                )
                .chain(copies.iter().cloned())
                .collect(),
            Some(view),
        );
        took(WALK, began);
        let s = match scan {
            Ok(s) if !s.incomplete => s,
            Ok(_) => return keep_whole("walk incomplete", cmdline, ""),
            Err(e) => return keep_whole("walk error", cmdline, &format!(", {e}")),
        };
        let settled: Vec<&str> = s
            .path_uses
            .iter()
            .map(|(name, _)| name.as_str())
            .chain(s.dead_uses.iter().map(String::as_str))
            .collect();
        let began = std::time::Instant::now();
        let inspected = inspect_reached(&s.includes, view, store_dir, outer, &settled, &outside);
        took(READ, began);
        let mut spelled = match inspected {
            Ok(sp) => sp,
            Err((why, file)) => return keep_whole(why, cmdline, &format!(", {}", file.display())),
        };
        // A macro's value is a spelling too: a carried header of that
        // name the walk did not reach is the same divergence.
        spelled.extend(s.path_uses.iter().map(|(_, v)| plain_tail(v).into()));
        let more = wrapper_copies(&spelled, &s.includes, &copies, store_dir, outer);
        if !more.is_empty() {
            copies.extend(more);
            continue;
        }
        // A header the walk read in the outer derivation's own output is
        // carried under its staged name.
        let staged: Vec<PathBuf> = s
            .includes
            .iter()
            .filter_map(|p| crate::task::outer_stage_output_path_in(p, outer))
            .collect();
        let reached: Vec<&Path> = s
            .includes
            .into_iter()
            .chain(staged.iter().chain(also_keep).map(PathBuf::as_path))
            .collect();
        let began = std::time::Instant::now();
        let narrowed = narrow_to_reached(drv, store_dir, build_dir, &reached, &spelled);
        took(REWRITE, began);
        match narrowed {
            Ok(n) => {
                NARROWED_TASKS.fetch_add(1, Ordering::Relaxed);
                DROPPED_INPUTS.fetch_add(n as u64, Ordering::Relaxed);
                SAME_NAME_KEPT.fetch_add(same_name.len() as u64, Ordering::Relaxed);
                WRAPPER_COPIES.fetch_add(copies.len() as u64, Ordering::Relaxed);
                return;
            }
            Err(more) => same_name.extend(more),
        }
    }
    let first = same_name.first().map(|p| format!(", {}", p.display()));
    keep_whole("divergence", cmdline, first.as_deref().unwrap_or(""))
}

/// The flags the compiler wrapper adds to every compile. Read once: the
/// wrapper's variables do not change while a build is driven.
fn wrapper_flags() -> &'static str {
    static FLAGS: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    FLAGS.get_or_init(|| {
        std::env::vars_os()
            .filter(|(k, _)| is_wrapper_flag_variable(&k.to_string_lossy()))
            .map(|(_, v)| v.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join(" ")
    })
}

/// The include directories among the wrapper's flags.
pub struct WrapperDirs {
    /// As words to add to a command line, each directory once, in the
    /// order and under the flag of its first mention.
    pub flags: String,
    pub dirs: Vec<PathBuf>,
}

fn wrapper_dirs() -> &'static WrapperDirs {
    static DIRS: std::sync::OnceLock<WrapperDirs> = std::sync::OnceLock::new();
    DIRS.get_or_init(|| include_dirs_in(wrapper_flags()))
}

/// The directories `flags` adds to the search. The wrapper expands its
/// variables unquoted, so a word ends at white space and nowhere else.
pub fn include_dirs_in(flags: &str) -> WrapperDirs {
    const KINDS: [&str; 4] = ["-isystem", "-idirafter", "-iquote", "-I"];
    let mut out = WrapperDirs {
        flags: String::new(),
        dirs: Vec::new(),
    };
    let mut words = flags.split_whitespace();
    while let Some(word) = words.next() {
        let Some((kind, glued)) = KINDS
            .iter()
            .find_map(|k| word.strip_prefix(k).map(|rest| (*k, rest)))
        else {
            continue;
        };
        let dir = match glued {
            "" => words.next(),
            // `-I=dir` is a directory under the sysroot, which no wrapper
            // variable carries; it is left to the compiler.
            d if d.starts_with('=') => None,
            d => Some(d),
        };
        let Some(dir) = dir.map(PathBuf::from) else {
            continue;
        };
        if !out.dirs.contains(&dir) {
            out.flags.push_str(&format!(
                " {kind} {}",
                shell_words::quote(&dir.to_string_lossy())
            ));
            out.dirs.push(dir);
        }
    }
    out
}

/// The wrapper's directories by whether what they hold can change while a
/// build is driven. One in the store cannot, the outer derivation's own
/// output excepted: it is listed once, and what it holds under a name is
/// kept. Any other is asked each time.
pub struct Held {
    /// Each with the names of its entries.
    fixed: Vec<(PathBuf, HashSet<std::ffi::OsString>)>,
    live: Vec<PathBuf>,
    /// The files the fixed ones hold under a spelled name, links resolved.
    under: RwLock<rustc_hash::FxHashMap<PathBuf, Arc<[PathBuf]>>>,
}

impl Held {
    pub fn new(dirs: &[PathBuf], store_dir: &StoreDir, outer: &[String]) -> Held {
        let (fixed, live): (Vec<PathBuf>, Vec<PathBuf>) = dirs.iter().cloned().partition(|d| {
            d.starts_with(store_dir.to_path()) && !outer.iter().any(|root| d.starts_with(root))
        });
        let entries = |d: &Path| {
            std::fs::read_dir(d)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.file_name())
                .collect()
        };
        Held {
            fixed: fixed
                .into_iter()
                .map(|d| {
                    let e = entries(&d);
                    (d, e)
                })
                .collect(),
            live,
            under: RwLock::default(),
        }
    }

    /// The files the directories hold under a spelled name, where the walk
    /// has not read them: neither among `reached` nor among `walked`, the
    /// copies given to it as roots already. Each is named as the walk names
    /// a store file, with its links resolved.
    pub fn copies(
        &self,
        spelled: &[impl AsRef<Path>],
        reached: &[impl AsRef<Path>],
        walked: &[PathBuf],
    ) -> Vec<PathBuf> {
        let file = |p: PathBuf| p.is_file().then(|| std::fs::canonicalize(p).ok()).flatten();
        let read = reached.iter().map(AsRef::as_ref);
        let have: HashSet<&Path> = read.chain(walked.iter().map(PathBuf::as_path)).collect();
        let mut more: Vec<PathBuf> = Vec::new();
        for name in spelled.iter().map(AsRef::as_ref) {
            let known = self.under.read().unwrap().get(name).cloned();
            let kept = known.unwrap_or_else(|| {
                let first = name.components().next().map(|c| c.as_os_str().to_owned());
                let found: Arc<[PathBuf]> = self
                    .fixed
                    .iter()
                    .filter(|(_, entries)| first.as_ref().is_some_and(|f| entries.contains(f)))
                    .filter_map(|(d, _)| file(d.join(name)))
                    .collect();
                self.under
                    .write()
                    .unwrap()
                    .insert(name.to_path_buf(), found.clone());
                found
            });
            let live = self.live.iter().filter_map(|d| file(d.join(name)));
            for p in kept.iter().cloned().chain(live) {
                if !have.contains(p.as_path()) && !more.contains(&p) {
                    more.push(p);
                }
            }
        }
        more
    }
}

/// `Held::copies` over the wrapper's directories. The store and the outer
/// outputs are those of the first call: they do not change in a process.
fn wrapper_copies(
    spelled: &[Cow<Path>],
    reached: &[&Path],
    walked: &[PathBuf],
    store_dir: &StoreDir,
    outer: &[String],
) -> Vec<PathBuf> {
    static HELD: std::sync::OnceLock<Held> = std::sync::OnceLock::new();
    let dirs = &wrapper_dirs().dirs;
    if dirs.is_empty() {
        return Vec::new();
    }
    HELD.get_or_init(|| Held::new(dirs, store_dir, outer))
        .copies(spelled, reached, walked)
}

/// Whether the compiler wrapper reads compile flags from this variable.
pub fn is_wrapper_flag_variable(name: &str) -> bool {
    name.starts_with("NIX_CFLAGS_COMPILE")
}

/// Whether `text` holds `word` as an identifier of its own.
fn names(text: &[u8], word: &[u8]) -> bool {
    let ident = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut from = 0;
    while let Some(at) = memchr::memmem::find(&text[from..], word).map(|i| i + from) {
        let end = at + word.len();
        if !(at > 0 && ident(text[at - 1]) || text.get(end).is_some_and(|b| ident(*b))) {
            return true;
        }
        from = at + 1;
    }
    false
}

/// How many times the walk is run again for carried headers of a spelled
/// name before the compile is kept whole.
const SAME_NAME_ROUNDS: usize = 8;

/// How many layers of macros defined by macros that ask are followed
/// before the compile is kept whole.
const MACRO_ROUNDS: usize = 4;

/// Where the walk reads a carried header. One staged under
/// `OUTER_STAGE_DIR` exists only in a task's sandbox; the driver reads the
/// file it was uploaded from, in the outer derivation's own output. Any
/// other path, and a staged one a producer makes (the view has it), is
/// read where it is carried.
fn unstaged(carried: &Path, build_dir: &Path, view: Made, outer: &[String]) -> PathBuf {
    let rest = match carried.strip_prefix(crate::task::OUTER_STAGE_DIR) {
        // A climb is no staged path: it would name a file outside the output.
        Ok(rest)
            if rest
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_)))
                && view.get(carried).is_none()
                && !build_dir.join(carried).exists() =>
        {
            rest
        }
        _ => return carried.to_path_buf(),
    };
    outer
        .iter()
        .map(|root| Path::new(root).join(rest))
        .find(|p| p.is_file())
        .unwrap_or_else(|| carried.to_path_buf())
}

/// What narrowing reads in one file, kept for every compile that reaches it:
/// a header is reached by many, and reading, splicing and searching each
/// again for each compile was most of narrowing's time in the driver (7 of
/// 11 ms a compile on qemu's `qemu-img`).
struct FileFacts {
    /// What the file asks with `__has_include` itself.
    asked: Asked,
    /// The operands of its include directives.
    spellings: Vec<PathBuf>,
    unmodelled: Unmodelled,
    /// What it asks with each macro it has been asked about so far. Few
    /// macros ask, so a list.
    uses: Mutex<Vec<Use>>,
}

/// A macro, what it does in a question, and what one file asks with it.
type Use = (Vec<u8>, Asks, &'static Asked);

impl FileFacts {
    /// What the file at `read` asks with `word`, read from it the first time.
    fn uses(&self, read: &Path, word: &[u8], kind: Asks) -> std::io::Result<&'static Asked> {
        let known = |uses: &Vec<Use>| {
            uses.iter()
                .find(|(w, k, _)| w == word && *k == kind)
                .map(|(_, _, a)| *a)
        };
        if let Some(hit) = known(&self.uses.lock().unwrap()) {
            return Ok(hit);
        }
        let asked = has_include_asked(&phase2(&std::fs::read(read)?), &[(word, kind)]);
        let mut uses = self.uses.lock().unwrap();
        if let Some(hit) = known(&uses) {
            return Ok(hit);
        }
        let asked = Box::leak(Box::new(asked));
        uses.push((word.to_vec(), kind, asked));
        Ok(asked)
    }
}

/// `FileFacts` of the file at `read`, from the record kept under its size
/// and modification time where they still hold (`file_key`, the key the
/// include scan keeps its own parse under, with the same limit: an edit of
/// the same size within the filesystem's time step is not seen). A record is
/// kept for the life of the process, as the paths of a walk are.
fn facts_of(read: &Path) -> std::io::Result<(FileKey, &'static FileFacts)> {
    // By the path's bytes: hashing each component costs several times more.
    type Facts =
        RwLock<rustc_hash::FxHashMap<std::ffi::OsString, ((u64, u128), &'static FileFacts)>>;
    static FACTS: LazyLock<Facts> = LazyLock::new(Default::default);
    let key = deps_infer::c_include_parser::file_key(read);
    if let Some(key) = key {
        if let Some((k, f)) = FACTS.read().unwrap().get(read.as_os_str()) {
            if *k == key {
                return Ok((Some(key), f));
            }
        }
    }
    let raw = std::fs::read(read)?;
    let text = phase2(&raw);
    let asked = has_include_asked(&text, &[(HAS_INCLUDE, Asks::Word)]);
    let f: &'static FileFacts = Box::leak(Box::new(FileFacts {
        unmodelled: unmodelled_in(&raw, &text, !asked.unread),
        spellings: directive_spellings(&text),
        asked,
        uses: Mutex::default(),
    }));
    if let Some(key) = key {
        FACTS.write().unwrap().insert(read.into(), (key, f));
    }
    Ok((key, f))
}

type FileKey = Option<(u64, u128)>;

/// `facts_of` for the paths a walk returned, by where each is kept in memory:
/// the walk keeps one copy of a path for the life of the process, so its
/// address says which it is without its text being hashed and compared.
#[derive(Default)]
struct ByPlace(rustc_hash::FxHashMap<(usize, usize), Placed>);

struct Placed {
    key: (u64, u128),
    /// Whether the file can no longer change, so its key is not asked for.
    fixed: bool,
    facts: &'static FileFacts,
}

impl ByPlace {
    fn place(p: &'static Path) -> (usize, usize) {
        let bytes = p.as_os_str().as_encoded_bytes();
        (bytes.as_ptr() as usize, bytes.len())
    }

    fn get(&self, p: &'static Path) -> Option<&'static FileFacts> {
        let known = self.0.get(&Self::place(p))?;
        let stands = known.fixed || deps_infer::c_include_parser::file_key(p) == Some(known.key);
        stands.then_some(known.facts)
    }

    fn read(p: &'static Path) -> std::io::Result<&'static FileFacts> {
        let (key, facts) = facts_of(p)?;
        if let Some(key) = key {
            let fixed = deps_infer::c_include_parser::never_changes(p);
            let placed = Placed { key, fixed, facts };
            BY_PLACE.write().unwrap().0.insert(Self::place(p), placed);
        }
        Ok(facts)
    }
}

static BY_PLACE: LazyLock<RwLock<ByPlace>> = LazyLock::new(Default::default);

/// Asks every reached file (a generated one through the view, as the walk
/// read it). `outside` is the text that defines macros outside them: the
/// command line and the compiler wrapper's flags. An error naming the
/// reason when a file outside the store, or
/// inside the outer derivation's own output, uses
/// a directive the walk does not model, or any file cannot be read
/// (unreachable in practice: the walk already read every file it reports,
/// and a failed read fails the walk first).
/// The error names the file with the reason.
/// Otherwise the include spellings those files write, each reduced to its
/// trailing plain components.
fn inspect_reached(
    reached: &[&'static Path],
    view: Made,
    store_dir: &StoreDir,
    outer: &[String],
    settled: &[&str],
    outside: &[&str],
) -> Result<Vec<Cow<'static, Path>>, (&'static str, PathBuf)> {
    // By bytes: most headers spell the same names.
    let mut spelled: rustc_hash::FxHashSet<&'static std::ffi::OsStr> = Default::default();
    let mut spell =
        |names: &'static [PathBuf]| spelled.extend(names.iter().map(|name| name.as_os_str()));
    // The macros that ask, each with what its definitions make it: one
    // definition in any other form than the name alone makes it opaque.
    let mut macros: HashMap<Vec<u8>, Asks> = HashMap::default();
    let learn = |asked: &Asked, macros: &mut HashMap<Vec<u8>, Asks>| {
        if asked.aliases.is_empty() && asked.opaque.is_empty() {
            return false;
        }
        let before = (
            macros.len(),
            macros.values().filter(|k| **k == Asks::Opaque).count(),
        );
        for name in &asked.aliases {
            macros.entry(name.clone()).or_insert(Asks::Alias);
        }
        for name in &asked.opaque {
            macros.insert(name.clone(), Asks::Opaque);
        }
        before
            != (
                macros.len(),
                macros.values().filter(|k| **k == Asks::Opaque).count(),
            )
    };
    // A STORE HEADER GIVES SPELLINGS ONLY. Vetoing on its directives
    // would keep nearly every compile whole (a dependency's headers use
    // `__has_include` freely), while its spellings, `#include_next`
    // operands included, keep any tree header it could reach. The outer
    // derivation's own output is the exception: its headers are the
    // package's, carried one by one and dropped like tree headers, so
    // what one of them reaches has to be known.
    let vetoes = |p: &Path| {
        !under(p, store_dir.to_path()) || outer.iter().any(|root| under(p, Path::new(root)))
    };
    // What each file holds is kept for the passes below, which nearly
    // every compile runs: the C library defines a macro that asks.
    let made: Vec<Option<&PathBuf>> = reached.iter().map(|p| view.get(p)).collect();
    let known: Vec<Option<&'static FileFacts>> = {
        let kept = BY_PLACE.read().unwrap();
        let of = |(&p, made): (_, &Option<_>)| made.is_none().then(|| kept.get(p)).flatten();
        reached.iter().zip(&made).map(of).collect()
    };
    let mut facts: Vec<&'static FileFacts> = Vec::with_capacity(reached.len());
    for ((&p, made), known) in reached.iter().zip(&made).zip(known) {
        let f = match (known, made) {
            (Some(f), _) => Ok(f),
            (None, Some(copy)) => facts_of(copy).map(|(_, f)| f),
            (None, None) => ByPlace::read(p),
        }
        .map_err(|_| ("unreadable", p.to_path_buf()))?;
        if let Some(why) = f.unmodelled.kind(settled) {
            if vetoes(p) {
                return Err((why, p.to_path_buf()));
            }
        }
        learn(&f.asked, &mut macros);
        spell(&f.asked.names);
        spell(&f.spellings);
        facts.push(f);
    }
    // A MACRO THAT STANDS FOR `__has_include` asks wherever it is used,
    // which may be another file than the one defining it, a store header
    // among them (googletest's `GTEST_INTERNAL_HAS_INCLUDE`). A macro that
    // asks in any other form (glibc's `__glibc_has_include(header)`) is
    // not followed: a file of the tree that uses one keeps the compile
    // whole. The files are asked once more for each layer of macros
    // defined by such macros.
    let mut rounds = 0;
    let mut grew = !macros.is_empty();
    while grew {
        rounds += 1;
        if rounds > MACRO_ROUNDS {
            return Err(("__has_include", PathBuf::from("a chain of macros")));
        }
        grew = false;
        let known: Vec<(Vec<u8>, Asks)> = macros.iter().map(|(k, v)| (k.clone(), *v)).collect();
        for ((&p, made), f) in reached.iter().zip(&made).zip(&facts) {
            for (word, kind) in &known {
                let read = made.map_or(p, PathBuf::as_path);
                let asked = f
                    .uses(read, word, *kind)
                    .map_err(|_| ("unreadable", p.to_path_buf()))?;
                if asked.unread && vetoes(p) {
                    return Err(("__has_include", p.to_path_buf()));
                }
                grew |= learn(asked, &mut macros);
                spell(&asked.names);
            }
        }
    }
    // A MACRO THAT ASKS, NAMED OUTSIDE THE FILES: the command line can give
    // it another name (`-DHAS=GTH`), and a use under that name is a
    // question no file here defines.
    if macros
        .keys()
        .any(|m| outside.iter().any(|t| names(t.as_bytes(), m)))
    {
        return Err(("__has_include", PathBuf::from("the command line")));
    }
    Ok(spelled.into_iter().map(|s| Path::new(s).into()).collect())
}

/// A raw directive line a backslash continues onto the next: `#\`, a keyword split (`#inc\`), or an include, embed or
/// import directive. A continued `#define` or `#if`, the common case, is not
/// one.
fn spliced_include(line: &[u8]) -> bool {
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    let line = line.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(line);
    if !line.ends_with(b"\\") {
        return false;
    }
    let Some(d) = after_hash(line) else {
        return false;
    };
    let d = d.trim_ascii_start();
    let kw_len = d
        .iter()
        .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_')
        .count();
    let (kw, rest) = d.split_at(kw_len);
    rest.starts_with(b"\\") || [&b"include"[..], b"include_next", b"import", b"embed"].contains(&kw)
}

/// The text the preprocessor's line reader sees: a leading byte order mark
/// removed and every backslash-newline splice joined.
fn phase2(text: &[u8]) -> Cow<'_, [u8]> {
    let text = text.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(text);
    let mut out = Vec::new();
    let mut from = 0;
    for at in memchr::memchr_iter(b'\\', text) {
        let splice = match &text[at + 1..] {
            [b'\n', ..] => 2,
            [b'\r', b'\n', ..] => 3,
            _ => continue,
        };
        out.extend_from_slice(&text[from..at]);
        from = at + splice;
    }
    if from == 0 {
        return text.into();
    }
    out.extend_from_slice(&text[from..]);
    out.into()
}

/// The lines of `text` that hold a `#` or a `%`, one of which every directive
/// has but a module's declaration. Most lines of a header have neither.
fn lines_with_hash(text: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut from = 0;
    std::iter::from_fn(move || {
        let at = from + memchr::memchr2(b'#', b'%', text.get(from..)?)?;
        let start = memchr::memrchr(b'\n', &text[from..at]).map_or(from, |i| from + i + 1);
        let end = memchr::memchr(b'\n', &text[at..]).map_or(text.len(), |i| at + i);
        from = end + 1;
        Some(&text[start..end])
    })
}

const HAS_INCLUDE: &[u8] = b"__has_include";

/// What a name does in a `__has_include` question.
#[derive(Clone, Copy, PartialEq)]
enum Asks {
    /// `__has_include` itself, where `_next` may follow.
    Word,
    /// A macro defined as a word or as another such macro, alone.
    Alias,
    /// A macro whose definition mentions one of them in any other way.
    Opaque,
}

/// What a file asks with `__has_include`.
#[derive(Default)]
struct Asked {
    /// The name in each question written out, without its leading `.` and
    /// `..`.
    names: Vec<PathBuf>,
    /// Each macro defined as the name alone (`#define HAS __has_include`).
    aliases: Vec<Vec<u8>>,
    /// Each macro defined with the name in its body in any other way
    /// (`#define HAS(x) __has_include(x)`).
    opaque: Vec<Vec<u8>>,
    /// A use that could not be read as a name written out: a macro's
    /// argument, a name that climbs or is absolute, the name in a string or
    /// in a block comment in another form than a question, any use of an
    /// opaque macro, or a longer identifier holding `__has_include`.
    unread: bool,
}

/// Every question `text` (already spliced) asks with one of `words`. A
/// `//` comment is not read; a block comment is read like code. A name as
/// what a directive defines or tests (`#ifndef __has_include`,
/// `defined(__has_include)`, `#define __has_include(x) 0`) asks about no
/// file. A `#define` with a name in its body asks nothing where it stands:
/// the macro it defines is returned, for its uses to be read.
///
/// A name asked about is a spelling like an included one: with every carried
/// header of that name kept, the question has the answer it had with all of
/// them carried.
///
/// Not seen at all: the word made by pasting tokens.
fn has_include_asked(text: &[u8], words: &[(&[u8], Asks)]) -> Asked {
    let found = memchr::memmem::find;
    let mut out = Asked::default();
    if !words.iter().any(|(w, _)| found(text, w).is_some()) {
        return out;
    }
    let ident = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    for (word, kind) in words {
        let mut from = 0;
        while let Some(at) = found(&text[from..], word).map(|i| i + from) {
            let mut end = at + word.len();
            if *kind == Asks::Word && text[end..].starts_with(b"_next") {
                end += 5;
            }
            from = end;
            let line_start = text[..at]
                .iter()
                .rposition(|b| *b == b'\n')
                .map_or(0, |i| i + 1);
            let line_end = text[end..]
                .iter()
                .position(|b| *b == b'\n')
                .map_or(text.len(), |i| end + i);
            // The line without its `//` comment, where it has one.
            let line_end = match line_comment_start(&text[line_start..line_end]) {
                Some(c) if line_start + c <= at => continue,
                Some(c) => line_start + c,
                None => line_end,
            };
            if at > 0 && ident(text[at - 1]) || text.get(end).is_some_and(|b| ident(*b)) {
                // A longer identifier that contains a macro's name is another
                // identifier; one that contains the word itself is unknown.
                out.unread |= *kind == Asks::Word;
                continue;
            }
            // The word before, over spaces and one opening parenthesis.
            let before = text[..at].trim_ascii_end();
            let before = before.strip_suffix(b"(").unwrap_or(before).trim_ascii_end();
            let prev_len = before.iter().rev().take_while(|b| ident(**b)).count();
            let prev = &before[before.len() - prev_len..];
            if [&b"define"[..], b"undef", b"ifdef", b"ifndef", b"defined"].contains(&prev) {
                continue;
            }
            // In the body of a `#define`: the macro is what asks.
            let defined = after_hash(&text[line_start..at])
                .map(<[u8]>::trim_ascii_start)
                .and_then(|d| d.strip_prefix(b"define"))
                .filter(|d| d.first().is_some_and(u8::is_ascii_whitespace))
                .map(<[u8]>::trim_ascii_start);
            if let Some(d) = defined {
                let name_len = d.iter().take_while(|b| ident(**b)).count();
                let (name, between) = d.split_at(name_len);
                if name.is_empty() {
                    out.unread = true;
                    continue;
                }
                let alone = *kind != Asks::Opaque
                    && between.trim_ascii().is_empty()
                    && text[end..line_end].trim_ascii().is_empty();
                if alone {
                    out.aliases.push(name.to_vec());
                } else {
                    out.opaque.push(name.to_vec());
                }
                continue;
            }
            if *kind == Asks::Opaque {
                out.unread = true;
                continue;
            }
            match question_name(&text[end..line_end]) {
                Some(name) if !name.as_os_str().is_empty() => out.names.push(name),
                Some(_) => {}
                None => out.unread = true,
            }
        }
    }
    out
}

/// The name in a question, from the text after `__has_include` to the end
/// of its line: `("x.h")` or `(<x.h>)`. None for anything else, and for a
/// name that climbs after its start or is absolute: names are matched
/// against carried paths by their components, so such a name would match
/// none and its header would go.
fn question_name(rest: &[u8]) -> Option<PathBuf> {
    let rest = rest
        .trim_ascii_start()
        .strip_prefix(b"(")?
        .trim_ascii_start();
    let close = match rest.first()? {
        b'"' => b'"',
        b'<' => b'>',
        _ => return None,
    };
    let len = rest[1..].iter().position(|b| *b == close)?;
    if !rest[2 + len..].trim_ascii_start().starts_with(b")") {
        return None;
    }
    let name = plain_tail(std::str::from_utf8(&rest[1..1 + len]).ok()?);
    name.components()
        .all(|c| matches!(c, std::path::Component::Normal(_)))
        .then_some(name)
}

/// Where a `//` comment starts in `line`, or None where none can be told
/// to. The `//` is a comment only if nothing before it could make it part of
/// something else: a `'` (a character constant can hold `//`, and a digit
/// separator makes pairs uncountable), an odd number of `"`, or an open `<`
/// on a directive line (a header name). A `*/` after it means the `//` may
/// sit inside a block comment that ends on this line, with code following.
/// Each refusal leaves the line whole, where a word in it is read as code.
fn line_comment_start(line: &[u8]) -> Option<usize> {
    let at = line.windows(2).position(|w| w == b"//")?;
    let (before, after) = line.split_at(at);
    let in_header_name = after_hash(before).is_some()
        && before.iter().rposition(|b| *b == b'<') > before.iter().rposition(|b| *b == b'>');
    // A quote after a backslash is inside a literal and closes nothing.
    let quotes = before
        .iter()
        .enumerate()
        .filter(|(i, b)| **b == b'"' && (*i == 0 || before[i - 1] != b'\\'))
        .count();
    (!before.contains(&b'\'')
        && quotes % 2 == 0
        && !in_header_name
        && !after.windows(2).any(|w| w == b"*/"))
    .then_some(at)
}

/// The quoted and angled operands of the file's `#include`, `#include_next`,
/// `#import` and `#embed` lines and of its `__has_include` questions, with
/// leading `.` and `..` components removed, so `../gen/g.h` matches any
/// build path ending in `gen/g.h`.
pub fn include_spellings(text: &[u8]) -> Vec<PathBuf> {
    let text = &phase2(text);
    let mut out = has_include_asked(text, &[(HAS_INCLUDE, Asks::Word)]).names;
    out.extend(directive_spellings(text));
    out
}

/// The operands of the include directives in `text`, already spliced.
fn directive_spellings(text: &[u8]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for line in lines_with_hash(text) {
        let Some(d) = after_hash(line) else {
            continue;
        };
        let d = d.trim_ascii_start();
        let Some(rest) = ["include_next", "include", "import", "embed"]
            .iter()
            .find_map(|kw| d.strip_prefix(kw.as_bytes()))
        else {
            continue;
        };
        let rest = rest.trim_ascii_start();
        let close = match rest.first() {
            Some(b'"') => b'"',
            Some(b'<') => b'>',
            _ => continue,
        };
        let Some(end) = rest[1..].iter().position(|b| *b == close) else {
            continue;
        };
        let Ok(name) = std::str::from_utf8(&rest[1..1 + end]) else {
            continue;
        };
        let trimmed = plain_tail(name);
        if !trimmed.as_os_str().is_empty() {
            out.push(trimmed);
        }
    }
    out
}

/// An include operand without its leading `.` and `..` components.
fn plain_tail(name: &str) -> PathBuf {
    Path::new(name)
        .components()
        .skip_while(|c| {
            matches!(
                c,
                std::path::Component::CurDir | std::path::Component::ParentDir
            )
        })
        .collect()
}

/// The stats-line clause, empty unless the switch is on, so an unset run
/// prints exactly what it printed before.
pub fn stats_clause() -> String {
    if !enabled() {
        return String::new();
    }
    let why: Vec<String> = WHY
        .iter()
        .zip(&KEPT_WHY)
        .filter_map(|(w, n)| {
            let n = n.load(Ordering::Relaxed);
            (n > 0).then(|| format!("{w} {n}"))
        })
        .collect();
    let same = SAME_NAME_KEPT.load(Ordering::Relaxed);
    let s = |part: usize| TOOK_US[part].load(Ordering::Relaxed) as f64 / 1e6;
    format!(
        ", narrowing walked {} task(s) and dropped {} input(s), {} kept whole{}{}, in {:.1} s ({:.1} walking, {:.1} reading, {:.1} rewriting)",
        NARROWED_TASKS.load(Ordering::Relaxed),
        DROPPED_INPUTS.load(Ordering::Relaxed),
        KEPT_WHOLE.load(Ordering::Relaxed),
        if why.is_empty() {
            String::new()
        } else {
            format!(" ({})", why.join(", "))
        },
        if same == 0 {
            String::new()
        } else {
            format!(", {same} header(s) kept for a name spelled twice")
        } + &match WRAPPER_COPIES.load(Ordering::Relaxed) {
            0 => String::new(),
            n => format!(", {n} more walked in the wrapper's directories"),
        },
        s(ALL),
        s(WALK),
        s(READ),
        s(REWRITE)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Over every short text of the bytes that matter to them, the searches
    /// answer as looking at each byte in turn does.
    #[test]
    fn the_searches_answer_as_reading_every_byte_does() {
        fn joined(text: &[u8]) -> Vec<u8> {
            let text = text.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(text);
            let (mut out, mut i) = (Vec::new(), 0);
            while i < text.len() {
                if text[i..].starts_with(b"\\\n") {
                    i += 2;
                } else if text[i..].starts_with(b"\\\r\n") {
                    i += 3;
                } else {
                    out.push(text[i]);
                    i += 1;
                }
            }
            out
        }
        let pieces = [
            &b"\\"[..],
            b"\n",
            b"\r",
            b"#",
            b"%:",
            b"a",
            b" ",
            b"??=",
            b"include <x.h>",
            b"import",
            b"*/",
            b"\xEF\xBB\xBF",
        ];
        let mut texts = vec![Vec::new()];
        let (mut spliced, mut kinds) = (0, 0);
        for _ in 0..5 {
            texts = texts
                .iter()
                .flat_map(|t: &Vec<u8>| pieces.map(|p| [t, p].concat()))
                .collect();
            for t in &texts {
                let want = joined(t);
                assert_eq!(*phase2(t), *want, "{t:?}");
                spliced += usize::from(want.len() < t.len());
                let hash = |l: &&[u8]| l.contains(&b'#') || l.contains(&b'%');
                let lines = || t.split(|b| *b == b'\n');
                assert!(lines_with_hash(t).eq(lines().filter(hash)), "{t:?}");
                assert!(lines()
                    .filter(|l| !hash(l))
                    .all(|l| after_hash(l).is_none()));
                let kind = unmodelled_in(t, t, true).then;
                let slow = if lines().any(spliced_include) {
                    Some("spliced include")
                } else if t.windows(3).any(|w| w == b"??=" || w == b"??/") {
                    Some("trigraph")
                } else {
                    lines().find_map(|l| match line_kind(l) {
                        Some(Line::Kind(k)) => Some(k),
                        _ => None,
                    })
                };
                assert_eq!(kind, slow, "{t:?}");
                kinds += usize::from(kind.is_some());
            }
        }
        assert!(spliced > 1000 && kinds > 1000, "{spliced} {kinds}");
    }

    /// A file's record is found again by where its path is kept, and one that
    /// changed is read again.
    #[test]
    fn a_changed_file_is_read_again_by_its_place() {
        let dir = crate::task::Scratch::new(format!("nn-place-{}", std::process::id()));
        let at: &'static Path = Box::leak(dir.join("a.h").into_boxed_path());
        let kept = || BY_PLACE.read().unwrap().get(at);
        let names = |f: &FileFacts| f.spellings.clone();
        std::fs::write(at, "#include \"one.h\"\n").unwrap();
        assert!(kept().is_none());
        let first = ByPlace::read(at).unwrap();
        assert!(std::ptr::eq(kept().unwrap(), first));
        assert_eq!(names(first), [PathBuf::from("one.h")]);
        std::fs::write(at, "#include \"other.h\"\n").unwrap();
        assert!(kept().is_none());
        let second = ByPlace::read(at).unwrap();
        assert_eq!(names(second), [PathBuf::from("other.h")]);
        assert!(std::ptr::eq(kept().unwrap(), second));
    }
}
