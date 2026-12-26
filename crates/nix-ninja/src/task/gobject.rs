//! What the gir scanner, vapigen, valac, glib-mkenums, gresource and gdbus-codegen runs read and write.

use super::*;

/// The `.vapi` a `vapigen --library=<name>` run writes, relative to the
/// build dir: `<directory>/<name>.vapi`, where `--directory`/`-d` defaults
/// to the directory the command runs in (a leading `cd`).
///
/// libayatana-appindicator 0.5.92's rule declares `OUTPUT
/// AyatanaAppIndicator3-0.1.vala`, a file vapigen never writes, and its
/// install reads `ayatana-appindicator3-0.1.vapi`, which nothing declares.
/// Real ninja checks neither. The task refused the unwritten name, and had
/// it not, the `.vapi` would have stayed in the sandbox.
pub fn vapigen_vapi(cmdline: &str, build_dir: &Path) -> Option<PathBuf> {
    let toks: Vec<&str> = cmdline.split_whitespace().collect();
    let at = toks
        .iter()
        .position(|t| token_program(t) == Some("vapigen"))?;
    let (mut lib, mut dir) = (None, ".");
    let mut it = toks[at + 1..].iter();
    while let Some(t) = it.next() {
        match *t {
            t if ends_command(t) => break,
            "--library" => lib = it.next().copied(),
            "--directory" | "-d" => dir = it.next().copied().unwrap_or("."),
            _ => {
                if let Some(v) = t.strip_prefix("--library=") {
                    lib = Some(v);
                } else if let Some(v) = t.strip_prefix("--directory=") {
                    dir = v;
                }
            }
        }
    }
    let vapi = Path::new(dir.trim_matches('"')).join(format!("{}.vapi", lib?.trim_matches('"')));
    let rel = if vapi.is_absolute() {
        relative_from(&vapi, build_dir)?
    } else {
        match toks.as_slice() {
            ["cd", d, "&&", ..] if d.starts_with('/') => {
                relative_from(&Path::new(d).join(&vapi), build_dir)?
            }
            ["cd", d, "&&", ..] => rebase_post_cd(Path::new(d), &vapi.to_string_lossy()),
            _ => vapi,
        }
    };
    let rel: PathBuf = rel
        .components()
        .filter(|c| *c != std::path::Component::CurDir)
        .collect();
    (rel.is_relative() && !rel.starts_with("..")).then_some(rel)
}

/// Declared outputs of a vapigen edge that vapigen does not write (anything
/// but `.vapi` and `.deps`), so the command can stamp them the way real
/// ninja's shared tree simply never misses them. Empty for every other edge.
pub fn vapigen_unwritten_outputs(
    cmdline: &str,
    build_dir: &Path,
    declared: &[PathBuf],
) -> Vec<PathBuf> {
    if vapigen_vapi(cmdline, build_dir).is_none() {
        return Vec::new();
    }
    declared
        .iter()
        .filter(|p| {
            !matches!(
                p.extension().and_then(|e| e.to_str()),
                Some("vapi" | "deps")
            )
        })
        .cloned()
        .collect()
}

/// The output directory, document prefix, document extension and input
/// xmls of a `gdbus-codegen --generate-{docbook,rst,md}` command, or None
/// for any other command. An input is a `.xml` argument that is not a flag,
/// as spelled. The prefix is the flag's value: `gdbus-codegen` names each
/// file `<prefix>-<interface>.<ext>` (`codegen_docbook.py`, `codegen_rst.py`,
/// `codegen_md.py`), and xdg-desktop-portal passes `portal`, not `dbus`.
/// meson declares `<prefix>-<input-stem>` for all three, `.xml` stem
/// included, so an rst or md edge's declared names are never written.
pub(super) fn gdbus_docbook_args(
    cmdline: &str,
) -> Option<(String, String, &'static str, Vec<String>)> {
    let toks: Vec<&str> = cmdline.split_whitespace().collect();
    let is_gdbus = toks
        .iter()
        .any(|t| token_program(t).is_some_and(|n| n.starts_with("gdbus-codegen")));
    const KINDS: [(&str, &str); 3] = [
        ("--generate-docbook", "xml"),
        ("--generate-rst", "rst"),
        ("--generate-md", "md"),
    ];
    let kind = KINDS.iter().find(|(flag, _)| {
        toks.iter()
            .any(|t| t == flag || t.strip_prefix(flag).is_some_and(|r| r.starts_with('=')))
    });
    let (Some(&(flag, ext)), true) = (kind, is_gdbus) else {
        return None;
    };
    let mut out_dir = None;
    let mut prefix = None;
    let mut inputs = Vec::new();
    let mut it = toks.iter();
    while let Some(t) = it.next() {
        match *t {
            t if ends_command(t) => break,
            "--output-directory" => {
                out_dir = it.next().copied();
            }
            t if t == flag => {
                prefix = it.next().copied();
            }
            _ => {
                if let Some(v) = t.strip_prefix("--output-directory=") {
                    out_dir = Some(v);
                } else if let Some(v) = t.strip_prefix(flag).and_then(|r| r.strip_prefix('=')) {
                    prefix = Some(v);
                } else if t.ends_with(".xml") && !t.starts_with('-') {
                    inputs.push(t.trim_matches('"').to_string());
                }
            }
        }
    }
    let od = out_dir.map(|s| s.trim_matches('"')).unwrap_or(".");
    let prefix = prefix?.trim_matches('"');
    Some((od.to_string(), prefix.to_string(), ext, inputs))
}

