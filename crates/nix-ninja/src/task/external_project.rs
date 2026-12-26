//! The steps and trees of CMake's ExternalProject.

use super::*;
use deps_infer::last_name::LastName;

/// Every undeclared directory an edge is known to write, from its declared
/// outputs: syncqt's `include/<Module>`, and for CMake's autogen edge both
/// `<T>_autogen` and `CMakeFiles/<T>_autogen.dir`. ONE function for the two
/// places that need the list - new_task, which declares them as task
/// outputs, and the build-result path in start(), which records what the
/// task produced. They computed it separately until 2026-08-23, the second
/// knew only the first tree, and the AUTOMOC-extraction edge then opened
/// `CMakeFiles/Svg_autogen.dir/ParseCache.txt` that the task had written
/// and the driver had never recorded.
pub(super) fn undeclared_trees(outputs: &[PathBuf]) -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(d) = common_include_root(outputs) {
        v.push(d);
    }
    // THE AUTOGEN EDGE WRITES A SECOND UNDECLARED DIRECTORY:
    // `CMakeFiles/<T>_autogen.dir/` holds ParseCache.txt, which the later
    // AUTOMOC-extraction edge for the same target opens by absolute path
    // ("Could not open: .../CMakeFiles/Svg_autogen.dir/ParseCache.txt",
    // qtsvg, 2026-08-23). Its AutogenInfo.json is a configure-time input
    // living in the same directory, which link_tree leaves in place.
    if let Some(d) = autogen_cache_dir(outputs) {
        if !v.contains(&d) {
            v.push(d);
        }
    }
    v
}

/// Every output an edge is known to write and ninja does not declare: the
/// directory trees, plus Qt's FINAL .prl FILE. QtPrlHelpers.cmake says in
/// as many words that the final prl "should not be specified as a
/// BYPRODUCT": the step2 edge's script writes it as a side effect, to the
/// path the edge passes as `-DFINAL_PRL_FILE_PATH=<abs>` (Qt 6.12) or
/// records in its own `-DIN_META_FILE` as `FINAL_PRL_FILE_PATH = <abs>`
/// (earlier), and `qt_install(FILES)` then installs it
/// ("file INSTALL cannot find .../lib/libQt6Svg.prl", 2026-08-23). The
/// meta file is configure-time content in the build dir, so it is readable
/// at planning. One function for both the planning and the result paths.
/// AN EXTERNALPROJECT STEP IS A STAMP EDGE. Each step (mkdir, download,
/// update, patch, configure, build, install) declares only
/// `<name>-prefix/src/<name>-stamp/<name>-<step>` and depends on the previous
/// step's stamp; the real products are the trees in SOURCE_DIR and
/// BINARY_DIR, written on a shared filesystem. The source tree is declared
/// on the step that writes it (`external_project_extract_dirs`), but the
/// build step's only input is the configure stamp, so the tree hanging off
/// the patch stamp never reached it ("No such file" copying
/// `deps/src/dep/data.txt`, measured on B). Recording these as stamp edges
/// lets the consumer worklist walk the chain back to every tree it carries.
pub(super) fn external_project_step<'a>(mut outs: impl Iterator<Item = &'a str>) -> bool {
    outs.any(|o| {
        let p = Path::new(o);
        let (Some(dir), Some(file)) = (
            p.parent()
                .and_then(|d| d.last_name())
                .and_then(|n| n.to_str()),
            p.last_name().and_then(|n| n.to_str()),
        ) else {
            return false;
        };
        dir.strip_suffix("-stamp")
            .is_some_and(|name| file.starts_with(&format!("{name}-")))
    })
}

/// Whether an edge is a step of an ExternalProject that configures with a
/// Ninja generator, read from the `<prefix>/tmp/<name>-cfgcmd.txt` CMake writes
/// beside every project (`_ep_add_configure_command`). A project that moves
/// its STAMP_DIR or TMP_DIR has no record there and reads as no.
pub(super) fn external_project_on_ninja<'a>(
    outs: impl Iterator<Item = &'a str>,
    build_dir: &Path,
) -> bool {
    outs.filter(|o| external_project_step(std::iter::once(*o)))
        .any(|o| {
            let record = || {
                let stamp_dir = Path::new(o).parent()?;
                let name = stamp_dir.last_name()?.to_str()?.strip_suffix("-stamp")?;
                let tmp = build_dir.join(stamp_dir.parent()?.parent()?).join("tmp");
                file_text(tmp.join(format!("{name}-cfgcmd.txt"))).ok()
            };
            record().is_some_and(|text| cfgcmd_generator_is_ninja(&text))
        })
}

