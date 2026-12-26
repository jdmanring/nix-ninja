//! What protoc, mojom, cap'n proto, flatc and swig runs import or include.

use super::*;

/// A `protoc` RUN RESOLVES ITS IMPORTS ITSELF. The trigger returns the
/// `-I` roots and the positional `.proto` files, so a separate function can
/// read the imports (the same split as swig's trigger/reader pair, and for
/// the same reason: the trigger is testable without a filesystem).
pub(super) fn protoc_invocation(args: &[String]) -> Option<(Vec<String>, Vec<String>)> {
    if !args.iter().any(|a| a.rsplit('/').next() == Some("protoc")) {
        return None;
    }
    let mut incs: Vec<String> = Vec::new();
    let mut protos: Vec<String> = Vec::new();
    let mut it = args.iter().peekable();
    while let Some(a) = it.next() {
        if a == "-I" {
            // `-I <dir>` separated: protoc accepts both spellings and CMake
            // emits the separated one (upb's failing edges carry `-I .` as
            // two argv entries). The bare flag must not fall through to the
            // positional branch or the DIRECTORY would masquerade as a file,
            // and the joined branch below cannot see it: `strip_prefix("-I")`
            // on a bare `-I` yields an empty value and returns None, so the
            // separated check must run FIRST.
            if let Some(v) = it.next() {
                if !v.is_empty() {
                    incs.push(v.clone());
                }
            }
        } else if let Some(v) = a.strip_prefix("-I") {
            if !v.is_empty() {
                incs.push(v.to_string());
            }
        } else if let Some(v) = a.strip_prefix("--proto_path=") {
            if !v.is_empty() {
                incs.push(v.to_string());
            }
        } else if a == "--proto_path" {
            if let Some(v) = it.next() {
                if !v.is_empty() {
                    incs.push(v.clone());
                }
            }
        } else if !a.starts_with('-') && a.ends_with(".proto") {
            protos.push(a.clone());
        }
    }
    // Chromium's protoc_wrapper.py hands protoc `--proto_path <proto-in-dir>`
    // and every positional proto JOINED to that dir, so a positional name is
    // relative to the root, not to the cwd.
    let (in_dir, roots) = protoc_wrapper_roots(args);
    incs.extend(roots);
    if let Some(d) = in_dir {
        for p in &mut protos {
            if !Path::new(p.as_str()).is_absolute() {
                *p = Path::new(&d).join(&*p).to_string_lossy().into_owned();
            }
        }
    }
    if incs.is_empty() && protos.is_empty() {
        return None;
    }
    Some((incs, protos))
}

/// `protoc_wrapper.py`'s import roots, separated and `=` spellings: the
/// `--proto-in-dir` (also the dir the positional protos are joined to) and
/// every `--import-dir`, returned as (proto-in-dir, all roots).
///
/// A ROOT IS NOT A DATA DIRECTORY. Read as an ordinary directory argument,
/// `--proto-in-dir ../../third_party/perfetto/` asked for all of perfetto
/// (over 4096 files) and the edge was refused; what protoc reads below a root
/// is the import closure `protoc_referenced_paths` resolves.
pub(super) fn protoc_wrapper_roots(args: &[String]) -> (Option<String>, Vec<String>) {
    let mut in_dir = None;
    let mut roots = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let (flag, value) = if let Some(v) = a.strip_prefix("--proto-in-dir=") {
            ("in", Some(v.to_string()))
        } else if a == "--proto-in-dir" {
            ("in", it.next().cloned())
        } else if let Some(v) = a.strip_prefix("--import-dir=") {
            ("import", Some(v.to_string()))
        } else if a == "--import-dir" {
            ("import", it.next().cloned())
        } else {
            continue;
        };
        let Some(v) = value.filter(|v| !v.is_empty()) else {
            continue;
        };
        if flag == "in" {
            in_dir = Some(v.clone());
        }
        roots.push(v);
    }
    (in_dir, roots)
}

