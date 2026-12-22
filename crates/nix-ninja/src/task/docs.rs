//! What rst, sphinx, XInclude, doxygen and gi-docgen runs read and write.

use super::*;

/// One `TAG = value` line of a Doxyfile: the first binding wins, quotes
/// stripped, `+=` folded the way `doxyfile_tag_values` folds it.
pub(super) fn doxyfile_tag_value(text: &str, tag: &str) -> Option<String> {
    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with('#') {
            continue;
        }
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        if name.trim_end_matches('+').trim() != tag {
            continue;
        }
        let v = value.trim().trim_matches('"').trim().to_string();
        if !v.is_empty() {
            return Some(v);
        }
    }
    None
}

/// The XML tree doxygen writes when an edge declares only two of its files.
/// wayland 1.25.0's `xml-Client-doc` declares `combine.xslt` and `index.xml`;
/// doxygen writes one XML file per documented struct beside them, and the
/// next edge's `xsltproc -o ClientAPI-combined.xml combine.xslt index.xml`
/// reads those through `document()`. Undeclared, they stayed in the task's
/// sandbox and the package built with its Client and Server API appendices
/// reduced to headers (B, 2026-12-10). The pair is doxygen's XML signature,
/// which no other generator writes together, so the directory holding both
/// is declared as a tree and rides their co-outputs; an edge declaring one of
/// them alone, or the pair at the build root or outside it, moves nothing.
pub(super) fn doxygen_xml_trees(declared: &[PathBuf]) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for index in declared
        .iter()
        .filter(|p| p.file_name() == Some("index.xml".as_ref()))
    {
        let Some(dir) = index.parent() else { continue };
        let inside = dir.is_relative()
            && !dir.as_os_str().is_empty()
            && !dir
                .components()
                .any(|c| c == std::path::Component::ParentDir);
        if inside && declared.contains(&dir.join("combine.xslt")) && !out.iter().any(|o| o == dir) {
            out.push(dir.to_path_buf());
        }
    }
    out
}