/// Declared document outputs of a `gdbus-codegen` docbook, rst or md edge
/// that the tool does not write, so the command can stamp them the way
/// real ninja's shared tree simply never misses them. Empty for every
/// other edge.
///
/// meson's `gnome.gdbus_codegen(docbook: 'dbus')` declares one docbook
/// output per input xml, each named `<output-directory>/dbus-<input-stem>.
/// xml`. `gdbus-codegen --generate-docbook dbus` writes one file per
/// INTERFACE, named for the interface (`dbus-<interface>.xml`), so an input
/// with several interfaces never gets the bare stem name. flatpak 1.18.4's
/// task `cv596rws` died in the task's written-output check on
/// `doc/reference/dbus-org.freedesktop.Flatpak.xml`, which `gdbus-codegen`
/// does not write (it writes `dbus-org.freedesktop.Flatpak.{SessionHelper,
/// Development,SystemHelper}.xml` instead). Stamping the bare stem is
/// harmless for a single-interface input the tool did write: `touch` on an
/// existing file is a no-op.
///
/// GATED on `gdbus-codegen` and one of `--generate-docbook`,
/// `--generate-rst` or `--generate-md` (read by `gdbus_docbook_args`): an
/// ordinary run and every other command yield nothing, and no other edge's
/// emission moves.
pub fn gdbus_unwritten_outputs(
    cmdline: &str,
    build_dir: &Path,
    declared: &[PathBuf],
) -> Vec<PathBuf> {
    let Some((od, prefix, ext, inputs)) = gdbus_docbook_args(cmdline) else {
        return Vec::new();
    };
    // Each input xml names one declared docbook output:
    // `<od>/<prefix>-<input-stem>`, the spelling meson declares.
    let candidates: Vec<String> = inputs
        .iter()
        .map(|input| {
            let stem = input.rsplit('/').next().unwrap_or("");
            format!("{od}/{prefix}-{stem}")
        })
        .collect();
    // ONLY THE NAMES NO INTERFACE PRODUCES. An input whose single interface
    // carries its stem is written by the tool; stamping it anyway appended
    // `&& touch` to every docbook edge that builds today and moved its key.
    let Some(written) = gdbus_docbook_written(&od, &prefix, ext, &inputs, build_dir) else {
        return Vec::new();
    };
    declared
        .iter()
        .filter(|p| {
            let s = p.to_string_lossy();
            candidates.iter().any(|c| s == c.as_str()) && !written.contains(*p)
        })
        .cloned()
        .collect()
}

/// The docbook files a `gdbus-codegen --generate-docbook dbus` run DOES
/// write, one per interface, as build-dir-relative paths. meson declares
/// none of them except where an input's single interface carries the
/// file's own stem, so the gtkdoc edge that xi:includes them (flatpak's
/// `libflatpak-docs.xml` names `dbus-org.freedesktop.Flatpak.SessionHelper.xml`
/// and eight more) was never handed them. Declared as outputs, they are
/// stored and ride the declared names to consumers. Interface names are read
/// from each input with comments removed, in either quote style; an input
/// that cannot be read contributes nothing.
///
/// An edge that builds today writes every declared name, which needs each
/// input's only interface to carry its stem, and then every name here is
/// already declared: no such edge's emission moves.
pub fn gdbus_docbook_interface_outputs(
    cmdline: &str,
    build_dir: &Path,
    declared: &[PathBuf],
) -> Vec<PathBuf> {
    let Some((od, prefix, ext, inputs)) = gdbus_docbook_args(cmdline) else {
        return Vec::new();
    };
    gdbus_docbook_written(&od, &prefix, ext, &inputs, build_dir)
        .unwrap_or_default()
        .into_iter()
        .filter(|p| !declared.contains(p))
        .collect()
}

/// Every `<od>/<prefix>-<interface>.<ext>` the inputs' interfaces name, or None
/// when any input cannot be read. An unreadable input is a GENERATED xml not
/// yet on disk, and guessing would fail the wrong way: read as naming no
/// interface, its stem would be stamped and an edge that builds today would
/// change its command. None leaves the edge's emission as it was.
pub(super) fn gdbus_docbook_written(
    od: &str,
    prefix: &str,
    ext: &str,
    inputs: &[String],
    build_dir: &Path,
) -> Option<Vec<PathBuf>> {
    let mut out = Vec::new();
    for input in inputs {
        let path = if input.starts_with('/') {
            PathBuf::from(input)
        } else {
            build_dir.join(input)
        };
        let text = read_text(&path).ok()?;
        let mut body = String::with_capacity(text.len());
        let mut rest = text.as_str();
        while let Some(i) = rest.find("<!--") {
            body.push_str(&rest[..i]);
            rest = rest[i..].find("-->").map_or("", |j| &rest[i + j + 3..]);
        }
        body.push_str(rest);
        let mut rest = body.as_str();
        while let Some(i) = rest.find("<interface") {
            rest = &rest[i + "<interface".len()..];
            let Some(attr) = rest.trim_start().strip_prefix("name=") else {
                continue;
            };
            let Some(q) = attr.chars().next().filter(|c| *c == '"' || *c == '\'') else {
                continue;
            };
            let Some(name) = attr[1..].split(q).next() else {
                continue;
            };
            let rel = lexical_join(
                Path::new(""),
                &Path::new(od).join(format!("{prefix}-{name}.{ext}")),
            );
            if !out.contains(&rel) {
                out.push(rel);
            }
        }
    }
    Some(out)
}

