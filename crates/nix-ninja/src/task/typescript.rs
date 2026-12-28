//! What tsc, its generated tsconfig files and node build scripts read and write.

use super::*;
use deps_infer::last_name::LastName;

/// The tsconfig devtools' `generate_css_js_files.js` writes beside the
/// `.css.js` files it declares: `<targetGenDir>/<targetName>-tsconfig.json`
/// from its argv (`<ts> <debug> <target> <srcDir> <targetGenDir> <files>`).
/// No edge declares it, and a ts_library edge reads it through `--deps`
/// (TS6053, qtwebengine 6.11.2, task khfkv2p6).
pub fn css_js_tsconfig_writes_checked(cmdline: &str, build_dir: &Path) -> Result<Vec<PathBuf>> {
    let toks = words_naming(cmdline, "generate_css_js_files.js");
    let Some(at) = toks.iter().position(|t| {
        t.trim_matches(['"', '\''])
            .ends_with("generate_css_js_files.js")
    }) else {
        return Ok(Vec::new());
    };
    // argv is <ts> <debug> <target> <srcDir> <targetGenDir> <files>; the
    // debug flag pins the positions, so a shifted argv is refused rather
    // than read one place off.
    let debug_flag = toks.get(at + 2).map(|t| t.trim_matches('"'));
    let (Some(target), Some(gen_dir), Some("true" | "false")) =
        (toks.get(at + 3), toks.get(at + 5), debug_flag)
    else {
        return Err(anyhow!(
            "generate_css_js_files.js takes <ts> <debug> <target> <srcDir> <targetGenDir> <files>, and this edge's arguments do not have that shape, so the tsconfig it writes cannot be named"
        ));
    };
    let cwd = match toks.as_slice() {
        ["cd", d, "&&", ..] if d.starts_with('/') => PathBuf::from(d),
        ["cd", d, "&&", ..] => build_dir.join(d),
        _ => build_dir.to_path_buf(),
    };
    let file = normalize_build_path_lexical(
        &cwd.join(gen_dir.trim_matches('"'))
            .join(format!("{}-tsconfig.json", target.trim_matches('"'))),
    );
    Ok(relative_from(&file, build_dir)
        .filter(|rel| rel.is_relative() && !rel.starts_with(".."))
        .into_iter()
        .collect())
}

pub fn css_js_tsconfig_writes(cmdline: &str, build_dir: &Path) -> Vec<PathBuf> {
    css_js_tsconfig_writes_checked(cmdline, build_dir).unwrap_or_default()
}

/// For a devtools `copy-files.js <srcDir> <genDir> a,b` run, each copied
/// tsconfig's `files` entries, spelled in genDir: (tsconfig, file) pairs,
/// read from the SOURCE copy, which exists at resolve time.
pub fn copied_tsconfig_files(args: &[String], build_dir: &Path) -> Vec<(String, String)> {
    let Some(i) = args.iter().position(|a| a.ends_with("copy-files.js")) else {
        return Vec::new();
    };
    let (Some(src), Some(gen), Some(list)) = (args.get(i + 1), args.get(i + 2), args.get(i + 3))
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for name in list.split(',').filter(|n| n.ends_with("tsconfig.json")) {
        let Ok(body) = read_text(build_dir.join(src).join(name)) else {
            continue;
        };
        let Ok(json) = serde_json::from_str::<serde_json::Value>(&body) else {
            continue;
        };
        let tsconfig = Path::new(gen).join(name).to_string_lossy().into_owned();
        for f in json
            .get("files")
            .and_then(|f| f.as_array())
            .into_iter()
            .flatten()
            .filter_map(|f| f.as_str())
        {
            out.push((
                tsconfig.clone(),
                lexical_join(Path::new(gen), Path::new(f))
                    .to_string_lossy()
                    .into_owned(),
            ));
        }
    }
    out
}

/// The one file a devtools `generate-tsconfig.js` project compiles, as its
/// command spells it (relative to the build dir).
pub fn generate_tsconfig_file(args: &[String]) -> Option<String> {
    let i = args
        .iter()
        .position(|a| a.ends_with("generate-tsconfig.js"))?;
    args.get(i + 2).cloned()
}