/// The import targets inside a `.proto` file.
///
/// THREE QUALIFIERS ARE IN USE and this function first enumerated two of
/// them, which silently dropped the third. Over protobuf 36.2's own tree the
/// population is `import "` 247, `import option "` 33, `import public "` 27;
/// the first version stripped only ` public` and ` weak`, so `import
/// option "upb/test/custom_options.proto"` fell through to the quote test
/// with its `o` still attached and was skipped WITHOUT A WORD. That is the
/// `edition = "2024"` spelling, and it is the 162-task KDE failure at pin
/// `16a3e01` (drv `cf8igx44`, 2026-10-10): the reader reported nothing for a
/// proto whose only imports were `import option`, reading as a wired reader
/// that found nothing to carry.
///
/// So the qualifier is now whatever sits between the keyword and the opening
/// quote, taken as one token, rather than a list to keep in sync. A future
/// qualifier costs nothing; the old shape cost this defect.
pub(super) fn proto_imports(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    // A statement starts after `;`, `{` or `}`: a file may hold several on a
    // line, and an import may span two.
    let (mut starts, mut import) = (true, false);
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if let Some(t) = rest.strip_prefix("//") {
            rest = t.split_once('\n').map_or("", |(_, t)| t);
        } else if let Some(t) = rest.strip_prefix("/*") {
            rest = t.split_once("*/").map_or("", |(_, t)| t);
        } else if c == '"' || c == '\'' {
            let end = rest[1..].find(c).map_or(rest.len(), |e| e + 1);
            if import && end > 1 && end < rest.len() {
                out.push(rest[1..end].to_string());
            }
            (starts, import) = (false, false);
            rest = rest.get(end + 1..).unwrap_or("");
        } else if c.is_alphanumeric() || c == '_' {
            let end = rest
                .find(|c: char| !(c.is_alphanumeric() || c == '_'))
                .unwrap_or(rest.len());
            // The word after `import` is its qualifier, whatever it says.
            import |= starts && &rest[..end] == "import";
            starts = false;
            rest = &rest[end..];
        } else {
            if matches!(c, ';' | '{' | '}') {
                (starts, import) = (true, false);
            }
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

pub(super) fn protoc_referenced_paths(
    build_dir: &Path,
    cd_dir: &Path,
    incs: &[String],
    protos: &[String],
) -> Vec<String> {
    static IMPORTS: FileMemo<Vec<String>> = FileMemo::new();
    let root = build_dir.join(cd_dir);
    // Each -I spelling relative to the post-cd cwd, resolved on disk.
    let roots: Vec<PathBuf> = incs
        .iter()
        .map(|d| {
            if Path::new(d).is_absolute() {
                PathBuf::from(d)
            } else {
                root.join(d)
            }
        })
        .collect();
    // Seed: the argv protos. A positional proto is itself a declared input
    // (the edge carries it), but resolving its IMPORTS needs it on disk
    // here, and one spelled relative to the cwd may exist while a
    // re-rooted spelling does not.
    let mut queue: Vec<PathBuf> = protos
        .iter()
        .filter_map(|p| {
            let abs = if Path::new(p).is_absolute() {
                PathBuf::from(p)
            } else {
                root.join(p)
            };
            abs.is_file().then_some(abs)
        })
        .collect();
    let mut seen: rustc_hash::FxHashSet<PathBuf> = queue.iter().cloned().collect();
    let mut out: Vec<String> = Vec::new();
    while let Some(doc) = queue.pop() {
        let Ok(imports) = IMPORTS.get(&doc, |t| proto_imports(&t)) else {
            continue;
        };
        for imp in imports.iter() {
            // protoc's own order: the first -I root holding the target wins.
            let Some(abs) = roots.iter().find_map(|r| {
                let c = r.join(imp);
                c.is_file().then_some(c)
            }) else {
                continue;
            };
            if !seen.insert(abs.clone()) {
                continue;
            }
            queue.push(abs.clone());
            // Spelled relative to the `cd` target, because
            // `referenced_file_rel` rebases every relative candidate under
            // it: with no `cd` that is the build dir, and under a `cd` into
            // a build subdir a build-relative spelling would be rebased twice
            // and dropped. One above it keeps the `..` climb.
            let rel = relative_from(&abs, &root)
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_else(|| abs.to_string_lossy().into_owned());
            if !out.contains(&rel) {
                out.push(rel);
            }
        }
    }
    out
}

/// The `--input-root`s and `--mojoms` of a mojom parser run, or None when the
/// command names no `--mojoms`. libcamera's softisp mojom module edge parses
/// `softisp.mojom`, which imports `include/libcamera/ipa/core.mojom` from the
/// source root; no edge declares it, and the task died `"include/libcamera/
/// ipa/core.mojom" does not exist in any of ['/build/source']`
/// (configuration B). The imports resolve through `protoc_referenced_paths`.
pub fn mojom_invocation(args: &[String]) -> Option<(Vec<String>, Vec<String>)> {
    let at = args.iter().position(|a| a == "--mojoms")?;
    let mojoms: Vec<String> = args[at + 1..]
        .iter()
        .take_while(|a| !a.starts_with("--") && !ends_command(a))
        .filter(|a| a.ends_with(".mojom"))
        .cloned()
        .collect();
    let roots: Vec<String> = args
        .windows(2)
        .filter(|w| w[0] == "--input-root")
        .map(|w| w[1].clone())
        .chain(
            args.iter()
                .filter_map(|a| a.strip_prefix("--input-root=").map(str::to_string)),
        )
        .collect();
    (!mojoms.is_empty() && !roots.is_empty()).then_some((roots, mojoms))
}

/// The `.i` files a swig invocation names and its `-I` roots in argv order,
/// or None if the command is not a swig run. Kept separate from the reader so
/// the trigger is testable without a filesystem.
///
/// Joined `-I` only: swig 4.4.1 rejects `-I dir` ("Unrecognized option
/// dir") and reads a bare `-I` as an empty root, so the argument after it is
/// still the interface file. `-I-` is swig's "do not search the current
/// directory" switch, not a root.
pub(super) fn swig_invocation(args: &[String]) -> Option<(Vec<String>, Vec<String>)> {
    if !args.iter().any(|a| a.rsplit('/').next() == Some("swig")) {
        return None;
    }
    let (mut files, mut incs) = (Vec::new(), Vec::new());
    for a in args {
        if let Some(v) = a.strip_prefix("-I") {
            if !v.is_empty() && v != "-" {
                incs.push(v.to_string());
            }
        } else if !a.starts_with('-') && a.ends_with(".i") {
            files.push(a.clone());
        }
    }
    Some((files, incs))
}

/// A FLATBUFFERS SCHEMA COMPILER RUN READS ITS OWN `include` TARGETS. Same
/// family as the swig `%include` and protoc `import` readers: the edge
/// declares the top schema and flatc opens what it includes. Chromium's GN
/// runs it behind `gn_run_binary.py host/flatc`, so the trigger is the
/// program token wherever it sits in argv, and the include roots are `-I`
/// in both spellings (separated first: a bare `-I` must not fall through
/// to the positional branch, the protoc trap one tool over).
pub(super) fn flatc_invocation(args: &[String]) -> Option<(Vec<String>, Vec<String>)> {
    if !args.iter().any(|a| a.rsplit('/').next() == Some("flatc")) {
        return None;
    }
    let (mut files, mut incs) = (Vec::new(), Vec::new());
    let mut it = args.iter().peekable();
    while let Some(a) = it.next() {
        if a == "-I" {
            if let Some(v) = it.next() {
                if !v.is_empty() {
                    incs.push(v.clone());
                }
            }
        } else if let Some(v) = a.strip_prefix("-I") {
            if !v.is_empty() {
                incs.push(v.to_string());
            }
        } else if !a.starts_with('-') && a.ends_with(".fbs") {
            files.push(a.clone());
        }
    }
    if incs.is_empty() && files.is_empty() {
        return None;
    }
    Some((incs, files))
}

/// The files a swig run opens through `%include` and `%import`, which its
/// command line does not name: `nvme.i:1256` is `%include
/// "../src/nvme/types.h"`, and a task carrying only `nvme.i` dies with
/// `Unable to find '../src/nvme/types.h'`. An included interface file is
/// read in turn.
///
/// The search order is swig's own (measured on 4.5.1 with `-MM`): the
/// working directory, then the directories of the including files from the
/// innermost out, then the `-I` roots in argv order. For an angle name the
/// roots come before the including files' directories. `-I-` changes none of
/// it.
///
/// A name is emitted in the spelling the working directory resolves and the
/// wiring rebases it. An absolute root stays absolute: the wiring drops a
/// store or foreign one and relativizes one inside the tree. Only a file that
/// exists is carried, so swig's own library, found nowhere here, is not.
pub(super) fn swig_referenced_paths(
    build_dir: &Path,
    cd_dir: &Path,
    files: &[String],
    incs: &[String],
) -> Vec<String> {
    static NAMES: FileMemo<Vec<(String, bool)>> = FileMemo::new();
    let root = build_dir.join(cd_dir);
    let key_of = |p: &Path| resolved_lexical(&root.join(p));
    let mut queue: Vec<(PathBuf, Vec<PathBuf>)> = files
        .iter()
        .filter(|a| a.ends_with(".i"))
        .map(|a| (PathBuf::from(a), Vec::new()))
        .collect();
    // ponytail: a file included from two places is read once, with the first
    // one's directories; key on both if a package needs the second reading.
    let mut seen: rustc_hash::FxHashSet<PathBuf> = queue.iter().map(|(p, _)| key_of(p)).collect();
    let mut out: Vec<String> = Vec::new();
    while let Some((doc, outer)) = queue.pop() {
        let Ok(names) = NAMES.get(root.join(&doc), |t| {
            let names = swig_include_names(&t).into_iter();
            names.map(|(n, angle)| (n.to_string(), angle)).collect()
        }) else {
            continue;
        };
        let mut dirs = vec![doc.parent().unwrap_or(Path::new("")).to_path_buf()];
        dirs.extend(outer);
        for (target, angle) in names.iter() {
            let roots = incs.iter().map(PathBuf::from);
            let places: Vec<PathBuf> = if *angle {
                roots.chain(dirs.iter().cloned()).collect()
            } else {
                dirs.iter().cloned().chain(roots).collect()
            };
            let Some(spelled) = std::iter::once(PathBuf::new())
                .chain(places)
                .map(|d| d.join(target))
                .find(|p| root.join(p).is_file())
            else {
                continue;
            };
            if seen.insert(key_of(&spelled)) {
                out.push(spelled.to_string_lossy().into_owned());
                queue.push((spelled, dirs.clone()));
            }
        }
    }
    out
}

/// The names `%include` and `%import` directives give, and whether each is
/// an angle name. swig takes a quoted, an angle and a bare name, after an
/// optional `(...)` option list, anywhere on a line. A directive in a comment
/// or a `%{ %}` block is returned too: the caller carries only files that
/// exist, so it costs at most an input the run does not read.
fn swig_include_names(text: &str) -> Vec<(&str, bool)> {
    let mut out = Vec::new();
    for line in text.lines() {
        for (i, _) in line.match_indices('%') {
            let rest = line[i + 1..].trim_start();
            let Some(rest) = rest
                .strip_prefix("include")
                .or_else(|| rest.strip_prefix("import"))
            else {
                continue;
            };
            let mut rest = rest.trim_start();
            if rest.starts_with('(') {
                let Some((_, after)) = rest.split_once(')') else {
                    continue;
                };
                rest = after.trim_start();
            }
            let name = match rest.chars().next() {
                Some(q @ ('"' | '\'')) => rest[1..].split_once(q).map(|(n, _)| n),
                Some('<') => rest[1..].split_once('>').map(|(n, _)| n),
                _ => rest.split_whitespace().next(),
            };
            if let Some(name) = name.filter(|n| !n.is_empty()) {
                out.push((name, rest.starts_with('<')));
            }
        }
    }
    out
}

/// The schemas a flatc run's `include "..."` lines name, walked as a
/// CLOSURE: flatc parses an included schema with that file as the source, so
/// an include of an include is opened exactly the same way (`DoParse` calls
/// itself). A one-level read carries the first and drops the second, and the
/// run dies on it with the same `unable to load include file`.
///
/// RESOLUTION ORDER IS flatc's, not the obvious one: the included file's own
/// directory first, then the `-I` roots in the order given. Two schemas of one
/// name resolve differently under the wrong order, and the task then reads a
/// different schema than real ninja does, with no error.
///
/// Spellings are as given on the command line or as composed from it, which
/// is what the post-`cd` cwd resolves: an `-I` root spelled `../chromium`
/// yields `../chromium/<include>`. `referenced_file_rel` rebases that once.
pub(super) fn flatc_referenced_paths(
    build_dir: &Path,
    cd_dir: &Path,
    incs: &[String],
    files: &[String],
) -> Vec<String> {
    static NAMES: FileMemo<Vec<String>> = FileMemo::new();
    // Every spelling is either as given or composed from one, so it is what
    // the post-`cd` cwd resolves; `on_disk` asks the filesystem for it.
    let root = build_dir.join(cd_dir);
    let on_disk = |p: &Path| {
        if p.is_absolute() {
            p.is_file()
        } else {
            root.join(p).is_file()
        }
    };
    // `seen` is keyed by the LEXICAL path, not the canonical one: in local
    // mode a placed product is a symlink into the store, and two build-tree
    // schemas that point at one content-addressed store file are two files
    // the command reads and two inputs the task needs. Canonicalizing would
    // collapse them and, when the store spelling came first, hide the
    // in-tree one that `referenced_file_rel` would have kept. Its `..` IS
    // resolved, still lexically: an include cycle spelled through a climb
    // (`x/a.fbs` including `../x/a.fbs`) is one file, and keyed by spelling
    // it was walked again at every turn until the path outgrew PATH_MAX.
    let key_of = |p: &Path| {
        resolved_lexical(&if p.is_absolute() {
            p.to_path_buf()
        } else {
            root.join(p)
        })
    };
    let mut queue: Vec<PathBuf> = files
        .iter()
        .filter(|a| a.ends_with(".fbs"))
        .map(PathBuf::from)
        .filter(|p| on_disk(p))
        .collect();
    let mut seen: rustc_hash::FxHashSet<PathBuf> = queue.iter().map(|p| key_of(p)).collect();
    let mut out: Vec<String> = Vec::new();
    while let Some(doc) = queue.pop() {
        // An absolute `doc` replaces the root it is joined to.
        let Ok(names) = NAMES.get(root.join(&doc), |t| flatc_include_names(&t)) else {
            continue;
        };
        let doc_dir = doc.parent().unwrap_or(Path::new("")).to_path_buf();
        for target in names.iter() {
            if target.is_empty() {
                continue;
            }
            let Some(spelled) = std::iter::once(doc_dir.join(target))
                .chain(incs.iter().map(|d| Path::new(d).join(target)))
                .find(|p| on_disk(p))
            else {
                continue;
            };
            if !seen.insert(key_of(&spelled)) {
                continue;
            }
            queue.push(spelled.clone());
            out.push(spelled.to_string_lossy().into_owned());
        }
    }
    out
}

/// The names an `include "..."` directive names. A directive opens the line
/// and its next non-space character is a quote, which rejects `includes` and
/// `include_x` while keeping flatc's own `include"x"`; a `//` comment line is
/// skipped, and any quote character flatc accepts closes the name.
pub(super) fn flatc_include_names(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let t = line.trim_start();
        if t.starts_with("//") {
            continue;
        }
        let Some(rest) = t.strip_prefix("include") else {
            continue;
        };
        let rest = rest.trim_start();
        let Some(quote) = rest.chars().next().filter(|c| *c == '"' || *c == '\'') else {
            continue;
        };
        let inner = &rest[quote.len_utf8()..];
        let Some(end) = inner.find(quote) else {
            continue;
        };
        out.push(inner[..end].to_string());
    }
    out
}

/// A CAP'N PROTO SCHEMA COMPILER RUN READS ITS OWN `import` AND `embed`
/// TARGETS. The edge declares the schema it compiles; capnp opens every
/// schema that one imports, so a sandboxed run fails `Import failed:
/// /lix/libutil/types.capnp` while real ninja, reading the shared tree,
/// succeeds (Lix's hook-instance and logging schemas, the two that import).
/// The program is `capnp compile` or a wrapper named `capnpc*` (Lix's
/// `capnpc_wrapper`), so the trigger is the basename of any token. Roots are `-I` in both spellings and
/// `--import-path` in both; a run naming no schema is not one.
pub(super) fn capnp_invocation(args: &[String]) -> Option<(Vec<String>, Vec<String>)> {
    if !args.iter().any(|a| {
        let b = a.rsplit('/').next().unwrap_or("");
        b == "capnp" || b.starts_with("capnpc")
    }) {
        return None;
    }
    let (mut files, mut incs) = (Vec::new(), Vec::new());
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let root = if a == "-I" || a == "--import-path" {
            it.next().cloned()
        } else if let Some(v) = a.strip_prefix("--import-path=") {
            Some(v.to_string())
        } else if let Some(v) = a.strip_prefix("-I") {
            Some(v.to_string())
        } else {
            if !a.starts_with('-') && a.ends_with(".capnp") {
                files.push(a.clone());
            }
            None
        };
        if let Some(v) = root.filter(|v| !v.is_empty()) {
            incs.push(v);
        }
    }
    if files.is_empty() {
        return None;
    }
    Some((incs, files))
}