/// The HTML tree a `doxygen` stamp edge writes but declares only its stamp.
/// kdsoap-ws-discovery-client 0.4.0 (KDE round 2026-10-18): `doxygen_add_docs
/// (docs ... ALL USE_STAMP_FILE)` runs `cmake -E make_directory <out> &&
/// doxygen <Doxyfile> && cmake -E touch docs.stamp` with the source dir as
/// its working directory; the task runs rc=0, the stamp is stored, the html
/// tree is an undeclared write and stays in the sandbox, and install dies
/// `file INSTALL cannot find <build>/docs/html`. Same undeclared-side-product
/// family as the copy reader's openblas header and the stamp script's
/// freerdp man pages; the Doxyfile names the tree the way their scripts do.
///
/// GATED ON A STAMP OUTPUT AND A RESOLVABLE DOXYFILE, so an ordinary cmake
/// task moves nothing: `GENERATE_HTML=NO` and an unresolvable config refuse,
/// and a directory at or above the build root is refused with them. Only the
/// stamp shape is read; a `doxygen_add_docs` without `USE_STAMP_FILE` has no
/// declared output to ride and stays unwitnessed until a package carries it.
pub(super) fn doxygen_html_output(
    declared: &[PathBuf],
    cmdline: &str,
    build_dir: &Path,
) -> Option<PathBuf> {
    if declared.is_empty()
        || !declared
            .iter()
            .any(|o| o.extension().is_some_and(|e| e == "stamp"))
    {
        return None;
    }
    let (doxyfile, _) = doxygen_run(cmdline, build_dir)?;
    let text = std::fs::read_to_string(&doxyfile).ok()?;
    if text.is_empty() {
        return None;
    }
    if doxyfile_tag_value(&text, "GENERATE_HTML").is_some_and(|v| v == "NO") {
        return None;
    }
    let outdir = doxyfile_tag_value(&text, "OUTPUT_DIRECTORY")?;
    let outdir = PathBuf::from(outdir);
    // CMake absolutizes a relative OUTPUT_DIRECTORY against the target's
    // binary dir, which is the stamp's own directory.
    let abs = if outdir.is_absolute() {
        outdir
    } else {
        let stamp_dir = declared.iter().find_map(|o| {
            o.extension()
                .is_some_and(|e| e == "stamp")
                .then(|| o.parent())
                .flatten()
        })?;
        build_dir.join(stamp_dir).join(&outdir)
    };
    let html = doxyfile_tag_value(&text, "HTML_OUTPUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("html"));
    in_tree_output_dir(&abs.join(html), build_dir)
}

/// The man-page directory a `doxygen` run writes when its Doxyfile says
/// `GENERATE_MAN = YES`: `<OUTPUT_DIRECTORY>/<MAN_OUTPUT>/<MAN_SUBDIR>`,
/// with doxygen's defaults (`man`, and `man` plus `MAN_EXTENSION` without
/// its dot, `.3` by default, a leading `3` when the section is not numeric).
/// editorconfig-core-c 0.12's html edge declares `html/index.html` and runs
/// doxygen with section 3, and install died `file INSTALL cannot find
/// <build>/doc/man/man3`. None where the edge already declares an output in
/// that directory (its man1 and man5 edges declare their page and ignore
/// the rest), or for a directory outside the build tree.
pub(super) fn doxygen_man_output(
    declared: &[PathBuf],
    cmdline: &str,
    build_dir: &Path,
) -> Option<PathBuf> {
    if declared.is_empty() {
        return None;
    }
    let (doxyfile, cwd) = doxygen_run(cmdline, build_dir)?;
    let text = std::fs::read_to_string(&doxyfile).ok()?;
    if doxyfile_tag_value(&text, "GENERATE_MAN").is_none_or(|v| v != "YES") {
        return None;
    }
    let outdir =
        doxyfile_tag_value(&text, "OUTPUT_DIRECTORY").map_or_else(|| cwd.clone(), |o| cwd.join(o));
    let man = outdir.join(doxyfile_tag_value(&text, "MAN_OUTPUT").unwrap_or_else(|| "man".into()));
    let subdir = doxyfile_tag_value(&text, "MAN_SUBDIR").unwrap_or_else(|| {
        let ext = doxyfile_tag_value(&text, "MAN_EXTENSION").unwrap_or_else(|| ".3".into());
        let ext = ext.trim_start_matches('.');
        if ext.starts_with(|c: char| c.is_ascii_digit()) {
            format!("man{ext}")
        } else {
            format!("man3{ext}")
        }
    });
    let rel = in_tree_output_dir(&lexical_join(Path::new(""), &man.join(subdir)), build_dir)?;
    (!declared.iter().any(|o| o.starts_with(&rel))).then_some(rel)
}

/// The Doxyfile a command's `doxygen` run reads, and the directory it runs
/// in (the last `cd` before it, else the build dir); None when no `doxygen`
/// names a readable file.
pub(super) fn doxygen_run(cmdline: &str, build_dir: &Path) -> Option<(PathBuf, PathBuf)> {
    let mut base = build_dir.to_path_buf();
    let mut doxyfile: Option<(PathBuf, PathBuf)> = None;
    for seg in cmdline.split("&&") {
        let Ok(toks) = shell_words::split(seg) else {
            continue;
        };
        let mut toks = toks.iter().peekable();
        // meson's `custom_target(env: ...)` runs the tool behind `env` and
        // its assignments: pipewire 1.6.12's docs edge is
        // `env ... BUILD_DIR=<b>/doc '<list>' doxygen doc/Doxyfile`.
        let Some(first) = toks.find(|t| !is_env_word(t) && !is_shell_assignment(t)) else {
            continue;
        };
        if first == "cd" {
            if let Some(dir) = toks.next() {
                base = cd_into(&base, Path::new(dir.trim_matches('"')));
            }
            continue;
        }
        if Path::new(first).file_name().is_none_or(|n| n != "doxygen") {
            continue;
        }
        for t in toks {
            if ends_command(t) {
                break;
            }
            if t.starts_with('-') {
                continue;
            }
            let p = Path::new(t.trim_matches('"'));
            let abs = if p.is_absolute() {
                p.to_path_buf()
            } else {
                base.join(p)
            };
            if abs.is_file() {
                doxyfile = Some((abs, base.clone()));
            }
            break;
        }
    }
    doxyfile
}

/// The script named by `-P`, which is the one CMake will EXECUTE.
/// Every document an XInclude-processing command pulls in, to fixpoint.
///
/// `xsltproc --nonet --xinclude` is handed one document and reads the ones
/// its `xi:include` elements name. Nothing declares those: they are named
/// inside the document rather than on the command line, so a task sandbox
/// holds the document and none of its parts and the run dies on
/// `failed to load external entity "../doc/adg/pam_start.xml"`. linux-pam
/// pulls about twenty that way, and it owns fourteen of one round's
/// cascade failures - the login path, the privilege-escalation path and a
/// greeter's PAM stack.
///
/// STATICALLY REACHABLE, which is what makes a reader the right answer here
/// rather than a design change: `--xinclude` on the command line is an
/// announcement that the document pulls in others, and the hrefs sit inside
/// a document the command NAMES. Stronger than the `cmake -P` case, where
/// the script's worth had to be inferred.
///
/// An href is relative to the DOCUMENT THAT CARRIES IT, which is XML's base
/// URI rule and is why this walks from each document's own directory rather
/// than from one root. Transitive, because an included part may include
/// more; a part that cannot be resolved is dropped and the walk continues.
/// Fragment-only and absolute-URI hrefs are skipped - neither names a file
/// to upload.
pub(super) fn xinclude_closure(root: &Path, seeds: &[PathBuf], cap: usize) -> Vec<PathBuf> {
    // Marked at push, for the reason `tablegen_include_closure` records.
    let mut found: Vec<PathBuf> = Vec::new();
    let mut queue: Vec<PathBuf> = seeds.iter().map(|p| root.join(p)).collect();
    // Keyed by the lexically resolved path: a cycle spelled through a climb
    // (`../x/a.xml` from `x/b.xml`) is one file.
    let mut seen: HashSet<PathBuf> = queue.iter().map(|p| resolved_lexical(p)).collect();
    while let Some(path) = queue.pop() {
        if seen.len() > cap {
            break;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Some(dir) = path.parent() else { continue };
        for href in xinclude_hrefs(&text) {
            let cand = dir.join(&href);
            if !cand.is_file() {
                continue;
            }
            // One entry per file: see the same guard in
            // `tablegen_include_closure` for what a per-occurrence push
            // costs in the task's mount namespace.
            if seen.insert(resolved_lexical(&cand)) {
                queue.push(cand.clone());
                found.push(cand);
            }
        }
    }
    found
}

/// The `href` of every `xi:include` element in a document.
///
/// Deliberately not an XML parser. The element name is matched with its
/// namespace prefix or without one, and the first `href="..."` after it is
/// taken. A wrong answer costs an input nobody needed; the caller uploads
/// only what exists on disk.
pub(super) fn xinclude_hrefs(text: &str) -> Vec<String> {
    // ONE SCAN, IN DOCUMENT ORDER. Asking for `<xi:include` and falling
    // back to `<include` skips every plain spelling that PRECEDES a
    // prefixed one, because the fallback only fires when no prefixed tag
    // remains anywhere ahead. A mixed document then under-declares, which
    // is the failure this reader exists to fix.
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find("<include").or_else(|| rest.find("<xi:include")) {
        // Both spellings end in `include`, so anchoring on that and then
        // checking what precedes it finds them in one pass. `<includes>`
        // and `<includeme` are other elements: the name must END here.
        let (i, tag_start) = match rest[i..].starts_with("<include") {
            true => (i, i + "<include".len()),
            false => (i, i + "<xi:include".len()),
        };
        let after_name = rest[tag_start..].chars().next();
        let end = rest[i..].find('>').map(|e| i + e).unwrap_or(rest.len());
        if matches!(after_name, Some(c) if c.is_whitespace() || c == '/' || c == '>') {
            if let Some(href) = xinclude_href_of(&rest[i..end]) {
                out.push(href);
            }
        }
        rest = &rest[end.min(rest.len())..];
        if rest.is_empty() {
            break;
        }
        rest = &rest[1.min(rest.len())..];
    }
    out
}

/// The `href` of one `xi:include` tag, or None when it names nothing this
/// caller can upload.
///
/// Single quotes are accepted because XML permits them and a document using
/// them would otherwise be silently under-declared. A fragment, an absolute
/// URI and an absolute path are each refused HERE rather than left to the
/// caller's `is_file` check: the first two would join to a nonsense path
/// that happens not to exist, so relying on the caller makes the refusal
/// untestable, and an ABSOLUTE href joins to a real file and would be
/// uploaded.
pub(super) fn xinclude_href_of(tag: &str) -> Option<String> {
    let h = tag.find("href=")?;
    let after = &tag[h + 5..];
    let quote = after.chars().next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let inner = &after[1..];
    let end = inner.find(quote)?;
    let href = &inner[..end];
    let refused =
        href.is_empty() || href.starts_with('#') || href.contains("://") || href.starts_with('/');
    (!refused).then(|| href.to_string())
}

/// The documents an XInclude-processing command names, or None when the
/// command does not ask for XInclude processing at all.
///
/// KEYED ON `--xinclude`, which is the flag that makes the parts load.
/// Without it xsltproc reads the one document and the parts are not inputs,
/// so a broader key would upload files no run opens.
/// A reStructuredText document handed to a docutils writer (`rst2man`,
/// `rst2html`, rdma-core's `pandoc-prebuilt.py --rst`). Its `.. include::`
/// directives name files the edge does not declare: rdma-core's man pages
/// pull option fragments from `<build>/infiniband-diags/man/common/`, a
/// directory of configure-time links into the source tree, and a build
/// directory over the blanket's limit delivered none of them (configuration
/// B, 2026-09-04, `InputError: No such file or directory: ...opt_G.rst`).
pub(super) fn rst_invocation(args: &[String]) -> Option<Vec<PathBuf>> {
    if !args
        .iter()
        .any(|a| a.contains("rst2") || a.ends_with("pandoc-prebuilt.py"))
    {
        return None;
    }
    let docs: Vec<PathBuf> = args
        .iter()
        .filter(|a| !a.starts_with('-') && a.ends_with(".rst"))
        .map(PathBuf::from)
        .collect();
    (!docs.is_empty()).then_some(docs)
}

/// Every file an rst document reaches through `.. include::`, transitively,
/// each resolved against the including document's directory as docutils
/// does. Missing files are reported as paths too: the caller's existence
/// check decides, and a reader that silently drops them has no way to say
/// so. Capped so a cycle terminates.
pub(super) fn rst_include_closure(root: &Path, docs: &[PathBuf], cap: usize) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut queue: Vec<PathBuf> = docs
        .iter()
        .map(|d| {
            if d.is_absolute() {
                d.clone()
            } else {
                root.join(d)
            }
        })
        .collect();
    while let Some(doc) = queue.pop() {
        // Keyed by the lexically resolved path, as `xinclude_closure`'s.
        if out.len() >= cap || !seen.insert(resolved_lexical(&doc)) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&doc) else {
            continue;
        };
        let dir = doc.parent().unwrap_or(root);
        for line in text.lines() {
            let t = line.trim_start();
            let Some(rest) = t.strip_prefix(".. include::") else {
                continue;
            };
            let name = rest.trim();
            if name.is_empty() {
                continue;
            }
            let p = dir.join(name);
            out.push(p.clone());
            queue.push(p);
        }
    }
    out
}