/// `-GNinja`, `-GNinja Multi-Config` or `-G;Ninja` in a `cmd='a;b;c'` record.
/// cmake takes the last `-G`.
pub(super) fn cfgcmd_generator_is_ninja(text: &str) -> bool {
    let args: Vec<&str> = text
        .trim()
        .trim_start_matches("cmd='")
        .trim_end_matches('\'')
        .split(';')
        .collect();
    args.iter()
        .enumerate()
        .rev()
        .find_map(|(i, a)| match a.strip_prefix("-G")? {
            "" => args.get(i + 1).copied(),
            joined => Some(joined),
        })
        .is_some_and(|g| g.starts_with("Ninja"))
}

/// The destination an ExternalProject `extract-<name>.cmake` names on its own
/// line, `get_filename_component(directory "<abs>" ABSOLUTE)`.
pub(super) fn extract_destination(script_text: &str) -> Option<PathBuf> {
    let line = script_text.lines().find(|l| {
        l.trim_start()
            .starts_with("get_filename_component(directory")
    })?;
    let rest = &line[line.find('"')? + 1..];
    Some(PathBuf::from(&rest[..rest.find('"')?]))
}

/// The `SOURCE_DIR` each ExternalProject `extract-<name>.cmake` script on
/// this command unpacks into, relative to the build dir. The script names its
/// destination in its own first statement,
/// `get_filename_component(directory "<abs>" ABSOLUTE)`, so the target is
/// read from the file CMake generated rather than inferred from the name.
pub(super) fn external_project_extract_dirs_checked(
    cmdline: &str,
    build_dir: &Path,
) -> Result<Vec<PathBuf>> {
    match external_project_extract_dirs_all(cmdline, build_dir) {
        (_, Some(e)) => Err(e),
        (out, None) => Ok(out),
    }
}

