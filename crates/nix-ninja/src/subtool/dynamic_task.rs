use crate::derived::{DerivedFile, InputLines};
use anyhow::{anyhow, Context, Result};
use harmonia_store_derivation::derivation::Derivation;
use harmonia_store_derivation::derived_path::{OutputName, SingleDerivedPath};
use harmonia_store_path::{StoreDir, StorePath};
use nix_builder_rpc_client::BuilderRpcClient;
use nix_ninja_task::derived_file::{header_like, split_encoded_list};
use rustc_hash::FxHashMap as HashMap;
use std::collections::hash_map::Entry;
use std::sync::Arc;
use std::{
    env, fs,
    path::{Path, PathBuf},
};

use crate::task::{discover_c_includes, new_opaque_files, tree_reached_headers};

pub fn run(store_dir: &StoreDir, targets: Vec<String>) -> Result<()> {
    let input_drv = targets
        .first()
        .ok_or_else(|| anyhow!("Expected derivation path as argument"))?;

    let drv_json = fs::read_to_string(input_drv)?;
    let mut drv: Derivation = serde_json::from_str(&drv_json)?;
    println!("nix-ninja-dynamic-task: Processing derivation {}", drv.name);

    // RETAINS NOTHING: this process exits through `run` without touching
    // `clone_drv`, which is the map's only reader, so every ATerm it kept
    // here would live until exit with nothing to serve. It is still
    // `in_drv`-derived, which on the consumer's route means one retained
    // ATerm per task on a 24,410-task package.
    let rpc_client = Arc::new(BuilderRpcClient::connect_from_env_retaining(None, false)?);

    // Stage 1: Prepare build environment
    let (build_dir, built_paths) = prepare_build_environment(store_dir)?;
    let mut lines = InputLines::of(&drv, store_dir)?;

    // Stage 2: Discover dynamic dependencies
    let discovered = discover_dynamic_dependencies(
        &rpc_client,
        store_dir,
        &build_dir,
        &drv,
        &lines,
        &built_paths.into(),
        None,
        &[],
        &|| None,
    )?
    .0;

    // A `..` spelling discovered HERE has to reach the final derivation:
    // this subtool emits the derivation, it does not run the command, so
    // creating the directory in this sandbox would help nobody.
    crate::task::declare_dotdot_dirs(&mut drv, &build_dir, &discovered.dotdot_dirs);

    // Stage 3: Update derivation with discovered dependencies
    let new_deps = update_derivation_with_discoveries(
        &mut drv,
        &mut lines,
        discovered.deps,
        discovered.store_paths,
    );
    lines.write_to(&mut drv);

    // Print discovery results
    if !new_deps.is_empty() {
        for dep in &new_deps {
            println!(
                "nix-ninja-dynamic-task: Discovered dependency: {}",
                dep.derived_path.root_path()
            );
        }
    } else {
        println!("nix-ninja-dynamic-task: No new dependencies discovered");
    }

    let drv_path = rpc_client.add_drv_to_store(store_dir, drv)?;

    rpc_client.submit_output(
        &SingleDerivedPath::Opaque(drv_path.clone()),
        &OutputName::default(),
    )?;

    println!("nix-ninja-dynamic-task: Added derivation to store: {drv_path}");
    Ok(())
}

/// Stage 1: Prepare build environment by setting up directories, copying source,
/// and building derived files
fn prepare_build_environment(store_dir: &StoreDir) -> Result<(PathBuf, HashMap<PathBuf, PathBuf>)> {
    // Set up build directory using NIX_BUILD_TOP
    let build_top =
        env::var("NIX_BUILD_TOP").map_err(|_| anyhow!("Expected $NIX_BUILD_TOP to be set"))?;
    let source_dir = PathBuf::from(build_top).join("source");
    let build_dir = source_dir.join("build");
    fs::create_dir_all(&build_dir)?;
    env::set_current_dir(&build_dir)?;

    // Copy $src into source_dir so we can discover dependencies from $src.
    let src = env::var("src").map_err(|_| anyhow!("Expected $src to be set"))?;
    copy_dir_all(PathBuf::from(&src), &source_dir)
        .with_context(|| format!("copying $src {src} to {}", source_dir.display()))?;

    // Get NIX_NINJA_INPUTS from process environment, these are the built
    // inputs to a derivation that may have discovered inputs and should be
    // scanned.
    // Inline, or via nix's passAsFile (NIX_NINJA_INPUTSPath) when the
    // encoded set is too large for an env var - see build_task_derivation.
    let inputs = match env::var("NIX_NINJA_INPUTS") {
        Ok(v) => v,
        Err(_) => match env::var("NIX_NINJA_INPUTSPath") {
            Ok(p) => std::fs::read_to_string(&p)
                .map_err(|e| anyhow!("reading NIX_NINJA_INPUTSPath={p}: {e}"))?,
            Err(_) => {
                return Err(anyhow!(
                    "neither NIX_NINJA_INPUTS nor NIX_NINJA_INPUTSPath in process environment"
                ))
            }
        },
    };

    // Get built inputs for dynamic dependency discovery
    let derived_files: Vec<DerivedFile> = split_encoded_list(&inputs)
        .filter_map(|encoded| DerivedFile::from_encoded(store_dir, encoded).ok())
        .collect();

    // In derivation mode, built files are already available as store paths
    // Create the virtual paths mapping from the derived files
    let built_paths: HashMap<PathBuf, PathBuf> = derived_files
        .iter()
        .map(|df| (df.build_path.clone(), df.absolute_path(store_dir)))
        .collect();

    Ok((build_dir, built_paths))
}

