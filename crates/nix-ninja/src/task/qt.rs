//! What moc, rcc, shiboken, qrcAlias and AUTOGEN runs read and write.

use super::*;
use deps_infer::last_name::LastName;

/// The build-tree directories a breeze-icons `qrcAlias -o <qrc> <dir>...`
/// run lists into its qrc. The same command writes them first
/// (`generate-24px-versions.py <src> <build>/breeze/icons`,
/// `generate-symbolic-dark ... <build>/breeze/icons-dark`) and declares only
/// the qrc, so the generated icons the qrc names stayed in the producer's
/// sandbox (breeze-icons 6.30.0, KDE round). Declared as trees
/// they ride the qrc's co-outputs into the rcc passes. Source dirs (outside
/// the build dir) are not outputs and are skipped.
pub fn qrcalias_trees(cmdline: &str, build_dir: &Path) -> Vec<PathBuf> {
    let toks = words_naming(cmdline, "qrcAlias");
    let mut out = Vec::new();
    for (i, t) in toks.iter().enumerate() {
        if token_program(t) != Some("qrcAlias") {
            continue;
        }
        let mut it = toks[i + 1..].iter();
        while let Some(a) = it.next() {
            let a = a.trim_matches('"');
            match a {
                t if ends_command(t) => break,
                "-o" => {
                    it.next();
                }
                _ if a.starts_with('-') => {}
                _ => {
                    let p = Path::new(a);
                    let Some(rel) = (if p.is_absolute() {
                        relative_from(p, build_dir)
                    } else {
                        Some(p.to_path_buf())
                    }) else {
                        continue;
                    };
                    if rel
                        .components()
                        .next()
                        .is_some_and(|c| matches!(c, std::path::Component::Normal(_)))
                        && !out.contains(&rel)
                    {
                        out.push(rel);
                    }
                }
            }
        }
    }
    out
}

/// Where shiboken sits in a command's shell words, the one test both
/// shiboken readers use: split as the shell splits, so a quoted program
/// (`"/nix/store/...-shiboken6/bin/shiboken6"`) is found by both or neither.
pub(super) fn shiboken_program_at(args: &[String]) -> Option<usize> {
    args.iter().position(|a| {
        matches!(
            Path::new(a).last_name().and_then(|n| n.to_str()),
            Some("shiboken6" | "shiboken2")
        )
    })
}

pub fn shiboken_written_headers(cmdline: &str, outputs: &[PathBuf]) -> Vec<PathBuf> {
    let is_shiboken = cmdline
        .contains("shiboken")
        .then(|| command_words(cmdline).ok())
        .flatten()
        .and_then(|args| shiboken_program_at(&args))
        .is_some();
    if !is_shiboken {
        return Vec::new();
    }
    outputs
        .iter()
        .filter_map(|o| {
            let file = o.last_name()?.to_str()?;
            match file.strip_suffix("_module_wrapper.cpp") {
                Some(name) => Some(o.with_file_name(format!("{name}_python.h"))),
                None => Some(
                    o.with_file_name(format!("{}_wrapper.h", file.strip_suffix("_wrapper.cpp")?)),
                ),
            }
        })
        .collect()
}

/// `<dir>/CMakeFiles/<T>_autogen.dir` for an autogen edge whose outputs
/// sit under `<dir>/<T>_autogen`; None for any other edge.
pub(super) fn autogen_cache_dir(outputs: &[PathBuf]) -> Option<PathBuf> {
    let root = autogen_include_root(outputs)?;
    let t = root.last_name()?.to_string_lossy().into_owned();
    Some(root.parent()?.join("CMakeFiles").join(format!("{t}.dir")))
}

/// The two trees of an autogen edge whose directory the project has moved
/// (`AUTOGEN_BUILD_DIR`), so that no name shows them: the `BUILD_DIR` its plan
/// gives, and the plan's own directory, where moc's cache is. Empty where
/// `autogen_include_root` knows the edge, and for any other command.
///
/// DEFER(a project that sets AUTOGEN_BUILD_DIR to its build directory): a
/// directory that holds the plan is not taken for a tree, since everything
/// the build makes would belong to it.
pub fn autogen_moved_trees(declared: &[PathBuf], cmdline: &str, build_dir: &Path) -> Vec<PathBuf> {
    if !cmdline.contains("cmake_autogen") || autogen_include_root(declared).is_some() {
        return Vec::new();
    }
    let moved = || -> Option<Vec<PathBuf>> {
        let args = command_words(cmdline).ok()?;
        let plan = build_dir.join(cmake_autogen_info_arg(&args)?);
        let text = read_text(&plan).ok()?;
        let plan_keys = serde_json::from_str::<serde_json::Value>(&text).ok()?;
        let dir = Path::new(plan_keys.get("BUILD_DIR")?.as_str()?);
        let tree = normalize_build_path_lexical(dir.strip_prefix(build_dir).ok()?);
        let cache = plan.parent()?.strip_prefix(build_dir).ok()?;
        let inside = !tree.as_os_str().is_empty() && !tree.starts_with("..");
        (inside && !cache.starts_with(&tree)).then(|| vec![tree, cache.to_path_buf()])
    };
    moved().unwrap_or_default()
}