/// Every SOURCE_DIR read, and the first script that could not be read. One
/// unreadable script must not discard its siblings on the unchecked path.
pub(super) fn external_project_extract_dirs_all(
    cmdline: &str,
    build_dir: &Path,
) -> (Vec<PathBuf>, Option<anyhow::Error>) {
    let mut first_err: Option<anyhow::Error> = None;
    // What names the step: its stamp, or the script itself.
    let toks = match words_naming(cmdline, "-stamp") {
        words if words.is_empty() => words_naming(cmdline, "extract-"),
        words => words,
    };
    // THE SCRIPT PATH IS RELATIVE TO THE LEADING `cd`, NOT THE BUILD DIR.
    // CMake emits `cd deps/src && cmake -P ../../<name>-prefix/.../extract-
    // <name>.cmake`; joined to the build dir that climbs two levels above
    // it, the read fails, and the reader returns nothing while its unit
    // test (absolute paths throughout) passes. The gate's real configure
    // caught this.
    let cwd = match toks.as_slice() {
        ["cd", dir, "&&", ..] => {
            let d = Path::new(dir);
            if d.is_absolute() {
                d.to_path_buf()
            } else {
                build_dir.join(d)
            }
        }
        _ => build_dir.to_path_buf(),
    };
    let mut out = Vec::new();
    // A STEP THAT RUNS INSIDE SOURCE_DIR MUTATES IT. ExternalProject's patch
    // (and update) step is `cd <SOURCE_DIR> && <cmd> && cmake -E touch
    // <stamp-dir>/<name>-patch`; real ninja leaves the patched tree in place
    // for configure and build, a sandboxed task discards it. The stamp dir
    // holds `extract-<name>.cmake`, whose destination is SOURCE_DIR, so a
    // step whose leading cd lands exactly there writes the tree. A configure
    // or build step cd's to BINARY_DIR and does not match.
    if toks.first() == Some(&"cd") {
        for t in &toks {
            let Some(stamp_dir) = Path::new(t).parent() else {
                continue;
            };
            if !stamp_dir.to_str().is_some_and(|s| s.ends_with("-stamp")) {
                continue;
            }
            let Some(name) = stamp_dir
                .last_name()
                .and_then(|n| n.to_str())
                .and_then(|n| n.strip_suffix("-stamp"))
            else {
                continue;
            };
            let stamp_abs = if stamp_dir.is_absolute() {
                stamp_dir.to_path_buf()
            } else {
                cwd.join(stamp_dir)
            };
            // ExternalProject writes this script only for an archive
            // download; a git or svn download has none, and every step's
            // stamp touch reaches here, so absence is not a failure.
            let Ok(text) = file_text(stamp_abs.join(format!("extract-{name}.cmake"))) else {
                continue;
            };
            // The script exists, so its destination line must too.
            let Some(src) = extract_destination(&text) else {
                first_err.get_or_insert(anyhow!(
                    "extract-{name}.cmake names no `get_filename_component(directory \"...\" ABSOLUTE)` line, so the SOURCE_DIR this step writes cannot be named"
                ));
                break;
            };
            if normalize_build_path_lexical(&cwd) == normalize_build_path_lexical(&src) {
                if let Some(rel) = relative_from(&src, build_dir)
                    .filter(|r| r.components().next() != Some(std::path::Component::ParentDir))
                {
                    if !out.contains(&rel) {
                        out.push(rel);
                    }
                }
            }
            break;
        }
    }
    for w in toks.windows(2) {
        if w[0] != "-P" {
            continue;
        }
        let script = Path::new(w[1]);
        let is_extract = script
            .last_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("extract-") && n.ends_with(".cmake"));
        if !is_extract {
            continue;
        }
        let path = if script.is_absolute() {
            script.to_path_buf()
        } else {
            cwd.join(script)
        };
        // ExternalProject writes `<stamp_dir>/extract-<name>.cmake` from a
        // template that names the archive in a
        // `get_filename_component(filename ...)` line. A script of this name
        // that is neither in a stamp dir nor from the template is a
        // project's own and not this reader's.
        let in_stamp_dir = path
            .parent()
            .and_then(|p| p.last_name())
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.ends_with("-stamp"));
        // Generated at configure time, so unreadable or without a
        // destination the parse failed, and the SOURCE_DIR it extracts would
        // be dropped in silence.
        let text = match file_text(&path) {
            Ok(t) => t,
            Err(e) if in_stamp_dir => {
                first_err.get_or_insert(anyhow!(e).context(format!(
                    "reading ExternalProject extract script {}",
                    path.display()
                )));
                continue;
            }
            Err(_) => continue,
        };
        let from_template = text.lines().any(|l| {
            l.trim_start()
                .starts_with("get_filename_component(filename ")
        });
        if !in_stamp_dir && !from_template {
            continue;
        }
        let Some(dir) = extract_destination(&text) else {
            first_err.get_or_insert(anyhow!(
                "{} names no `get_filename_component(directory \"...\" ABSOLUTE)` line, so the SOURCE_DIR it extracts into cannot be named",
                path.display()
            ));
            continue;
        };
        let rel = if dir.is_absolute() {
            match relative_from(&dir, build_dir) {
                Some(r) => r,
                None => continue,
            }
        } else {
            dir
        };
        // A destination outside the build tree is not this task's to store.
        if rel.components().next() == Some(std::path::Component::ParentDir) {
            continue;
        }
        if !out.contains(&rel) {
            out.push(rel);
        }
    }
    (out, first_err)
}

pub(super) fn external_project_extract_dirs(cmdline: &str, build_dir: &Path) -> Vec<PathBuf> {
    external_project_extract_dirs_all(cmdline, build_dir).0
}