/// The files a `gdbus-codegen --generate-c-code <base>` command writes,
/// `<output-directory>/<base>.c` and `.h`, as build-dir-relative paths;
/// empty for any other command. meson takes this form when it cannot
/// detect glib's version ("assuming 2.54", gcr 4.4.0.1) and then emits TWO
/// edges running the same command, one declaring the `.c` and one the
/// `.h`, the header edge depending on the source edge. Real ninja's shared
/// tree lets the second run overwrite the first one's `.c`; the task tree
/// places that `.c` as a read-only input, so the header edge died on
/// `PermissionError: 'gcr/gcr-dbus-generated.c'`. The `--body`/`--header`
/// form writes one named file and yields nothing here. A file the edge
/// itself declares is its output, not an overwritten input, and is kept.
pub fn gdbus_c_code_writes(cmdline: &str, outputs: &[PathBuf]) -> Vec<PathBuf> {
    let toks: Vec<&str> = cmdline.split_whitespace().collect();
    let is_gdbus = toks
        .iter()
        .any(|t| token_program(t).is_some_and(|n| n.starts_with("gdbus-codegen")));
    if !is_gdbus {
        return Vec::new();
    }
    let mut out_dir = None;
    let mut base = None;
    let mut it = toks.iter();
    while let Some(t) = it.next() {
        match *t {
            t if ends_command(t) => break,
            "--output-directory" => out_dir = it.next().copied(),
            "--generate-c-code" => base = it.next().copied(),
            _ => {
                if let Some(v) = t.strip_prefix("--output-directory=") {
                    out_dir = Some(v);
                } else if let Some(v) = t.strip_prefix("--generate-c-code=") {
                    base = Some(v);
                }
            }
        }
    }
    let Some(base) = base.map(|b| b.trim_matches('"')) else {
        return Vec::new();
    };
    let od = Path::new(out_dir.map(|s| s.trim_matches('"')).unwrap_or("."));
    ["c", "h"]
        .iter()
        .map(|ext| lexical_join(Path::new(""), &od.join(format!("{base}.{ext}"))))
        .filter(|w| !outputs.contains(w))
        .collect()
}