/// A `sphinx-build` run's source dir and the directory holding its
/// `conf.py` (`-c`, else the source dir), as the command spells them.
///
/// ponytail: `python -m sphinx` is not recognised; add it when a package
/// runs sphinx that way.
pub(super) fn sphinx_invocation(args: &[String]) -> Option<(PathBuf, PathBuf)> {
    const VALUED: [&str; 16] = [
        "-b",
        "-d",
        "-j",
        "-D",
        "-A",
        "-t",
        "-w",
        "-M",
        "--builder",
        "--doctree-dir",
        "--jobs",
        "--define",
        "--html-define",
        "--tag",
        "--warning-file",
        "--conf-dir",
    ];
    let at = args
        .iter()
        .position(|a| a.rsplit('/').next() == Some("sphinx-build"))?;
    let (mut conf, mut src) = (None, None);
    let mut it = args[at + 1..].iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            t if ends_command(t) => break,
            "-c" => conf = it.next().map(PathBuf::from),
            v if VALUED.contains(&v) => {
                let val = it.next();
                if v == "--conf-dir" {
                    conf = val.map(PathBuf::from);
                }
            }
            v if v.starts_with('-') => {
                if let Some(d) = v.strip_prefix("--conf-dir=") {
                    conf = Some(PathBuf::from(d));
                }
            }
            v if src.is_none() => src = Some(PathBuf::from(v)),
            _ => {}
        }
    }
    let src = src?;
    Some((src.clone(), conf.unwrap_or(src)))
}