/// Whether CMake's autogen writes `path`, given below its build directory: the
/// include directory (one for each configuration), the directories it names
/// after a checksum, and its files. A project may keep other files beside them.
fn autogen_writes(path: &Path) -> bool {
    let Some(first) = path.iter().next().and_then(|f| f.to_str()) else {
        return false;
    };
    let checksum = first.len() == 10
        && first
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit());
    let named = [
        "include",
        "timestamp",
        "deps",
        "mocs_compilation",
        "moc_predefs",
        "autouic_",
    ];
    checksum || named.iter().any(|n| first.starts_with(n))
}

/// The inputs that an autogen edge with these declared outputs writes itself,
/// other than its plan: its products from an earlier pass. `moved` is
/// `autogen_moved_trees`. Empty for any edge that is not CMake's autogen.
pub fn autogen_own_products<'a>(
    declared: &[PathBuf],
    moved: &[PathBuf],
    plan: Option<&Path>,
    inputs: impl Iterator<Item = &'a PathBuf>,
) -> Vec<PathBuf> {
    let usual: Vec<PathBuf> = autogen_include_root(declared)
        .into_iter()
        .chain(autogen_cache_dir(declared))
        .collect();
    let (([tree, cache], _) | ([], [tree, cache])) = (&usual[..], moved) else {
        return Vec::new();
    };
    inputs
        .filter(|p| {
            // The command names its files from the directory it is in, `.`.
            let p = p.strip_prefix(".").unwrap_or(p);
            let written = p.strip_prefix(tree).is_ok_and(autogen_writes);
            written || (p.starts_with(cache) && p != cache)
        })
        .filter(|p| plan != Some(p.strip_prefix(".").unwrap_or(p)))
        .cloned()
        .collect()
}

/// The include walk a `moc @<params>` edge needs: a scan command carrying
/// the response file's `-I` and `-D` flags (each shell-quoted, since a `-D`
/// value may hold a quote), and the header-shaped files moc reads (the
/// headers it is handed and any `--include` file). `root_view` is the
/// response file with absolute in-tree paths rewritten root-relative.
/// `None` unless the program is moc and some header it is handed is
/// produced by another edge (`produced`); `--collect-json` reads JSON lists,
/// not headers, and is left alone.
///
/// kdsoap 2.2.0's `qt_wrap_cpp` edge runs moc over `wsdl_helloworld.h`,
/// which kdwsdl2cpp generates and which includes
/// `<KDSoapServer/KDSoapServerObjectInterface.h>` through a source-tree
/// `-I` named only in the parameters file. The edge has no depfile, so no
/// discovery ran, and the response-file scan skips flag tokens, so nothing
/// under the source tree was carried. moc skips an include it cannot open
/// and then fails `Undefined interface` at the header's `Q_INTERFACES`.
/// A moc edge over source headers only is left as it was.
pub fn moc_rsp_scan(
    cmdline: &str,
    root_view: &str,
    produced: impl Fn(&Path) -> bool,
) -> Option<(String, Vec<PathBuf>)> {
    if Path::new(command_program(cmdline)?).last_name()? != "moc" {
        return None;
    }
    let mut scan = String::from("moc");
    let mut seeds: Vec<PathBuf> = Vec::new();
    let mut toks = root_view.lines().map(str::trim).filter(|t| !t.is_empty());
    while let Some(t) = toks.next() {
        if t == "--collect-json" {
            return None;
        }
        if t.len() > 2 && (t.starts_with("-I") || t.starts_with("-D")) {
            scan.push(' ');
            scan.push_str(&shell_words::quote(t));
        } else if t == "--include" {
            seeds.extend(toks.next().map(PathBuf::from));
        } else if matches!(
            t,
            "-o" | "-b" | "-p" | "--dep-file-path" | "--dep-file-rule-name" | "--compiler-flavor"
        ) {
            toks.next();
        } else if !t.starts_with('-') {
            seeds.push(PathBuf::from(t));
        }
    }
    seeds.retain(|s| nix_ninja_task::derived_file::header_like(s));
    seeds.iter().any(|s| produced(s)).then_some((scan, seeds))
}