/// The files the include scan is SEEDED with, drawn from a task's built
/// inputs.
///
/// A DIRECTORY-SHAPED BUILT INPUT IS NOT A TRANSLATION UNIT, AND SEEDING ONE
/// FAILS THE WHOLE TASK. An edge may declare a directory as its output -
/// `ninja-build-include-kernel-abi`, whose interior `include/kernel-abi` is a
/// directory - and every built input is seeded for the scan AND handed to it
/// as the virtual map. That PAIRING is what defeats the directory guard:
/// `canonicalize_cached` takes the virtual hit before reaching its own
/// `is_dir` check, hands back the store path, and the walk reads it:
///
/// ```text
/// Failed to read file <store>-ninja-build-include-kernel-abi/
///   include/kernel-abi: Is a directory (os error 21)
/// ```
///
/// 189 occurrences of the message in one round, 161 rdma-core and 28
/// llvm-tblgen, counted by the consumer over round 19. That is a count of
/// OCCURRENCES; CLAUDE.md's "185 task failures" is a count of TASKS and the
/// two are not the same unit. The guard `4e591a0` added is an ancestor of
/// that round's pin, which is verified here; that the round WAS pinned
/// there is the consumer's reading of their own lock.
/// Every edition needs clang.
///
/// The STORE side decides, because the map's value is what the walk reads.
///
/// ONLY THE SEED IS FILTERED, AND THE RESIDUAL IS NOT BENIGN. The virtual
/// entry stays, so an include that RESOLVES to that directory still
/// resolves; the downstream check then refuses it, and that refusal is
/// `.ok_or(anyhow!("Required file not found ..."))?` - a hard error that
/// fails the whole task, not a fall-through. So this covers the SEED route
/// and a task whose source includes the directory by name still dies, with
/// a different message. `#include <memory>` against a `memory/` directory
/// is the shape, and this tree has met it once already.
/// The seed route is what the round's 189 failures are.
///
/// THE ROOT FIX LANDED AT `7b60645` AND THIS PARAGRAPH SPENT LONGER SAYING
/// OTHERWISE THAN THE FIX TOOK. `canonicalize_cached` carries `virtual_hit`,
/// which refuses a directory at BOTH bypasses, the direct probe and the
/// lexically normalized one below it, so every route is covered at the
/// resolution point and any further probe added to that function inherits
/// the refusal by construction. The text here described the fix as declined
/// on fileset cost and told a reader to land it with the next batch, which
/// is a state claim in a place that is read far more often than it is
/// revised: the state changed, the paragraph did not, and the next reader
/// pays for the analysis twice.
///
/// Extracted rather than written inline so a test can execute it. Three
/// defects have been repaired in this tree's placement code and none was
/// covered by a test that ran it.
pub fn scan_seeds(built_paths: &HashMap<PathBuf, PathBuf>) -> Vec<PathBuf> {
    built_paths
        .iter()
        .filter(|(_, store_path)| seed_readable(store_path))
        .map(|(build_path, _)| build_path.clone())
        .collect()
}

/// A seed must be OPENABLE AS A FILE, and `is_dir()` is not that predicate.
///
/// An ALIAS OUTPUT IS STORED AS LINK TEXT (`alias_link_target`): the .so a
/// versioned-library edge declares alongside its `libx.so.36.2.0` sibling is
/// its own store object holding only a relative link, because each declared
/// output is a separate realisation and the sibling lives in a DIFFERENT
/// object. Realised on its own, the link dangles. protobuf 36.2's four
/// protoc link edges each take `libutf8_validity.so` as a built input, the
/// filter passed it exactly as it passes a real file, and the walk died
///
/// ```text
/// Failed to read file <store>-ninja-build-third_party-utf8_range-
///   libutf8_validity.so/third_party/utf8_range/libutf8_validity.so:
///   No such file or directory (os error 2)
/// ```
///
/// 4 task(s) failed under keep-going, KDE round at pin fe4e173, 2026-10-10.
/// Same class as the directory seed above, one predicate over: the guard
/// asks the shape and not whether the walk can open it.
///
/// `try_exists()` follows the link, so a dangling one is `Ok(false)` here
/// rather than an error, and an existing real file is `Ok(true)`. The
/// "does not exist yet" case below the directory guard in `scan_seeds`'s
/// sibling (task.rs's static seed filter) does not apply HERE: every entry
/// of this map is a REALISED store object, so nothing is pending.
fn seed_readable(store_path: &Path) -> bool {
    deps_infer::c_include_parser::is_dir_once(store_path) == Some(false)
}

/// A FILE INSIDE A REALISED DIRECTORY OUTPUT IS REACHABLE ONLY THROUGH ITS
/// OWN KEY. The map holds one entry per declared output, so a directory
/// output answers for its own path and nothing under it, and an include
/// naming a file inside it falls through to the disk, where the directory
/// has not been placed. qtbase 6.11.2: `mocs_compilation.cpp` includes
/// `MVTLVZ3TR3/moc_qxcbglintegrationplugin.cpp` from the
/// `XcbQpaPrivate_autogen` tree, the moc file was never read, and the
/// source header it includes went undeclared.
///
/// Adds one entry per regular file (or link) under each directory value,
/// keyed by its build path. Seeds are taken BEFORE this runs, so the walk
/// still reads only what an include reaches. An existing key is kept: an
/// individually declared output is authoritative over the tree's copy,
/// the order `create_symlinks_with` places them in.
pub fn expand_directory_outputs(built_paths: &mut HashMap<PathBuf, PathBuf>) {
    let mut extra = Vec::new();
    for (build, store) in built_paths.iter() {
        if deps_infer::c_include_parser::is_dir_once(store) == Some(true) {
            let files = crate::task::files_in_tree(store);
            extra.extend(files.paths.iter().map(|f| (build.join(f), store.join(f))));
        }
    }
    for (b, s) in extra {
        built_paths.entry(b).or_insert(s);
    }
}

/// The seeds one discovery reads, and its resolution map made in place, in
/// that order: seeds from the declared outputs alone, then the map widened
/// to the files inside directory outputs. A function so the order is tested.
pub fn scan_inputs(built_paths: &mut HashMap<PathBuf, PathBuf>) -> Vec<PathBuf> {
    let files = scan_seeds(built_paths);
    if files.len() < built_paths.len() {
        expand_directory_outputs(built_paths);
    }
    files
}

/// The headers `tree_reached_headers` finds for this task: its command, its
/// carried inputs (the static walk's results among them) and the realised
/// map. The scan below seeds from the Built inputs alone, so a tree header
/// that a carried source includes is read only here.
pub fn through_tree_headers(
    cmdline: &str,
    build_dir: &Path,
    lines: &InputLines,
    built_paths: &HashMap<PathBuf, PathBuf>,
) -> Vec<PathBuf> {
    let store_dir = lines.store_dir();
    let made = |f: &DerivedFile| match f.derived_path {
        SingleDerivedPath::Opaque(_) => Some(f.absolute_path(store_dir)),
        SingleDerivedPath::Built { .. } => built_paths.get(&f.build_path).cloned(),
    };
    let carried: Vec<(&Path, PathBuf)> = lines
        .iter()
        .filter_map(|f| Some((&*f.build_path, made(f)?)))
        .collect();
    tree_reached_headers(
        cmdline,
        build_dir,
        store_dir.to_path(),
        &carried,
        built_paths,
    )
}

/// The files a step is given by other steps, once those are made: where each
/// is, by its build path, with what `scan_inputs` does to both.
pub struct MadeInputs {
    pub paths: HashMap<PathBuf, PathBuf>,
    seeds: Vec<PathBuf>,
    /// How many are named as a header is.
    pub headers: u64,
}

impl From<HashMap<PathBuf, PathBuf>> for MadeInputs {
    fn from(mut paths: HashMap<PathBuf, PathBuf>) -> Self {
        let headers = paths.keys().filter(|p| header_like(p)).count() as u64;
        let seeds = scan_inputs(&mut paths);
        MadeInputs {
            paths,
            seeds,
            headers,
        }
    }
}

impl MadeInputs {
    /// Every one that is no directory is a seed.
    fn hold_a_tree(&self) -> bool {
        self.seeds.len() < self.paths.len()
    }
}

/// `MadeInputs` for the last lists asked about: the compiles of a target are
/// given the same files, and each found them and hashed every path anew. Few,
/// since a list can hold thousands. The files keep their addresses while they
/// are in a list here, so nearly every comparison is of those.
#[derive(Default)]
pub struct LastMade(std::sync::Mutex<std::collections::VecDeque<MadeOf>>);