/// What a sphinx run reads past its source dir, as existing regular files:
///
/// - files `conf.py` names by a relative string literal, against its own
///   directory (qemu 11.1.2 reads `../VERSION` and parses it at load, so a
///   missing file fails every docs edge `invalid literal for int()`);
/// - files a directive names by path (`.. kernel-doc:: include/qom/object.h`,
///   `.. qapi-doc:: qapi/qapi-schema.json`, `.. hxtool-doc:: qemu-options.hx`),
///   against the document's directory, then the source dir and each
///   directory above it inside the project tree, which is where qemu's
///   extensions resolve them (`*_srctree` is `docdir/..`). The first regular
///   file wins; a leading `/` is the source dir, as sphinx reads it;
/// - a qapi schema's `'include'` pragmas, from each file found.
///
/// The source dir itself is not returned: the command line carries it.
/// MEASURED against an strace of qemu 11.1.2's manual build: 88 files
/// outside `docs/`, every non-python one of them returned here.
pub(super) fn sphinx_referenced_files(
    build_dir: &Path,
    root: &Path,
    src: &Path,
    conf: &Path,
    cap: usize,
) -> Vec<PathBuf> {
    let src = resolved_lexical(&root.join(src));
    let conf = resolved_lexical(&root.join(conf));
    if !same_project_tree(build_dir, &src) || !same_project_tree(build_dir, &conf) {
        return Vec::new();
    }
    // In the tree by its spelling AND by where it leads: the caller's
    // upload follows links, so an in-tree link to a host file must stop here.
    let regular = |p: &Path| -> Option<PathBuf> {
        let p = resolved_lexical(p);
        let lands_in_tree = std::fs::canonicalize(&p)
            .ok()
            .is_some_and(|c| same_project_tree(build_dir, &c));
        (same_project_tree(build_dir, &p) && lands_in_tree && p.is_file()).then_some(p)
    };
    let mut out: Vec<PathBuf> = Vec::new();
    let push = |p: PathBuf, out: &mut Vec<PathBuf>| {
        if out.len() < cap && !out.contains(&p) {
            out.push(p);
        }
    };
    let pathlike = |s: &str| {
        !s.is_empty() && !s.starts_with('-') && !s.contains("://") && s.contains(['/', '.'])
    };

    if let Ok(text) = std::fs::read_to_string(conf.join("conf.py")) {
        for lit in py_string_literals(&text) {
            if pathlike(lit) && !lit.contains(char::is_whitespace) {
                if let Some(p) = regular(&conf.join(lit)) {
                    push(p, &mut out);
                }
            }
        }
    }

    let bases: Vec<PathBuf> = src
        .ancestors()
        .take_while(|a| {
            same_project_tree(build_dir, a)
                && a.components()
                    .filter(|c| matches!(c, std::path::Component::Normal(_)))
                    .count()
                    >= 2
        })
        .map(Path::to_path_buf)
        .collect();
    let mut docs = Vec::new();
    let mut dirs = vec![src.clone()];
    let mut visited = 0usize;
    'walk: while let Some(d) = dirs.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            visited += 1;
            if visited > cap * 8 || docs.len() >= cap {
                break 'walk;
            }
            let p = e.path();
            match e.file_type() {
                Ok(t) if t.is_dir() => dirs.push(p),
                Ok(t) if t.is_file() && p.extension().is_some_and(|x| x == "rst" || x == "inc") => {
                    docs.push(p)
                }
                _ => {}
            }
        }
    }
    docs.sort();
    for doc in docs.iter().take(cap) {
        let Ok(text) = std::fs::read_to_string(doc) else {
            continue;
        };
        let here = doc.parent().unwrap_or(&src);
        for line in text.lines() {
            let Some((name, rest)) = line
                .trim_start()
                .strip_prefix(".. ")
                .and_then(|l| l.split_once("::"))
            else {
                continue;
            };
            if name.is_empty()
                || !name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == ':')
            {
                continue;
            }
            let arg = rest.split_whitespace().next().unwrap_or("");
            if !pathlike(arg) {
                continue;
            }
            let found = match arg.strip_prefix('/') {
                Some(r) => regular(&src.join(r)),
                None => std::iter::once(here)
                    .chain(bases.iter().map(PathBuf::as_path))
                    .find_map(|b| regular(&b.join(arg))),
            };
            if let Some(p) = found {
                push(p, &mut out);
            }
        }
    }

    let mut queue: Vec<PathBuf> = out
        .iter()
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .cloned()
        .collect();
    while let Some(schema) = queue.pop() {
        if out.len() >= cap {
            break;
        }
        let Ok(text) = std::fs::read_to_string(&schema) else {
            continue;
        };
        let dir = schema.parent().unwrap_or(&src);
        for line in text.lines() {
            let Some(i) = line.find("'include'") else {
                continue;
            };
            let Some(name) = py_string_literals(&line[i + "'include'".len()..]).next() else {
                continue;
            };
            if let Some(p) = regular(&dir.join(name)) {
                if out.len() < cap && !out.contains(&p) {
                    out.push(p.clone());
                    queue.push(p);
                }
            }
        }
    }
    out
}