/// The in-tree girs a `g-ir-scanner` command includes by path, from its
/// `--include-uninstalled=<path>` arguments (meson's spelling for a gir of
/// the same project; an installed one is `--include=<Name-V>` and resolves
/// through the store `--includedir`, already an input). As spelled, which
/// meson makes RELATIVE to the build dir; the caller maps each onto the
/// graph, stripping the build dir from an absolute one.
pub(super) fn gir_included_girs(cmdline: &str) -> Vec<PathBuf> {
    if !cmdline.contains("g-ir-scanner") {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut words = deps_infer::words::split(cmdline)
        .unwrap_or_default()
        .into_iter();
    while let Some(w) = words.next() {
        if let Some(v) = w.strip_prefix("--include-uninstalled=") {
            if !v.is_empty() {
                out.push(PathBuf::from(v));
            }
        } else if w == "--include-uninstalled" {
            if let Some(v) = words.next() {
                out.push(PathBuf::from(v));
            }
        }
    }
    out
}

/// The girs a `g-ir-scanner` command includes BY NAME that may be in-tree:
/// `<dir>/<Name-V>.gir` for every `--include=<Name-V>` against every
/// `--add-include-path` dir, as spelled. gobject-introspection's own test
/// girs name an in-tree gir this way (`--include=Utility-1.0
/// --add-include-path <build>/tests/scanner`), and so do CMake's
/// introspection macros; `g-ir-doc-tool` on `Regress-1.0.gir` then died
/// `Couldn't find include 'Utility-1.0.gir'` (task `xmcns4d9`). Most
/// candidates name nothing in the graph; the caller keeps only a gir the
/// graph PRODUCES, so an installed include adds nothing, and a produced one
/// becomes an input of every task that reads a gir this edge writes.
pub(super) fn gir_named_include_candidates(args: &[String]) -> Vec<PathBuf> {
    if !names_gir_scanner(args) {
        return Vec::new();
    }
    let (mut names, mut dirs) = (Vec::new(), Vec::new());
    let mut words = args.iter();
    while let Some(w) = words.next() {
        let (flag, inline) = match w.split_once('=') {
            Some((f, v)) => (f, Some(v)),
            None => (w.as_str(), None),
        };
        let into = match flag {
            "--include" => &mut names,
            "--add-include-path" => &mut dirs,
            _ => continue,
        };
        if let Some(v) = inline.or_else(|| words.next().map(String::as_str)) {
            if !v.is_empty() {
                into.push(v.to_string());
            }
        }
    }
    dirs.iter()
        .flat_map(|d| {
            names
                .iter()
                .map(move |n| Path::new(d).join(format!("{n}.gir")))
        })
        .collect()
}

/// Resolve a protoc run's `.proto` IMPORT CLOSURE against its `-I` roots and
/// push each as a build-dir-relative spelling. protoc resolves `import
/// "a/b.proto"` through `-I` and no ninja edge declares the siblings
/// (upb 33.6.0 / 36.2.0, 134 protoc tasks failed across two desktop rounds
/// at pin `348e2cf`, 2026-10-10): the argv proto arrives as an input, its
/// imports do not, and the sandbox hides them. Recurses through imports
/// (an imported file may import others), dedups, and carries only targets
/// that EXIST so an unresolvable reference drops rather than failing a read.
/// Emitted RELATIVE: the wiring's absolute filters drop a store or foreign
/// path in silence (see `swig_referenced_paths`).
/// A `vapigen` run: its `--metadatadir` values and its `.gir` arguments.
pub fn vapigen_invocation(args: &[String]) -> Option<(Vec<String>, Vec<String>)> {
    let at = args
        .iter()
        .position(|a| Path::new(a).file_name().and_then(|n| n.to_str()) == Some("vapigen"))?;
    let (mut dirs, mut girs) = (Vec::new(), Vec::new());
    let mut it = args[at + 1..].iter();
    while let Some(a) = it.next() {
        if ends_command(a) {
            break;
        }
        if a == "--metadatadir" {
            dirs.extend(it.next().cloned());
        } else if let Some(d) = a.strip_prefix("--metadatadir=") {
            dirs.push(d.to_string());
        } else if !a.starts_with('-') && a.ends_with(".gir") {
            girs.push(a.clone());
        }
    }
    (!dirs.is_empty() && !girs.is_empty()).then_some((dirs, girs))
}

/// `<dir>/<Namespace>.metadata` for each metadata dir and `.gir` argument,
/// where the file exists, as absolute paths.
pub fn vapigen_referenced_paths(
    build_dir: &Path,
    cd_dir: &Path,
    dirs: &[String],
    girs: &[String],
) -> Vec<String> {
    let root = build_dir.join(cd_dir);
    let mut out = Vec::new();
    for gir in girs {
        let Some(stem) = Path::new(gir).file_stem() else {
            continue;
        };
        for d in dirs {
            // By string: `with_extension` would take the `.0` of
            // `PackageKitGlib-1.0` for the extension and replace it.
            let mut name = stem.to_os_string();
            name.push(".metadata");
            let c = lexical_join(&root, Path::new(d)).join(name);
            let s = c.to_string_lossy().into_owned();
            if c.is_file() && !out.contains(&s) {
                out.push(s);
            }
        }
    }
    out
}

/// The `--vapidir` roots and `--pkg` names of a valac run, or None when the
/// command is not valac.
///
/// A VALA RUN RESOLVES A `--pkg` TO A FILE NOBODY DECLARES, and it is the same
/// family as the protoc `-I`, the swig `%include` and the g-ir-scanner
/// `--filelist` readers around this one. umockdev 0.19.3's valac edge lists
/// three vapis BY PATH (`src/selinux.vapi`, `src/ioctl.vapi`,
/// `src/linux_fixes.vapi`, all carried) and reaches a fourth only through
/// `--vapidir=/build/umockdev-0.19.3/src --pkg libpcap`, so `libpcap.vapi` never
/// appears on a command line an edge can see. It is IN the package's own source
/// tarball, the sandbox did not stage it, and the run dies `Package 'libpcap'
/// not found in specified Vala API directories or GObject-Introspection GIR
/// directories`. Measured 2026-10-13: 610 of 842 `Cannot build` blocks across
/// ten iterations of one desktop round are that single derivation, with the
/// closure behind it (pipewire, gobject-introspection, gtk+3, qtbase and the
/// rest) failing as a consequence.
///
/// THE TRIGGER IS SEPARATE FROM THE READER so it is testable without a
/// filesystem, as every reader here is.
pub(super) fn valac_invocation(args: &[String]) -> Option<(Vec<String>, Vec<String>)> {
    if !args.iter().any(|a| a.rsplit('/').next() == Some("valac")) {
        return None;
    }
    let mut dirs = Vec::new();
    let mut pkgs = Vec::new();
    let mut it = args.iter().peekable();
    while let Some(a) = it.next() {
        if let Some(v) = a.strip_prefix("--vapidir=") {
            if !v.is_empty() {
                dirs.push(v.to_string());
            }
        } else if a == "--vapidir" {
            if let Some(v) = it.next() {
                if !v.is_empty() {
                    dirs.push(v.clone());
                }
            }
        } else if let Some(v) = a.strip_prefix("--pkg=") {
            if !v.is_empty() {
                pkgs.push(v.to_string());
            }
        } else if a == "--pkg" {
            if let Some(v) = it.next() {
                if !v.is_empty() {
                    pkgs.push(v.clone());
                }
            }
        }
    }
    Some((dirs, pkgs))
}

/// The `<name>.vapi` files a valac run will look for, resolved the way valac
/// resolves them, emitted as RELATIVE spellings the wiring keeps.
///
/// FOUR THINGS DECIDE WHETHER A CANDIDATE IS CARRIED, and each is a way this
/// reader could be wrong without saying so:
///
/// (1) THE PACKAGE MAY BE SPELLED WITH A VERSION. valac takes `.vapi` AND
///     `.deps`, and a package `foo-1.0` is found as `foo-1.0.vapi`. Both
///     spellings are tried. The `--pkg` value itself is used verbatim first,
///     because that is what the command asked for.
/// (2) EACH `--vapidir` IS A ROOT, AND A RELATIVE ONE RESOLVES AGAINST THE
///     PROCESS CWD, which is the post-`cd` directory. This is the branch that
///     actually runs: `rewrite_ancestor_paths_ups` has already spelled
///     `/build/<pkg>/...` as the `../` climb that reaches it, so by the time
///     the reader sees it the value is RELATIVE. Reading it from the build
///     root instead of the cwd would miss the file the command finds. An
///     absolute value is still probed, because a `--vapidir` naming a store
///     path arrives that way and never passes through the rewrite.
/// (3) THE EMITTED SPELLING MUST BE RELATIVE. A candidate that is absolute is
///     dropped in silence by the `starts_with(store_dir)` filter - the trap
///     `swig_referenced_paths` records - so an absolute `--vapidir` is emitted
///     relative to the build dir when it can be, and skipped when it cannot.
///     Skipping costs the old behavior; emitting an absolute would cost a
///     drop that reads as a fix that changed nothing.
/// (4) ONLY A FILE THAT EXISTS IS CARRIED. An unresolvable package is dropped,
///     so the worst case is an input nobody needed and never a path that fails
///     a read.
///
/// The `.deps` companion is deliberately NOT carried: valac only reads one when
/// the package is found, so a `.deps` without its `.vapi` is a file for a
/// package that will fail anyway.
pub(super) fn valac_referenced_paths(
    build_dir: &Path,
    cd_dir: &Path,
    dirs: &[String],
    pkgs: &[String],
) -> Vec<String> {
    let cwd = build_dir.join(cd_dir);
    let mut out = Vec::new();
    for pkg in pkgs {
        if pkg.is_empty() || pkg.contains('/') {
            continue;
        }
        let mut names = vec![format!("{pkg}.vapi")];
        // valac accepts `<name>` and `<name>-<version>`; a versioned package is
        // spelled with its version in the FILE and without it in `--pkg`, so
        // both a bare and a suffixed name are tried. The suffixed form cannot
        // be guessed, so the bare one is the one that matters and the suffix
        // loop exists for the reverse spelling.
        if let Some((base, ver)) = pkg.rsplit_once('-') {
            if ver.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                names.push(format!("{base}.vapi"));
            }
        }
        for dir in dirs {
            if dir.is_empty() {
                continue;
            }
            let root = if Path::new(dir).is_absolute() {
                PathBuf::from(dir)
            } else {
                cwd.join(dir)
            };
            for name in &names {
                let abs = root.join(name);
                if !abs.is_file() {
                    continue;
                }
                // Spell it the way the command resolves it, relative to the
                // `cd` target, which `referenced_file_rel` rebases every
                // relative candidate under (the build dir when there is no
                // `cd`): one above it keeps the `..` climb. A STORE hit
                // comes out as a climb too, and `referenced_file_rel` drops
                // it by where the climb lands.
                let spelled = if Path::new(dir).is_absolute() {
                    match relative_from(&abs, &cwd) {
                        Some(p) if !p.is_absolute() => p,
                        _ => continue,
                    }
                } else {
                    Path::new(dir).join(name)
                };
                let s = spelled.to_string_lossy().into_owned();
                if !out.contains(&s) {
                    out.push(s);
                }
            }
        }
    }
    out
}