/// The files a capnp run opens beyond its declared schemas, walked as a
/// CLOSURE over `import`: an imported schema is parsed like the first. An
/// `embed` target is read and not parsed, so it is carried and not walked.
///
/// RESOLUTION IS capnp's (capnproto.org/language.html, Imports): a path
/// starting with `/` is joined onto each `-I` root in order and never onto
/// the importer's directory; any other path is relative to the importing
/// file and never searched in the roots. A target found in neither, such
/// as `/capnp/c++.capnp` from capnp's own install directory, is capnp's
/// built-in search path and is not carried.
///
/// Spellings and the lexical `seen` key follow `flatc_referenced_paths`.
pub(super) fn capnp_referenced_paths(
    build_dir: &Path,
    cd_dir: &Path,
    incs: &[String],
    files: &[String],
) -> Vec<String> {
    static NAMES: FileMemo<Vec<(String, bool)>> = FileMemo::new();
    let root = build_dir.join(cd_dir);
    let key_of = |p: &Path| {
        resolved_lexical(&if p.is_absolute() {
            p.to_path_buf()
        } else {
            root.join(p)
        })
    };
    let on_disk = |p: &Path| key_of(p).is_file();
    let mut queue: Vec<PathBuf> = files
        .iter()
        .map(PathBuf::from)
        .filter(|p| on_disk(p))
        .collect();
    let mut seen: rustc_hash::FxHashSet<PathBuf> = queue.iter().map(|p| key_of(p)).collect();
    let mut out: Vec<String> = Vec::new();
    while let Some(doc) = queue.pop() {
        let Ok(names) = NAMES.get(key_of(&doc), |t| capnp_import_names(&t)) else {
            continue;
        };
        let doc_dir = doc.parent().unwrap_or(Path::new("")).to_path_buf();
        for (target, is_schema) in names.iter() {
            let candidates: Vec<PathBuf> = match target.strip_prefix('/') {
                Some(rel) => incs.iter().map(|d| Path::new(d).join(rel)).collect(),
                None => vec![doc_dir.join(target)],
            };
            let Some(spelled) = candidates.into_iter().find(|p| on_disk(p)) else {
                continue;
            };
            if !seen.insert(key_of(&spelled)) {
                continue;
            }
            if *is_schema {
                queue.push(spelled.clone());
            }
            out.push(spelled.to_string_lossy().into_owned());
        }
    }
    out
}

