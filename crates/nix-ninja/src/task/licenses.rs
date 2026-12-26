//! What Chromium's licenses.py reads: its third-party directories and their README files.

use super::*;
use deps_infer::last_name::LastName;

/// The modelled `licenses.py credits` options: every one is accepted in `=`
/// and space forms, and anything else is refused. Shared by the trigger,
/// which must skip a value that could be mistaken for the `credits`
/// subcommand, and by the option check, which refuses what is not modelled.
pub(super) const LICENSES_VALUE_OPTS: [&str; 5] = [
    "--file-template",
    "--entry-template",
    "--reciprocal-template",
    "--target-os",
    "--depfile",
];

/// The script path of a Chromium `licenses.py credits` run with no
/// `--gn-target`. Other subcommands and the GN-driven form take a different
/// scan path and are left unrecognised. Options outside the modelled set are
/// not silently ignored: the resolver rejects them once it can name the hash.
///
/// `credits` is the SUBCOMMAND, the first positional after the options and
/// their values (argparse takes the first `command` choice positionally), not
/// any token anywhere: a `license_file` edge writing an output named
/// `credits` is a different walk.
pub(super) fn licenses_invocation(args: &[String]) -> Option<String> {
    let script = args
        .iter()
        .find(|a| a.ends_with("tools/licenses/licenses.py"))?;
    // The interpreter and the script spelling are not option parsing: the
    // subcommand is the first positional after them.
    let mut it = args
        .iter()
        .filter(|a| *a != &args[0] && !a.ends_with("tools/licenses/licenses.py"));
    while let Some(a) = it.next() {
        if LICENSES_VALUE_OPTS.iter().any(|o| a == o) {
            it.next();
        } else if a.starts_with("--") || a.contains('=') {
            continue;
        } else {
            return if a == "credits"
                && !args
                    .iter()
                    .any(|b| b == "--gn-target" || b.starts_with("--gn-target="))
            {
                Some(script.clone())
            } else {
                None
            };
        }
    }
    None
}

/// Options that change what `licenses.py credits` reads. Unmodelled ones
/// refuse the edge; accepting them silently would ship a short credits page.
pub(super) fn licenses_check_options(args: &[String]) -> Result<()> {
    // Template overrides are NOT modelled: changing either changes the
    // bytes the script writes. Every option that reaches this check except
    // the explicit Linux target-os arm is therefore refused.
    const KNOWN: [&str; 3] = ["--target-os=linux", "--enable-warnings", "--format=txt"];
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a.starts_with("--") {
            let (opt, value) = match a.split_once('=') {
                Some((o, v)) => (o, Some(v)),
                None if LICENSES_VALUE_OPTS.contains(&a.as_str()) => {
                    (a.as_str(), it.next().map(|v| v.as_str()))
                }
                None => (a.as_str(), None),
            };
            if LICENSES_VALUE_OPTS.contains(&opt) {
                // A modelled option still refuses an unknown value: only the
                // explicit Linux target-os arm is carried.
                if opt != "--depfile"
                    && !KNOWN.contains(&format!("{opt}={}", value.unwrap_or_default()).as_str())
                {
                    return Err(anyhow!(
                        "unmodelled licenses.py option {a}; refusing credits edge"
                    ));
                }
            } else if !KNOWN.contains(&a.as_str()) {
                return Err(anyhow!(
                    "unmodelled licenses.py option {a}; refusing credits edge"
                ));
            }
        }
    }
    Ok(())
}

/// The body sha256 (`licenses_py_hash`: past the `#!` line) of
/// `tools/licenses/licenses.py` in qtwebengine 6.11.2's Chromium. The same
/// for the tarball's copy and the patchShebangs copy a build runs. The
/// reader replicates this script's walk; a different script can read a
/// different set, so a drift is a loud refusal that names the new hash.
pub(super) const KNOWN_LICENSES_PY: [&str; 1] =
    ["fe3dcbef5407126f86e969e04ff55badc859295b07712610695d9727a4de2f97"];

/// The modules `licenses.py` imports beside the standard library, relative to
/// the Chromium root: `spdx_writer` from its own directory, then
/// `action_helpers` (and its `gn_helpers` import) from `build`, which the
/// script adds to `sys.path`. Listed beside the hash they were traced under:
/// a new import means a new script hash, and without these in the declared
/// set the sandbox run dies on `ModuleNotFoundError`.
pub(super) const LICENSES_PY_IMPORTS: [&str; 3] = [
    "tools/licenses/spdx_writer.py",
    "build/action_helpers.py",
    "build/gn_helpers.py",
];