/// The command runs `g-ir-scanner`: some shell word names it by file name.
pub fn names_gir_scanner(args: &[String]) -> bool {
    args.iter()
        .any(|a| a.rsplit('/').next() == Some("g-ir-scanner"))
}

/// A `g-ir-scanner` RUN READS ITS SOURCES FROM A FILE IT NAMES ON THE COMMAND
/// LINE, and nothing else declares them. The trigger returns the `--filelist`
/// VALUE (the file the scanner opens), not the sources: a separate function
/// reads that file, the way `gresource_referenced_files` reads its manifest.
pub(super) fn gir_filelist_invocation(args: &[String]) -> Option<Vec<String>> {
    if !names_gir_scanner(args) {
        return None;
    }
    let mut out = Vec::new();
    let mut it = args.iter().peekable();
    while let Some(a) = it.next() {
        if let Some(v) = a.strip_prefix("--filelist=") {
            if !v.is_empty() {
                out.push(v.to_string());
            }
        } else if a == "--filelist" {
            if let Some(v) = it.next() {
                if !v.is_empty() {
                    out.push(v.clone());
                }
            }
        }
    }
    Some(out)
}

/// The source paths INSIDE a `--filelist` file. One path per line, blank lines
/// and `#` comments skipped. The scanner resolves each against the process
/// CWD, and the filelist g-ir-scanner WRITES (via meson) holds paths that are
/// absolute or build-relative, so both spellings are carried unchanged and the
/// caller rebases.
pub(super) fn gir_filelist_sources(text: &str) -> Vec<String> {
    text.lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| l.to_string())
        .collect()
}

/// Resolve a `g-ir-scanner --filelist` into the SOURCE files the scanner will
/// read. colord's gir edge carries `--filelist=<build>/...Colord_1_0_gir_filelist`,
/// the scanner opens it, and every entry it lists is a source file the task
/// never received, so the run dies `Invalid filelist entry-no such file or
/// directory`. Entries are emitted as the RELATIVE spelling the wiring keeps
/// (see `swig_referenced_paths` for why an absolute one is dropped), and only
/// files that exist are carried.
pub(super) fn gir_filelist_referenced_paths(
    build_dir: &Path,
    cd_dir: &Path,
    filelists: &[String],
) -> Vec<String> {
    let root = build_dir.join(cd_dir);
    let mut out = Vec::new();
    for fl in filelists {
        let fl_abs = if Path::new(fl).is_absolute() {
            PathBuf::from(fl)
        } else {
            root.join(fl)
        };
        let Ok(text) = read_text(&fl_abs) else {
            continue;
        };
        for src in gir_filelist_sources(&text) {
            let abs = if Path::new(&src).is_absolute() {
                PathBuf::from(&src)
            } else {
                root.join(&src)
            };
            if !abs.is_file() {
                continue;
            }
            // Spelled relative to the `cd` target, which `referenced_file_rel`
            // rebases every relative candidate under: a source in the build
            // dir but outside the `cd` target keeps its climb rather than
            // coming back build-relative and being rebased twice.
            let s = relative_from(&abs, &root)
                .unwrap_or_else(|| PathBuf::from(&src))
                .to_string_lossy()
                .into_owned();
            if !out.contains(&s) {
                out.push(s);
            }
        }
    }
    out
}