/// The paths a schema's `import "..."` and `embed "..."` expressions name,
/// with `true` for an import (a schema to walk). Both are expressions, so
/// they appear anywhere: `using X = import "..."`, a field type, an
/// annotation `$import "...".namespace(...)`. Lexed as capnp lexes: `#`
/// outside a string ends the line, a string may hold `\"`, and the keyword
/// is a whole identifier (`reimport` and `import_x` are not it).
pub(super) fn capnp_import_names(text: &str) -> Vec<(String, bool)> {
    fn string_at(s: &str) -> Option<(String, usize)> {
        let mut chars = s.char_indices().skip(1);
        let mut val = String::new();
        while let Some((i, c)) = chars.next() {
            match c {
                '"' => return Some((val, i + 1)),
                '\\' => val.push(chars.next()?.1),
                _ => val.push(c),
            }
        }
        None
    }
    let mut out = Vec::new();
    for line in text.lines() {
        let mut rest = line;
        while let Some(c) = rest.chars().next() {
            if c == '#' {
                break;
            }
            if c == '"' {
                let Some((_, n)) = string_at(rest) else {
                    break;
                };
                rest = &rest[n..];
                continue;
            }
            if c.is_ascii_alphanumeric() || c == '_' {
                let word_len = rest
                    .find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_'))
                    .unwrap_or(rest.len());
                let word = &rest[..word_len];
                let after = rest[word_len..].trim_start();
                if word == "import" || word == "embed" {
                    if let Some((path, _)) =
                        after.starts_with('"').then(|| string_at(after)).flatten()
                    {
                        out.push((path, word == "import"));
                    }
                }
                rest = &rest[word_len..];
                continue;
            }
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}