pub(super) const LICENSES_METADATA_FILE_NAMES: [&str; 5] = [
    "README.chromium",
    "README.crashpad",
    "README.v8",
    "README.pdfium",
    "README.angle",
];

pub(super) const LICENSES_PRUNE_PATHS: [&str; 45] = [
    "third_party/adobe",
    "third_party/android_tools_internal",
    "third_party/widevine",
    "third_party/valgrind",
    "components/variations/test_data/cipd",
    "build/secondary",
    "third_party/bison",
    "third_party/chromite",
    "third_party/clang-format",
    "third_party/cygwin",
    "third_party/gnu_binutils",
    "third_party/gold",
    "third_party/gperf",
    "third_party/lighttpd",
    "third_party/llvm",
    "third_party/llvm-build",
    "third_party/mingw-w64",
    "third_party/nacl_sdk_binaries",
    "third_party/pefile",
    "third_party/perl",
    "third_party/psyco_win32",
    "third_party/pyelftools",
    "third_party/pylib",
    "third_party/pywebsocket",
    "third_party/syzygy",
    "third_party/amd",
    "third_party/clear_cache",
    "third_party/gnu",
    "third_party/googlemac",
    "third_party/pcre",
    "third_party/psutils",
    "third_party/sawbuck",
    "third_party/wix",
    "chrome/browser/resources/chromeos/quickoffice",
    "clank",
    "third_party/barhopper",
    "components/optimization_guide/internal/third_party",
    "third_party/devtools-frontend-internal",
    "third_party/directxsdk",
    "isolate_deps_dir",
    "tools/binary_size/libsupersize/testdata",
    "third_party/webrtc_overrides",
    "buildtools/third_party/libc++",
    "buildtools/third_party/libc++abi",
    "buildtools/third_party/libunwind",
];

pub(super) const LICENSES_PRUNE_DIRS: [&str; 3] = [".svn", ".git", "layout_tests"];

/// `_ContainsFiles` removes only these, not `layout_tests`.
pub(super) const LICENSES_VCS_METADATA_DIRS: [&str; 2] = [".svn", ".git"];

pub(super) const LICENSES_ADDITIONAL_PATHS: [&str; 12] = [
    "chrome/test/chromeos/autotest",
    "chrome/test/data",
    "native_client",
    "third_party/android_deps/autorolled",
    "third_party/boringssl/src/third_party/fiat",
    "third_party/devtools-frontend/src/front_end/third_party",
    "third_party/devtools-frontend-internal/front_end/third_party",
    "tools/page_cycler/acid3",
    "url/third_party/mozilla",
    "v8",
    "v8/strongtalk",
    "v8/fdlibm",
];

pub(super) const LICENSES_ADDITIONAL_PATHS_FILENAME: &str = "additional_readme_paths.json";

/// (directory, comma-separated License File values, or None when the entry
/// has no License File key). The other fields matter only to the script's
/// validation, which already passed upstream; the reader needs the paths.
pub(super) const LICENSES_SPECIAL_CASES: [(&str, Option<&str>); 22] = [
    ("native_client", Some("//native_client/LICENSE")),
    ("third_party/angle", None),
    ("third_party/cros_system_api", Some("//LICENSE.chromium_os")),
    ("third_party/ipcz", Some("//third_party/ipcz/LICENSE")),
    ("third_party/lss", Some("//third_party/lss/LICENSE")),
    (
        "third_party/openscreen/src/third_party/abseil",
        Some("//third_party/abseil-cpp/LICENSE"),
    ),
    (
        "third_party/openscreen/src/third_party/boringssl",
        Some("//third_party/boringssl/src/LICENSE"),
    ),
    (
        "third_party/openscreen/src/third_party/jsoncpp",
        Some("//third_party/jsoncpp/LICENSE"),
    ),
    (
        "third_party/openscreen/src/third_party/mozilla",
        Some("LICENSE.txt"),
    ),
    ("third_party/pdfium", None),
    ("third_party/ppapi", None),
    (
        "third_party/crashpad/crashpad/third_party/getopt",
        Some("//third_party/crashpad/crashpad/third_party/getopt/LICENSE"),
    ),
    (
        "third_party/crashpad/crashpad/third_party/xnu",
        Some("APPLE_LICENSE"),
    ),
    ("third_party/v8-i18n", None),
    (
        "third_party/blink",
        Some("//third_party/blink/LICENSE_FOR_ABOUT_CREDITS"),
    ),
    ("v8", None),
    ("v8/strongtalk", Some("//v8/LICENSE.strongtalk")),
    ("v8/fdlibm", Some("//v8/LICENSE.fdlibm")),
    (
        "third_party/swiftshader",
        Some("//third_party/swiftshader/LICENSE.txt"),
    ),
    (
        "third_party/swiftshader/third_party/SPIRV-Tools",
        Some("//third_party/swiftshader/third_party/SPIRV-Tools/LICENSE"),
    ),
    (
        "third_party/swiftshader/third_party/SPIRV-Headers",
        Some("//third_party/swiftshader/third_party/SPIRV-Headers/LICENSE"),
    ),
    (
        "third_party/dawn/third_party/khronos",
        Some("//third_party/dawn/third_party/khronos/LICENSE"),
    ),
];