/// The include walk a shiboken binding edge needs, in `moc_rsp_scan`'s
/// shape: a scan command carrying every include root shiboken is given
/// (`--include-paths=` and `--system-include-paths=`, each a `:` list, and
/// `-I`) and the header-shaped files it parses. `root_view` is the command
/// with absolute in-tree paths rewritten root-relative. `None` unless the
/// program is shiboken and it is handed a header.
///
/// kcoreaddons 6.26's binding edge runs shiboken6 over `python/bindings.h`,
/// which includes the generated forwarding header `KAboutComponent`, which
/// includes the SOURCE header `kaboutdata.h` through a root named only in
/// `--include-paths`. No edge declares it and the build-dir blanket cannot
/// reach the source tree, so the task died `'kaboutdata.h' file not found`
/// (configuration B, nixpkgs defaults with Python bindings on).
pub fn shiboken_scan(root_view: &str) -> Option<(String, Vec<PathBuf>)> {
    if !root_view.contains("shiboken") {
        return None;
    }
    let args = command_words(root_view).ok()?;
    let at = shiboken_program_at(&args)?;
    let mut scan = String::from("shiboken");
    let mut seeds: Vec<PathBuf> = Vec::new();
    for a in &args[at + 1..] {
        let roots = a
            .strip_prefix("--include-paths=")
            .or_else(|| a.strip_prefix("--system-include-paths="))
            .or_else(|| a.strip_prefix("-I"));
        if let Some(v) = roots {
            for d in v.split(':').filter(|d| !d.is_empty()) {
                scan.push(' ');
                scan.push_str(&shell_words::quote(&format!("-I{d}")));
            }
        } else if !a.starts_with('-') && nix_ninja_task::derived_file::header_like(Path::new(a)) {
            seeds.push(PathBuf::from(a));
        }
    }
    (!seeds.is_empty()).then_some((scan, seeds))
}

/// The resolution map a moc walk reads: an Opaque input at its store copy,
/// a Built input at its own build path (declared, not yet written), and the
/// Built inputs among `seeds` returned apart for the caller to realise when
/// `realise` holds (local mode, not a query). A seed left unrealised reads
/// as absent and contributes nothing.
pub fn moc_virtual_paths(
    inputs: &[DerivedFile],
    seeds: &[PathBuf],
    store_dir: &StoreDir,
    realise: bool,
) -> (HashMap<PathBuf, PathBuf>, Vec<DerivedFile>) {
    let mut map: HashMap<PathBuf, PathBuf> = HashMap::default();
    let mut unbuilt: Vec<DerivedFile> = Vec::new();
    for df in inputs {
        match df.derived_path {
            SingleDerivedPath::Opaque(_) => {
                map.insert(df.build_path.clone(), df.absolute_path(store_dir));
            }
            SingleDerivedPath::Built { .. } if realise && seeds.contains(&df.build_path) => {
                unbuilt.push(df.clone());
            }
            SingleDerivedPath::Built { .. } => {
                map.insert(df.build_path.clone(), df.build_path.clone());
            }
        }
    }
    (map, unbuilt)
}

/// Runs the walk `moc_rsp_scan` planned, in the worker: realises the Built
/// seeds (local mode, not a query), keeps the seeds that resolve, and hands
/// them to the compile discovery with the scan command.
pub(super) fn moc_walk(
    rpc_client: &Arc<BuilderRpcClient>,
    task: &Task,
    scan: &str,
    seeds: &[PathBuf],
) -> Result<Discovered> {
    let realise = task.local_mode && !task.emit_only;
    rpc_client.send_held_back(super::uploads(&task.inputs))?;
    let (mut map, unbuilt) = moc_virtual_paths(&task.inputs, seeds, &task.store_dir, realise);
    if !unbuilt.is_empty() {
        map.extend(local::build_derived_files(
            rpc_client,
            &task.store_dir,
            &unbuilt,
        )?);
    }
    let seeds: Vec<PathBuf> = seeds
        .iter()
        .filter(|s| map.contains_key(*s) || s.is_file())
        .cloned()
        .collect();
    let (found, _) = discover_c_includes(
        rpc_client,
        &task.store_dir,
        &task.build_dir,
        scan,
        seeds.into(),
        Some(&map),
        None,
        None,
        &[],
        &EdgeView {
            label: "moc",
            may_realise: false,
            task_view: &|| None,
        },
    )?;
    Ok(found)
}

