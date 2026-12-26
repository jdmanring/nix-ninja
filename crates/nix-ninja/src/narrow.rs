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
use deps_infer::c_include_parser::after_hash;
use harmonia_store_derivation::derivation::Derivation;
use harmonia_store_derivation::placeholder::StorePathOrPlaceholder;
use harmonia_store_path::StoreDir;
use nix_ninja_task::derived_file::{header_like, split_encoded_list, ENCODED_LIST_SEP};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// The switch. Part of the invocation record (`cli::invocation`), so a later
/// pass with it flipped reuses no derivation the other setting wrote.
pub const KNOB: &str = "NIX_NINJA_NARROW_COMPILE_INPUTS";

pub static NARROWED_TASKS: AtomicU64 = AtomicU64::new(0);
pub static DROPPED_INPUTS: AtomicU64 = AtomicU64::new(0);
pub static KEPT_WHOLE: AtomicU64 = AtomicU64::new(0);
/// Carried headers kept and walked because a reached file spells their name
/// and the walk had taken another file of it.
pub static SAME_NAME_KEPT: AtomicU64 = AtomicU64::new(0);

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
    let args = shell_words::split(cmdline).map_err(|_| "operator")?;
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
        let ext = Path::new(a).extension().and_then(|e| e.to_str());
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
    if text.split(|b| *b == b'\n').any(spliced_include) {
        return Some("spliced include");
    }
    let text = &phase2(text);
    if has_include_operands(text).is_none() {
        return Some("__has_include");
    }
    // `??=` spells `#` and `??/` a backslash where the compiler reads
    // trigraphs. The walk reads neither.
    if text.windows(3).any(|w| w == b"??=" || w == b"??/") {
        return Some("trigraph");
    }
    text.split(|b| *b == b'\n').find_map(|line| {
        if line
            .windows(2)
            .enumerate()
            .any(|(i, w)| w == b"*/" && after_hash(&line[i + 2..]).is_some())
        {
            return Some("comment at #");
        }
        let line = line.trim_ascii_start();
        if let Some(d) = after_hash(line) {
            let d = d.trim_ascii_start();
            if d.starts_with(b"/") {
                return Some("comment at #");
            }
            if d.starts_with(b"include_next") || d.starts_with(b"import") {
                return Some("include_next or import");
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
                    return (!(kw == b"include"
                        && alone
                        && settled.iter().any(|s| s.as_bytes() == name)))
                    .then_some("computed include");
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
            || line.starts_with(b"module "))
        .then_some("module")
    })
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
    reached: &[PathBuf],
    spelled: &[PathBuf],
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
    let norm = |p: &Path| normalize_build_path_lexical(&build_dir.join(p));
    let keep: HashSet<PathBuf> = reached.iter().map(|p| norm(p)).collect();
    let (kept, dropped): (Vec<&str>, Vec<&str>) = split_encoded_list(&raw).partition(|e| {
        let bp = PathBuf::from(encoded_build_path(e));
        !header_like(&bp) || keep.contains(&norm(&bp))
    });
    let same_name: Vec<PathBuf> = dropped
        .iter()
        .map(|e| PathBuf::from(encoded_build_path(e)))
        .filter(|bp| spelled.iter().any(|sp| bp.ends_with(sp)))
        .collect();
    if !same_name.is_empty() {
        return Err(same_name);
    }
    if dropped.is_empty() {
        return Ok(0);
    }
    let path_of = |e: &str| e.split(':').next().unwrap_or("").to_string();
    let still_named: HashSet<String> = kept.iter().map(|e| path_of(e)).collect();
    let gone: HashSet<String> = dropped
        .iter()
        .map(|e| path_of(e))
        .filter(|p| !still_named.contains(p))
        .collect();
    drv.inputs.retain(|dp| {
        !gone.contains(
            &store_dir
                .display(&StorePathOrPlaceholder::from(dp))
                .to_string(),
        )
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
    view: HashMap<PathBuf, PathBuf>,
    also_keep: &[PathBuf],
    outer: &[String],
) {
    let (unit, forced) = match compile_roots(cmdline) {
        Ok(r) => r,
        Err(why) => return keep_whole(why, cmdline, ""),
    };
    // THE VIEW UNDER BOTH SPELLINGS: it is keyed by relative build path, and
    // a walk through an absolute `-I` onto the build dir (CMake's form) asks
    // for `/build/.../gen/g.h`, missed it, and reported itself complete.
    let view: HashMap<PathBuf, PathBuf> = view
        .into_iter()
        .flat_map(|(k, v)| [(build_dir.join(&k), v.clone()), (k, v)])
        .collect();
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
    let mut same_name: Vec<PathBuf> = Vec::new();
    for _ in 0..SAME_NAME_ROUNDS {
        let scan = crate::task::scan_c_includes(
            cmdline,
            std::iter::once(unit.clone())
                .chain(roots.iter().cloned())
                .chain(
                    same_name
                        .iter()
                        .map(|p| unstaged(p, build_dir, &view, outer)),
                )
                .collect(),
            Some(view.clone()),
            // As discovery does: the BOM pass reads a generated file through
            // the view, or an include on its first line is missed and dropped.
            Some(&view),
            store_dir.to_path(),
        );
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
        let mut spelled = match inspect_reached(&s.includes, &view, store_dir, outer, &settled) {
            Ok(sp) => sp,
            Err((why, file)) => return keep_whole(why, cmdline, &format!(", {}", file.display())),
        };
        // A macro's value is a spelling too: a carried header of that
        // name the walk did not reach is the same divergence.
        spelled.extend(s.path_uses.iter().map(|(_, v)| plain_tail(v)));
        // A header the walk read in the outer derivation's own output is
        // carried under its staged name.
        let staged: Vec<PathBuf> = s
            .includes
            .iter()
            .filter_map(|p| crate::task::outer_stage_output_path_in(p, outer))
            .collect();
        let reached: Vec<PathBuf> = s
            .includes
            .into_iter()
            .chain(staged)
            .chain(also_keep.iter().cloned())
            .collect();
        match narrow_to_reached(drv, store_dir, build_dir, &reached, &spelled) {
            Ok(n) => {
                NARROWED_TASKS.fetch_add(1, Ordering::Relaxed);
                DROPPED_INPUTS.fetch_add(n as u64, Ordering::Relaxed);
                SAME_NAME_KEPT.fetch_add(same_name.len() as u64, Ordering::Relaxed);
                return;
            }
            Err(more) => same_name.extend(more),
        }
    }
    let first = same_name.first().map(|p| format!(", {}", p.display()));
    keep_whole("divergence", cmdline, first.as_deref().unwrap_or(""))
}

/// How many times the walk is run again for carried headers of a spelled
/// name before the compile is kept whole.
const SAME_NAME_ROUNDS: usize = 8;

/// Where the walk reads a carried header. One staged under
/// `OUTER_STAGE_DIR` exists only in a task's sandbox; the driver reads the
/// file it was uploaded from, in the outer derivation's own output. Any
/// other path, and a staged one a producer makes (the view has it), is
/// read where it is carried.
fn unstaged(
    carried: &Path,
    build_dir: &Path,
    view: &HashMap<PathBuf, PathBuf>,
    outer: &[String],
) -> PathBuf {
    let rest = match carried.strip_prefix(crate::task::OUTER_STAGE_DIR) {
        Ok(rest) if !view.contains_key(carried) && !build_dir.join(carried).exists() => rest,
        _ => return carried.to_path_buf(),
    };
    outer
        .iter()
        .map(|root| Path::new(root).join(rest))
        .find(|p| p.is_file())
        .unwrap_or_else(|| carried.to_path_buf())
}

/// Reads every reached file (a generated one through the view, as the walk
/// read it). An error naming the reason when a file outside the store, or
/// inside the outer derivation's own output, uses
/// a directive the walk does not model, or any file cannot be read
/// (unreachable in practice: the walk already read every file it reports,
/// and a failed read fails the walk first).
/// The error names the file with the reason.
/// Otherwise the include spellings those files write, each reduced to its
/// trailing plain components.
fn inspect_reached(
    reached: &[PathBuf],
    view: &HashMap<PathBuf, PathBuf>,
    store_dir: &StoreDir,
    outer: &[String],
    settled: &[&str],
) -> Result<Vec<PathBuf>, (&'static str, PathBuf)> {
    let mut spelled: HashSet<PathBuf> = HashSet::new();
    for p in reached {
        let at = view.get(p).unwrap_or(p);
        let text = std::fs::read(at).map_err(|_| ("unreadable", p.clone()))?;
        // A STORE HEADER GIVES SPELLINGS ONLY. Vetoing on its directives
        // would keep nearly every compile whole (a dependency's headers use
        // `__has_include` freely), while its spellings, `#include_next`
        // operands included, keep any tree header it could reach. The outer
        // derivation's own output is the exception: its headers are the
        // package's, carried one by one and dropped like tree headers, so
        // what one of them reaches has to be known.
        if !p.starts_with(store_dir.to_path()) || outer.iter().any(|root| p.starts_with(root)) {
            if let Some(why) = unmodelled_kind(&text, settled) {
                return Err((why, p.clone()));
            }
        }
        spelled.extend(include_spellings(&text));
    }
    Ok(spelled.into_iter().collect())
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
fn phase2(text: &[u8]) -> Vec<u8> {
    let text = text.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(text);
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        if text[i] == b'\\' {
            if text.get(i + 1) == Some(&b'\n') {
                i += 2;
                continue;
            }
            if text.get(i + 1) == Some(&b'\r') && text.get(i + 2) == Some(&b'\n') {
                i += 3;
                continue;
            }
        }
        out.push(text[i]);
        i += 1;
    }
    out
}

/// The operand of every `__has_include` and `__has_include_next` in `text`
/// (already spliced), each without its leading `.` and `..` components, or
/// None when one is not a quoted or angled name written out: a macro's
/// argument, or the word in a comment. The word as the name a directive
/// defines or tests (`#ifndef __has_include`, `defined(__has_include)`,
/// `#define __has_include(x) 0`) asks about no file and is passed over.
///
/// A name asked about is a spelling like an included one: with every carried
/// header of that name kept, the question has the answer it had with all of
/// them carried.
fn has_include_operands(text: &[u8]) -> Option<Vec<PathBuf>> {
    const WORD: &[u8] = b"__has_include";
    let ident = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(at) = text[from..]
        .windows(WORD.len())
        .position(|w| w == WORD)
        .map(|i| i + from)
    {
        let mut end = at + WORD.len();
        if text[end..].starts_with(b"_next") {
            end += 5;
        }
        from = end;
        if at > 0 && ident(text[at - 1]) || text.get(end).is_some_and(|b| ident(*b)) {
            return None;
        }
        // The word before, over spaces and one opening parenthesis.
        let before = text[..at].trim_ascii_end();
        let before = before.strip_suffix(b"(").unwrap_or(before).trim_ascii_end();
        let prev_len = before.iter().rev().take_while(|b| ident(**b)).count();
        let prev = &before[before.len() - prev_len..];
        if [&b"define"[..], b"undef", b"ifdef", b"ifndef", b"defined"].contains(&prev) {
            continue;
        }
        let rest = text[end..].trim_ascii_start().strip_prefix(b"(")?;
        let rest = rest.trim_ascii_start();
        let close = match rest.first()? {
            b'"' => b'"',
            b'<' => b'>',
            _ => return None,
        };
        let len = rest[1..].iter().position(|b| *b == close || *b == b'\n')?;
        if rest[1 + len] != close || !rest[2 + len..].trim_ascii_start().starts_with(b")") {
            return None;
        }
        let name = plain_tail(std::str::from_utf8(&rest[1..1 + len]).ok()?);
        if !name.as_os_str().is_empty() {
            out.push(name);
        }
    }
    Some(out)
}

/// The quoted and angled operands of the file's `#include`, `#include_next`,
/// `#import` and `#embed` lines and of its `__has_include` questions, with
/// leading `.` and `..` components removed, so `../gen/g.h` matches any
/// build path ending in `gen/g.h`.
pub fn include_spellings(text: &[u8]) -> Vec<PathBuf> {
    let text = &phase2(text);
    let mut out = has_include_operands(text).unwrap_or_default();
    for line in text.split(|b| *b == b'\n') {
        let Some(d) = line.trim_ascii_start().strip_prefix(b"#") else {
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
    format!(
        ", narrowing walked {} task(s) and dropped {} input(s), {} kept whole{}{}",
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
        }
    )
}