/// The comma-separated `License File` values of one SPECIAL_CASES entry, or
/// the default `LICENSE` where the entry names none.
pub(super) fn licenses_special_file_list(files: Option<&str>) -> Vec<String> {
    let mut names: Vec<String> = files
        .unwrap_or("LICENSE")
        .split(',')
        .map(|s| s.trim().to_string())
        .collect();
    if names.is_empty() {
        names.push("LICENSE".to_string());
    }
    names
}

/// sha256 of the script's BODY: every byte after a leading `#!` line, or
/// the whole file when it has none. The drift guard names it on refusal.
/// Kept apart from the resolver so fixtures can bypass the guard with their
/// own script text.
///
/// THE INTERPRETER LINE IS NOT THE SCRIPT. nixpkgs' patchShebangs rewrites
/// line 1 to the build's python store path, so a whole-file hash keyed the
/// reader on the consumer's python env (`4ecf0783...` was the patched file,
/// not Chromium's `eafbddd2...`): any python bump refused the edge with
/// Chromium unchanged. The walk never reads line 1.
pub fn licenses_py_hash(path: &Path) -> Result<String> {
    let bytes = fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    let body = match bytes.strip_prefix(b"#!") {
        Some(rest) => rest
            .iter()
            .position(|&b| b == b'\n')
            .map_or(&[][..], |nl| &rest[nl + 1..]),
        None => &bytes[..],
    };
    Ok(format!("{:x}", Sha256::digest(body)))
}