/// What a QML document imports: a dotted module name, or a directory still in
/// its quotes.
pub(super) fn qml_imports(text: &str) -> Vec<&str> {
    text.lines()
        .flat_map(|l| l.split(';'))
        .filter_map(|s| s.trim_start().strip_prefix("import"))
        .filter(|s| s.starts_with([' ', '\t', '"', '\'']))
        .filter_map(|s| s.split_whitespace().next())
        .collect()
}

/// The build-relative files of the project's own QML modules that a
/// `qmlcachegen` run reads: for each module reached from the sources' imports
/// and from its own `-i` qmldir, the `qmldir`, the type list that names, and
/// the documents it lists; and the documents its `--resource` files list. The
/// imports of each document are followed in turn, and so are the `depends` and
/// `import` lines of an imported module's `qmldir`. The tool does not follow
/// those of the `-i` qmldir, nor an `optional import` or `default import`.
///
/// No edge declares these, and the tool says nothing when one is absent: it
/// exits 0 with the functions that use its types left out of the compiled
/// code. plasma-workspace 6.8.4's clipboard applet kept 6,949 of its 35,749
/// bytes of code. The type lists are written by other edges, so a name is
/// returned whether or not the file exists. A `--resource` file that is not on
/// disk is read from the copy `made` finds; without one it is returned too.
pub fn qml_module_files(
    build_dir: &Path,
    cd_dir: &Path,
    args: &[String],
    made: &mut dyn FnMut(&Path) -> Result<Option<PathBuf>>,
) -> Result<Vec<PathBuf>> {
    let bare = |a: &String| a.trim_matches(['"', '\'']).to_string();
    let Some(at) = args.iter().position(|a| {
        Path::new(&bare(a))
            .last_name()
            .is_some_and(|n| n == "qmlcachegen" || n == "qmltc" || n == "qmllint")
    }) else {
        return Ok(Vec::new());
    };
    let place = |p: &str| {
        let p = if Path::new(p).is_absolute() {
            PathBuf::from(p)
        } else {
            build_dir.join(rebase_post_cd(cd_dir, p))
        };
        normalize_build_path_lexical(&p)
    };
    let is_document = |f: &str| [".qml", ".js", ".mjs"].iter().any(|e| f.ends_with(e));
    let (mut roots, mut todo, mut sources) = (Vec::new(), Vec::new(), Vec::new());
    let mut qrcs: Vec<PathBuf> = Vec::new();
    let import = |dir: PathBuf| (dir, true);
    let mut rest = args[at + 1..]
        .iter()
        .take_while(|a| !ends_command(a))
        .map(bare);
    while let Some(a) = rest.next() {
        match a.as_str() {
            "-I" => roots.extend(rest.next().map(|r| place(&r))),
            "-i" | "--qmldir" => todo.extend(
                rest.next()
                    .and_then(|q| Some((place(&q).parent()?.into(), false))),
            ),
            "--resource" => qrcs.extend(rest.next().map(|q| place(&q))),
            "-o" | "--resource-path" => drop(rest.next()),
            f if f.starts_with("-I") => roots.push(place(&f[2..])),
            f if !f.starts_with('-') && f.ends_with(".qml") => sources.push(place(f)),
            _ => {}
        }
    }
    // The first root holding the module wins, a store one included.
    let module_dir = |from: &Path, name: &str| -> Option<PathBuf> {
        let quoted = name.trim_matches(['"', '\'']);
        if quoted != name {
            return Some(normalize_build_path_lexical(&from.join(quoted)));
        }
        roots
            .iter()
            .map(|r: &PathBuf| r.join(name.replace('.', "/")))
            .find(|d| d.join("qmldir").is_file())
    };
    let imported = |doc: &Path| -> Vec<(PathBuf, bool)> {
        static NAMES: FileMemo<Vec<String>> = FileMemo::new();
        let names = NAMES.get(doc, |t| {
            qml_imports(&t).into_iter().map(str::to_string).collect()
        });
        let (Ok(names), Some(dir)) = (names, doc.parent()) else {
            return Vec::new();
        };
        names
            .iter()
            .filter_map(|m| module_dir(dir, m))
            .map(import)
            .collect()
    };
    // A document sees the others of its directory: the ones its resource
    // files list, or without any the directory itself.
    let mut found: Vec<PathBuf> = Vec::new();
    for qrc in &qrcs {
        let copy = match qrc.is_file() || !same_project_tree(build_dir, qrc) {
            true => None,
            false => made(qrc)?,
        };
        let (Ok(text), Some(dir)) = (file_text(copy.as_deref().unwrap_or(qrc)), qrc.parent())
        else {
            found.push(qrc.clone());
            continue;
        };
        found.extend(
            qrc_file_entries(&text)
                .iter()
                .filter(|f| is_document(f))
                .map(|f| normalize_build_path_lexical(&dir.join(f)))
                .filter(|f| same_project_tree(build_dir, f)),
        );
    }
    if qrcs.is_empty() {
        todo.extend(
            sources
                .iter()
                .filter_map(|s| Some(import(s.parent()?.into()))),
        );
    }
    todo.extend(sources.iter().chain(&found).flat_map(|s| imported(s)));
    let mut seen: rustc_hash::FxHashSet<(PathBuf, bool)> = Default::default();
    while let Some((dir, is_import)) = todo.pop() {
        if !same_project_tree(build_dir, &dir) || !seen.insert((dir.clone(), is_import)) {
            continue;
        }
        let qmldir = dir.join("qmldir");
        let Ok(text) = file_text(&qmldir) else {
            // A directory is a module of the documents in it.
            for doc in fs::read_dir(&dir).into_iter().flatten().flatten() {
                if is_document(&doc.file_name().to_string_lossy()) {
                    todo.extend(imported(&doc.path()));
                    found.push(doc.path());
                }
            }
            continue;
        };
        found.push(qmldir);
        for line in text.lines() {
            match line.split_whitespace().collect::<Vec<_>>().as_slice() {
                [c, ..] if c.starts_with('#') => {}
                ["typeinfo", f, ..] => found.push(normalize_build_path_lexical(&dir.join(f))),
                ["depends" | "import", m, ..] if is_import => {
                    todo.extend(module_dir(&dir, m).map(import))
                }
                [.., f] if is_document(f) => {
                    let doc = normalize_build_path_lexical(&dir.join(f));
                    if !same_project_tree(build_dir, &doc) {
                        continue;
                    }
                    todo.extend(imported(&doc));
                    found.push(doc);
                }
                _ => {}
            }
        }
    }
    found.sort();
    found.dedup();
    Ok(found
        .iter()
        .filter(|p| same_project_tree(build_dir, p))
        .filter_map(|p| relative_from(p, build_dir))
        .collect())
}