/// The single- and double-quoted string literals of a python text, in
/// order, without their quotes. Escapes are skipped, not decoded.
pub(super) fn py_string_literals(text: &str) -> impl Iterator<Item = &str> {
    let b = text.as_bytes();
    let mut i = 0;
    std::iter::from_fn(move || {
        while i < b.len() {
            let q = b[i];
            if q == b'#' {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            i += 1;
            if q != b'\'' && q != b'"' {
                continue;
            }
            let start = i;
            while i < b.len() && b[i] != q && b[i] != b'\n' {
                if b[i] == b'\\' {
                    i += 1;
                }
                i += 1;
            }
            let end = i.min(b.len());
            i += 1;
            return Some(&text[start..end]);
        }
        None
    })
}

/// `gi-docgen generate` opens, besides the gir and the TOML it is handed,
/// every file the TOML's `[extra]` table names: `content_files`,
/// `content_images` and `urlmap_file`, each resolved against the
/// `--content-dir` list in order and against the cwd when none is given
/// (`utils.find_extra_content_file`). MEASURED 2026-10-17 on libgweather
/// 4.6.0 (task `zdrin8s7`): meson's edge declared the TOML and the two
/// markdown pages and the run died `Content file libgweather-logo.svg not
/// found in any content directory`. Keyed on the tool AND the `generate`
/// subcommand: `gi-docgen check` reads the gir alone.
pub(super) fn gi_docgen_invocation(args: &[String]) -> Option<(PathBuf, Vec<PathBuf>)> {
    let tool = args
        .iter()
        .position(|a| a.rsplit('/').next() == Some("gi-docgen"))?;
    if args.get(tool + 1).map(String::as_str) != Some("generate") {
        return None;
    }
    let mut config = None;
    let mut dirs = Vec::new();
    let mut it = args[tool + 2..].iter();
    while let Some(a) = it.next() {
        if let Some(v) = a.strip_prefix("--config=") {
            config = Some(PathBuf::from(v));
        } else if a == "--config" {
            config = it.next().map(PathBuf::from);
        } else if let Some(v) = a.strip_prefix("--content-dir=") {
            dirs.push(PathBuf::from(v));
        } else if a == "--content-dir" {
            if let Some(v) = it.next() {
                dirs.push(PathBuf::from(v));
            }
        }
    }
    config.map(|c| (c, dirs))
}

/// Every file a gi-docgen TOML names under `[extra]`, offered under every
/// content directory; the caller's existence check decides, exactly as the
/// tool's own first-match search does. Same family and discipline as
/// `gresource_referenced_files`.
pub(super) fn gi_docgen_referenced_files(
    root: &Path,
    config: &Path,
    dirs: &[PathBuf],
) -> Vec<PathBuf> {
    let cfg = if config.is_absolute() {
        config.to_path_buf()
    } else {
        root.join(config)
    };
    let Ok(text) = std::fs::read_to_string(&cfg) else {
        return Vec::new();
    };
    let bases: Vec<PathBuf> = if dirs.is_empty() {
        vec![root.to_path_buf()]
    } else {
        dirs.iter()
            .map(|d| {
                if d.is_absolute() {
                    d.clone()
                } else {
                    root.join(d)
                }
            })
            .collect()
    };
    let mut out = Vec::new();
    for name in gi_docgen_extra_names(&text) {
        for base in &bases {
            out.push(base.join(&name));
        }
    }
    out
}

/// The quoted strings of `content_files`, `content_images` and
/// `urlmap_file` in the `[extra]` table, in file order. `logo_url` under
/// `[library]` is a URL the template emits, never a file the tool opens.
///
/// ponytail: a section-scoped string extraction, not a TOML parser. The
/// three keys are a string or a string array in every gi-docgen manifest
/// (gi-docgen's `config.py` reads them with `.get`); a nested table under
/// `[extra]`, a literal `'...'` string or a `#` inside a quoted name would
/// need the `toml` crate.
pub(super) fn gi_docgen_extra_names(text: &str) -> Vec<String> {
    const KEYS: [&str; 3] = ["content_files", "content_images", "urlmap_file"];
    let quoted = |s: &str, out: &mut Vec<String>| {
        for (i, seg) in s.split('"').enumerate() {
            if i % 2 == 1 {
                out.push(seg.to_string());
            }
        }
    };
    let mut out = Vec::new();
    let mut in_extra = false;
    let mut array_open = false;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') && !array_open {
            in_extra = t == "[extra]";
            continue;
        }
        if !in_extra {
            continue;
        }
        if array_open {
            quoted(t, &mut out);
            array_open = !t.contains(']');
        } else if let Some((k, v)) = t.split_once('=') {
            if KEYS.contains(&k.trim()) {
                quoted(v, &mut out);
                array_open = v.contains('[') && !v.contains(']');
            }
        }
    }
    out
}