pub(super) fn licenses_path_string(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

pub(super) fn licenses_abs(root: &Path, dir: &str, filename: &str) -> PathBuf {
    let rel = if filename.starts_with('/') {
        // Any leading slash is root-relative, the way AbsolutePath strips
        // every one before joining under the root.
        PathBuf::from(filename.trim_start_matches('/'))
    } else {
        Path::new(dir).join(filename)
    };
    // os.path.normpath semantics, the way `py_path_eval` normalizes: a `..`
    // that climbs past the start survives as a leading `..`, and AbsolutePath
    // joins that under the root and checks existence.
    lexical_join(root, &lexical_join(Path::new(""), &rel))
}

/// The first regular file in `_ContainsFiles` walk order, skipping VCS
/// metadata dirs the way licenses.py does. A kept directory with no README,
/// license or JSON carries this witness so its existence still decides
/// whether the SPECIAL_CASES entry contributes an entry.
pub(super) fn licenses_witness(dir: &Path) -> Option<PathBuf> {
    let mut pending = vec![dir.to_path_buf()];
    while let Some(d) = pending.pop() {
        let mut entries: Vec<_> = fs::read_dir(&d).ok()?.filter_map(Result::ok).collect();
        entries.sort_by_key(|e| e.file_name());
        let mut dirs = Vec::new();
        for e in entries {
            // os.walk without followlinks: an entry that is a directory
            // through a link is listed but not entered, and every other
            // entry, a link or a dangling one included, is a file.
            let Ok(ty) = e.file_type() else { continue };
            if e.path().is_dir() {
                let name = e.file_name();
                let name = name.to_string_lossy();
                if !ty.is_symlink() && !LICENSES_VCS_METADATA_DIRS.contains(&name.as_ref()) {
                    dirs.push(e.path());
                }
            } else {
                return Some(e.path());
            }
        }
        // os.walk is depth-first in directory order; push reversed so the
        // first sibling is visited first.
        pending.extend(dirs.into_iter().rev());
    }
    None
}

/// `_MaybeAddThirdPartyPath`: the walk keeps a directory only when it holds a
/// file, then follows `additional_readme_paths.json` recursively. Both the
/// walk and this function mutate a seen set, which makes a cycle terminate.
/// A pruned path returns before the witness is taken: the real walk never
/// descends into one, so nothing under it is declared.
pub(super) fn licenses_maybe_add_dir(
    root: &Path,
    dir: &str,
    seen: &mut HashSet<String>,
    declared: &mut Vec<PathBuf>,
) -> Result<()> {
    if seen.contains(dir) || LICENSES_PRUNE_PATHS.contains(&dir) {
        return Ok(());
    }
    seen.insert(dir.to_string());
    let full = root.join(dir);
    let Some(witness) = licenses_witness(&full) else {
        return Ok(());
    };
    declared.push(witness);
    // The metadata READMEs are read by ParseDir for every kept dir, whether
    // or not it carries an additional_readme_paths.json: the JSON only adds
    // more dirs. Reading them after the JSON early-return would drop the
    // README of every leaf dir (mitt, parsel, rxjs in production). A
    // SPECIAL_CASES dir is the exception: ParseDir returns its table entry
    // without opening a README, so parsing one here could refuse an edge
    // the script runs cleanly.
    let special = LICENSES_SPECIAL_CASES.iter().any(|(d, _)| *d == dir);
    for name in LICENSES_METADATA_FILE_NAMES {
        let readme = full.join(name);
        if !special && readme.is_file() {
            declared.push(readme.clone());
            licenses_parse_readme(dir, &readme, root, declared)?;
        }
    }
    let json_path = full.join(LICENSES_ADDITIONAL_PATHS_FILENAME);
    if !json_path.is_file() {
        return Ok(());
    }
    declared.push(json_path.clone());
    let text = read_text(&json_path).with_context(|| format!("reading {}", json_path.display()))?;
    let paths: Vec<String> =
        serde_json::from_str(&text).with_context(|| format!("parsing {}", json_path.display()))?;
    for p in paths {
        let sub = licenses_path_string(&lexical_join(Path::new(""), &Path::new(dir).join(&p)));
        licenses_maybe_add_dir(root, &sub, seen, declared)?;
    }
    Ok(())
}

pub(super) fn licenses_find_dirs(root: &Path, declared: &mut Vec<PathBuf>) -> Result<()> {
    let mut walked: HashSet<PathBuf> = HashSet::default();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        if !walked.insert(dir.clone()) {
            continue;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        let mut children: Vec<_> = entries.filter_map(Result::ok).collect();
        children.sort_by_key(|e| e.file_name());
        let base = licenses_path_string(dir.strip_prefix(root).unwrap_or(&dir));
        // The real walk stops at a pruned path, an `out`-prefixed tree, or
        // an ADDITIONAL_PATHS member: the members below an additional root
        // arrive only through its `additional_readme_paths.json`, handled
        // after this walk, never by descending into it.
        if LICENSES_PRUNE_PATHS.contains(&base.as_str())
            || base.starts_with("out")
            || LICENSES_ADDITIONAL_PATHS.contains(&base.as_str())
        {
            continue;
        }
        let is_third_party = dir.last_name().is_some_and(|n| n == "third_party");
        let mut dirs = Vec::new();
        for e in children {
            let Ok(ty) = e.file_type() else { continue };
            // os.walk without followlinks lists a `third_party` child that is
            // a symlink to a directory in `dirs` (so a kept one is offered)
            // but does not descend into it.
            if !ty.is_dir() && !e.path().is_dir() {
                continue;
            }
            let name = e.file_name();
            let name = name.to_string_lossy();
            if LICENSES_PRUNE_DIRS.contains(&name.as_ref()) {
                continue;
            }
            let sub = if base.is_empty() {
                name.into_owned()
            } else {
                format!("{base}/{name}")
            };
            if is_third_party || LICENSES_SPECIAL_CASES.iter().any(|(d, _)| *d == sub) {
                let mut claimed = HashSet::default();
                let mut added = Vec::new();
                licenses_maybe_add_dir(root, &sub, &mut claimed, &mut added)?;
                declared.extend(added);
                // Keep walking BELOW a kept third_party child: nested
                // `third_party` dirs below it are found by the same walk. A
                // child reached through a link is offered but not entered,
                // the way os.walk without followlinks lists it in `dirs`
                // without descending.
                if !ty.is_symlink() {
                    dirs.push(e.path());
                }
            } else if !LICENSES_PRUNE_PATHS.contains(&sub.as_str())
                && !LICENSES_ADDITIONAL_PATHS.contains(&sub.as_str())
                && !ty.is_symlink()
            {
                dirs.push(e.path());
            }
        }
        pending.extend(dirs.into_iter().rev());
    }
    for extra in LICENSES_ADDITIONAL_PATHS {
        if !root.join(extra).is_dir() {
            continue;
        }
        // A kept extra dir carries its files through `licenses_maybe_add_dir`
        // below; no separate witness is needed before it.
        let mut claimed = HashSet::default();
        let mut added = Vec::new();
        licenses_maybe_add_dir(root, extra, &mut claimed, &mut added)?;
        declared.extend(added);
    }
    Ok(())
}

/// `ParseMetadataFile` plus `ProcessMetadata`'s license-path resolution.
/// Fields the script does not recognize are ignored the same way. A DUPLICATE
/// field is an `InvalidMetadata` upstream, which only omits that dependency
/// with exit 0; refusing the edge instead is the safe choice, since a partial
/// declaration would otherwise be a silent short page.
///
/// A divider is exactly `^-{20} DEPENDENCY DIVIDER -{20}$`, the script's
/// PATTERN_DEPENDENCY_DIVIDER: twenty dashes each side, nothing more.
pub(super) const LICENSES_DIVIDER: &str =
    "-------------------- DEPENDENCY DIVIDER --------------------";

pub(super) fn licenses_parse_readme(
    dir: &str,
    path: &Path,
    root: &Path,
    declared: &mut Vec<PathBuf>,
) -> Result<()> {
    let text = read_text(path).with_context(|| format!("reading {}", path.display()))?;
    let known = [
        "name",
        "url",
        "license",
        "license file",
        "shipped",
        "shipped in chromium",
    ];
    let mut fields: HashMap<String, String> = HashMap::default();
    let mut finish = |fields: &mut HashMap<String, String>| -> Result<()> {
        if fields.is_empty() {
            return Ok(());
        }
        // `Shipped in Chromium` wins over `Shipped`, the way the script's
        // ALIAS_FIELDS overwrite the field: `metadata[field] = metadata[alias]`
        // unconditionally.
        if let Some(v) = fields.remove("shipped in chromium") {
            fields.insert("shipped".to_string(), v);
        }
        let files = fields.entry("license file".to_string()).or_default();
        if files.is_empty() {
            files.push_str("LICENSE");
        }
        let files: Vec<String> = files.split(',').map(|s| s.trim().to_string()).collect();
        let mut resolved = false;
        for f in &files {
            if f == "NOT_SHIPPED" {
                continue;
            }
            let abs = licenses_abs(root, dir, f);
            if abs.is_file() {
                if !declared.contains(&abs) {
                    declared.push(abs);
                }
                resolved = true;
            }
        }
        if !resolved {
            let abs = licenses_abs(root, dir, "COPYING");
            if abs.is_file() && !declared.contains(&abs) {
                declared.push(abs);
            }
        }
        fields.clear();
        Ok(())
    };
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if line == LICENSES_DIVIDER {
            finish(&mut fields)?;
            continue;
        }
        if let Some((key, value)) = line.split_once(": ") {
            let lower = key.to_ascii_lowercase();
            if known.contains(&lower.as_str()) && fields.insert(lower, value.to_string()).is_some()
            {
                return Err(anyhow!(
                    "duplicate field in {}: {} (licenses.py omits this dependency; refusing the edge is safer)",
                    path.display(),
                    key
                ));
            }
        }
    }
    finish(&mut fields)?;
    Ok(())
}