type MadeOf = (Vec<DerivedFile>, Arc<MadeInputs>);

impl LastMade {
    const KEPT: usize = 16;

    pub fn get(
        &self,
        files: Vec<DerivedFile>,
        make: impl FnOnce(&[DerivedFile]) -> Result<HashMap<PathBuf, PathBuf>>,
    ) -> Result<Arc<MadeInputs>> {
        let mut last = self.0.lock().unwrap();
        if let Some(at) = last.iter().position(|(of, _)| *of == files) {
            let found = last.remove(at).expect("a place in it");
            let made = found.1.clone();
            last.push_front(found);
            return Ok(made);
        }
        // Not held over a build.
        drop(last);
        let made = Arc::new(MadeInputs::from(make(&files)?));
        let mut last = self.0.lock().unwrap();
        last.push_front((files, made.clone()));
        last.truncate(Self::KEPT);
        Ok(made)
    }
}

/// Stage 2: Discover dynamic dependencies by analyzing built files for includes
#[allow(clippy::too_many_arguments)]
pub fn discover_dynamic_dependencies(
    rpc_client: &Arc<BuilderRpcClient>,
    store_dir: &StoreDir,
    build_dir: &Path,
    drv: &Derivation,
    lines: &InputLines,
    made: &MadeInputs,
    producer: Option<&crate::task::ProducerIndex>,
    carried_trees: &[PathBuf],
    task_view: &dyn Fn() -> Option<PathBuf>,
) -> Result<(crate::task::Discovered, Option<crate::task::DeferMiss>)> {
    let cmdline_bytes = drv
        .args
        .first()
        .ok_or_else(|| anyhow!("No command line found in derivation"))?;
    let cmdline = std::str::from_utf8(cmdline_bytes)?;
    let drv_name = drv.name.clone();

    let built_paths = &made.paths;
    let has_tree = made.hold_a_tree() || lines.iter().any(|f| f.is_store_tree(store_dir));
    let t_trees = crate::task::PhaseTimer::new(&crate::task::DYN_THROUGH_TREES_US);
    let through_trees = if has_tree {
        through_tree_headers(cmdline, build_dir, lines, built_paths)
    } else {
        Vec::new()
    };
    t_trees.report();

    let (mut found, defer) = discover_c_includes(
        rpc_client,
        store_dir,
        build_dir,
        cmdline,
        (&made.seeds).into(),
        Some(built_paths),
        // The dynamic task reconstructs its build dir fresh inside the
        // sandbox, so no prior run's depfile can exist there; the scan is
        // the only source. Upstream #17's read-back applies to the outer,
        // persistent build dir path only.
        None,
        producer,
        // A header absent from a tree the task carries is not a miss the
        // tree's producer could answer: it already ran.
        carried_trees,
        // The subtool runs one derivation per invocation, so the drv name is
        // the edge identity here.
        &crate::task::EdgeView {
            label: &drv_name,
            may_realise: true,
            task_view,
        },
    )?;
    if !through_trees.is_empty() {
        let t_trees = crate::task::PhaseTimer::new(&crate::task::DYN_THROUGH_TREES_US);
        let uploaded = new_opaque_files(rpc_client, build_dir, through_trees)?;
        t_trees.report();
        found.deps.extend(uploaded);
    }
    Ok((found, defer))
}

/// Stage 3: Update derivation with discovered dependencies and store paths
/// Returns the list of new dependencies that were added
pub fn update_derivation_with_discoveries(
    drv: &mut Derivation,
    lines: &mut InputLines,
    discovered_deps: Vec<DerivedFile>,
    discovered_store_paths: Vec<StorePath>,
) -> Vec<DerivedFile> {
    let store_dir = lines.store_dir();
    for store_path in &discovered_store_paths {
        drv.inputs
            .insert(SingleDerivedPath::Opaque(store_path.clone()));
    }

    // ONE BUILD PATH, ONE CLAIMANT, ON THE MERGE PATH TOO. Telling whole
    // ENCODED entries apart is not enough: a second upload of one file under a
    // different store path would be added beside the first and the task die in
    // sandbox setup: "Two different files claim one build path." The pass
    // that exists for this in `build_task_derivation` groups by build path,
    // but it runs over the STATIC input set and never sees this merge, so
    // local mode (the compiler route) has no guard at all.
    //
    // Witnessed on virglrenderer 1.3.0: an LTO task's `config.h` is swapped
    // for a RAW re-upload naming the real outer output, discovery then
    // re-uploads the same file through the placeholder rewrite, and the two
    // spellings of one content reach one task. Both entries carry the
    // identical build path `config.h`, which is what says the collision is
    // here and not in the grouping key.
    //
    // THE EXISTING CLAIMANT WINS WHERE THERE IS ONE, and it is the only
    // available order: this function holds no rpc client, so it cannot
    // re-read the file the way the static pass does, and on an LTO task the
    // declared input was chosen deliberately over the rewritten one. A file
    // that really changed mid-scan therefore keeps the older bytes here
    // rather than failing, which is what the static pass would call stale.
    //
    // WHERE BOTH CLAIMANTS ARE OFFERS there is no declared input to prefer
    // and the first the scan emitted wins, which is arbitrary but total.
    // Said explicitly because the sentence above does not cover it, and a
    // reader would otherwise take a guarantee this site cannot give.
    //
    // `discovered_store_paths` needs no seat here: an include resolving
    // inside the store takes that branch and returns, so the two vectors
    // are disjoint, and such an input carries no build path to collide on.
    //
    // THE ONE LEGITIMATE COLLISION INSIDE `discovered_deps` IS SAFE AND WAS
    // CHECKED RATHER THAN ASSUMED, because dropping it would take nss's
    // staged headers with it. A header found inside the outer output is
    // re-staged with a COMPOSED build path under `.nn-outer`, and the same
    // header can also be scanned at that mirrored path on disk. Both then
    // claim one build path under two store paths, since the upload name
    // comes from the path asked about, so before this guard such a task
    // refused with exactly the message above. The bytes are the same file,
    // so keeping either is correct.
    let mut claimed: rustc_hash::FxHashMap<&str, Option<&str>> = Default::default();
    if !discovered_deps.is_empty() {
        claimed.extend(lines.iter().map(|f| (f.line_path(store_dir), None)));
    }
    let mut new_deps = Vec::new();
    for file in &discovered_deps {
        let (bp, line) = (file.line_path(store_dir), file.line(store_dir));
        let known = match claimed.entry(bp) {
            Entry::Vacant(free) => {
                free.insert(Some(line));
                drv.inputs.insert(file.derived_path.clone());
                new_deps.push(file.clone());
                continue;
            }
            Entry::Occupied(first) => match first.get() {
                Some(offered) => *offered == line,
                None => lines.contains(file),
            },
        };
        if !known {
            eprintln!(
                "nix-ninja: {bp} is already claimed by a declared input; keeping that one and dropping the discovered upload"
            );
        }
    }
    for file in &new_deps {
        lines.insert(file);
    }
    new_deps
}