/// The Doxyfile a `doxygen` run reads: its first positional argument, or
/// `Doxyfile` in the cwd when none is given, with the positional arguments
/// after it. doxygen itself takes one, so the rest are a wrapper's, and a
/// wrapper that runs doxygen elsewhere names the directory among them:
/// libxkbcommon's `scripts/doxygen-wrapper <doxygen> <Doxyfile> <srcdir>`
/// does `cd <srcdir>`, where its `EXAMPLE_PATH = test` resolves. A run
/// carrying a flag (`-g`, `-u`, `-w`, `-x`, `-s`) writes or inspects a
/// config rather than generating from one and names no input.
pub(super) fn doxygen_invocation(args: &[String]) -> Option<(PathBuf, Vec<PathBuf>)> {
    let tool = args
        .iter()
        .position(|a| a.rsplit('/').next() == Some("doxygen"))?;
    let rest = &args[tool + 1..];
    let rest = rest
        .iter()
        .position(|a| ends_command(a))
        .map_or(rest, |k| &rest[..k]);
    if rest.iter().any(|a| a.starts_with('-')) {
        return None;
    }
    Some((
        PathBuf::from(rest.first().map_or("Doxyfile", String::as_str)),
        rest.iter().skip(1).map(PathBuf::from).collect(),
    ))
}