/// The Chromium source root is two levels above `tools/licenses`.
pub(super) fn script_path_source_root(cmd_cwd: &Path, script: &str) -> PathBuf {
    let script = Path::new(script);
    let absolute = if script.is_absolute() {
        script.to_path_buf()
    } else {
        lexical_join(cmd_cwd, script)
    };
    let licenses_dir = absolute.parent().unwrap_or(&absolute);
    lexical_join(licenses_dir, Path::new("../.."))
}

/// The declared set for the production `licenses.py credits` edge. Root and
/// cmd_cwd are absolute; the script can itself be spelled relatively to the
/// command's cwd.
///
/// Spellings are relative to the command's run directory (`build_dir` joined
/// with the edge's `cd`, like the swig and flatc readers emit): that is what
/// the post-`cd` cwd resolves, which is what `referenced_file_rel` rebases.
/// `build_dir` is the directory the edge runs in (the GN out dir in
/// production, which is also the command cwd). The read-only resolver takes
/// the source root and the script directly so its fixtures need no graph.
pub(super) fn licenses_resolve(
    root: &Path,
    cmd_cwd: &Path,
    build_dir: &Path,
    cd_dir: &Path,
    script: &str,
    args: &[String],
) -> Result<Vec<PathBuf>> {
    licenses_check_options(args)?;
    let script_path = if Path::new(script).is_absolute() {
        PathBuf::from(script)
    } else {
        lexical_join(cmd_cwd, Path::new(script))
    };
    let hash = licenses_py_hash(&script_path)?;
    if !KNOWN_LICENSES_PY.contains(&hash.as_str()) {
        return Err(anyhow!(
            "unknown licenses.py sha256 {hash}; refusing credits edge"
        ));
    }
    let mut declared = Vec::new();
    licenses_resolved_paths(root, &mut declared)?;
    Ok(licenses_emit_spellings(&declared, build_dir, cd_dir))
}