/// A QT `rcc` run names its `.qrc` files on the command line, and the files
/// they list are read by no other route (breeze-icons 6.30.0's
/// `icons/breeze-icons.qrc`, qttools 6.11.2's `.qt/rcc/*.qrc`, qtquick3d
/// 6.11.2's generated `.qrc`, a KDE build: every one died
/// `RCC: Error ... Cannot find file`). Same undeclared-read family as the
/// swig `%include` and protoc import readers; the trigger returns the `.qrc`
/// spellings the way the filelist trigger returns its file.
pub(super) fn rcc_invocation(args: &[String]) -> Option<Vec<String>> {
    let mut at_program = true;
    let mut found = false;
    let mut out = Vec::new();
    for (i, a) in args.iter().enumerate() {
        if i == 0 || ends_command(&args[i - 1]) {
            at_program = true;
        }
        if at_program {
            at_program = false;
            if Path::new(a).last_name().is_some_and(|n| {
                n.to_string_lossy().trim_matches(|c| c == '"' || c == '\'') == "rcc"
            }) {
                found = true;
            }
            continue;
        }
        let t = a.trim_matches(|c| c == '"' || c == '\'');
        if found && !t.starts_with('-') && t.ends_with(".qrc") {
            out.push(t.to_string());
        }
    }
    if found && !out.is_empty() {
        Some(out)
    } else {
        None
    }
}

/// The `<file>` entries of a `.qrc` document. The alias attribute, when
/// present, names the resource, never the file: the content is the path.
/// Scanned as text rather than parsed as XML: the witnessed documents are
/// flat single-line entries, and a scanner degrades to no entries where a
/// parser would abort the whole task.
pub(super) fn qrc_file_entries(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("<file") {
        let after_tag = &rest[start + "<file".len()..];
        let Some(gt) = after_tag.find('>') else {
            break;
        };
        let after_gt = &after_tag[gt + 1..];
        let Some(end) = after_gt.find("</file>") else {
            break;
        };
        let entry = after_gt[..end].trim();
        if !entry.is_empty() {
            out.push(entry.to_string());
        }
        rest = &after_gt[end + "</file>".len()..];
    }
    out
}