/// The config tags whose values name files or directories doxygen opens.
/// `TAGFILES` entries are `file=url` pairs; the file is the part before `=`.
pub(super) const DOXYFILE_PATH_TAGS: [&str; 15] = [
    "INPUT",
    "HTML_HEADER",
    "HTML_FOOTER",
    "HTML_STYLESHEET",
    "HTML_EXTRA_STYLESHEET",
    "HTML_EXTRA_FILES",
    "IMAGE_PATH",
    "EXAMPLE_PATH",
    "LAYOUT_FILE",
    "PROJECT_LOGO",
    "CITE_BIB_FILES",
    "USE_MDFILE_AS_MAINPAGE",
    "INCLUDE_PATH",
    "TAGFILES",
    "@INCLUDE",
];

/// Every path a Doxyfile names under `DOXYFILE_PATH_TAGS`, resolved against
/// `cwd`, the directory the doxygen command runs in. MEASURED on rapidjson
/// (consumer ledger 2026-09-26, task `1yyv38wq`): `HTML_HEADER =
/// ./doc/misc/header.html` with `cd /build/source && doxygen
/// <build>/doc/Doxyfile` resolved against the cwd and failed `header file
/// './doc/misc/header.html' does not exist` with 29 inputs and none under
/// `doc/misc`. The caller sorts files from directories and applies the
/// store and project-tree guards; a name that resolves to nothing is dropped
/// by the existence checks there.
///
/// A relative name is also resolved against each of `run_dirs` (a wrapper's
/// arguments after the Doxyfile, relative ones against `cwd`), and every
/// resolution that exists is returned; one that exists nowhere is returned
/// against `cwd`, for the caller's existence checks to drop.
///
/// ponytail: `=` and `+=` lines with `\` continuations and double-quoted
/// values; `$(ENV)` expansion and `@INCLUDE` transitivity are not followed
/// (the included file itself is carried). A Doxyfile that needs either
/// names the next arm.
pub(super) fn doxygen_referenced_paths(
    build_dir: &Path,
    cwd: &Path,
    doxyfile: &Path,
    run_dirs: &[PathBuf],
) -> Vec<PathBuf> {
    // The Doxyfile comes from the DISCOVERY argv, which `rewrite_cmdline`
    // has respelled build-root relative and stripped of a `cd` above the
    // build dir (`cd /build/source && doxygen /build/source/build/doc/Doxyfile`
    // reaches here as `doxygen doc/Doxyfile`), so the cwd alone names a file
    // that does not exist. The values inside it are not respelled and stay
    // relative to the cwd. Same two candidates as the glib-mkenums reader.
    let path = [cwd.join(doxyfile), build_dir.join(doxyfile)]
        .into_iter()
        .find(|p| p.is_file());
    let Some(text) = path.and_then(|p| std::fs::read_to_string(p).ok()) else {
        return Vec::new();
    };
    let mut bases = vec![cwd.to_path_buf()];
    for d in run_dirs.iter().map(|d| lexical_join(cwd, d)) {
        if d.is_dir() && !bases.contains(&d) {
            bases.push(d);
        }
    }
    let mut out = Vec::new();
    for value in doxyfile_tag_values(&text) {
        let name = value.split_once('=').map_or(value.as_str(), |(f, _)| f);
        let name = name.trim();
        if name.is_empty() {
            continue;
        }
        let p = Path::new(name);
        if p.is_absolute() {
            out.push(p.to_path_buf());
            continue;
        }
        let found: Vec<PathBuf> = bases
            .iter()
            .map(|b| b.join(p))
            .filter(|q| q.exists())
            .collect();
        if found.is_empty() {
            out.push(cwd.join(p));
        }
        out.extend(found);
    }
    out
}