/// Spellings relative to the command's run directory, extracted so the
/// wiring test drives the same code the resolver does rather than a copy.
pub(super) fn licenses_emit_spellings(
    declared: &[PathBuf],
    build_dir: &Path,
    cd_dir: &Path,
) -> Vec<PathBuf> {
    let run_dir = lexical_join(build_dir, cd_dir);
    let mut out = Vec::new();
    for p in declared {
        // Every declared path is absolute under the root. Relativize against
        // the run directory the way the swig and flatc readers do; the wiring
        // rebases the rest onto the command's directory.
        let Some(rel) = relative_from(p, &run_dir) else {
            continue;
        };
        if !out.contains(&rel) {
            out.push(rel);
        }
    }
    out
}

/// The declared set as ABSOLUTE paths under the Chromium root. No layout
/// string lives here: the single caller relativizes each one against the
/// build dir with `relative_from`, the helper the other readers use, so the
/// spelling is right for whatever build dir the edge ran under. Separate
/// from `licenses_resolve` so a synthetic root can exercise the walk
/// without the sha256 drift guard.
pub fn licenses_resolved_paths(root: &Path, declared: &mut Vec<PathBuf>) -> Result<()> {
    let license = root.join("LICENSE");
    if !license.is_file() {
        return Err(anyhow!("no root LICENSE at {}", license.display()));
    }
    declared.push(license);
    // The hashed script and the modules it imports: without them the
    // sandbox run dies on ModuleNotFoundError, and a new import changes the
    // script hash, so the drift guard re-pins this list with it.
    for m in ["tools/licenses/licenses.py"]
        .into_iter()
        .chain(LICENSES_PY_IMPORTS)
    {
        let p = root.join(m);
        if !p.is_file() {
            return Err(anyhow!("no licenses.py import at {}", p.display()));
        }
        declared.push(p);
    }
    for t in [
        "components/webui/about/resources/about_credits.tmpl",
        "components/webui/about/resources/about_credits_entry.tmpl",
        "components/webui/about/resources/about_credits_reciprocal.tmpl",
    ] {
        let p = root.join(t);
        if !p.is_file() {
            return Err(anyhow!("no credits template at {}", p.display()));
        }
        declared.push(p);
    }
    licenses_find_dirs(root, declared)?;
    // Single pass over the kept set: outside licenses and witnesses for the
    // SPECIAL_CASES dirs the walk never reaches. READMEs and their licenses
    // arrived during the walk itself, in `licenses_maybe_add_dir`; every kept
    // dir already carries at least its witness, which is what keeps it
    // visible to the script's `_ContainsFiles`.
    for (special, files) in LICENSES_SPECIAL_CASES {
        let mut resolved = false;
        for f in licenses_special_file_list(files) {
            let target = licenses_abs(root, special, &f);
            if target.is_file() {
                resolved = true;
                if !declared.contains(&target) {
                    declared.push(target);
                }
            }
        }
        // The script's COPYING fallback applies to a special case too
        // (`process_license_files` runs for every dependency).
        if !resolved {
            let copying = licenses_abs(root, special, "COPYING");
            if copying.is_file() && !declared.contains(&copying) {
                declared.push(copying);
            }
        }
        if let Some(w) = licenses_witness(&root.join(special)) {
            if !declared.contains(&w) {
                declared.push(w);
            }
        }
    }
    Ok(())
}