/// Resolve a `.qrc`'s entries the way `rcc` opens them: a relative entry
/// against the command's own directory (the `cd` its edge carries, the way
/// the glib-mkenums names resolve), an absolute one as given. Returns, per
/// qrc, the files to upload, the build-relative candidates for the
/// producer-index routing below (a generated member exists nowhere at scan
/// time), and the climb prefixes to create.
///
/// The prefixes are the whole fix for one member. qttools' generated qrc
/// spells its images `/build/.../src/designer/src/designer/../../../shared/
/// ...`: the kernel resolves each `..` against a directory that must exist,
/// and `src/designer/src/designer` is declared by nothing, so the open dies
/// ENOENT although the normalized target is materialized (measured
/// 2026-10-18 on the kept task sandbox: the un-normalized path resolves
/// false, the normalized one true). The clean leading prefixes of a
/// climbing entry ride `make_dirs`, whose task-side creation admits climbs
/// confined to the tree. Prefixes the normalized file path already carries
/// are skipped: placement creates those.
#[allow(clippy::type_complexity)]
pub(super) fn qrc_referenced_paths(
    build_dir: &Path,
    cmd_cwd: &Path,
    cd_dir: &Path,
    qrcs: &[String],
) -> Vec<(Vec<String>, Vec<PathBuf>, Vec<String>)> {
    let mut out = Vec::new();
    for q in qrcs {
        let qrc_abs = if Path::new(q).is_absolute() {
            PathBuf::from(q)
        } else {
            build_dir.join(rebase_post_cd(cd_dir, q))
        };
        let (qrc_abs, text) = match read_text(&qrc_abs) {
            Ok(text) => (qrc_abs, text),
            Err(_) => {
                // Normalized fallback: the join is lexical, so a qrc
                // spelled through a missing intermediate directory fails
                // the open although the normalized path exists (the
                // qttools climbs go through directories nothing declares).
                // Without this the reader and the candidate push below
                // both skip an existing qrc.
                let norm = normalize_build_path_lexical(&qrc_abs);
                if norm == qrc_abs {
                    continue;
                }
                match read_text(&norm) {
                    Ok(text) => (norm, text),
                    Err(_) => continue,
                }
            }
        };
        let (mut files, cands, dirs) = qrc_members(build_dir, cmd_cwd, &qrc_abs, &text);
        files.insert(0, qrc_abs.to_string_lossy().into_owned());
        files.sort();
        files.dedup();
        out.push((files, cands, dirs));
    }
    out
}

/// The members of one `.qrc` whose text is in hand, resolved the way `rcc`
/// opens them (see `qrc_referenced_paths`): the files to upload, the
/// build-relative candidates for the producer-index routing, and the climb
/// prefixes to create. `qrc_abs` is the qrc's BUILD-TREE path, which the
/// relative entries join onto, wherever the text was read from.
#[allow(clippy::type_complexity)]
pub(super) fn qrc_members(
    build_dir: &Path,
    cmd_cwd: &Path,
    qrc_abs: &Path,
    text: &str,
) -> (Vec<String>, Vec<PathBuf>, Vec<String>) {
    {
        let qrc_dir = qrc_abs.parent().unwrap_or(Path::new(""));
        let mut files: Vec<String> = Vec::new();
        let mut cands = Vec::new();
        let mut dirs = Vec::new();
        for e in qrc_file_entries(text) {
            let ep = Path::new(&e);
            // Both joins: rcc resolves a relative entry against the
            // command's directory, and the qrc's own directory is the
            // other spelling production has needed. `cmd_cwd` is always
            // absolute, so every candidate below is absolute too.
            let raws: Vec<PathBuf> = if ep.is_absolute() {
                vec![ep.to_path_buf()]
            } else {
                vec![qrc_dir.join(ep), cmd_cwd.join(ep)]
            };
            let mut placed = false;
            for raw in &raws {
                // Judged where the path lands: breeze-icons' qrcAlias writes
                // `../../../../../nix/store/<h>-index.theme`, lexically in the
                // tree and resolving into the store; uploaded, it took a
                // climbing build path that collided with the store input.
                if !same_project_tree(build_dir, &normalize_build_path_lexical(raw)) {
                    continue;
                }
                if raw.is_file() {
                    files.push(raw.to_string_lossy().into_owned());
                    placed = true;
                    push_climb_prefixes(build_dir, raw, &mut dirs);
                } else {
                    let norm = normalize_build_path_lexical(raw);
                    if norm != *raw && norm.is_file() {
                        files.push(norm.to_string_lossy().into_owned());
                        placed = true;
                        push_climb_prefixes(build_dir, raw, &mut dirs);
                    }
                }
            }
            if !placed {
                for rel in qrc_candidate_rels(build_dir, qrc_dir, cmd_cwd, &e) {
                    if !cands.contains(&rel) {
                        cands.push(rel);
                    }
                }
            }
        }
        (files, cands, dirs)
    }
}