/// The BINARY_DIR a `cmake -B <dir>` CONFIGURE step writes, relative to the
/// build dir. The second half of the same ExternalProject class
/// `external_project_extract_dirs` handles: that function declares SOURCE_DIR
/// on the step that writes it, and nothing ever declared BINARY_DIR - the
/// module comment above `external_project_step` names both trees and only the
/// source half was built.
///
/// WHAT IT COSTS WHEN MISSING, measured on curl-impersonate 2.1.1's nghttp2 at
/// pin `e1101af`: the configure step declares only its stamp
/// (`nghttp2-prefix/src/nghttp2-stamp/nghttp2-configure`) while running
/// `cmake -B deps/build/nghttp2 -S deps/src/nghttp2`, so the whole CMake
/// binary directory is a side effect real ninja leaves on disk and a sandboxed
/// task discards. The build step then carries only the stamps - its
/// NIX_NINJA_INPUTS holds zero `deps/build` entries - and `cmake --build
/// deps/build/nghttp2` finds the directory absent. `NIX_NINJA_MAKE_DIRS`
/// lists it, which is the tell that the driver filed it as a directory to
/// CREATE EMPTY rather than one to carry.
///
/// ONLY THE `-B` SPELLING IS READ, and only from a command that also carries
/// `-S`: that pair is what a configure invocation is, and it keeps a link's
/// unrelated `-B` (a linker search path on some toolchains) or a `-D` value
/// from being declared as a tree. `-DCMAKE_BINARY_DIR=` is deliberately NOT
/// read - it does not create the directory the way `-B` does, and a
/// configure-time variable is a different thing from the argument that tells
/// cmake where to write.
/// The INSTALL_DIR an ExternalProject install step writes and declares only
/// its stamp for. qtwebengine 6.11.2's gn install step runs `cmake --build .
/// --target install` into `<build>/install`, which `QtGnGen.cmake`'s
/// `find_package(Gn ... EXACT)` searches and the package's own `install
/// (PROGRAMS ${installDir}/bin/gn)` reads; as a task the tree stayed in the
/// task's output (replica of KDE round 2026-10-19, `install/bin` absent
/// after `gn-install`). The step's command does not name the directory;
/// CMake's configure-time `<prefix>/tmp/<name>-mkdirs.cmake` does, as the
/// second entry of its multi-path `file(MAKE_DIRECTORY ...)`
/// (`mkdirs.cmake.in`: binary, install, tmp, stamp, download, log).
/// Gated on a declared `<name>-stamp/<name>-install` output and an install
/// dir inside the build dir, so no other task moves.
///
/// A project that leaves INSTALL_DIR at its default and passes
/// `-DCMAKE_INSTALL_PREFIX=` in CMAKE_ARGS installs to the prefix instead:
/// curl-impersonate 2.1.1's boringssl writes `deps/install` while its
/// mkdirs script names `boringssl-prefix`, so curl's configure found no
/// `OpenSSL::SSL` (B, 2026-12-12). That prefix is read from
/// `<tmp>/<name>-cfgcmd.txt`, which ExternalProject writes for every
/// project beside the mkdirs script (`_ep_add_configure_command`).
pub(super) fn external_project_install_dir(declared: &[PathBuf], build_dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut push = |install: &str| {
        if let Some(rel) = relative_from(Path::new(install), build_dir) {
            if rel
                .components()
                .next()
                .is_some_and(|c| matches!(c, std::path::Component::Normal(_)))
                && !out.contains(&rel)
            {
                out.push(rel);
            }
        }
    };
    for d in declared {
        let (Some(stamp_dir), Some(file)) = (d.parent(), d.last_name().and_then(|f| f.to_str()))
        else {
            continue;
        };
        let Some(name) = stamp_dir
            .last_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_suffix("-stamp"))
        else {
            continue;
        };
        if file != format!("{name}-install") {
            continue;
        }
        let Some(prefix) = stamp_dir.parent().and_then(Path::parent) else {
            continue;
        };
        let tmp = build_dir.join(prefix).join("tmp");
        if let Ok(text) = file_text(tmp.join(format!("{name}-mkdirs.cmake"))) {
            if let Some(install) = cmake_call_bodies(&text, "file")
                .into_iter()
                .find(|b| {
                    b.trim_start().starts_with("MAKE_DIRECTORY") && b.matches('"').count() >= 4
                })
                .and_then(|body| body.split('"').nth(3).map(str::to_string))
            {
                push(&install);
            }
        }
        if let Ok(text) = file_text(tmp.join(format!("{name}-cfgcmd.txt"))) {
            if let Some(install) = cfgcmd_install_prefix(&text) {
                push(install);
            }
        }
    }
    out
}