/// The whitespace-separated values of every `DOXYFILE_PATH_TAGS` line, with
/// `\` continuations joined and double quotes stripped, in file order.
pub(super) fn doxyfile_tag_values(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut carry: Option<String> = None;
    for raw in text.lines() {
        let line = raw.trim();
        let (body, continued) = match line.strip_suffix('\\') {
            Some(b) => (b.trim_end(), true),
            None => (line, false),
        };
        let values = if let Some(acc) = carry.as_mut() {
            acc.push(' ');
            acc.push_str(body);
            if continued {
                continue;
            }
            carry.take()
        } else {
            if body.starts_with('#') {
                continue;
            }
            let Some((tag, value)) = body.split_once('=') else {
                continue;
            };
            let tag = tag.trim_end_matches('+').trim();
            if !DOXYFILE_PATH_TAGS.contains(&tag) {
                continue;
            }
            if continued {
                carry = Some(value.to_string());
                continue;
            }
            Some(value.to_string())
        };
        if let Some(v) = values {
            let mut in_quote = false;
            let mut cur = String::new();
            for ch in v.chars() {
                match ch {
                    '"' => in_quote = !in_quote,
                    c if c.is_whitespace() && !in_quote => {
                        if !cur.is_empty() {
                            out.push(std::mem::take(&mut cur));
                        }
                    }
                    c => cur.push(c),
                }
            }
            if !cur.is_empty() {
                out.push(cur);
            }
        }
    }
    out
}

pub(super) fn xinclude_invocation(args: &[String]) -> Option<Vec<PathBuf>> {
    if !args.iter().any(|a| a == "--xinclude") {
        return None;
    }
    let docs: Vec<PathBuf> = args
        .iter()
        .skip(1)
        .filter(|a| !a.starts_with('-') && a.ends_with(".xml"))
        .map(PathBuf::from)
        .collect();
    (!docs.is_empty()).then_some(docs)
}