/// Recursively copies a directory and all its contents. Every step with a
/// generated input copies the package's whole source here, so the files go
/// through two threads, and through memory: `fs::copy` shares the blocks of a
/// file on btrfs, which costs more than writing a source file does.
fn copy_dir_all(src: PathBuf, dst: &Path) -> Result<()> {
    use std::os::unix::fs::{symlink, OpenOptionsExt, PermissionsExt};
    use walkdir::WalkDir;

    fs::create_dir_all(dst)?;
    let mut files = Vec::new();
    // A directory comes before what is in it.
    for entry in WalkDir::new(&src).min_depth(1) {
        let entry = entry?;
        if entry.file_type().is_dir() {
            fs::create_dir_all(dst.join(entry.path().strip_prefix(&src)?))?;
        } else {
            files.push(entry);
        }
    }
    crate::task::in_order_by_workers(&files, 2, |entry| {
        let from = entry.path();
        let to = dst.join(from.strip_prefix(&src)?);
        if entry.file_type().is_symlink() {
            symlink(fs::read_link(from)?, to)?;
        } else {
            let mut file = fs::File::open(from)?;
            let mode = file.metadata()?.permissions().mode();
            let mut data = Vec::new();
            std::io::Read::read_to_end(&mut file, &mut data)?;
            let mut out = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(mode)
                .open(&to)?;
            std::io::Write::write_all(&mut out, &data)?;
        }
        Ok(())
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::task::encoded_build_path;
    use nix_ninja_task::derived_file::ENCODED_LIST_SEP;

    #[test]
    fn a_copied_tree_keeps_contents_modes_links_and_empty_directories() {
        use std::os::unix::fs::PermissionsExt;
        let d = std::env::temp_dir().join(format!("nn-copy-tree-{}", std::process::id()));
        let (src, dst) = (d.join("src"), d.join("dst"));
        fs::create_dir_all(src.join("a/b")).unwrap();
        fs::create_dir_all(src.join("empty")).unwrap();
        for i in 0..40 {
            fs::write(src.join(format!("a/b/{i}.c")), format!("int f{i};\n")).unwrap();
        }
        fs::write(src.join("run.sh"), "#!/bin/sh\n").unwrap();
        fs::set_permissions(src.join("run.sh"), fs::Permissions::from_mode(0o555)).unwrap();
        std::os::unix::fs::symlink("../run.sh", src.join("a/link")).unwrap();
        // The build directory is made in the copy before the copy is.
        fs::create_dir_all(dst.join("build")).unwrap();

        copy_dir_all(src.clone(), &dst).unwrap();

        for i in 0..40 {
            assert_eq!(
                fs::read_to_string(dst.join(format!("a/b/{i}.c"))).unwrap(),
                format!("int f{i};\n")
            );
        }
        assert!(dst.join("empty").is_dir());
        let mode = fs::metadata(dst.join("run.sh"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o555);
        assert_eq!(
            fs::read_link(dst.join("a/link")).unwrap(),
            Path::new("../run.sh")
        );
        fs::remove_dir_all(&d).unwrap();
    }

    /// THE FIX, EXECUTED. `directory_seed_scan.rs` pins WHY this filter must
    /// exist, by reproducing the round's EISDIR through the scanner; this
    /// runs the filter itself. Reverting it fails here while those stay
    /// green either way, which is the contrast that says the coverage is
    /// real - three defects have been repaired in this tree's placement code
    /// and none was caught by a test that ran the code.
    ///
    /// INLINE RATHER THAN UNDER `tests/`, because `subtool` is a private
    /// module and widening it to admit a test would ship a wider API than
    /// the code needs. Same price either way: both are `crates/nix-ninja`.
    ///
    /// WHAT THIS DOES NOT PIN, said plainly because a green run reads like
    /// more than it is: that `discover_dynamic_dependencies` calls
    /// `scan_seeds` at all. Replacing that one call with
    /// `built_paths.keys()` leaves this green. Covering it needs a task
    /// driven through the dynamic path, which needs a daemon.
    #[test]
    fn scan_seeds_drops_a_directory_output_and_keeps_the_files() {
        let d = std::env::temp_dir().join(format!(
            "nn-seeds-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let dir_out = d.join("ninja-build-include-kernel-abi/include/kernel-abi");
        std::fs::create_dir_all(&dir_out).unwrap();
        let file_out = d.join("ninja-build-verbs/verbs.h");
        std::fs::create_dir_all(file_out.parent().unwrap()).unwrap();
        std::fs::write(&file_out, b"#pragma once\n").unwrap();

        // THE BUILD-SIDE PATHS ARE DELIBERATELY NOT CREATED ON DISK, and
        // that is the test's sharpest property rather than an oversight.
        // It is what makes a filter written on the WRONG SIDE fail here:
        // `!build_path.is_dir()` keeps both entries, because neither build
        // path exists. Creating them to make the fixture look realistic
        // silently destroys that discrimination.
        let mut built_paths = HashMap::default();
        built_paths.insert(d.join("build/include/kernel-abi"), dir_out);
        built_paths.insert(d.join("build/verbs.h"), file_out);

        let seeds = scan_seeds(&built_paths);

        // BOTH HALVES. Dropping everything would also drop the directory,
        // and a scan seeded with nothing declares nothing - which is the
        // silent failure this class produces one phase later.
        assert_eq!(seeds.len(), 1, "exactly the file survives: {seeds:?}");
        assert!(
            seeds[0].ends_with("verbs.h"),
            "the real header must be kept: {seeds:?}"
        );

        let _ = std::fs::remove_dir_all(&d);
    }

    /// THE SECOND MEMBER OF THE CLASS, EXECUTED. An alias output's store
    /// object is a DANGLING LINK (link text naming a sibling in a different
    /// object), so `is_dir()` passes it and the walk dies ENOENT reading
    /// it - protobuf 36.2's four protoc link edges, 2026-10-10. Reverting
    /// `seed_readable` fails here while the directory test above stays
    /// green, which is what says this arm is real and not a restatement.
    ///
    /// THE LINK IS CREATED DANGLING ON PURPOSE and points at a sibling
    /// that exists NOWHERE in the fixture - not in another store object,
    /// not in the temp dir. Making it resolvable here would pass both the
    /// old and new filters and the test would assert nothing, the fake
    /// pass this corpus has shipped before.
    #[test]
    fn scan_seeds_drops_an_alias_output_whose_link_dangles() {
        let d = std::env::temp_dir().join(format!(
            "nn-seeds-alias-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        // The alias: a store object holding only the link text.
        let alias_out = d.join("ninja-build-third_party-utf8_range-libutf8_validity.so/third_party/utf8_range/libutf8_validity.so");
        std::fs::create_dir_all(alias_out.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink("libutf8_validity.so.36.2.0", &alias_out).unwrap();
        let file_out = d.join("ninja-build-verbs/verbs.h");
        std::fs::create_dir_all(file_out.parent().unwrap()).unwrap();
        std::fs::write(&file_out, b"#pragma once\n").unwrap();

        let mut built_paths = HashMap::default();
        built_paths.insert(
            d.join("build/third_party/utf8_range/libutf8_validity.so"),
            alias_out,
        );
        built_paths.insert(d.join("build/verbs.h"), file_out);

        let seeds = scan_seeds(&built_paths);

        assert_eq!(seeds.len(), 1, "exactly the real file survives: {seeds:?}");
        assert!(
            seeds[0].ends_with("verbs.h"),
            "the real header must be kept: {seeds:?}"
        );

        let _ = std::fs::remove_dir_all(&d);
    }

    /// ONE BUILD PATH REACHES THE MERGED TASK UNDER ONE STORE PATH.
    ///
    /// The fixture is the real pair, from a round that failed 110 tasks on
    /// it: `config.h` declared as the RAW re-upload naming virglrenderer's
    /// own outer output, and discovery offering the same build path as the
    /// upload carrying the outer-output placeholder. Both spell the build
    /// path `config.h`, so the collision is not a second spelling and the
    /// grouping key in `build_task_derivation`'s pass is not the defect;
    /// that pass never ran, because it does not cover this merge.
    ///
    /// THE SECOND ASSERTION IS THE CONTROL. A function that added nothing
    /// would satisfy the first, and that is the failure mode this merge
    /// already has in the other direction, so an unclaimed build path has
    /// to arrive in the same call.
    #[test]
    fn a_claimed_build_path_takes_no_second_upload() {
        let store_dir = StoreDir::new(std::path::Path::new("/nix/store")).unwrap();
        let mut drv = Derivation::new(
            "ninja-build".parse().unwrap(),
            b"x86_64-linux"[..].into(),
            b"/nn-task/bin/nix-ninja-task"[..].into(),
        );

        let raw = "/nix/store/hz96sb8291vrix4ln92a6jbacypqh8qb-config.h";
        let offer = |path: &str, bp: &str| {
            DerivedFile::new(
                SingleDerivedPath::Opaque(store_dir.parse(path).unwrap()),
                PathBuf::from(bp),
                None,
            )
        };
        let rewritten = offer(
            "/nix/store/f6m77zjnky9zy1vsiwfz3d9886x4pn3b-config.h",
            "config.h",
        );
        let fresh = offer(
            "/nix/store/fixs6b76qaj5m5h3xbyjzkgwlqcd5480-prog.h",
            "src/prog.h",
        );
        let mut lines = InputLines::new([&offer(raw, "config.h")], &store_dir);

        let new_deps = update_derivation_with_discoveries(
            &mut drv,
            &mut lines,
            vec![rewritten.clone(), fresh.clone()],
            Vec::new(),
        );

        assert!(
            !drv.inputs.contains(&rewritten.derived_path),
            "the second claimant of config.h must not become an input"
        );
        assert!(
            drv.inputs.contains(&fresh.derived_path),
            "an unclaimed build path must still be added: {:?}",
            drv.inputs
        );
        assert_eq!(new_deps.len(), 1, "only the unclaimed offer is a new dep");

        let claimants: Vec<&str> = lines
            .iter()
            .filter(|f| f.build_path == Path::new("config.h"))
            .map(|f| f.line(&store_dir))
            .collect();
        assert_eq!(claimants, [format!("{raw}:config.h:")]);
    }

    /// THE MERGE ORDERS BY BUILD PATH, NEVER BY PLACEHOLDER. The two Built
    /// entries carry placeholders that sort opposite to their build paths,
    /// which is what a producer re-key does to them, and the discovered
    /// opaque upload sorts after both as a whole string. A whole-string
    /// sort yields last, first, mid; the build-path order is first, mid,
    /// last whatever the placeholders say.
    #[test]
    fn the_merged_inputs_are_ordered_by_build_path() {
        let store_dir = StoreDir::new(std::path::Path::new("/nix/store")).unwrap();
        let mut drv = Derivation::new(
            "ninja-build".parse().unwrap(),
            b"x86_64-linux"[..].into(),
            b"/nn-task/bin/nix-ninja-task"[..].into(),
        );
        // The placeholders sort last, first.
        let made = |drv: &str, build: &str| {
            let drv = store_dir.parse(&format!("/nix/store/{drv}")).unwrap();
            let derived_path = SingleDerivedPath::Built {
                drv_path: Arc::new(SingleDerivedPath::Opaque(drv)),
                output: "out".parse().unwrap(),
            };
            DerivedFile::new(derived_path, build.into(), None)
        };
        let made_by = |build: &str| {
            [
                "f6m77zjnky9zy1vsiwfz3d9886x4pn3b",
                "hz96sb8291vrix4ln92a6jbacypqh8qb",
            ]
            .map(|hash| made(&format!("{hash}-gen.drv"), build))
        };
        let [mut first, second] = made_by("gen/a/first.h");
        let [mut last, other] = made_by("gen/z/last.h");
        if first.line(&store_dir) < other.line(&store_dir) {
            first = second;
        } else {
            last = other;
        }
        assert!(last.line(&store_dir) < first.line(&store_dir));
        let mut lines = InputLines::new([&last, &first], &store_dir);
        let mid = DerivedFile::new(
            SingleDerivedPath::Opaque(
                store_dir
                    .parse("/nix/store/fixs6b76qaj5m5h3xbyjzkgwlqcd5480-mid.h")
                    .unwrap(),
            ),
            PathBuf::from("gen/m/mid.h"),
            None,
        );

        let mid = vec![mid];
        let new_deps = update_derivation_with_discoveries(&mut drv, &mut lines, mid, Vec::new());
        assert_eq!(new_deps.len(), 1, "the offer must reach the merge");

        let order = lines.write_to(&mut drv);
        assert_eq!(order, ["gen/a/first.h", "gen/m/mid.h", "gen/z/last.h"]);
        let emitted = std::str::from_utf8(&drv.env[&b"NIX_NINJA_INPUTS"[..]]).unwrap();
        let written: Vec<&str> = split_encoded_list(emitted)
            .map(encoded_build_path)
            .collect();
        assert_eq!(written, order, "{emitted}");
    }

    /// The merge over every list of up to three entries and every pair of
    /// offers, among two stores' copies of two paths, against sets of whole
    /// strings: what is listed, what is new, and what becomes an input.
    #[test]
    fn a_merge_keeps_what_sets_of_entries_kept() {
        use rustc_hash::FxHashSet as HashSet;
        let store_dir = StoreDir::new(std::path::Path::new("/nix/store")).unwrap();
        let file = |n: usize| {
            let hash = [
                "f6m77zjnky9zy1vsiwfz3d9886x4pn3b",
                "hz96sb8291vrix4ln92a6jbacypqh8qb",
            ];
            let path = format!("/nix/store/{}-x.h", hash[n % 2]);
            DerivedFile::new(
                SingleDerivedPath::Opaque(store_dir.parse(&path).unwrap()),
                PathBuf::from(["z.h", "a/x.h"][n / 2]),
                None,
            )
        };
        let lists = (0..5usize.pow(5)).map(|mut n| {
            let mut picked = [0; 5];
            for p in &mut picked {
                (*p, n) = (n % 5, n / 5);
            }
            let some = |at: &[usize]| -> Vec<DerivedFile> {
                at.iter().filter(|p| **p < 4).map(|p| file(*p)).collect()
            };
            (some(&picked[..3]), some(&picked[3..]))
        });
        for (listed, offers) in lists {
            let old: Vec<String> = listed.iter().map(|d| d.to_encoded(&store_dir)).collect();
            let old = old.join(ENCODED_LIST_SEP);
            let mut drv = Derivation::new(
                "ninja-build".parse().unwrap(),
                b"x86_64-linux"[..].into(),
                b"/b"[..].into(),
            );
            let mut lines = InputLines::new(&listed, &store_dir);

            let mut set: HashSet<String> = split_encoded_list(&old).map(str::to_string).collect();
            let mut paths: HashSet<String> = set
                .iter()
                .map(|e| encoded_build_path(e).to_string())
                .collect();
            let mut new = Vec::new();
            for offer in &offers {
                let entry = offer.to_encoded(&store_dir);
                if !set.contains(&entry) && paths.insert(encoded_build_path(&entry).to_string()) {
                    set.insert(entry);
                    new.push(offer.clone());
                }
            }
            let mut want: Vec<String> = set.into_iter().collect();
            want.sort_by(|a, b| {
                let by_path = encoded_build_path(a).cmp(encoded_build_path(b));
                by_path.then_with(|| a.cmp(b))
            });

            let none = Vec::new();
            let got = update_derivation_with_discoveries(&mut drv, &mut lines, offers, none);
            assert!(got == new, "{old}");
            lines.write_to(&mut drv);
            assert_eq!(
                std::str::from_utf8(&drv.env[&b"NIX_NINJA_INPUTS"[..]]).unwrap(),
                want.join(ENCODED_LIST_SEP),
                "{old}"
            );
            let inputs = new.iter().map(|d| d.derived_path.clone()).collect();
            assert_eq!(drv.inputs, inputs, "{old}");
        }
    }

    /// TWO OFFERS AND NO DECLARED INPUT, which the case above cannot reach
    /// and the guard's comment claims nothing about beyond totality. The
    /// merge has no bytes to compare and no client to re-read with, so the
    /// first offer wins; what matters is that exactly one survives.
    #[test]
    fn two_offers_for_one_build_path_resolve_to_one() {
        let store_dir = StoreDir::new(std::path::Path::new("/nix/store")).unwrap();
        let mut drv = Derivation::new(
            "ninja-build".parse().unwrap(),
            b"x86_64-linux"[..].into(),
            b"/nn-task/bin/nix-ninja-task"[..].into(),
        );

        let offer = |path: &str| {
            DerivedFile::new(
                SingleDerivedPath::Opaque(store_dir.parse(path).unwrap()),
                PathBuf::from("config.h"),
                None,
            )
        };
        let first = offer("/nix/store/f6m77zjnky9zy1vsiwfz3d9886x4pn3b-config.h");
        let second = offer("/nix/store/hz96sb8291vrix4ln92a6jbacypqh8qb-config.h");

        let new_deps = update_derivation_with_discoveries(
            &mut drv,
            &mut InputLines::new([], &store_dir),
            vec![first.clone(), second.clone()],
            Vec::new(),
        );

        assert_eq!(new_deps.len(), 1, "exactly one offer survives");
        assert!(
            drv.inputs.contains(&first.derived_path) && !drv.inputs.contains(&second.derived_path),
            "the first offer is the one kept: {:?}",
            drv.inputs
        );
    }

    /// THE TRANSITIVE HALF OF THE KEYING KNOB, and it is the only property
    /// that makes a dynamic task derivation free of the task binary's store
    /// path. `build_dynamic_task_derivation` emits the dynamic derivation
    /// with `driver_builder_path` and embeds a plain derivation already
    /// emitted through `task_builder_path`; this function is what re-reads
    /// that plain derivation inside the sandbox, and the knob's coverage
    /// depends on it leaving the builder alone rather than re-deriving it.
    ///
    /// WRITTEN AFTER A RETRACTION, which is why it exists at all: the
    /// dynamic class was recorded as UNCOVERED on the strength of a store
    /// search whose corpus predated the knob and could only return zero.
    /// The property is established by reading, and a read is exactly what
    /// a later edit does not repeat. A mutant reassigning `drv.builder`
    /// here fails this and nothing else in the tree.
    #[test]
    fn discoveries_do_not_touch_the_builder() {
        let store_dir = StoreDir::new(std::path::Path::new("/nix/store")).unwrap();
        let builder = b"/nn-task/bin/nix-ninja-task";
        let mut drv = Derivation::new(
            "ninja-build".parse().unwrap(),
            b"x86_64-linux"[..].into(),
            builder[..].into(),
        );

        let discovered: StorePath = store_dir
            .parse("/nix/store/fixs6b76qaj5m5h3xbyjzkgwlqcd5480-prog.c")
            .unwrap();
        let new_deps = update_derivation_with_discoveries(
            &mut drv,
            &mut InputLines::new([], &store_dir),
            Vec::new(),
            vec![discovered.clone()],
        );

        // THE CONTROL, and without it the builder assertion is satisfied by
        // a function that returned early and did nothing. The discovered
        // store path must have landed as an input.
        assert!(new_deps.is_empty(), "no derived files were offered");
        assert!(
            drv.inputs.contains(&SingleDerivedPath::Opaque(discovered)),
            "the discovered store path must become an input: {:?}",
            drv.inputs
        );
        assert_eq!(
            drv.builder.as_ref(),
            &builder[..],
            "the embedded plain derivation keeps the builder it was emitted with"
        );
    }

    /// A list asked about again is not built again, one that differs in a file
    /// is, and only the last of them are kept. A failure keeps nothing.
    #[test]
    fn the_last_lists_are_made_once() {
        let store_dir = StoreDir::new(Path::new("/nix/store")).unwrap();
        let file = |name: &str| {
            let path = "/nix/store/f6m77zjnky9zy1vsiwfz3d9886x4pn3b-x";
            let path = SingleDerivedPath::Opaque(store_dir.parse(path).unwrap());
            DerivedFile::new(path, name.into(), None)
        };
        let last = LastMade::default();
        let asked = std::cell::Cell::new(0);
        let ask = |names: &[&str]| {
            let files: Vec<_> = names.iter().map(|n| file(n)).collect();
            let made = last.get(files, |files| {
                asked.set(asked.get() + 1);
                let at = |f: &DerivedFile| (f.build_path.clone(), "/absent".into());
                Ok(files.iter().map(at).collect())
            });
            let made = made.unwrap();
            assert_eq!(made.paths.len(), names.len());
            assert!(names.iter().all(|n| made.paths.contains_key(Path::new(n))));
            (asked.get(), made.headers)
        };
        assert_eq!(ask(&["a.h", "b.c"]), (1, 1));
        assert_eq!(ask(&["a.h", "b.c"]), (1, 1));
        assert_eq!(ask(&["a.h"]), (2, 1));
        assert_eq!(ask(&["a.h", "c.h"]), (3, 2));
        for n in 0..LastMade::KEPT - 1 {
            ask(&[&format!("{n}.h")]);
        }
        let so_far = asked.get();
        assert_eq!(ask(&["a.h", "c.h"]).0, so_far);
        assert_eq!(ask(&["a.h"]).0, so_far + 1);

        let last = LastMade::default();
        let fails = |_: &[DerivedFile]| Err(anyhow!("not built"));
        assert!(last.get(vec![file("a.h")], fails).is_err());
        assert!(last
            .get(vec![file("a.h")], |_| Ok(HashMap::default()))
            .is_ok());
    }

    fn automoc_scratch() -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let p = std::env::temp_dir().join(format!("nn-automoc-{}-{nanos}", std::process::id()));
        fs::create_dir(&p).unwrap();
        p.canonicalize().unwrap()
    }

    /// A MOC FILE INSIDE A REALISED DIRECTORY OUTPUT CLIMBS BACK TO ITS SOURCE.
    ///
    /// qtbase 6.11.2, `XcbQpaPrivate_autogen/mocs_compilation.cpp`, the KDE round
    /// of 2026-10-17: AUTOMOC writes the moc files into hash-named directories of
    /// the autogen tree, and each includes its source header by a climb out of
    /// the build tree:
    ///
    /// ```text
    /// mocs_compilation.cpp:        #include "MVTLVZ3TR3/moc_qxcbglintegrationplugin.cpp"
    /// moc_qxcbglintegrationplugin: #include "../../../../../../../src/plugins/platforms/xcb/gl_integrations/qxcbglintegrationplugin.h"
    /// ```
    ///
    /// Discovery missed both steps. The tree is ONE map entry, so the moc file
    /// under it fell through to a disk the tree was never placed on
    /// (`expand_directory_outputs`), and the climb was resolved physically
    /// through a directory that exists only in the realised output, where the
    /// sandbox has it real (the lexical probe in `canonicalize_cached`). The
    /// header went undeclared and the compile died on it.
    ///
    /// The fixture builds its own "store" tree; the autogen build path is absent
    /// from the build directory, which is the state discovery runs in.
    #[test]
    fn a_moc_climb_out_of_a_realised_tree_declares_its_source_header() {
        let t = automoc_scratch();
        let src = t.join("q/src/gl");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("plugin.h"), "").unwrap();
        let build = t.join("q/build");
        fs::create_dir_all(&build).unwrap();

        // The realised outputs, each in its own object as the store holds them.
        let store_tree = t.join("store/ag");
        fs::create_dir_all(store_tree.join("MVTLVZ3TR3")).unwrap();
        // MVTLVZ3TR3 -> ag -> a -> build -> q
        fs::write(
            store_tree.join("MVTLVZ3TR3/moc_plugin.cpp"),
            "#include \"../../../../src/gl/plugin.h\"\n",
        )
        .unwrap();
        let store_mc = t.join("store/mc/mocs_compilation.cpp");
        fs::create_dir_all(store_mc.parent().unwrap()).unwrap();
        fs::write(&store_mc, "#include \"MVTLVZ3TR3/moc_plugin.cpp\"\n").unwrap();

        let ag = build.join("a/ag");
        let mc = ag.join("mocs_compilation.cpp");
        let mut built = HashMap::default();
        built.insert(mc.clone(), store_mc);
        built.insert(ag.clone(), store_tree);
        let mut map = built;
        let seeds = scan_inputs(&mut map);
        assert_eq!(seeds, vec![mc.clone()], "a directory output became a seed");

        let cmd = format!("g++ -I{} -c {}", src.display(), mc.display());
        let scan =
            deps_infer::c_include_parser::retrieve_c_includes_checked(&cmd, seeds, Some(&map))
                .unwrap();
        let _ = fs::remove_dir_all(&t);

        assert!(
            scan.includes.contains(&&*src.join("plugin.h")),
            "the moc file's source header was not declared; includes: {:?}",
            scan.includes
        );
    }

    /// The qttools 6.11.2 shape, built in a scratch dir with its own "store".
    /// `dialog.cpp` and `dialog_p.h` are carried (static walk results, store
    /// copies), `dialog_p.h` includes `ui_dialog.h`, which exists only inside
    /// the realised `gen/ag` tree and is reached through an ABSOLUTE `-I`,
    /// and the tree header's own includes are what `ui` writes. The build
    /// path of the tree is not on disk, the state discovery runs in.
    struct TreeFixture {
        root: PathBuf,
        store: PathBuf,
        build: PathBuf,
        src: PathBuf,
        tree: PathBuf,
    }

    impl TreeFixture {
        fn new(ui_body: &str, dialog_p_body: &str) -> Self {
            let root = automoc_scratch();
            let (store, build, src) = (
                root.join("store"),
                root.join("q/build"),
                root.join("q/src/a"),
            );
            let tree = store.join("aaaa-ninja-build-gen-ag");
            for d in [
                &build,
                &src,
                &tree.join("include"),
                &store.join("qtbase/include/QtCore"),
            ] {
                fs::create_dir_all(d).unwrap();
            }
            fs::write(store.join("qtbase/include/QtCore/QVariant"), "").unwrap();
            fs::write(tree.join("include/ui_dialog.h"), ui_body).unwrap();
            fs::write(
                tree.join("include/other_ui.h"),
                "#include <QtCore/QVariant>\n",
            )
            .unwrap();
            fs::write(
                src.join("view_p.h"),
                "#include \"view_more.h\"\n#include <QtCore/QVariant>\n",
            )
            .unwrap();
            fs::write(src.join("view_more.h"), "").unwrap();
            fs::write(src.join("loose.h"), "").unwrap();
            fs::write(
                store.join("cccccccccccccccccccccccccccccccc-dialog.cpp"),
                "#include \"dialog_p.h\"\n",
            )
            .unwrap();
            fs::write(
                store.join("dddddddddddddddddddddddddddddddd-dialog_p.h"),
                dialog_p_body,
            )
            .unwrap();
            TreeFixture {
                root,
                store,
                build,
                src,
                tree,
            }
        }

        fn cmdline(&self) -> String {
            format!(
                "g++ -I{}/gen/ag/include -I{} -isystem {}/qtbase/include -c {}/dialog.cpp",
                self.build.display(),
                self.src.display(),
                self.store.display(),
                self.src.display()
            )
        }

        fn store_dir(&self) -> StoreDir {
            StoreDir::new(&self.store).unwrap()
        }

        /// An input the store holds as `name`.
        fn carried(&self, name: &str, build_path: &str) -> DerivedFile {
            let path = format!("{}/{name}", self.store.display());
            let path = SingleDerivedPath::Opaque(self.store_dir().parse(&path).unwrap());
            DerivedFile::new(path, build_path.into(), None)
        }

        /// An input a step makes.
        fn made(&self, build_path: &str) -> DerivedFile {
            let mut file = self.carried("ffffffffffffffffffffffffffffffff-made.drv", build_path);
            file.derived_path = SingleDerivedPath::Built {
                drv_path: Arc::new(file.derived_path.clone()),
                output: "out".parse().unwrap(),
            };
            file
        }

        /// The inputs and the realised map; `with_tree` false drops the tree
        /// from both, `extra` adds carried entries.
        fn inputs(
            &self,
            with_tree: bool,
            extra: &[DerivedFile],
        ) -> (Vec<DerivedFile>, HashMap<PathBuf, PathBuf>) {
            let mut files = vec![
                self.carried(
                    "cccccccccccccccccccccccccccccccc-dialog.cpp",
                    "../src/a/dialog.cpp",
                ),
                self.carried(
                    "dddddddddddddddddddddddddddddddd-dialog_p.h",
                    "../src/a/dialog_p.h",
                ),
            ];
            let mut built = HashMap::default();
            if with_tree {
                files.push(self.made("gen/ag"));
                built.insert(PathBuf::from("gen/ag"), self.tree.clone());
            }
            files.extend(extra.iter().cloned());
            (files, built)
        }

        fn reached(
            &self,
            cmdline: &str,
            files: &[DerivedFile],
            built: &HashMap<PathBuf, PathBuf>,
        ) -> Vec<PathBuf> {
            let store_dir = self.store_dir();
            let lines = InputLines::new(files, &store_dir);
            through_tree_headers(cmdline, &self.build, &lines, built)
        }

        fn run(&self, with_tree: bool, extra: &[DerivedFile]) -> Vec<PathBuf> {
            let (inputs, built) = self.inputs(with_tree, extra);
            self.reached(&self.cmdline(), &inputs, &built)
        }
    }

    impl Drop for TreeFixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    const UI_REACHES_PROJECT: &str = "#include <QtCore/QVariant>\n#include \"view_p.h\"\n";

    /// A project header a tree header includes becomes an input, with its own
    /// project closure; the store header both include does not.
    #[test]
    fn a_project_header_reached_through_a_tree_header_is_declared() {
        let f = TreeFixture::new(UI_REACHES_PROJECT, "#include \"ui_dialog.h\"\n");
        let got = f.run(true, &[]);
        assert_eq!(
            got,
            vec![f.src.join("view_p.h"), f.src.join("view_more.h")],
            "the tree header's project include and its closure, nothing else"
        );
    }

    /// CONTROL (i): a tree header including only a store header adds nothing.
    #[test]
    fn a_tree_header_reaching_only_the_store_adds_nothing() {
        let f = TreeFixture::new("#include <QtCore/QVariant>\n", "#include \"ui_dialog.h\"\n");
        assert_eq!(f.run(true, &[]), Vec::<PathBuf>::new());
    }

    /// CONTROL (ii): a tree header including another tree header adds
    /// neither; tree files are carried by the tree.
    #[test]
    fn a_tree_header_reaching_another_tree_header_adds_nothing() {
        let f = TreeFixture::new("#include \"other_ui.h\"\n", "#include \"ui_dialog.h\"\n");
        assert_eq!(f.run(true, &[]), Vec::<PathBuf>::new());
    }

    /// A quoted name answers per includer directory: `"a.h"` from the tree's
    /// `x/` is the project's `a.h`, from its `y/` the tree's own, which
    /// reaches the project's `y_only.h`. One answer for both loses one.
    #[test]
    fn a_quoted_name_resolves_per_includer_directory() {
        let f = TreeFixture::new("", "#include \"x/ui_1.h\"\n#include \"y/ui_2.h\"\n");
        for d in ["x", "y"] {
            fs::create_dir_all(f.tree.join("include").join(d)).unwrap();
        }
        fs::write(f.tree.join("include/x/ui_1.h"), "#include \"a.h\"\n").unwrap();
        fs::write(f.tree.join("include/y/ui_2.h"), "#include \"a.h\"\n").unwrap();
        fs::write(f.tree.join("include/y/a.h"), "#include \"y_only.h\"\n").unwrap();
        fs::write(f.src.join("a.h"), "").unwrap();
        fs::write(f.src.join("y_only.h"), "").unwrap();
        let mut got = f.run(true, &[]);
        got.sort();
        assert_eq!(got, vec![f.src.join("a.h"), f.src.join("y_only.h")]);
    }

    /// CONTROL (iv): the positive case's tree and headers under a command
    /// that is not a compile add nothing.
    #[test]
    fn a_tree_reached_header_is_not_declared_for_a_link() {
        let f = TreeFixture::new(UI_REACHES_PROJECT, "#include \"ui_dialog.h\"\n");
        let (inputs, built) = f.inputs(true, &[]);
        let link = f.cmdline().replace(" -c ", " -o app ");
        assert_eq!(f.reached(&link, &inputs, &built), Vec::<PathBuf>::new());
    }

    /// CONTROL (iii): without a carried tree the answer is empty, the
    /// emission of before, though the tree header's content is unchanged.
    #[test]
    fn no_carried_tree_adds_nothing() {
        let f = TreeFixture::new(UI_REACHES_PROJECT, "#include \"ui_dialog.h\"\n");
        assert_eq!(f.run(false, &[]), Vec::<PathBuf>::new());
    }

    /// Two more halves of the rule: a header already carried is not added
    /// again (by its build-path spelling), and an undeclared project header
    /// a CARRIED file includes directly is not this walk's to add; only
    /// what is reached through a tree file is.
    #[test]
    fn only_uncarried_headers_reached_through_a_tree_are_declared() {
        let f = TreeFixture::new(UI_REACHES_PROJECT, "#include \"ui_dialog.h\"\n");
        let carried = f.carried(
            "gggggggggggggggggggggggggggggggg-view_p.h",
            "../src/a/view_p.h",
        );
        assert_eq!(f.run(true, &[carried]), Vec::<PathBuf>::new());

        let g = TreeFixture::new(
            "#include <QtCore/QVariant>\n",
            "#include \"loose.h\"\n#include \"ui_dialog.h\"\n",
        );
        assert_eq!(g.run(true, &[]), Vec::<PathBuf>::new());

        // A carried Built header that is NOT ON DISK still answers its
        // spelling: the compiler finds it in the sandbox, so the search ends
        // there and never reaches the same-named source header further down
        // the include path.
        let h = TreeFixture::new(UI_REACHES_PROJECT, "#include \"ui_dialog.h\"\n");
        let realised = h.store.join("ffff-view_p.h");
        fs::write(&realised, "").unwrap();
        let (mut inputs, mut built) = h.inputs(true, &[]);
        inputs.push(h.made("gen/ag/include/view_p.h"));
        built.insert(PathBuf::from("gen/ag/include/view_p.h"), realised);
        assert_eq!(
            h.reached(&h.cmdline(), &inputs, &built),
            Vec::<PathBuf>::new()
        );
    }
}