/// ExternalProject's own step names. A stamp named anything else is an
/// `ExternalProject_Add_Step` custom step.
pub(super) const EP_STANDARD_STEPS: &[&str] = &[
    "mkdir",
    "download",
    "update",
    "patch",
    "configure",
    "build",
    "install",
    "test",
    "done",
];

/// The SOURCE_DIR or BINARY_DIR a CUSTOM ExternalProject step writes by
/// naming a path inside it. `ExternalProject_Add_Step(dep edit COMMAND cmake
/// -E copy new.c <SOURCE_DIR>/hello.c)` without WORKING_DIRECTORY runs as
/// `cd <build> && cmake -E copy ... <build>/deps/src/dep/hello.c && cmake -E
/// touch <stamp>/dep-edit`: no leading `cd` into SOURCE_DIR, so
/// `external_project_extract_dirs` does not see it, and the edit stayed in
/// the task's sandbox. A later install step re-ran the nested ninja on the
/// unedited tree and installed the stale binary while real ninja installed
/// the edited one (negative-control fixture on B at `19e7913`).
///
/// Both trees are read from `<prefix>/tmp/<name>-mkdirs.cmake`, which CMake
/// writes for every download method: SOURCE_DIR in its own single-path
/// `file(MAKE_DIRECTORY ...)`, BINARY_DIR first in the multi-path one
/// (`mkdirs.cmake.in`). A path EQUAL to a tree is not a write into it
/// (`-S <SOURCE_DIR>`), and the standard steps have their own readers, so
/// only a custom step naming a path strictly inside a tree moves. A step
/// that only READS a file in a tree declares it too: it started from that
/// tree, so its output is the same tree at the cost of one copy, never a
/// wrong one.
pub(super) fn external_project_custom_step_trees(
    declared: &[PathBuf],
    cmdline: &str,
    build_dir: &Path,
) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let in_stamp_dir = |d: &PathBuf| {
        d.parent()
            .is_some_and(|p| p.as_os_str().as_encoded_bytes().ends_with(b"-stamp"))
    };
    if !declared.iter().any(in_stamp_dir) {
        return out;
    }
    let toks: Vec<&str> = cmdline.split_whitespace().collect();
    let cwd = match toks.as_slice() {
        ["cd", dir, "&&", ..] => lexical_join(build_dir, Path::new(dir)),
        _ => build_dir.to_path_buf(),
    };
    for d in declared {
        let (Some(stamp_dir), Some(file)) = (d.parent(), d.last_name().and_then(|f| f.to_str()))
        else {
            continue;
        };
        let Some(name) = stamp_dir
            .last_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_suffix("-stamp"))
        else {
            continue;
        };
        let Some(step) = file.strip_prefix(&format!("{name}-")) else {
            continue;
        };
        if EP_STANDARD_STEPS.contains(&step) {
            continue;
        }
        let Some(prefix) = stamp_dir.parent().and_then(Path::parent) else {
            continue;
        };
        let mkdirs = build_dir
            .join(prefix)
            .join("tmp")
            .join(format!("{name}-mkdirs.cmake"));
        let Ok(text) = file_text(mkdirs) else {
            continue;
        };
        let mut trees = Vec::new();
        for body in cmake_call_bodies(&text, "file") {
            if !body.trim_start().starts_with("MAKE_DIRECTORY") {
                continue;
            }
            let quotes = body.matches('"').count();
            if quotes == 2 || quotes >= 4 {
                if let Some(first) = body.split('"').nth(1) {
                    trees.push(normalize_build_path_lexical(Path::new(first)));
                }
            }
        }
        let cwd = normalize_build_path_lexical(&cwd);
        for tree in trees {
            // A step RUNNING in a tree writes it (the patch step's rule in
            // `external_project_extract_dirs`); otherwise only a path token,
            // one carrying a `/`, can name a file inside it.
            let writes = cwd.starts_with(&tree)
                || toks.iter().filter(|t| t.contains('/')).any(|t| {
                    let p = normalize_build_path_lexical(&lexical_join(&cwd, Path::new(t)));
                    p != tree && p.starts_with(&tree)
                });
            if !writes {
                continue;
            }
            if let Some(rel) = relative_from(&tree, build_dir).filter(|r| {
                r.components()
                    .next()
                    .is_some_and(|c| matches!(c, std::path::Component::Normal(_)))
            }) {
                if !out.contains(&rel) {
                    out.push(rel);
                }
            }
        }
    }
    out
}