/// The include closure of the sources a `g-ir-scanner` run is handed, as
/// absolute paths. The scanner runs the C preprocessor over every listed
/// header, so a header those sources include is read as surely as the
/// sources are, and no edge declares it: gnome-desktop 44.5's `gnome-bg.h`
/// includes `<libgnome-desktop/gnome-desktop-thumbnail.h>` through the
/// command's `-I.../libgnome-desktop/..` and the gir task died on it.
/// `cmdline` is the ORIGINAL command, whose `-I` values are absolute, so the
/// walk does not depend on the process cwd. Paths outside the project tree
/// and in the store are left to the consumer's filters.
///
/// `produced` maps the absolute path of each file another edge PRODUCES to
/// itself, so a generated header resolves before it is written: gcr
/// 4.4.0.1's `gck/gck.h` includes `gck/gck-enum-types.h`, which the
/// glib-mkenums edge writes and nothing has placed on disk when the gir
/// edge resolves, and its task died on it. A seed mapped to a different
/// existing path (its realised copy) is read from that copy, its quoted
/// includes resolved beside the seed's own place.
pub fn gir_header_closure(
    cmdline: &str,
    build_dir: &Path,
    seeds: &[PathBuf],
    produced: Option<HashMap<PathBuf, PathBuf>>,
) -> Vec<String> {
    // A seed absent from disk is kept when `produced` maps it to a copy that
    // exists (a realised output); the walk reads those bytes.
    let seeds: Vec<PathBuf> = seeds
        .iter()
        .filter(|p| {
            p.is_file()
                || produced
                    .as_ref()
                    .and_then(|m| m.get(*p))
                    .is_some_and(|a| a.is_file())
        })
        .cloned()
        .collect();
    if seeds.is_empty() {
        return Vec::new();
    }
    let scan = match deps_infer::c_include_parser::retrieve_c_includes_checked(
        cmdline,
        seeds.clone(),
        produced.as_ref(),
    ) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("nix-ninja: g-ir-scanner header closure not read: {e:#}");
            return Vec::new();
        }
    };
    let mut out = Vec::new();
    for inc in scan.includes {
        let abs = lexical_join(build_dir, &inc);
        if seeds.contains(&abs) {
            continue;
        }
        let s = abs.to_string_lossy().into_owned();
        if !out.contains(&s) {
            out.push(s);
        }
    }
    out
}

/// The source files a `g-ir-scanner` run names POSITIONALLY on its command
/// line, with no `--filelist`. Meson's custom command passes them as bare
/// names after the program token (`g-ir-scanner app-indicator.c
/// app-indicator.h --add-include-path=... --output ...`), and the edge
/// declares none of them. Only tokens that look like SOURCE files are
/// carried: a bare name ending in a C-family suffix, which is what the
/// scanner itself opens. `--output`'s value is NOT a source and is skipped
/// explicitly, because the resolver carries only files that exist and a
/// missing output would otherwise pass the filter in silence; `--include`
/// names a GIR module, not a path, and every other flag starts with `-`.
pub(super) fn gir_positional_sources_invocation(args: &[String]) -> Option<Vec<String>> {
    let program = args
        .iter()
        .position(|a| a.rsplit('/').next() == Some("g-ir-scanner"))?;
    let mut out = Vec::new();
    let mut it = args[program + 1..].iter().peekable();
    while let Some(a) = it.next() {
        if a == "--output" {
            let _ = it.next();
            continue;
        }
        if a.starts_with('-') {
            continue;
        }
        // A bare name that is a C source or header. Anything else here is a
        // value that lost its flag (a library name, a directory argument) and
        // must not be declared as an input. The suffix set is the real
        // population: three store `--filelist`s list `.c` and `.h` and nothing
        // else, so a wider set would be speculation this arm cannot prove.
        if matches!(a.rsplit('.').next(), Some("c") | Some("h")) {
            out.push(a.clone());
        }
    }
    if out.is_empty() {
        return None;
    }
    Some(out)
}

/// The operands of the filter commands a `g-ir-scanner` run executes. The
/// scanner pipes every identifier (`--identifier-filter-cmd`) or symbol
/// (`--symbol-filter-cmd`) through the command the flag's value spells, and
/// that value is a whole command line in ONE argv token: graphene 1.10.8
/// passes `'--identifier-filter-cmd=<python3> /build/source/src/identfilter.py'`,
/// no edge declares the script, and the gir task died `can't open file
/// '/build/source/src/identfilter.py'`. Every word of every value is returned;
/// the caller keeps only files that exist in the project tree, so the store
/// interpreter is dropped there.
pub(super) fn gir_filter_cmd_operands(args: &[String]) -> Option<Vec<String>> {
    let program = args
        .iter()
        .position(|a| a.rsplit('/').next() == Some("g-ir-scanner"))?;
    let mut out = Vec::new();
    let mut it = args[program + 1..].iter();
    while let Some(a) = it.next() {
        let value = ["--identifier-filter-cmd", "--symbol-filter-cmd"]
            .iter()
            .find_map(|flag| match a.strip_prefix(flag) {
                Some("") => it.next().cloned(),
                Some(rest) => rest.strip_prefix('=').map(str::to_string),
                None => None,
            });
        if let Some(v) = value {
            out.extend(deps_infer::words::split(&v).unwrap_or_default());
        }
    }
    if out.is_empty() {
        return None;
    }
    Some(out)
}