/// A qrc the command names, as a build-relative candidate: the join is
/// lexical (a climbing entry never matches a graph node), so normalize
/// before relativizing, the same normalization the member candidates get.
/// An existing file is None (the reader above tries the raw spelling and
/// then the normalized one, so it already carried it); a spelling outside
/// the tree yields a climbing rel that matches no graph node, and the
/// routing loop's lookup is the filter. Pure so the spelling the
/// producer's edge outputs is testable without a Runner.
pub(super) fn qrc_file_candidate_rel(build_dir: &Path, cd_dir: &Path, q: &str) -> Option<PathBuf> {
    let joined = if Path::new(q).is_absolute() {
        PathBuf::from(q)
    } else {
        build_dir.join(rebase_post_cd(cd_dir, q))
    };
    let norm = normalize_build_path_lexical(&joined);
    if norm.is_file() {
        return None;
    }
    let rel = relative_from(&norm, build_dir)?;
    if rel.is_absolute() {
        return None;
    }
    Some(rel)
}

/// The edge's own outputs as normalized build-relative paths. A qrc
/// candidate naming one is the edge naming what it writes (`rcc -project
/// -o gen.qrc`): absent at scan time, so without this guard it would defer
/// on itself and abort on the cycle. The two qrc candidate sites and the grd
/// candidate site consult it.
pub(super) fn own_output_rels(
    build: &Build,
    files: &graph::GraphFiles,
    build_dir: &Path,
) -> Vec<PathBuf> {
    build
        .outs()
        .iter()
        .filter_map(|fid| {
            let abs = normalize_build_path_lexical(&build_dir.join(&files.by_id[*fid].name));
            relative_from(&abs, build_dir)
        })
        .collect()
}

/// The build-relative spellings under which one `.qrc` entry can name a
/// graph node: itself where absolute, the qrc-directory join and the
/// command-directory join where relative. Pure so the producer-index
/// routing the merge does is testable without a Runner: a spelling that
/// does not match the producing edge's output build path binds nothing.
pub(super) fn qrc_candidate_rels(
    build_dir: &Path,
    qrc_dir: &Path,
    cmd_cwd: &Path,
    entry: &str,
) -> Vec<PathBuf> {
    let ep = Path::new(entry);
    let raws: Vec<PathBuf> = if ep.is_absolute() {
        vec![ep.to_path_buf()]
    } else {
        vec![qrc_dir.join(ep), cmd_cwd.join(ep)]
    };
    let mut out = Vec::new();
    for raw in &raws {
        // Normalized before relativizing: a climbing entry
        // (`../icons/gen.dat`) joins lexically (`.qt/rcc/../icons/gen.dat`),
        // which never matches the producing edge's output spelling
        // (`icons/gen.dat`), so the candidate silently binds nothing. The
        // normalized join is the spelling the graph holds.
        let raw = normalize_build_path_lexical(raw);
        if same_project_tree(build_dir, &raw) {
            if let Some(rel) = relative_from(&raw, build_dir) {
                if !rel.is_absolute() && !out.contains(&rel) {
                    out.push(rel);
                }
            }
        }
    }
    out
}

/// The clean leading prefixes of a climbing path, build-relative, minus the
/// ones the normalized file's own placement already creates. qttools'
/// `.../src/designer/src/designer/../../../shared/.../back.png` yields
/// `../src/designer`, `../src/designer/src` and
/// `../src/designer/src/designer` (`../src` is the file's own parent and is
/// skipped).
pub(super) fn push_climb_prefixes(build_dir: &Path, raw: &Path, dirs: &mut Vec<String>) {
    if !raw
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return;
    }
    let norm = normalize_build_path_lexical(raw);
    let mut prefix = PathBuf::new();
    for c in raw.components() {
        if matches!(
            c,
            std::path::Component::ParentDir | std::path::Component::CurDir
        ) {
            break;
        }
        prefix.push(c);
        if prefix == norm || norm.starts_with(&prefix) {
            continue;
        }
        let rel = relative_from(&prefix, build_dir);
        if let Some(rel) = rel {
            if rel.is_absolute() {
                continue;
            }
            let s = rel.to_string_lossy().into_owned();
            if !s.is_empty() && !dirs.contains(&s) {
                dirs.push(s);
            }
        }
    }
}

/// The `AutogenInfo.json` a `cmake -E cmake_autogen` invocation is handed, as
/// spelled on the command line.
///
/// The plan is on the command line and its contents are the inputs: cmake's
/// autogen driver resolves every header it will include from the lists inside
/// this file, and no ninja edge declares them, because at configure time they
/// were reachable on a shared filesystem. Same family as the `-P` script, the
/// `g-ir-scanner --filelist` and the protoc imports: a file a command reads
/// whose own references nothing declares.
pub(super) fn cmake_autogen_info_arg(args: &[String]) -> Option<&str> {
    let i = args.iter().position(|a| a == "cmake_autogen")?;
    args.get(i + 1).map(String::as_str)
}