/// The absolute `-DCMAKE_INSTALL_PREFIX[:TYPE]=` value of an ExternalProject
/// `cmd='a;b;c'` record. A value still carrying a `<TAG>` placeholder (a
/// custom CONFIGURE_COMMAND's `<INSTALL_DIR>`) names nothing here: the
/// mkdirs script already gives that directory.
pub fn cfgcmd_install_prefix(text: &str) -> Option<&str> {
    let body = text.trim().strip_prefix("cmd='")?;
    let body = &body[..body.rfind('\'')?];
    // cmake applies the LAST `-D` for a variable, so the last one decides.
    body.rsplit(';')
        .find_map(|arg| {
            let rest = arg.strip_prefix("-DCMAKE_INSTALL_PREFIX")?;
            let (ty, value) = rest.split_once('=')?;
            (ty.is_empty() || ty.starts_with(':')).then_some(value)
        })
        .filter(|v| v.starts_with('/') && !v.contains('<'))
}

pub(super) fn external_project_binary_dir(cmdline: &str, build_dir: &Path) -> Vec<PathBuf> {
    let toks = words_naming(cmdline, "cmake");
    // THE COMMAND MUST NAME CMAKE, and this is the whole guard rather than a
    // spelling detail. `-S` is ALSO gcc's compile-to-assembly flag and `-B` is
    // ALSO a gcc/linker search prefix, so a real compile such as
    // `gcc -S -Bstatic a.c -o a.s` carries both and a reader matching on the
    // flags ALONE declares `static` as an output tree. That shipped in
    // `34038d2` and was caught by a failing test, not by review: the test's
    // own negative control gave a `-B` with no `-S`, so it never exercised the
    // two flags together. A `-B` destination is a CMake argument; requiring
    // the program to be cmake is what makes the flag pair mean what this
    // reader assumes it means.
    let names_cmake = toks
        .iter()
        .any(|t| t.rsplit('/').next().is_some_and(|b| b.starts_with("cmake")));
    if !names_cmake {
        return Vec::new();
    }
    // `-B` TAKES ITS VALUE BOTH JOINED AND SEPARATED, and CMake emits the
    // SEPARATED form (`cmake -D... -GNinja -S <src> -B <bin>`). The protoc
    // reader paid for missing the separated spelling once already; read both
    // here rather than repeating it.
    let has_source = toks
        .iter()
        .any(|t| *t == "-S" || (t.starts_with("-S") && t.len() > 2));
    if !has_source {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (i, t) in toks.iter().enumerate() {
        let dest = if *t == "-B" {
            toks.get(i + 1).map(|v| v.trim_matches('"'))
        } else {
            t.strip_prefix("-B").filter(|v| !v.is_empty())
        };
        let Some(dest) = dest else { continue };
        let p = Path::new(dest);
        let rel = if p.is_absolute() {
            match relative_from(p, build_dir) {
                Some(r) => r,
                None => continue,
            }
        } else {
            p.to_path_buf()
        };
        // Outside the build tree, or this build dir itself, is not a tree to
        // carry: `-B .` names where the task already runs.
        if rel.components().next() == Some(std::path::Component::ParentDir)
            || rel.as_os_str().is_empty()
        {
            continue;
        }
        if !out.contains(&rel) {
            out.push(rel);
        }
    }
    out
}

/// The binary dir a later ExternalProject step builds into: the operand of
/// `cmake --build <dir>`. curl-impersonate 2.1.1's curl build step runs
/// `cmake --build deps/build/curl` and declares only its stamp, so the objects
/// and `src/curl-impersonate` stayed in the task's sandbox and the package's
/// installPhase found no binary (B, 2026-12-12); the install step that follows
/// started from the configure-time tree and rebuilt it. Declared, the tree
/// passes from configure to build to install as it does on one filesystem. A
/// relative operand resolves against a leading `cd`. Gated by the caller on an
/// ExternalProject step, like the `-B` reader.
pub(super) fn external_project_build_dir(cmdline: &str, build_dir: &Path) -> Vec<PathBuf> {
    let toks = words_naming(cmdline, "--build");
    let cwd = match toks.as_slice() {
        ["cd", d, "&&", ..] => cd_into(build_dir, Path::new(d.trim_matches('"'))),
        _ => build_dir.to_path_buf(),
    };
    let mut out = Vec::new();
    for (i, t) in toks.iter().enumerate() {
        let names_cmake = i > 0 && token_program(toks[i - 1]) == Some("cmake");
        if *t != "--build" || !names_cmake {
            continue;
        }
        // `cmake --build --preset <name>` names no directory.
        let Some(op) = toks
            .get(i + 1)
            .map(|v| v.trim_matches('"'))
            .filter(|v| !v.starts_with('-'))
        else {
            continue;
        };
        let Some(rel) = relative_from(&normalize_build_path_lexical(&cwd.join(op)), build_dir)
        else {
            continue;
        };
        if rel.components().next() == Some(std::path::Component::ParentDir)
            || rel.as_os_str().is_empty()
        {
            continue;
        }
        if !out.contains(&rel) {
            out.push(rel);
        }
    }
    out
}

/// A cmake command line that configures (`-S <dir>`).
pub(super) fn ep_configure_step(c: &str) -> bool {
    c.split_whitespace()
        .any(|t| t == "-S" || (t.starts_with("-S") && t.len() > 2))
}

/// A cmake command line that builds a configured binary dir.
pub(super) fn ep_build_step(c: &str) -> bool {
    c.split_whitespace().any(|t| t == "--build")
}

/// The SOURCE_DIR an ExternalProject configure step reads, taken from the
/// stamp sibling `<name>-source_dirinfo.txt` the way
/// `external_project_extract_dirs` takes the download tree from
/// `extract-<name>.cmake`. Only the `method=source_dir` shape is read: a
/// downloaded tree is written by its extract step and already rides it.
/// Gated on the stamp shape AND a cmake configure command, so a passing
/// non-configure step gains no input.
pub(super) fn ep_source_dir_trees<'a>(
    build_dir: &Path,
    cmdline: Option<&str>,
    outs: impl Iterator<Item = &'a str>,
) -> Vec<PathBuf> {
    let names: Vec<&str> = outs.collect();
    if !external_project_step(names.iter().copied()) {
        return Vec::new();
    }
    let Some(c) = cmdline else {
        return Vec::new();
    };
    let is_cmake =
        command_program(c).is_some_and(|p| Path::new(p).last_name().is_some_and(|n| n == "cmake"));
    // The configure step (`-S`) and every later step that drives the binary
    // dir (`cmake --build`): its ninja re-checks the configure inputs and
    // re-runs cmake against SOURCE_DIR when one is absent (qtwebengine's gn
    // build step: `The source directory ".../src/gn" does not exist`).
    if !is_cmake || !(ep_configure_step(c) || ep_build_step(c)) {
        return Vec::new();
    }
    let mut out = Vec::new();
    for name in &names {
        let p = Path::new(name);
        let (Some(stamp_dir), Some(file)) = (p.parent(), p.last_name().and_then(|f| f.to_str()))
        else {
            continue;
        };
        let Some(step) = stamp_dir
            .last_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_suffix("-stamp"))
        else {
            continue;
        };
        if !file.starts_with(&format!("{step}-")) {
            continue;
        }
        let info = build_dir
            .join(stamp_dir)
            .join(format!("{step}-source_dirinfo.txt"));
        let Ok(text) = file_text(&info) else {
            continue;
        };
        let mut method = String::new();
        let mut source_dir = String::new();
        for line in text.lines() {
            let line = line.trim();
            if let Some(v) = line.strip_prefix("method=") {
                method = v.trim().to_string();
            } else if let Some(v) = line.strip_prefix("source_dir=") {
                source_dir = v.trim().to_string();
            }
        }
        if method != "source_dir" || source_dir.is_empty() {
            continue;
        }
        let abs = PathBuf::from(&source_dir);
        if !abs.is_absolute() || !same_project_tree(build_dir, &abs) {
            continue;
        }
        let Some(rel) = relative_from(&abs, build_dir) else {
            continue;
        };
        if rel.is_absolute() || !build_dir.join(&rel).is_dir() {
            continue;
        }
        if !out.contains(&rel) {
            out.push(rel);
        }
    }
    out
}