/// The `.d.ts` a devtools `generate-tsconfig.js` project promises: its one
/// file `<stem>.ts` compiles to `<stem>.d.ts` beside the tsconfig, written
/// by a separate generate-declaration edge. A project referencing it reads
/// that file (TS6305 "has not been built from source", core/root, task
/// d82agz60), so it rides the tsconfig as a co-output.
pub fn generate_tsconfig_declaration(args: &[String]) -> Vec<String> {
    let Some(i) = args
        .iter()
        .position(|a| a.ends_with("generate-tsconfig.js"))
    else {
        return Vec::new();
    };
    let (Some(out), Some(src)) = (args.get(i + 1), args.get(i + 2)) else {
        return Vec::new();
    };
    let Some(stem) = Path::new(src)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
    else {
        return Vec::new();
    };
    let base = Path::new(out).parent().unwrap_or(Path::new(""));
    vec![base
        .join(format!("{stem}.d.ts"))
        .to_string_lossy()
        .into_owned()]
}

/// What a devtools ts project's outputs carry to their consumers, spelled
/// from the build dir: the tsconfigs it references, the declaration and
/// bundle its generate-tsconfig project promises, and generated files it
/// compiles. A project over a generated file (`locales.js`) carries that
/// file: a bundle reading the project's output imports it (rollup `Could not
/// load core/i18n/locales.js`, task 8cyhqd83). A source file is read through
/// its .d.ts and stays out. A copied tsconfig (copy-files.js, 23 edges)
/// lists generated files beside it: i18n's locales_js-tsconfig.json names
/// `locales.js`, which generate_locales_js writes.
pub fn tsconfig_project_carries(
    args: &[String],
    build_dir: &Path,
    is_produced: impl Fn(&str) -> bool,
) -> Vec<String> {
    ts_library_dep_tsconfigs(args)
        .into_iter()
        .chain(generate_tsconfig_references(args))
        .chain(generate_tsconfig_declaration(args))
        .chain(generate_tsconfig_bundle(args))
        .chain(generate_tsconfig_file(args).filter(|f| is_produced(f)))
        .chain(
            copied_tsconfig_files(args, build_dir)
                .into_iter()
                .map(|(_, f)| f),
        )
        .collect()
}

/// The bundle a devtools `generate-tsconfig.js` project stands for: its one
/// file `<stem>.ts` is a devtools_entrypoint, which rollup writes as
/// `<stem>.js` beside the tsconfig (253 of 253 such projects in qtwebengine
/// 6.11.2). A bundle importing the entrypoint reads that file, and no edge
/// declares it to the importer (rollup `Could not resolve
/// .../web-vitals/web-vitals.js`, task mhbrw58i; `Could not load
/// .../formatter_worker/FormatterActions.js`, task gwcqxq6c), so it rides
/// the tsconfig as a co-output.
pub fn generate_tsconfig_bundle(args: &[String]) -> Vec<String> {
    generate_tsconfig_declaration(args)
        .into_iter()
        .filter_map(|d| d.strip_suffix(".d.ts").map(|s| format!("{s}.js")))
        .collect()
}

/// The tsconfigs a devtools `generate-tsconfig.js` output references, by
/// the script's own rule: `<tsconfig> <file> <dep>...`, each dep `:foo`,
/// `../path:foo` or `../path` (target = last component), resolved to
/// `<path>/<target>-tsconfig.json` beside the written tsconfig.
pub fn generate_tsconfig_references(args: &[String]) -> Vec<String> {
    let Some(i) = args
        .iter()
        .position(|a| a.ends_with("generate-tsconfig.js"))
    else {
        return Vec::new();
    };
    let Some(out) = args.get(i + 1) else {
        return Vec::new();
    };
    let base = Path::new(out).parent().unwrap_or(Path::new(""));
    args.iter()
        .skip(i + 3)
        .map(|dep| {
            let (path_part, target) = match dep.split_once(':') {
                Some((p, t)) => (if p.is_empty() { "." } else { p }, t.to_string()),
                None => (
                    dep.as_str(),
                    Path::new(dep)
                        .last_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                ),
            };
            lexical_join(
                base,
                &Path::new(path_part).join(format!("{target}-tsconfig.json")),
            )
            .to_string_lossy()
            .into_owned()
        })
        .collect()
}

/// Each tsconfig an edge writes without declaring it, keyed by its build-dir
/// spelling, with that edge's declared outputs: devtools'
/// `css_files-tsconfig.json` from generate_css_js_files.js, the only such
/// write a tsconfig reference reaches in qtwebengine 6.11.2 (94 of 94).
pub fn undeclared_tsconfig_writers<'a>(
    builds: impl Iterator<Item = (&'a str, &'a [FileId])>,
    build_dir: &Path,
) -> HashMap<PathBuf, Vec<FileId>> {
    let mut writers: HashMap<PathBuf, Vec<FileId>> = HashMap::default();
    for (cmdline, outs) in builds {
        if !cmdline.contains("generate_css_js_files.js") {
            continue;
        }
        for w in css_js_tsconfig_writes(cmdline, build_dir) {
            writers.entry(w).or_default().extend(outs.iter().copied());
        }
    }
    writers
}