/// Resolve filter-command operands to the RELATIVE spellings the wiring
/// keeps, against the directory the command runs in. Only regular files in
/// the project tree are carried: a store interpreter, or a word that is not a
/// path, yields nothing.
pub(super) fn gir_filter_cmd_referenced_paths(
    build_dir: &Path,
    cd_dir: &Path,
    words: &[String],
) -> Vec<String> {
    let root = build_dir.join(cd_dir);
    let mut out = Vec::new();
    for w in words {
        let abs = lexical_join(&root, Path::new(w));
        if !abs.is_file() || !same_project_tree(build_dir, &abs) {
            continue;
        }
        if let Some(rel) = relative_from(&abs, &root) {
            let s = rel.to_string_lossy().into_owned();
            if !out.contains(&s) {
                out.push(s);
            }
        }
    }
    out
}

/// A GLIB GENERATOR RUN (`glib-mkenums`, `glib-genmarshal`) NAMES ITS INPUTS
/// **BARE**, with no
/// directory in the token at all. The generic relative-argument branch below
/// requires a `/` before it will carry a relative name, so it never sees
/// either, and the CMake rule that writes the edge declares no `DEPENDS` on
/// them either: `add_custom_command(OUTPUT idotypebuiltins.h WORKING_DIRECTORY
/// ${CMAKE_CURRENT_SOURCE_DIR} COMMAND glib-mkenums --template
/// idotypebuiltins.h.template ${HEADERS} ...)`. Real ninja reads both off that
/// working directory and succeeds; the sandbox materializes the working
/// directory from declared inputs, so a file nothing declares is not there and
/// the tool dies `FileNotFoundError: 'idotypebuiltins.h.template'`.
///
/// MEASURED 2026-10-14: it was the DOMINANT leaf failure of the live KDE round,
/// 11 task drvs across ayatana-ido, llvm, onetbb and qtbase. The task's own
/// derivation (`6p8jp3i7ikv9m4bdrzdv1pgpr041vlkc-ninja-build.drv`) declared
/// fifteen inputs and not one was the template or a header, and `source/src/`
/// in the kept tree was empty.
///
/// Same family as the swig `%include`, the g-ir-scanner `--filelist` and the
/// valac `--vapidir` readers around it: files a command reads that no edge
/// declares. The `--output` target is deliberately NOT collected - it is the
/// thing the edge writes, and the resolver carries only files that exist, so
/// collecting it would drop it anyway.
pub(super) fn glib_mkenums_invocation(args: &[String]) -> Option<Vec<String>> {
    // THE PROGRAM IS NOT ALWAYS argv[0]. Every CMake custom command arrives
    // behind a `cd <dir> &&` prologue, so on the edge this reader exists for the
    // program token sits at index 3 (`cd`, `/build/source/src`, `&&`, the tool).
    // Skipping a FIXED index therefore carries the prologue as headers - `cd`,
    // the directory and `&&` - and the fixture that fed the reader a bare argv
    // could not see it. The arguments are read from the token AFTER the program,
    // which is the one place both shapes agree.
    // THE GLIB GENERATOR FAMILY, not one program. `glib-mkenums` names its
    // template with `--template` and its inputs positionally; `glib-genmarshal`
    // names the `.list` it reads positionally after `--header`. Both run behind
    // the same `cd <dir> &&` prologue and both open a file that lives in the
    // SOURCE tree while the build dir is its child, so one reader answers for
    // the family. Measured 2026-10-14: `glib-genmarshal --prefix=X --header
    // indicator-object-marshal.list --quiet --output=Y` died `can't open
    // 'indicator-object-marshal.list'` on 10 task drvs, the round's largest
    // single cause at that point.
    let program = args.iter().position(|a| {
        matches!(
            a.rsplit('/').next(),
            Some("glib-mkenums") | Some("glib-genmarshal")
        )
    })?;
    let mut out = Vec::new();
    let mut it = args[program + 1..].iter().peekable();
    while let Some(a) = it.next() {
        if let Some(v) = a.strip_prefix("--template=") {
            if !v.is_empty() {
                out.push(v.to_string());
            }
        } else if a == "--template" {
            if let Some(v) = it.next() {
                if !v.is_empty() {
                    out.push(v.clone());
                }
            }
        } else if !a.starts_with('-') {
            // The positional arguments are the headers. Over-collecting is
            // safe here for the same reason it is safe for the readers above:
            // the resolver carries a name only when it resolves to a file that
            // EXISTS, so a format string or the `--output` target that happened
            // to land here is dropped rather than declared.
            out.push(a.clone());
        }
    }
    Some(out)
}