/// The source directories an `AutogenInfo.json` names, which is where its
/// headers live.
///
/// Measured on qtbase 6.11.2, and it blocks every Qt package and the
/// KDE stack behind them: the autogen task for `Core` carried 470 inputs and
/// none of them was under `src/3rdparty/`, so `cmake_autogen` died
/// `The header file "SRC:/src/3rdparty/forkfd/forkfd.h" does not exist` and all
/// 475 downstream `Core.dir` translation units failed with it. Of the 116
/// `MOC_INCLUDES` entries, four were absent from the task's tree: `forkfd`,
/// `tinycbor/src`, `kernel` and `mkspecs/linux-g++`.
///
/// The lists are directories rather than files, so the caller uploads them the
/// way it uploads a directory argument - `MOC_INCLUDES` names a directory and
/// cmake expands it to the headers inside. `CMAKE_LIST_FILES` is read too
/// because a `CMakeLists.txt` can be regenerated between the two passes.
pub fn cmake_autogen_referenced_dirs(text: &str) -> Vec<String> {
    const KEYS: [&str; 2] = ["MOC_INCLUDES", "CMAKE_LIST_FILES"];
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for key in KEYS {
        let Some(arr) = v.get(key).and_then(|a| a.as_array()) else {
            continue;
        };
        for e in arr {
            let Some(p) = e.as_str() else { continue };
            if p.starts_with('/') && !out.contains(&p.to_string()) {
                out.push(p.to_string());
            }
        }
    }
    out
}

/// The files an `AutogenInfo.json` lists in `HEADERS` and `SOURCES`, each
/// entry `[path, flags, ...]`. cmake_autogen checks every one exists before
/// it runs moc. Measured on qtbase 6.11.2 (KDE round, task
/// `cckhnws9`): `QTlsBackendCertOnlyPlugin` lists
/// `src/plugins/tls/shared/qasn1element_p.h`, a sibling of its own source
/// dir that no `MOC_INCLUDES` directory covers, and died `The header file
/// "SRC:/src/plugins/tls/shared/qasn1element_p.h" does not exist`.
pub fn cmake_autogen_referenced_files(text: &str) -> Vec<String> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for key in ["HEADERS", "SOURCES"] {
        let Some(arr) = v.get(key).and_then(|a| a.as_array()) else {
            continue;
        };
        for e in arr {
            let Some(p) = e.get(0).and_then(|p| p.as_str()) else {
                continue;
            };
            if p.starts_with('/') && !out.contains(&p.to_string()) {
                out.push(p.to_string());
            }
        }
    }
    out
}

/// Which of an autogen plan's include directories carry the include closure
/// (`autogen_reached_under`) instead of their own tree.
///
/// None, unless the plan names a build-dir directory over `DATA_DIR_CAP`. Such
/// a plan refused the edge outright before this existed, so its tasks were
/// never emitted and nothing banked keys on them; every other plan keeps the
/// whole-tree route unchanged. The gate is per emission, read from the tree the
/// driver sees then: a directory that grows past the cap between passes makes
/// the same edge refuse under the old route, so it also takes this one.
///
/// Then every directory over `DIR_UPLOAD_CAP`, source or build. moc exits 0 on
/// an include it cannot resolve and omits it from its dependency file, so a
/// missing header changes the generated code rather than failing the task: a
/// `#if BUILDFLAG(...)` reads differently without the buildflags header, and
/// `BUILDFLAG` itself is defined in Chromium's SOURCE tree
/// (`build/buildflag.h`). qtwebengine 6.140.0's WebEngineCore plan names both
/// the GN `gen` dir (65,226 files) and `src/3rdparty/chromium` (267,614
/// files, which the whole-tree route reduces to its python packages), and its
/// headers reach into both.
pub fn autogen_closure_dirs(
    plan_dirs: &[PathBuf],
    build_dir: &Path,
    exceeds: impl Fn(&Path, usize) -> bool,
) -> Vec<PathBuf> {
    let refused = plan_dirs
        .iter()
        .any(|d| d.starts_with(build_dir) && exceeds(d, DATA_DIR_CAP));
    if !refused {
        return Vec::new();
    }
    plan_dirs
        .iter()
        .filter(|d| exceeds(d, DIR_UPLOAD_CAP))
        .cloned()
        .collect()
}