/// The graph nodes standing for a tsconfig a ts project references. A
/// declared tsconfig is its own node. One an edge writes without declaring
/// it has no node until that edge resolves, so the writer's declared
/// outputs stand in: they are the `.css.js` files the tsconfig lists, and
/// they carry the tsconfig as a co-output once it is registered. tsc
/// follows a referenced bundle's references transitively, and a consumer
/// two references away failed TS6053 (qtwebengine 6.11.2, tasks 4p9rsyz0,
/// yrj0vpvd).
pub fn tsconfig_reference_nodes(
    dep: &str,
    lookup: impl Fn(&str) -> Option<FileId>,
    undeclared_writers: &HashMap<PathBuf, Vec<FileId>>,
) -> Vec<FileId> {
    match lookup(dep) {
        Some(fid) => vec![fid],
        None => undeclared_writers
            .get(Path::new(dep))
            .cloned()
            .unwrap_or_default(),
    }
}

/// A `ts_library.py` run's `--deps` tsconfigs, spelled from the build dir:
/// each value is relative to the directory of `--tsconfig_output_location`.
pub fn ts_library_dep_tsconfigs(args: &[String]) -> Vec<String> {
    if !args.iter().any(|a| a.ends_with("ts_library.py")) {
        return Vec::new();
    }
    let Some(out) = args
        .iter()
        .position(|a| a == "--tsconfig_output_location")
        .and_then(|i| args.get(i + 1))
    else {
        return Vec::new();
    };
    let base = Path::new(out).parent().unwrap_or(Path::new(""));
    let mut deps = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a != "--deps" {
            continue;
        }
        for v in it.by_ref() {
            if v.starts_with("--") {
                break;
            }
            deps.push(
                lexical_join(base, Path::new(v))
                    .to_string_lossy()
                    .into_owned(),
            );
        }
    }
    deps
}