/// Resolve the names a `glib-mkenums` run was given against the directory it
/// actually runs in. That directory is NOT always the build dir: the edge this
/// reader was written for is `cd /build/source/src && glib-mkenums ...` while
/// the build dir is `/build/source/build`, so a name resolved against the
/// build dir finds nothing and the read fails.
///
/// The spelling emitted is the climb the wiring keeps: an absolute candidate is
/// dropped in silence by the `starts_with(store_dir)` filter, so what goes back
/// is relative to the build dir, exactly as `include_dirs_as_given` returns
/// `../clc/include` rather than an absolute path.
///
/// THE SPELLING IS RELATIVE TO `cd_dir`, THE REWRITTEN `cd` TARGET, because
/// `referenced_file_rel` rebases every relative candidate under it. A `cd`
/// ABOVE the build dir is dropped by the rewrite, `cd_dir` is empty and the
/// spelling is the climb above; a `cd` INTO the build dir (CMake's default
/// working directory) survives, and a build-relative spelling would be rebased
/// twice and dropped with the file present.
///
/// One reader for every tool that names its inputs bare against the
/// directory it runs in: the glib generators and a g-ir-scanner run that
/// names its sources positionally.
/// The headers NetworkManager's `tools/generate-docs-nm-property-infos.py`
/// opens: for each `<p>/libnm-core-impl/nm-setting-<x>.c` it is handed, it
/// reads `<p>/libnm-core-public/nm-setting-<x>.h` for the setting's name
/// (`get_setting_names`; `nm-setting-ip-config` is a base class and opens
/// none). The edge declares the sources only, and the nmcli docs task died
/// `Can not open header file` (1.58.1, B, task `wzx77ipa`). Spelled as the
/// sources are, for the command's own directory; None for any other command.
pub fn nm_property_infos_headers(args: &[String]) -> Option<Vec<String>> {
    args.iter()
        .any(|a| a.ends_with("/generate-docs-nm-property-infos.py"))
        .then(|| {
            args.iter()
                .filter_map(|a| {
                    let (prefix, file) = a.rsplit_once("/libnm-core-impl/")?;
                    let base = file.strip_suffix(".c")?;
                    (base.starts_with("nm-setting-")
                        && !base.contains('/')
                        && base != "nm-setting-ip-config")
                        .then(|| format!("{prefix}/libnm-core-public/{base}.h"))
                })
                .collect()
        })
}

pub(super) fn gresource_invocation(args: &[String]) -> Option<(Vec<PathBuf>, Vec<PathBuf>)> {
    if !args
        .iter()
        .any(|a| a.rsplit('/').next() == Some("glib-compile-resources"))
    {
        return None;
    }
    let mut docs = Vec::new();
    let mut dirs = Vec::new();
    let mut it = args.iter().peekable();
    while let Some(a) = it.next() {
        if let Some(v) = a.strip_prefix("--sourcedir=") {
            dirs.push(PathBuf::from(v));
        } else if a == "--sourcedir" {
            if let Some(v) = it.next() {
                dirs.push(PathBuf::from(v));
            }
        } else if !a.starts_with('-') && a.ends_with(".gresource.xml") {
            docs.push(PathBuf::from(a));
        }
    }
    (!docs.is_empty()).then_some((docs, dirs))
}

/// Every file a gresource manifest lists, resolved as
/// `glib-compile-resources` resolves it: against each `--sourcedir` in turn,
/// and against the manifest's own directory, which is the tool's default.
///
/// THE INPUTS ARE INSIDE THE DOCUMENT, WHICH IS WHY THE ARGUMENT SWEEP
/// CANNOT REACH THEM. glib's gio tests declare
/// `<file>test1.txt</file>` and the edge stages the XML alone, so the tool
/// exits `Failed to locate 'test1.txt' in any source directory`. Same family
/// and same discipline as the readers around it: names are statically
/// reachable inside the document the command names, every candidate is
/// reported and the caller's existence check decides.
///
/// ponytail: `<file>` elements only. `<gresource>` has no include
/// mechanism, so there is nothing to make transitive; a manifest that ever
/// grows one needs the queue the rst and tablegen readers use.
pub(super) fn gresource_referenced_files(
    root: &Path,
    docs: &[PathBuf],
    dirs: &[PathBuf],
) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for doc in docs {
        let doc_path = if doc.is_absolute() {
            doc.clone()
        } else {
            root.join(doc)
        };
        let Ok(text) = read_text(&doc_path) else {
            continue;
        };
        let mut bases: Vec<PathBuf> = dirs
            .iter()
            .map(|d| {
                if d.is_absolute() {
                    d.clone()
                } else {
                    root.join(d)
                }
            })
            .collect();
        if let Some(parent) = doc_path.parent() {
            bases.push(parent.to_path_buf());
        }
        for name in gresource_file_names(&text) {
            for base in &bases {
                out.push(base.join(&name));
            }
        }
    }
    out
}

/// The text content of every `<file>` element in a gresource manifest, in
/// file order. Attributes (`alias`, `compressed`, `preprocess`) name no
/// input and are skipped with the rest of the tag.
pub(super) fn gresource_file_names(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find("<file") {
        rest = &rest[i + 5..];
        // Only `<file>` and `<file attr=...>`, never `<fileset`.
        let Some(close) = rest.find('>') else { break };
        let after_tag = &rest[close + 1..];
        let head = &rest[..close];
        if !(head.is_empty() || head.starts_with(char::is_whitespace)) {
            rest = after_tag;
            continue;
        }
        if head.ends_with('/') {
            rest = after_tag;
            continue;
        }
        let Some(end) = after_tag.find("</file>") else {
            break;
        };
        let name = after_tag[..end].trim();
        if !name.is_empty() {
            out.push(name.to_string());
        }
        rest = &after_tag[end + 7..];
    }
    out
}