/// What tsc reads beside a `ts_library.py` edge's sources that no edge
/// declares: each relative import, resolved the way tsc resolves it (a
/// `.js` specifier to the `.ts`, then the `.d.ts`, then the `.js` itself),
/// followed through every file reached. devtools' code_highlighter failed
/// TS2792 on `../../../third_party/codemirror.next/codemirror.next.js`,
/// whose `.d.ts` sits in the source tree (qtwebengine 6.11.2, task
/// wcyrl24y). Sources come as `--sources` operands or a `--sources-list`
/// file. Spelled relative to the build dir.
pub fn ts_library_imports(build_dir: &Path, cd_dir: &Path, args: &[String]) -> Vec<String> {
    if !args.iter().any(|a| a.ends_with("ts_library.py")) {
        return Vec::new();
    }
    let at = |rel: &Path| build_dir.join(rel);
    let mut srcs: Vec<PathBuf> = args
        .iter()
        .filter(|a| !a.starts_with('-') && a.ends_with(".ts"))
        .map(|a| lexical_join(Path::new(""), &rebase_post_cd(cd_dir, a)))
        .collect();
    if let Some(list) = args
        .iter()
        .position(|a| a == "--sources-list")
        .and_then(|i| args.get(i + 1))
    {
        if let Ok(body) = read_text(at(&rebase_post_cd(cd_dir, list))) {
            srcs.extend(
                body.split_whitespace()
                    .filter(|t| t.ends_with(".ts"))
                    .map(|t| lexical_join(Path::new(""), &rebase_post_cd(cd_dir, t))),
            );
        }
    }
    static NAMED: FileMemo<Vec<String>> = FileMemo::new();
    static SPEC: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let spec = SPEC.get_or_init(|| {
        Regex::new(r#"(?:\bfrom\s*|\bimport\s*\(?\s*|require\(\s*)['"](\.{1,2}/[^'"\n]+)['"]"#)
            .unwrap()
    });
    let mut seen: Vec<PathBuf> = srcs.clone();
    let mut queue = srcs;
    let mut out = Vec::new();
    while let Some(f) = queue.pop() {
        if seen.len() > 5000 {
            break;
        }
        let Ok(named) = NAMED.get(at(&f), |t| {
            let found = spec.captures_iter(&t);
            found.map(|c| c[1].to_string()).collect()
        }) else {
            continue;
        };
        let dir = f.parent().unwrap_or(Path::new("")).to_path_buf();
        for sp in named.iter() {
            let base = lexical_join(&dir, Path::new(sp));
            // tsc's own order per extension: `.mjs` resolves to `.mts`, then
            // `.d.mts`, then the file, never `<stem>.d.ts`, which for acorn
            // is the UMD declaration that leaves `Acorn.*` as `any`
            // (Substitute.ts TS2833, task ajysiyqw); `.cjs` likewise.
            let spelled = base.to_string_lossy();
            let cands: Vec<PathBuf> = if let Some(s) = spelled.strip_suffix(".mjs") {
                vec![
                    format!("{s}.mts").into(),
                    format!("{s}.d.mts").into(),
                    base.clone(),
                ]
            } else if let Some(s) = spelled.strip_suffix(".cjs") {
                vec![
                    format!("{s}.cts").into(),
                    format!("{s}.d.cts").into(),
                    base.clone(),
                ]
            } else {
                let stem = spelled.strip_suffix(".js").unwrap_or(&spelled);
                vec![
                    format!("{stem}.ts").into(),
                    format!("{stem}.d.ts").into(),
                    base.clone(),
                ]
            };
            for cand in cands {
                if at(&cand).is_file() {
                    if !seen.contains(&cand) {
                        seen.push(cand.clone());
                        out.push(cand.to_string_lossy().into_owned());
                        queue.push(cand);
                    }
                    break;
                }
            }
        }
    }
    out
}

/// What a node script run through Chromium's `node.py` loads that no edge
/// declares: its relative requires and imports (followed file by file) and
/// the `node_modules` package each bare specifier resolves to by node's own
/// rule (the nearest `node_modules/<pkg>` walking up from the requiring
/// file), with every package's `package.json` dependencies resolved the
/// same way from the package. devtools' generate_devtools_json.js died
/// `Cannot find module 'uuid'` (qtwebengine 6.11.2, task h5n0i7d9).
/// Returns (files, package dirs): files spelled relative to the `cd` target,
/// as the `referenced` channel they feed expects, package dirs relative to
/// the build dir.
pub fn node_script_requires(
    build_dir: &Path,
    cd_dir: &Path,
    args: &[String],
) -> (Vec<String>, Vec<PathBuf>) {
    const BUILTINS: &[&str] = &[
        "assert",
        "buffer",
        "child_process",
        "crypto",
        "events",
        "fs",
        "http",
        "https",
        "module",
        "net",
        "os",
        "path",
        "perf_hooks",
        "process",
        "querystring",
        "readline",
        "stream",
        "string_decoder",
        "tty",
        "url",
        "util",
        "vm",
        "worker_threads",
        "zlib",
    ];
    let Some(i) = args
        .iter()
        .position(|a| a.ends_with("/node.py") || a == "node.py")
    else {
        return (Vec::new(), Vec::new());
    };
    // The program node runs is the first operand after node.py, whatever
    // its name (`node_modules/@rollup/wasm-node/dist/bin/rollup` has no
    // extension); every other script operand (`--config rollup.config.mjs`)
    // is a root too.
    let is_js = |a: &str| a.ends_with(".js") || a.ends_with(".mjs") || a.ends_with(".cjs");
    let mut roots: Vec<&String> = Vec::new();
    if let Some(prog) = args[i + 1..].iter().find(|a| !a.starts_with('-')) {
        roots.push(prog);
    }
    roots.extend(
        args[i + 1..]
            .iter()
            .filter(|a| !a.starts_with('-') && is_js(a)),
    );
    static NAMED: FileMemo<Vec<String>> = FileMemo::new();
    static SPEC: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let spec = SPEC.get_or_init(|| {
        Regex::new(r#"(?:require\(\s*|\bfrom\s*|\bimport\s*\(?\s*)['"]([^'"\n]+)['"]"#).unwrap()
    });
    let at = |rel: &Path| build_dir.join(rel);
    // Node's rule, on real parents: from the requiring file's directory up
    // to the filesystem root, the first `node_modules/<name>` wins.
    let resolve_pkg = |from: &Path, name: &str| resolve_node_pkg(build_dir, from, name);
    let mut files: Vec<PathBuf> = Vec::new();
    let mut pkgs: Vec<PathBuf> = Vec::new();
    let mut queue: Vec<PathBuf> = Vec::new();
    let mut seen: Vec<PathBuf> = Vec::new();
    let mut pkg_queue: Vec<PathBuf> = Vec::new();
    for r in roots {
        let f = lexical_join(Path::new(""), &rebase_post_cd(cd_dir, r));
        if !at(&f).is_file() || seen.contains(&f) {
            continue;
        }
        // A script inside node_modules runs inside its package: carry the
        // package (rollup's bin requires `../shared/rollup.js`).
        if let Some(rel) = computed_path_carry(&at(&f))
            .filter(|p| p.is_dir())
            .and_then(|p| relative_from(&p, build_dir))
        {
            if !pkgs.contains(&rel) {
                pkgs.push(rel.clone());
                pkg_queue.push(rel);
            }
        }
        seen.push(f.clone());
        queue.push(f);
    }
    while let Some(f) = queue.pop() {
        if seen.len() > 2000 {
            break;
        }
        let Ok(named) = NAMED.get(at(&f), |t| {
            let found = spec.captures_iter(&t);
            found.map(|c| c[1].to_string()).collect()
        }) else {
            continue;
        };
        let dir = f.parent().unwrap_or(Path::new("")).to_path_buf();
        for sp in named.iter() {
            if sp.starts_with("node:") || BUILTINS.contains(&sp.split('/').next().unwrap_or("")) {
                continue;
            }
            if sp.starts_with("./") || sp.starts_with("../") {
                let base = lexical_join(&dir, Path::new(sp));
                let hit = [
                    base.clone(),
                    base.with_extension("js"),
                    PathBuf::from(format!("{}.js", base.display())),
                    PathBuf::from(format!("{}.mjs", base.display())),
                    base.join("index.js"),
                ]
                .into_iter()
                .find(|c| at(c).is_file());
                if let Some(h) = hit {
                    if !seen.contains(&h) {
                        seen.push(h.clone());
                        files.push(h.clone());
                        queue.push(h);
                    }
                }
                continue;
            }
            if sp.starts_with('/') {
                continue;
            }
            let mut parts = sp.split('/');
            let name = match parts.next() {
                Some(scope) if scope.starts_with('@') => match parts.next() {
                    Some(n) => format!("{scope}/{n}"),
                    None => continue,
                },
                Some(n) => n.to_string(),
                None => continue,
            };
            if let Some(pkg) = resolve_pkg(&dir, &name) {
                if !pkgs.contains(&pkg) {
                    pkgs.push(pkg.clone());
                    pkg_queue.push(pkg);
                }
            }
        }
        // A package's own dependencies resolve from the package.
        node_package_dependencies(build_dir, &mut pkgs, std::mem::take(&mut pkg_queue));
    }
    // Files are walked build-relative, but the `referenced` channel rebases
    // each one under the `cd` target, so they leave spelled from it.
    let cd_root = lexical_join(build_dir, cd_dir);
    (
        files
            .iter()
            .filter_map(|f| relative_from(&lexical_join(build_dir, f), &cd_root))
            .map(|f| f.to_string_lossy().into_owned())
            .collect(),
        pkgs,
    )
}

/// Node's rule, on real parents: from the requiring directory from (build
/// relative) up to the filesystem root, the first `node_modules/<name>`
/// directory wins.
pub(super) fn resolve_node_pkg(build_dir: &Path, from: &Path, name: &str) -> Option<PathBuf> {
    let mut cur = Some(lexical_join(build_dir, from));
    while let Some(d) = cur {
        let cand = d.join("node_modules").join(name);
        if cand.is_dir() {
            return relative_from(&cand, build_dir);
        }
        cur = d.parent().map(Path::to_path_buf);
    }
    None
}

/// Adds to PKGS each package queue's packages depend on (`package.json`
/// `dependencies`, resolved from the depending package), transitively.
pub(super) fn node_package_dependencies(
    build_dir: &Path,
    pkgs: &mut Vec<PathBuf>,
    mut queue: Vec<PathBuf>,
) {
    while let Some(pkg) = queue.pop() {
        let Ok(body) = file_text(build_dir.join(pkg.join("package.json"))) else {
            continue;
        };
        let Ok(json) = serde_json::from_str::<serde_json::Value>(&body) else {
            continue;
        };
        let Some(deps) = json.get("dependencies").and_then(|d| d.as_object()) else {
            continue;
        };
        let mut names: Vec<&String> = deps.keys().collect();
        names.sort();
        for n in names {
            if let Some(dep) = resolve_node_pkg(build_dir, &pkg, n) {
                if !pkgs.contains(&dep) {
                    pkgs.push(dep.clone());
                    queue.push(dep);
                }
            }
        }
    }
}
