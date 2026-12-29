use crate::derived::DerivedFile;
use anyhow::Result;
use deps_infer::last_name::LastName;
use deps_infer::real_path::real_path;
use harmonia_store_derivation::derived_path::SingleDerivedPath;
use harmonia_store_path::StoreDir;
use nix_builder_rpc_client::{BuilderRpcClient, Patience};
use nix_ninja_task::derived_file::{create_symlinks, Made};
use rustc_hash::FxHashMap as HashMap;
use std::io::{Read, Write};
use std::os::unix::fs::{FileExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

pub fn build_derived_files(
    rpc_client: &BuilderRpcClient,
    store_dir: &StoreDir,
    derived_files: &[DerivedFile],
) -> Result<HashMap<PathBuf, PathBuf>> {
    let derived_paths: Vec<_> = derived_files.iter().map(|df| &df.derived_path).collect();

    // Build derived paths so the Nix store paths exist on the host.
    let store_paths = rpc_client.build_paths(store_dir, &derived_paths, Patience::Escalating)?;

    use std::fmt::Write;
    // Create mapping from build_path to actual store path
    let built_paths: HashMap<PathBuf, PathBuf> = derived_files
        .iter()
        .zip(store_paths.iter())
        .map(|(df, store_path)| {
            // Written into one string of the right size: every compile asks
            // for each of its built inputs.
            let rel = df.rel_path.as_deref();
            let mut at = String::with_capacity(128 + rel.map_or(0, |r| r.as_os_str().len()));
            write!(at, "{}/{store_path}", store_dir.to_str()).expect("a String takes any write");
            let mut at = PathBuf::from(at);
            at.extend(rel);
            (df.build_path.clone(), at)
        })
        .collect();

    Ok(built_paths)
}

/// The task outputs of a placement set, grouped by graph depth, shallowest
/// first. An output the depth map does not name goes in the last wave, which
/// is where the batch realise would have built it anyway.
pub fn placement_waves(
    derived_files: &[DerivedFile],
    depths: &HashMap<PathBuf, u32>,
) -> Vec<Vec<SingleDerivedPath>> {
    let mut by_depth: std::collections::BTreeMap<u32, Vec<SingleDerivedPath>> =
        std::collections::BTreeMap::new();
    for df in derived_files {
        if matches!(df.derived_path, SingleDerivedPath::Built { .. }) {
            let d = depths.get(&df.build_path).copied().unwrap_or(u32::MAX);
            by_depth.entry(d).or_default().push(df.derived_path.clone());
        }
    }
    by_depth.into_values().collect()
}

/// Realise a placement set in waves, shallowest first, so every request goes
/// in over inputs an earlier wave already made valid: through a build's
/// socket a request over an unbuilt closure holds about twice the daemon
/// memory of the same request over a valid one. The realised
/// paths land in the client's memo, so the placement batch after this sends
/// nothing for them. A failed wave ends the waves and leaves the failure to
/// that batch, which reports it as before (a failed derivation is not built
/// twice in one run).
pub fn realise_in_waves(
    rpc_client: &BuilderRpcClient,
    store_dir: &StoreDir,
    derived_files: &[DerivedFile],
    depths: &HashMap<PathBuf, u32>,
) {
    let waves = placement_waves(derived_files, depths);
    if waves.len() < 2 {
        return;
    }
    let sizes: Vec<usize> = waves.iter().map(Vec::len).collect();
    eprintln!(
        "nix-ninja: placement in {} waves by graph depth, sizes {sizes:?}",
        waves.len()
    );
    // One line per finished wave, so progress and the daemon request rate are
    // read from the log: the sizes above count outputs, and the client memo
    // answers some of them without a request, so they bound the remaining
    // work without estimating it. Nothing else realises while the waves run
    // (the build has returned), so the counter's delta is this wave's.
    let total: usize = sizes.iter().sum();
    let (all_started, mut placed) = (std::time::Instant::now(), 0usize);
    for (i, wave) in waves.iter().enumerate() {
        let started = std::time::Instant::now();
        let calls_before = nix_builder_rpc_client::realise_calls();
        if let Err(e) = rpc_client.build_paths(store_dir, wave, Patience::Escalating) {
            eprintln!(
                "nix-ninja: placement wave {} of {} failed ({e}); the placement \
                 realise below reports it",
                i + 1,
                waves.len()
            );
            return;
        }
        placed += wave.len();
        eprintln!(
            "nix-ninja: placement wave {} of {} done: {} output(s), {} daemon \
             request(s), {} s; {placed} of {total} output(s) after {} s",
            i + 1,
            waves.len(),
            wave.len(),
            nix_builder_rpc_client::realise_calls() - calls_before,
            started.elapsed().as_secs(),
            all_started.elapsed().as_secs()
        );
    }
}

fn opaque_twin(df: &DerivedFile, store_path: &harmonia_store_path::StorePath) -> DerivedFile {
    DerivedFile::new(
        SingleDerivedPath::Opaque(store_path.clone()),
        df.build_path.clone(),
        df.rel_path.clone(),
    )
}

/// The outputs a set of placed links point at and nobody asked for. A
/// versioned library's aliases are stored as their link text (a sibling
/// name); when only an alias reaches the placement set, the library it
/// names must come too or the placed link dangles. One step: the caller
/// realises what this returns and asks again, so a chain of aliases
/// resolves one link per round.
pub fn link_targets_to_place(
    realised: &[DerivedFile],
    store_dir: &StoreDir,
    all_outputs: &HashMap<PathBuf, DerivedFile>,
    have: &rustc_hash::FxHashSet<PathBuf>,
) -> Vec<DerivedFile> {
    let mut out = Vec::new();
    let mut added = rustc_hash::FxHashSet::default();
    for df in realised {
        let object = df.absolute_path(store_dir);
        let Ok(target) = std::fs::read_link(&object) else {
            continue;
        };
        if target.is_absolute() || target.components().count() != 1 {
            continue;
        }
        let sibling = match df.build_path.parent() {
            Some(p) if !p.as_os_str().is_empty() => p.join(&target),
            _ => target.clone(),
        };
        if have.contains(&sibling) || !added.insert(sibling.clone()) {
            continue;
        }
        if let Some(t) = all_outputs.get(&sibling) {
            out.push(t.clone());
        }
    }
    out
}

/// Realises `derived_files` and places them under `prefix`. Returns how many
/// could not be built, which is above zero only under keep-going: each was
/// reported, and the others are in place.
pub fn symlink_derived_files(
    rpc_client: &BuilderRpcClient,
    store_dir: &StoreDir,
    prefix: &Path,
    derived_files: &[DerivedFile],
    all_outputs: &HashMap<PathBuf, DerivedFile>,
) -> Result<usize> {
    let mut derived_files: Vec<DerivedFile> = derived_files.to_vec();
    let mut store_paths = Vec::new();
    let mut scanned = 0;
    let keep_going = std::env::var("NIX_NINJA_KEEP_GOING").as_deref() == Ok("1");
    let mut failed = 0usize;
    // A placed link needs its target beside it, and the target may be an
    // output nobody requested (openfec: `all` names the alias phony, the
    // installer copies through it, and the library it pointed at was never
    // placed; configuration B). Realise, read the links, add
    // their targets, and go round until nothing new appears.
    loop {
        let derived_paths: Vec<_> = derived_files[scanned..]
            .iter()
            .map(|df| df.derived_path.clone())
            .collect();
        match rpc_client.build_paths(store_dir, &derived_paths, Patience::Escalating) {
            Ok(got) => store_paths.extend(got),
            // Under keep-going one failed output is that output's failure, not
            // the run's. The batch realise is where a local build's tasks are
            // actually built, so one failure there aborted the run and named
            // only the batch: no FAILED line, no count, and every other
            // requested target unreported (qtwebengine's devtools chain).
            // Each path is realised on its own; a failure is reported and
            // its output left unplaced.
            Err(e) if keep_going => {
                eprintln!("nix-ninja: batch realise failed under keep-going ({e}); realising each output alone");
                let mut kept: Vec<DerivedFile> = derived_files[..scanned].to_vec();
                for df in &derived_files[scanned..] {
                    match rpc_client.build_paths(
                        store_dir,
                        std::slice::from_ref(&df.derived_path),
                        Patience::Escalating,
                    ) {
                        Ok(mut one) if one.len() == 1 => {
                            store_paths.push(one.remove(0));
                            kept.push(df.clone());
                        }
                        Ok(_) => anyhow::bail!(
                            "realising {} returned no single path",
                            df.build_path.display()
                        ),
                        Err(e) => {
                            failed += 1;
                            eprintln!("nix-ninja: FAILED {}: {e}", df.build_path.display());
                        }
                    }
                }
                derived_files = kept;
            }
            Err(e) => return Err(e.into()),
        }
        let have: rustc_hash::FxHashSet<PathBuf> = derived_files
            .iter()
            .map(|df| df.build_path.clone())
            .collect();
        let realised: Vec<DerivedFile> = derived_files[scanned..]
            .iter()
            .zip(store_paths[scanned..].iter())
            .map(|(df, sp)| opaque_twin(df, sp))
            .collect();
        scanned = derived_files.len();
        let extra = link_targets_to_place(&realised, store_dir, all_outputs, &have);
        if extra.is_empty() {
            break;
        }
        eprintln!(
            "nix-ninja: placing {} link target(s) beside the requested outputs",
            extra.len()
        );
        derived_files.extend(extra);
    }
    place_realised(store_dir, prefix, &derived_files, &store_paths)?;
    Ok(failed)
}

/// Place realised outputs: the half of `symlink_derived_files` after the
/// daemon has answered, so a test can drive every placement route.
fn place_realised(
    store_dir: &StoreDir,
    prefix: &Path,
    derived_files: &[DerivedFile],
    store_paths: &[harmonia_store_path::StorePath],
) -> Result<()> {
    // Create new DerivedFiles with opaque store paths instead of placeholders
    let opaque_files: Vec<DerivedFile> = derived_files
        .iter()
        .zip(store_paths.iter())
        .map(|(df, store_path)| opaque_twin(df, store_path))
        .collect();

    // What configure left where an output lands is kept before anything is
    // written there, so a later pass can read it (configure_state). Never on
    // the compiler route, which keeps no record.
    if std::env::var_os("NIX_NINJA_NO_BUILD_DIR_SCAN").is_none() {
        crate::configure_state::keep_originals(
            prefix,
            opaque_files.iter().map(|d| d.build_path.as_path()),
        )?;
    }

    // Placeholder -> real outer path, by copy, and never exposed as the
    // placeholder first. A task output that names an outer output path
    // carries the placeholder (task.rs outer_rewrite_map); the build tree
    // needs the real one, and a store file is read-only, so such an output
    // is materialized as a rewritten copy. The first version symlinked
    // everything and then replaced the placeholder-carrying ones - a window
    // in which a parallel consumer reads the placeholder. Restore-needing
    // outputs are now written to a temp name and renamed into place, so
    // every visible state is post-restore; everything else stays a
    // symlink, created afterwards.
    // The window was real and was not bison's cause. This comment first
    // credited the temp-and-rename with fixing bison's 698-of-744
    // installcheck failure (PKGDATADIR left as the placeholder); the
    // failure recurred 2026-08-24 with the window closed, because a slim
    // LTO object carries its literals inside compressed, checksummed IR
    // that no byte rewrite can reach - measured both ways in
    // task.rs::scan_lto_flags. LTO compile tasks now never see a
    // placeholder; this restore stays correct for everything else.
    //
    // Local mode only. A run that submits its build as an output derivation
    // never holds the results, so its tasks are given the real paths and there
    // is nothing to restore (`NOTHING_IS_PLACED`).
    let restore = crate::task::outer_restore_map();
    // NIX_NINJA_DIAG: where each placement comes from. The question a
    // wrong placement raises is which registration won the node, and the
    // build log is the only place a sandboxed run can answer it.
    if std::env::var_os("NIX_NINJA_DIAG").is_some() {
        for df in &opaque_files {
            eprintln!(
                "nix-ninja: DIAG placing {} from {}",
                df.build_path.display(),
                df.absolute_path(store_dir).display()
            );
        }
    }
    // Links and trees, whose names may already be taken by the files.
    let mut others: Vec<&DerivedFile> = Vec::new();
    let mut placed = Ok(());
    let mut made = Made::default();
    let mut residue: Vec<(PathBuf, String)> = Vec::new();
    let mut announced = std::time::Instant::now();
    let items: Vec<(&DerivedFile, PathBuf)> = opaque_files
        .iter()
        .zip(store_paths)
        .map(|(df, store_path)| {
            // A derived file with a `rel_path` points into a store directory, so
            // the store path itself is not a file and the restore was skipped;
            // build_derived_files joins it for exactly this reason.
            let target = store_path.to_absolute_path(store_dir);
            let target = match &df.rel_path {
                Some(rel) => target.join(rel),
                None => target,
            };
            (df, target)
        })
        .collect();
    // Read and searched on four threads, a batch at a time so that few restored
    // files are held at once; written below in order, on this one. The 6,400
    // outputs of qemu 11.1.2 hold 1.26 GB and 0.5 GB of compressed sections.
    let read = items.chunks(PLACE_BATCH).flat_map(|batch| {
        crate::task::in_order_by_workers(batch, 4, |(_, target)| {
            Ok(restored_output(target, restore))
        })
        .unwrap_or_else(|e| vec![Err(e)])
    });
    for (done, ((df, target), read)) in items.iter().zip(read).enumerate() {
        // Every task has finished by now, so nothing else prints while this
        // loop reads the products of a large build.
        if announced.elapsed() >= std::time::Duration::from_secs(60) {
            eprintln!(
                "nix-ninja: still placing outputs, {done} of {} read",
                opaque_files.len()
            );
            announced = std::time::Instant::now();
        }
        let dest = prefix.join(&df.build_path);
        let bytes = match read? {
            Restored::Unchanged => None,
            Restored::File(bytes) => Some(bytes),
            Restored::Name => {
                others.push(df);
                continue;
            }
            // Neither guessed at nor built again: see `restored_output`.
            Restored::Residue(p) => {
                residue.push((df.build_path.clone(), p));
                continue;
            }
            Restored::Link(real) => {
                if let Some(parent) = dest.parent() {
                    made.dir(parent)?;
                }
                match std::fs::remove_file(&dest) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
                    _ => {}
                }
                std::os::unix::fs::symlink(real, &dest)?;
                continue;
            }
        };
        if placed.is_ok() {
            let parent = dest.parent().map_or(Ok(()), |p| made.dir(p));
            match parent.and_then(|()| place_file(target, &dest, bytes.as_deref())) {
                Ok(true) => {}
                Ok(false) => others.push(df),
                Err(e) => placed = Err(e),
            }
        }
    }
    // Residue outranks a placement error: it names the file the restore
    // could not reach, and returning the other error would lose the finding.
    if !residue.is_empty() {
        return Err(PlaceholderResidue(residue).into());
    }
    placed?;
    for tree in others
        .iter()
        .filter(|df| df.absolute_path(store_dir).is_dir())
    {
        crate::placed_before::make_way(&tree.build_path)?;
        let (from, to) = (tree.absolute_path(store_dir), prefix.join(&tree.build_path));
        if let Some(began) = crate::ninja_state::started() {
            clear_changed(&from, &to, began)?;
        }
    }
    create_symlinks(prefix, store_dir, others.iter().map(|df| &***df), true)?;
    refresh_placed_mtimes(prefix, store_dir, &others)?;
    Ok(())
}

/// How many outputs `place_realised` reads before it writes any of them.
const PLACE_BATCH: usize = 256;

/// What an output in the store becomes in the build directory.
enum Restored {
    /// It names no outer output, and is placed as it is.
    Unchanged,
    /// The same, for a link.
    Name,
    /// The text of a link, with the real outer path in it.
    Link(String),
    /// A file's bytes, with the real outer path in them.
    File(Vec<u8>),
    /// A placeholder is left that no swap reaches.
    Residue(String),
}

/// The output at `target` with its placeholders swapped for the outer paths.
///
/// A placeholder the whole-path and whole-hash swaps could not reach is
/// refused, neither guessed at nor built again. The driver used to re-run
/// itself with every task keyed to the real outer paths, which rebuilt the run
/// a second time (a whole package on the ninja route), and then to swap the
/// hash's surviving pieces in place, which compiler output proved cannot be
/// done from the bytes alone (a piece's edge matches its neighbor by chance).
/// A file still carrying it is not placed: it is wrong in a way nothing
/// downstream detects.
fn restored_output(target: &Path, restore: &[(String, String)]) -> Result<Restored> {
    // A link's own text can name an outer output (`alias_link_target`),
    // and no file read through the link shows it.
    if let Ok(text) = std::fs::read_link(target) {
        match crate::task::restore_placed(text.as_os_str().as_encoded_bytes(), restore) {
            Ok(None) => return Ok(Restored::Name),
            Ok(Some(real)) => return Ok(Restored::Link(String::from_utf8(real)?)),
            Err(p) => return Ok(Restored::Residue(p)),
        }
    }
    if restore.is_empty() {
        return Ok(Restored::Unchanged);
    }
    let known = crate::task::SEARCHED.lock().unwrap().take(target);
    if let Some(known) = known {
        return Ok(known.map_or(Restored::Unchanged, Restored::File));
    }
    if !target.is_file() {
        return Ok(Restored::Unchanged);
    }
    let Some(data) = crate::task::read_if_stand_in(target, restore)? else {
        return Ok(Restored::Unchanged);
    };
    Ok(match crate::task::restore_placed(&data, restore) {
        Ok(None) => Restored::Unchanged,
        Ok(Some(bytes)) => Restored::File(bytes),
        Err(p) => Restored::Residue(p),
    })
}

/// Outputs left unplaced because the restore could not reach their
/// placeholder (`task::placeholder_residue`). `cli::run` fails the run with
/// it; nothing is built again. Only the placement in this file
/// scans, so an output placed by the dynamic or outer-stage paths is not
/// covered.
#[derive(Debug)]
pub struct PlaceholderResidue(pub Vec<(PathBuf, String)>);

impl std::fmt::Display for PlaceholderResidue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "outer-output placeholder survived the restore in")?;
        for (path, placeholder) in &self.0 {
            write!(f, " {} ({placeholder})", path.display())?;
        }
        Ok(())
    }
}

impl std::error::Error for PlaceholderResidue {}

/// Places one built file as bytes of its own with a time of its own, because
/// `make` stats through a symlink and nix gives every store file mtime 1.
/// False, and nothing done, for a directory.
///
/// A symlink into the store is right for identity and wrong for anything
/// `make` will stat: the object reads as older than every source, so the
/// whole tree is out of date on every pass. Measured across one round -
/// guile 135 objects compiled once, gnutar 199 compiled twice, bison 166
/// compiled four times, uniform within each package and tracking how many
/// passes that package's build makes. guile is the control: a package walked
/// once shows no repetition.
///
/// It is not only wasted work. A target that reads out of date is RELINKED
/// during `installcheck`, so at `-j24` two jobs link it at once and something
/// execs it mid-write - ETXTBSY - while at `-j1` the testsuite runs against a
/// tree `make` is still rebuilding and fails broadly with a perfectly good
/// binary. One cause at two widths.
///
/// Setting the symlink's own time cannot work, which is the obvious cheaper
/// fix: `utimensat` with `AT_SYMLINK_NOFOLLOW` sets the link, and `stat`
/// follows. Measured - `lstat` reads the new time and `stat` still reads 1.
///
/// So the bytes are placed instead, by REFLINK where the filesystem supports
/// it: copy-on-write costs no data blocks and lands with a fresh mtime, and
/// the store path stays the identity per-TU resumability rests on. Falls back
/// to a real copy across devices (`EXDEV`) or on a filesystem without it.
///
/// The time must be now rather than a sentinel. A sentinel above 1 satisfies
/// the comparison against store sources at mtime 1 and fails against a
/// generated source carrying a real time; `make`'s treatment of equal
/// timestamps also varies, so a fix that lands equal rather than newer takes
/// four passes to two and reads as a partial success. The acceptance test is
/// bison reaching one, with guile as the floor.
///
/// `bytes` is the content where it is not the store file's own (a restored
/// placeholder). The file is written beside `dest` and renamed over it, a link
/// a run before left there included, so no reader sees part of it.
///
/// The mode is the store file's plus owner write. The store's mode alone
/// leaves a read-only file in a writable build tree, so a later step cannot
/// replace it; a new file's mode alone drops the execute bit of a generated
/// script.
fn place_file(src: &Path, dest: &Path, bytes: Option<&[u8]>) -> std::io::Result<bool> {
    static DIAG: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var_os("NIX_NINJA_DIAG").is_some());
    let failed = |e: std::io::Error| {
        std::io::Error::new(e.kind(), format!("placing {}: {e}", dest.display()))
    };
    let from = std::fs::File::open(src).map_err(failed)?;
    let source = from.metadata().map_err(failed)?;
    if source.is_dir() {
        return Ok(false);
    }
    if *DIAG {
        eprintln!(
            "nix-ninja: DIAG refresh copies {} from {}",
            dest.display(),
            src.display()
        );
    }
    let tmp = unique_sibling(dest);
    let write = || {
        let to = std::fs::File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&tmp)?;
        let read = match bytes {
            Some(bytes) => {
                to.write_all_at(bytes, 0)?;
                &to
            }
            // Its first page is in memory, and the new file's may not be.
            None => {
                clone_or_copy(&from, &source, &to)?;
                &from
            }
        };
        scrub_placed_runpath(read, &to, dest.parent().unwrap_or(Path::new("")))?;
        let mut mode = source.permissions();
        mode.set_mode(mode.mode() | 0o200);
        to.set_permissions(mode)?;
        std::fs::rename(&tmp, dest)
    };
    write().map(|()| true).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        failed(e)
    })
}

/// Removes each file below `now` that the step's directory `tree` holds with
/// other bytes: the step wrote over what configure left there. One written
/// since the run began was placed by the run, under its own name.
fn clear_changed(tree: &Path, now: &Path, began: std::time::SystemTime) -> std::io::Result<()> {
    let there = match std::fs::read_dir(now) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        there => there?,
    };
    for entry in there {
        let entry = entry?;
        let (made, now) = (tree.join(entry.file_name()), entry.path());
        let Ok(new) = std::fs::metadata(&made) else {
            continue;
        };
        if entry.file_type()?.is_dir() {
            if new.is_dir() {
                clear_changed(&made, &now, began)?;
            }
        } else if new.is_file() && entry.metadata()?.modified()? < began {
            let is_same = std::fs::metadata(&now).is_ok_and(|m| m.len() == new.len())
                && std::fs::read(&now)? == std::fs::read(&made)?;
            if !is_same {
                std::fs::remove_file(&now)?;
            }
        }
    }
    Ok(())
}

/// Gives the files of every placed tree what `place_file` gives a file.
/// `create_symlinks` links a directory input's contents rather than the
/// directory, and each of those links reads as mtime 1. Left so, an autogen or
/// syncqt tree is older than every source and is made again on every pass.
///
/// A placed link that is not a tree is a NAME: `libfoo.so` and `libfoo.so.1`
/// point at a sibling, `libfoo.so.1.2.3`, and stay links.
fn refresh_placed_mtimes(
    prefix: &Path,
    store_dir: &StoreDir,
    files: &[&DerivedFile],
) -> std::io::Result<()> {
    for df in files {
        let src = df.absolute_path(store_dir);
        if src.is_dir() {
            refresh_tree_mtimes(&src, &prefix.join(&df.build_path))?;
        }
    }
    Ok(())
}

/// Every file placed under a directory input, walked in step with the
/// per-file links `create_symlinks` wrote for it.
///
/// The links point into the store object, so each one answers
/// `placement_is_ours` on its own; a file the build tree already held was
/// skipped at placement and is a real file rather than a link, so it is
/// skipped here too and keeps the time it has.
fn refresh_tree_mtimes(src: &Path, dest: &Path) -> std::io::Result<()> {
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let from = entry.path();
        let to = dest.join(entry.file_name());
        if entry.file_type()?.is_symlink() && to.is_symlink() {
            // A name, as it is in the tree: what it leads to is seen to there.
        } else if from.is_dir() {
            refresh_tree_mtimes(&from, &to)?;
        } else if to.is_symlink() {
            if placement_is_ours(&to, &from) {
                place_file(&from, &to, None)?;
            }
        } else {
            // One that was placed as a copy has the time of the store, and may
            // be written.
            let (is, was) = (std::fs::metadata(&to)?, entry.metadata()?);
            let same = (is.mtime(), is.len()) == (was.mtime(), was.len());
            if same && is.mode() & 0o200 != 0 {
                std::fs::File::open(&to)?.set_modified(std::time::SystemTime::now())?;
            }
        }
    }
    Ok(())
}

/// This symlink is the one this placement created, rather than a name the
/// build put there.
///
/// A versioned shared library is the case that makes the distinction real:
/// `libfoo.so` and `libfoo.so.1` are aliases of `libfoo.so.1.2.3` pointing at
/// a sibling. Replacing those with content loses the soname relationship,
/// freezes each copy at the bytes it held when the copy was taken, and makes
/// CMake's install-time RPATH rewrite skip them, because CMake believes it
/// created a link there and a link has no RPATH of its own to rewrite. Three
/// real files of identical size where there should be one file and two links
/// is the signature.
///
/// So the target is asked where it actually points rather than the caller's
/// list being trusted. An alias resolves to a sibling and is left alone.
fn placement_is_ours(dest: &Path, src: &Path) -> bool {
    // The source is asked first, and the canonical comparison below cannot
    // answer this. A link edge declares all three of `libfoo.so.1.2.3`,
    // `libfoo.so.1` and `libfoo.so` as outputs, so each is a `DerivedFile` and
    // the two aliases are stored as symlinks. Placing one and then copying it
    // resolves both sides of that comparison to the same real library, so the
    // comparison says yes and the alias becomes a third copy - which is the
    // defect, not a case the comparison excludes.
    //
    // An output that is a link in the store is a NAME. Materializing it as
    // content is what loses the soname relationship, so it is refused on the
    // source's own type rather than on where anything resolves to.
    if !std::fs::symlink_metadata(src).is_ok_and(|m| !m.file_type().is_symlink()) {
        return false;
    }
    // Placement writes the source's own path as the link's text.
    if std::fs::read_link(dest).is_ok_and(|text| text == src) {
        return true;
    }
    match (real_path(dest), real_path(src)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// Shares `from`'s blocks with `to`, or copies its bytes.
///
/// `FICLONE` is the same ioctl `cp --reflink` uses. It fails with `EXDEV`
/// across devices and `EOPNOTSUPP` on a filesystem without copy-on-write,
/// and both are ordinary rather than exceptional - the fallback is a plain
/// copy, which is correct and only costs the bytes.
///
/// A file built a moment ago is copied to begin with. Its blocks are not on
/// the disk yet, and sharing them has btrfs write them out first: 0.19 ms
/// against 0.05 for 90 KB, 4.0 against 1.5 for 8 MB. Sharing one that has
/// settled takes half the time of a copy.
fn clone_or_copy(
    mut from: &std::fs::File,
    source: &std::fs::Metadata,
    mut to: &std::fs::File,
) -> std::io::Result<()> {
    use std::os::unix::io::AsRawFd;
    const FICLONE: libc::c_ulong = 0x4004_9409;
    // The kernel writes out what has been in memory for 30 seconds.
    let now = std::time::SystemTime::UNIX_EPOCH.elapsed();
    let fresh = now.is_ok_and(|now| source.ctime() + 30 > now.as_secs() as i64);
    if source.len() <= COPY_FRESH && (fresh || source.len() <= COPY_SMALL) {
        let mut bytes = vec![0u8; source.len().min(128 * 1024) as usize];
        loop {
            match from.read(&mut bytes)? {
                0 => return Ok(()),
                n => to.write_all(&bytes[..n])?,
            }
        }
    }
    // SAFETY: both descriptors are open for the length of the call.
    if unsafe { libc::ioctl(to.as_raw_fd(), FICLONE, from.as_raw_fd()) } != 0 {
        std::io::copy(&mut from, &mut to)?;
    }
    Ok(())
}

/// The longest file copied where its blocks could be shared.
const COPY_FRESH: u64 = 8 * 1024 * 1024;

/// The longest that is copied at any age. On btrfs a block takes 5 us to copy
/// and 8 to share; two take as long either way.
const COPY_SMALL: u64 = 4 * 1024;

/// Drop from a placed ELF file's runpath every absolute entry that repeats
/// the expansion of an earlier `$ORIGIN` entry against `dir`, the directory
/// the file is placed in.
///
/// The task binary resolves a needed library through a `$ORIGIN` climb into
/// the build tree and appends that directory as an absolute entry as well
/// (weston's plugins: `$ORIGIN/../frontend` then `/build/source/build/frontend`).
/// The fixup's `patchelf --shrink-rpath` keeps it, since the library is
/// there, and the audit then refuses the installed file for naming `/build`.
/// Every other entry, empty and `$ORIGIN` included, stays in place and in
/// order. The string is rewritten in place, NUL-padded to its old length,
/// the way meson's depfixer does; the rest of the file and its mode are
/// untouched.
///
/// The drop changes no lookup in the build tree: the loader reaches that
/// directory through the earlier `$ORIGIN` entry first. That holds while
/// the lexical expansion and the kernel's agree, which a symlinked
/// directory between the file and the climb's target would break.
///
/// `Ok` for anything the scrub does not apply to (not ELF64 little-endian,
/// not an executable or shared library, no runpath, nothing to drop); `Err`
/// from the read or the write. `read` holds the same header and tables as
/// `write`, the file being placed.
///
/// DEFER(a refused install naming a deepened task build dir): the
/// expansion assumes the placed file's dir is the one the task ran in.
/// DEFER(an ELF32 output refused for the same entry): ELF64 only.
fn scrub_placed_runpath(
    read: &std::fs::File,
    write: &std::fs::File,
    dir: &Path,
) -> std::io::Result<()> {
    let Some(head) = linked_elf_head(read)? else {
        return Ok(());
    };
    let Some((off, old)) = runpath_string(read, &head)? else {
        return Ok(());
    };
    let Some(new) = std::str::from_utf8(&old)
        .ok()
        .and_then(|old| scrub_runpath(old, dir))
    else {
        return Ok(());
    };
    let mut bytes = new.into_bytes();
    bytes.resize(old.len(), 0);
    write.write_all_at(&bytes, off)
}

/// The header of an ELF64 little-endian executable or shared library, None for
/// any other file. An object carries no runpath, and objects are most of what
/// is placed, so they are never read whole.
fn linked_elf_head(f: &std::fs::File) -> std::io::Result<Option<[u8; 0x40]>> {
    let mut head = [0u8; 0x40];
    match f.read_exact_at(&mut head, 0) {
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        r => r?,
    }
    // e_type: ET_EXEC 2, ET_DYN 3.
    let linked = matches!(u16::from_le_bytes([head[0x10], head[0x11]]), 2 | 3);
    Ok((crate::task::is_elf64_le(&head) && linked).then_some(head))
}

/// The file offset and bytes of an ELF64 little-endian file's `DT_RUNPATH`
/// string (else `DT_RPATH`), mapped through the `PT_LOAD` segments the way the
/// loader maps `DT_STRTAB`; `None` for anything the walk cannot read. Only the
/// tables on the way are read: the rest of a library can be tens of megabytes.
fn runpath_string(f: &std::fs::File, head: &[u8; 0x40]) -> std::io::Result<Option<(u64, Vec<u8>)>> {
    let len = f.metadata()?.len();
    let window = |off: u64, n: u64| -> std::io::Result<Option<Vec<u8>>> {
        if off.checked_add(n).is_none_or(|end| end > len) {
            return Ok(None);
        }
        let mut bytes = vec![0u8; n as usize];
        f.read_exact_at(&mut bytes, off)?;
        Ok(Some(bytes))
    };
    let word = |b: &[u8], at: usize| u64::from_le_bytes(b[at..at + 8].try_into().unwrap());
    let half = |at: usize| u16::from_le_bytes([head[at], head[at + 1]]);
    // Elf64_Phdr, 0x38 bytes: p_type u32 at +0, p_offset +8, p_vaddr +0x10,
    // p_filesz +0x20.
    let (entry, count) = (half(0x36), half(0x38));
    if entry < 0x38 {
        return Ok(None);
    }
    let table = window(word(head, 0x20), u64::from(entry) * u64::from(count))?;
    let segments = |kind: u8| {
        let entries = table.iter().flat_map(|t| t.chunks_exact(entry.into()));
        entries.filter(move |p| p[..4] == [kind, 0, 0, 0])
    };
    let Some(dynamic) = segments(2).next() else {
        return Ok(None);
    };
    let Some(dynamic) = window(word(dynamic, 8), word(dynamic, 0x20))? else {
        return Ok(None);
    };
    // Elf64_Dyn: d_tag at +0, d_val at +8. DT_STRTAB is an address; the
    // runpath tags are offsets into that table.
    let (mut strtab, mut runpath, mut rpath) = (None, None, None);
    for e in dynamic.as_chunks::<16>().0 {
        match word(e, 0) {
            0 => break,
            5 => strtab = Some(word(e, 8)),
            29 => runpath = Some(word(e, 8)),
            15 => rpath = Some(word(e, 8)),
            _ => {}
        }
    }
    let address = strtab
        .zip(runpath.or(rpath))
        .and_then(|(t, s)| t.checked_add(s));
    let off = address.and_then(|at| {
        segments(1).find_map(|p| {
            let into = at.checked_sub(word(p, 0x10))?;
            (into < word(p, 0x20)).then(|| word(p, 8).checked_add(into))?
        })
    });
    let Some(off) = off else {
        return Ok(None);
    };
    let mut n = 4096;
    loop {
        let rest = len.saturating_sub(off);
        let Some(mut bytes) = window(off, rest.min(n))? else {
            return Ok(None);
        };
        if let Some(end) = bytes.iter().position(|&b| b == 0) {
            bytes.truncate(end);
            return Ok(Some((off, bytes)));
        }
        if n >= rest {
            return Ok(None);
        }
        n *= 2;
    }
}

/// `runpath` without each absolute entry equal to the lexical expansion of
/// an earlier `$ORIGIN` entry against `dir`; `None` when nothing is dropped.
pub(crate) fn scrub_runpath(runpath: &str, dir: &Path) -> Option<String> {
    let mut origins: Vec<PathBuf> = Vec::new();
    let mut kept: Vec<&str> = Vec::new();
    let mut dropped = false;
    for e in runpath.split(':') {
        let rest = e
            .strip_prefix("$ORIGIN")
            .or_else(|| e.strip_prefix("${ORIGIN}"))
            .filter(|r| r.is_empty() || r.starts_with('/'));
        if let Some(rest) = rest {
            let climb = Path::new(rest.trim_start_matches('/'));
            origins.push(crate::task::lexical_join(dir, climb));
        } else if e.starts_with('/') && origins.iter().any(|o| o == Path::new(e)) {
            dropped = true;
            continue;
        }
        kept.push(e);
    }
    dropped.then(|| kept.join(":"))
}

#[cfg(test)]
mod scrub_runpath_tests {
    use super::{place_realised, scrub_runpath, SingleDerivedPath};
    use crate::derived::DerivedFile;
    use harmonia_store_path::StoreDir;
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    #[test]
    fn only_a_later_absolute_repeat_of_an_origin_expansion_is_dropped() {
        let dir = Path::new("/b/plugin");
        let cases: &[(&str, Option<&str>)] = &[
            // weston's shape: the climb, the store entries, the repeat.
            (
                "$ORIGIN/../frontend:/s/lib:/b/frontend",
                Some("$ORIGIN/../frontend:/s/lib"),
            ),
            (
                "${ORIGIN}/../frontend:/b/frontend",
                Some("${ORIGIN}/../frontend"),
            ),
            ("$ORIGIN:::/b/plugin", Some("$ORIGIN::")),
            // An absolute entry ahead of the climb is a first occurrence.
            ("/b/frontend:$ORIGIN/../frontend", None),
            // An empty entry is not `$ORIGIN`, whatever the loader does with it.
            (":/b/plugin", None),
            // Read as `$ORIGIN` + `AL/../..`, this would land on /b/frontend.
            ("$ORIGINAL/../../frontend:/b/frontend", None),
            ("$ORIGIN/../frontend:/b/other", None),
            ("/s/lib", None),
        ];
        for (runpath, want) in cases {
            assert_eq!(scrub_runpath(runpath, dir).as_deref(), *want, "{runpath}");
        }
    }

    fn have(tool: &str) -> bool {
        Command::new(tool).arg("--version").output().is_ok()
    }

    /// `readelf -d`'s runpath (or rpath) line: a reader independent of the
    /// one under test.
    fn readelf_runpath(f: &Path) -> String {
        let out = Command::new("readelf").arg("-d").arg(f).output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        text.lines()
            .find(|l| l.contains("(RUNPATH)") || l.contains("(RPATH)"))
            .and_then(|l| Some(l.split_once('[')?.1.trim_end_matches(']').to_string()))
            .unwrap_or_else(|| panic!("no runpath in {}: {text}", f.display()))
    }

    /// `$out` for the restore arm, and the placeholder a task output carries
    /// in its place (`outer_rewrite_map`, which hashes the output name).
    const OUT: &str = "/nix/store/0123456789abcdfghijklmnpqrsvwxyz-wtest-1";

    fn with_out<T>(out: Option<&str>, f: impl FnOnce() -> T) -> T {
        let _env = crate::task::OUT_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        match out {
            Some(o) => {
                std::env::set_var("outputs", "out");
                std::env::set_var("out", o);
            }
            None => {
                std::env::remove_var("outputs");
                std::env::remove_var("out");
            }
        }
        let r = f();
        std::env::remove_var("outputs");
        std::env::remove_var("out");
        r
    }

    fn placeholder() -> String {
        with_out(Some(OUT), crate::task::outer_rewrite_map)[0]
            .1
            .clone()
    }

    /// Link with gcc into a store-shaped dir (read-only, as the store is)
    /// and place it through `place_realised`, the half of
    /// `symlink_derived_files` after the daemon answers, so production picks
    /// the route: a link refreshed into bytes, a `$ORIGIN`-relative copy, or
    /// a placeholder restore when `out` is set.
    fn place(
        d: &Path,
        tag: &str,
        args: &[&str],
        build_path: &str,
        out: Option<&str>,
    ) -> (PathBuf, PathBuf) {
        let store_root = d.join("store");
        std::fs::create_dir_all(&store_root).unwrap();
        let unit = "int f(void) { return 1; }\nint main(void) { return f(); }\n";
        std::fs::write(d.join("x.c"), unit).unwrap();
        let src = store_root.join(format!(
            "1ccccccccccccccccccccccccccccccc-ninja-build-{tag}"
        ));
        let st = Command::new("gcc")
            .args(args)
            .arg(d.join("x.c"))
            .arg("-o")
            .arg(&src)
            .status()
            .unwrap();
        assert!(st.success(), "gcc {args:?}");
        let ro = std::fs::Permissions::from_mode(0o555);
        std::fs::set_permissions(&src, ro).unwrap();
        let store_dir = StoreDir::new(&store_root).unwrap();
        let df = DerivedFile::from_encoded(&store_dir, &format!("{}:{build_path}:", src.display()))
            .unwrap();
        let SingleDerivedPath::Opaque(sp) = df.derived_path.clone() else {
            unreachable!("an encoded store file is opaque")
        };
        let build = d.join("build");
        std::fs::create_dir_all(&build).unwrap();
        with_out(out, || place_realised(&store_dir, &build, &[df], &[sp])).unwrap();
        let dest = build.join(build_path);
        assert!(!dest.is_symlink(), "{build_path} was placed as bytes");
        (src, dest)
    }

    fn scratch(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("nn-rps-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    /// The bytes differ only inside one window shorter than `max`.
    fn differ_within(a: &[u8], b: &[u8], max: usize) -> bool {
        let diff: Vec<usize> = (0..a.len()).filter(|&i| a[i] != b[i]).collect();
        a.len() == b.len() && diff.last().is_some_and(|l| l - diff[0] < max)
    }

    /// plasma-workspace's `lookandfeeltool`, a link into the package's own
    /// `$out`: placed naming the real path, over what the build dir held.
    #[test]
    fn a_link_into_the_outer_output_is_placed_restored() {
        let d = scratch("outlink");
        let object = d.join("store/1ccccccccccccccccccccccccccccccc-ninja-build-link");
        std::fs::create_dir_all(object.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(format!("{}/bin/tool", placeholder()), &object).unwrap();
        let store_dir = StoreDir::new(d.join("store")).unwrap();
        let df = DerivedFile::from_encoded(&store_dir, &format!("{}:sub/tool:", object.display()))
            .unwrap();
        let SingleDerivedPath::Opaque(sp) = df.derived_path.clone() else {
            unreachable!("an encoded store file is opaque")
        };
        let build = d.join("build");
        std::fs::create_dir_all(build.join("sub")).unwrap();
        std::fs::write(build.join("sub/tool"), "configure's").unwrap();
        with_out(Some(OUT), || {
            place_realised(&store_dir, &build, &[df], &[sp])
        })
        .unwrap();
        assert_eq!(
            std::fs::read_link(build.join("sub/tool")).unwrap(),
            Path::new(OUT).join("bin/tool")
        );
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// Every shape an output has, over what an earlier run left: a file and a
    /// header are bytes with a new time, a file built just now and one from
    /// long ago alike; a link that names a sibling stays one; a tree's files
    /// are bytes, and what the build tree has in it stays.
    #[test]
    fn each_shape_of_output_is_placed_as_itself() {
        let d = scratch("shapes");
        let store_root = d.join("store");
        let build = d.join("build");
        std::fs::create_dir_all(store_root.join("deep")).unwrap();
        std::fs::create_dir_all(build.join("tree")).unwrap();
        let store_dir = StoreDir::new(&store_root).unwrap();
        let object = |name: &str| {
            store_root.join(format!(
                "1ccccccccccccccccccccccccccccccc-ninja-build-{name}"
            ))
        };
        let one = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1);
        let old = |p: &Path| {
            let f = std::fs::File::options().write(true).open(p).unwrap();
            f.set_modified(one).unwrap();
            std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o444)).unwrap();
        };
        for (name, bytes) in [("x.o", vec![7u8; 300_000]), ("gen.h", b"h".to_vec())] {
            std::fs::write(object(name), bytes).unwrap();
            old(&object(name));
        }
        std::os::unix::fs::symlink("x.o", object("alias")).unwrap();
        std::fs::create_dir_all(object("tree").join("sub")).unwrap();
        for name in ["sub/a", "kept"] {
            std::fs::write(object("tree").join(name), "the store's").unwrap();
            old(&object("tree").join(name));
        }
        std::fs::write(build.join("tree/kept"), "the build's").unwrap();
        std::os::unix::fs::symlink("/nonexistent", build.join("x.o")).unwrap();
        let (mut files, mut paths) = (Vec::new(), Vec::new());
        for (name, at) in [
            ("tree", "tree"),
            ("alias", "lib/alias"),
            ("x.o", "x.o"),
            ("gen.h", "inc/gen.h"),
        ] {
            let encoded = format!("{}:{at}:", object(name).display());
            let df = DerivedFile::from_encoded(&store_dir, &encoded).unwrap();
            let SingleDerivedPath::Opaque(sp) = df.derived_path.clone() else {
                unreachable!("an encoded store file is opaque")
            };
            files.push(df);
            paths.push(sp);
        }
        for _ in 0..2 {
            with_out(None, || place_realised(&store_dir, &build, &files, &paths)).unwrap();
            for (at, bytes) in [
                ("x.o", &[7u8; 300_000][..]),
                ("inc/gen.h", b"h"),
                ("tree/sub/a", b"the store's"),
            ] {
                let md = std::fs::symlink_metadata(build.join(at)).unwrap();
                assert!(md.is_file() && md.modified().unwrap() > one, "{at}");
                assert_eq!(md.permissions().mode() & 0o777, 0o644, "{at}");
                assert_eq!(std::fs::read(build.join(at)).unwrap(), bytes, "{at}");
            }
            let alias = std::fs::read_link(build.join("lib/alias")).unwrap();
            assert_eq!(alias, Path::new("x.o"));
            let kept = std::fs::read_to_string(build.join("tree/kept")).unwrap();
            assert_eq!(kept, "the build's");
        }
        let left: Vec<_> = std::fs::read_dir(&build).unwrap().flatten().collect();
        assert_eq!(left.len(), 4, "nothing written beside them stays: {left:?}");
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// A file whose blocks have settled is shared, one built just now is
    /// copied, and both are the same file.
    #[test]
    fn shared_or_copied_the_bytes_are_the_same() {
        let d = scratch("clone");
        std::fs::create_dir_all(&d).unwrap();
        let bytes: Vec<u8> = (0..500_000u32).map(|i| (i % 253) as u8).collect();
        std::fs::write(d.join("a"), &bytes).unwrap();
        std::fs::write(d.join("empty"), b"").unwrap();
        std::fs::File::create(d.join("long"))
            .and_then(|f| f.set_len(super::COPY_FRESH + 1))
            .unwrap();
        for name in ["a", "empty", "long"] {
            let from = std::fs::File::open(d.join(name)).unwrap();
            let to = std::fs::File::create(d.join("to")).unwrap();
            super::clone_or_copy(&from, &from.metadata().unwrap(), &to).unwrap();
            let same = std::fs::read(d.join("to")).unwrap() == std::fs::read(d.join(name)).unwrap();
            assert!(same, "{name}");
        }
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// Outputs are read on several threads, a batch at a time. Each is placed
    /// with its own bytes, and the refused ones are named in the order given.
    #[test]
    fn outputs_read_in_batches_keep_their_places() {
        let fake = placeholder();
        let d = scratch("batches");
        let store_root = d.join("store");
        std::fs::create_dir_all(&store_root).unwrap();
        let store_dir = StoreDir::new(&store_root).unwrap();
        let count = super::PLACE_BATCH + 3;
        let torn = [0, super::PLACE_BATCH, count - 1];
        let (mut files, mut paths) = (Vec::new(), Vec::new());
        for i in 0..count {
            let src = store_root.join(format!("1ccccccccccccccccccccccccccccccc-ninja-build-{i}"));
            let text = match i {
                _ if torn.contains(&i) => format!("{i} {}", &fake[..30]),
                _ if i % 2 == 0 => format!("{i} {fake}"),
                _ => format!("{i}"),
            };
            std::fs::write(&src, text).unwrap();
            let df = DerivedFile::from_encoded(&store_dir, &format!("{}:o/{i}:", src.display()))
                .unwrap();
            let SingleDerivedPath::Opaque(sp) = df.derived_path.clone() else {
                unreachable!("an encoded store file is opaque")
            };
            files.push(df);
            paths.push(sp);
        }
        let build = d.join("build");
        std::fs::create_dir_all(&build).unwrap();
        let err = with_out(Some(OUT), || {
            place_realised(&store_dir, &build, &files, &paths)
        })
        .unwrap_err();
        let refused = &err.downcast_ref::<super::PlaceholderResidue>().unwrap().0;
        let named: Vec<_> = refused.iter().map(|(p, _)| p.clone()).collect();
        assert_eq!(named, torn.map(|i| PathBuf::from(format!("o/{i}"))));
        for i in 0..count {
            let got = std::fs::read_to_string(build.join(format!("o/{i}")));
            match i {
                _ if torn.contains(&i) => assert!(got.is_err(), "{i} was placed"),
                _ if i % 2 == 0 => assert_eq!(got.unwrap(), format!("{i} {OUT}")),
                _ => assert_eq!(got.unwrap(), format!("{i}")),
            }
        }
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// zziplib's `zzipmmapped.pc` through placement: upstream's `sed` renamed
    /// the output inside its own path, so only the placeholder's hash is
    /// whole. It is placed restored to the real hash, not refused.
    #[test]
    fn a_renamed_placeholder_path_is_placed_restored() {
        let fake = placeholder();
        let renamed = fake.replace("-wtest-1", "-zzipmmapped-1");
        assert_ne!(renamed, fake, "control: the name part was renamed");
        let d = scratch("renamed");
        let store_root = d.join("store");
        std::fs::create_dir_all(&store_root).unwrap();
        let src = store_root.join("1ccccccccccccccccccccccccccccccc-ninja-build-renamed");
        std::fs::write(&src, format!("prefix={renamed}\n")).unwrap();
        std::fs::set_permissions(&src, std::fs::Permissions::from_mode(0o444)).unwrap();
        let store_dir = StoreDir::new(&store_root).unwrap();
        let df = DerivedFile::from_encoded(
            &store_dir,
            &format!("{}:zzip/zzipmmapped.pc:", src.display()),
        )
        .unwrap();
        let SingleDerivedPath::Opaque(sp) = df.derived_path.clone() else {
            unreachable!("an encoded store file is opaque")
        };
        let build = d.join("build");
        std::fs::create_dir_all(&build).unwrap();
        with_out(Some(OUT), || {
            place_realised(&store_dir, &build, &[df], &[sp])
        })
        .expect("placed, not refused for residue");
        let got = std::fs::read_to_string(build.join("zzip/zzipmmapped.pc")).unwrap();
        assert_eq!(
            got,
            format!("prefix={}\n", OUT.replace("-wtest-1", "-zzipmmapped-1"))
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_placed_library_loses_the_build_tree_repeat_and_nothing_else() {
        if !have("gcc") || !have("readelf") {
            eprintln!("SKIP: gcc and readelf are both needed to link a real library");
            return;
        }
        // The non-PIE executable is ET_EXEC with its first PT_LOAD at
        // 0x400000 against file offset 0, so `.dynstr`'s address and file
        // offset differ; in a shared library they coincide. p_paddr equals
        // p_vaddr in anything ld emits, so reading one for the other is not
        // a defect these arms can see.
        let fake = placeholder();
        for (tag, dtags, exec, restored) in [
            ("runpath", "--enable-new-dtags", false, false),
            ("rpath", "--disable-new-dtags", false, false),
            ("exec", "--enable-new-dtags", true, false),
            // weston's plugins: the stdenv self-rpath arrives as the `out`
            // placeholder, so the file takes the restore route.
            ("restored", "--enable-new-dtags", false, true),
        ] {
            let d = scratch(tag);
            let repeat = format!("{}/build/frontend", d.display());
            let mid = if restored {
                format!("{fake}/lib")
            } else {
                "/s/lib".into()
            };
            let flag = format!("-Wl,{dtags},-rpath,$ORIGIN/../frontend:{mid}:{repeat}");
            let args: &[&str] = if exec {
                &["-no-pie", &flag]
            } else {
                &["-shared", "-fPIC", &flag]
            };
            let out = restored.then_some(OUT);
            let (src, dest) = place(&d, tag, args, "plugin/x", out);
            if exec {
                let h = Command::new("readelf")
                    .arg("-h")
                    .arg(&src)
                    .output()
                    .unwrap();
                let h = String::from_utf8_lossy(&h.stdout).into_owned();
                assert!(h.contains("EXEC (Executable file)"), "{tag}: {h}");
            }
            let before = readelf_runpath(&src);
            let after = readelf_runpath(&dest);
            // Control: the real linker wrote the shape the scrub is for.
            let shape = format!("$ORIGIN/../frontend:{mid}:{repeat}");
            assert!(before.contains(&shape), "{tag}: {before}");
            let want: Vec<&str> = before.split(':').filter(|e| *e != repeat).collect();
            let want = want.join(":").replace(&fake, OUT);
            assert_eq!(after, want, "{tag}: only the repeat goes");
            // The restore's swap lies inside the same string, so one window
            // still holds every changed byte.
            let (a, b) = (std::fs::read(&src).unwrap(), std::fs::read(&dest).unwrap());
            assert!(
                differ_within(&a, &b, before.len()),
                "{tag}: only the string moved"
            );
            let _ = std::fs::remove_dir_all(&d);
        }
    }

    /// Only the tables on the way to the string are read, so a string longer
    /// than one read still comes whole, and a file cut short, or whose tables
    /// point past its end, is one that has none and not an error.
    #[test]
    fn a_long_runpath_is_read_whole_and_a_cut_file_has_none() {
        if !have("gcc") || !have("readelf") {
            eprintln!("SKIP: gcc and readelf are both needed to link a real library");
            return;
        }
        let d = scratch("long");
        // In a build the linker's wrapper drops a path outside the store and
        // the temporary directory.
        let long = format!("{}/{}", d.display(), "x".repeat(9000));
        let flag = format!("-Wl,--enable-new-dtags,-rpath,{long}");
        let (src, _) = place(&d, "long", &["-shared", "-fPIC", &flag], "x.so", None);
        let read = |path: &Path| {
            let f = std::fs::File::open(path).unwrap();
            let head = super::linked_elf_head(&f).unwrap().expect("linked");
            super::runpath_string(&f, &head).unwrap()
        };
        let bytes = std::fs::read(&src).unwrap();
        let (off, got) = read(&src).expect("a runpath");
        assert!(String::from_utf8_lossy(&got).contains(&long));
        assert_eq!(bytes[off as usize..][..got.len()], got);
        assert_eq!(bytes[off as usize + got.len()], 0);
        let cut = d.join("cut");
        for keep in [0x40, 0x100, off as usize + 5000] {
            std::fs::write(&cut, &bytes[..keep]).unwrap();
            assert_eq!(read(&cut), None, "cut at {keep}");
        }
        let mut far = bytes.clone();
        far[0x20..0x28].copy_from_slice(&u64::MAX.to_le_bytes());
        std::fs::write(&cut, &far).unwrap();
        assert_eq!(read(&cut), None);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn an_object_and_a_library_without_the_repeat_are_left_byte_for_byte() {
        if !have("gcc") || !have("readelf") {
            eprintln!("SKIP: gcc and readelf are both needed to link a real library");
            return;
        }
        // Placed one level shallower, the climb lands outside the tree and
        // the same absolute entry repeats nothing.
        let d = scratch("norep");
        let flag = format!(
            "-Wl,-rpath,$ORIGIN/../frontend:{}/build/frontend",
            d.display()
        );
        let (src, dest) = place(&d, "norep", &["-shared", "-fPIC", &flag], "x.so", None);
        assert_eq!(std::fs::read(&src).unwrap(), std::fs::read(&dest).unwrap());
        let _ = std::fs::remove_dir_all(&d);
        // An object carrying a runpath-shaped string is never read as one.
        let d = scratch("obj");
        let (src, dest) = place(&d, "obj", &["-c", "-fPIC"], "plugin/x.o", None);
        assert_eq!(std::fs::read(&src).unwrap(), std::fs::read(&dest).unwrap());
        let _ = std::fs::remove_dir_all(&d);
    }
}

#[cfg(test)]
mod refresh_tree_mtimes_tests {
    use super::refresh_placed_mtimes;
    use crate::derived::DerivedFile;
    use harmonia_store_path::StoreDir;

    fn dir(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("nn-rtm-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A placed tree gets the same treatment as a placed file, and nothing
    /// else in the directory does.
    ///
    /// `make` stats through a symlink and every store file reads as mtime 1,
    /// so a link left under an autogen tree is older than every source and
    /// the tree rebuilds on every pass. The two things that must not be
    /// touched are in the same directory: a file the build tree already held
    /// (a real file, never a placement) and a link the build itself made to a
    /// sibling, which is a NAME rather than a product.
    #[test]
    fn a_placed_tree_is_refreshed_and_the_build_s_own_files_are_not() {
        // Through refresh_placed_mtimes, not through the tree walk it calls.
        // Written the direct way first, this passed with the call site
        // deleted - the fourth inert test in this tree, and the rule that
        // keeps being relearned is to pin the wiring.
        let d = dir("tree");
        let store_root = d.join("store");
        let hash = "1ccccccccccccccccccccccccccccccc";
        let store = store_root.join(format!("{hash}-ninja-build-gen"));
        let build = d.join("build/gen");
        std::fs::create_dir_all(store.join("sub")).unwrap();
        std::fs::create_dir_all(&build).unwrap();
        std::fs::write(store.join("moc_a.cpp"), b"generated").unwrap();
        std::fs::write(store.join("sub/moc_b.cpp"), b"generated deeper").unwrap();
        // Both negatives must lie inside the store tree, because that is what
        // the walk reads. Placed only in the build tree they are unreachable
        // and their assertions hold whatever the guard does: mutating the
        // guard to `true` leaves them green, so a negative outside the walked
        // tree asserts nothing about the guard it is written for.
        std::fs::write(store.join("kept.cpp"), b"the store's copy").unwrap();
        std::os::unix::fs::symlink("moc_a.cpp", store.join("alias.cpp")).unwrap();
        std::fs::create_dir_all(build.join("sub")).unwrap();

        // What create_symlinks would have written for the tree.
        std::os::unix::fs::symlink(store.join("moc_a.cpp"), build.join("moc_a.cpp")).unwrap();
        std::os::unix::fs::symlink(store.join("sub/moc_b.cpp"), build.join("sub/moc_b.cpp"))
            .unwrap();
        // The build tree's own file, which link_tree skipped at placement
        // because it was already there, so it is a real file rather than a
        // placement and must not be overwritten by the store's copy. And the
        // build's own alias to a sibling, which is a NAME rather than a
        // product: `placement_is_ours` must refuse it.
        std::fs::write(build.join("kept.cpp"), b"the build tree's").unwrap();
        std::os::unix::fs::symlink("kept.cpp", build.join("alias.cpp")).unwrap();
        // The build tree's own 0444 file at mtime 1 inside the placed tree
        // (cmake `file(COPY)` keeps both), which placement never wrote and
        // must neither stamp nor fail on.
        let one = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1);
        let stamp = |p: &std::path::Path| {
            std::fs::File::options()
                .write(true)
                .open(p)
                .and_then(|f| f.set_modified(one))
                .unwrap()
        };
        std::fs::write(store.join("ui_c.h"), b"uic").unwrap();
        std::fs::write(build.join("ui_c.h"), b"uic").unwrap();
        for p in [store.join("ui_c.h"), build.join("ui_c.h")] {
            stamp(&p);
        }
        std::fs::set_permissions(
            build.join("ui_c.h"),
            std::os::unix::fs::PermissionsExt::from_mode(0o444),
        )
        .unwrap();
        // A header is placed as a copy, with the store's time.
        for p in [store.join("n.h"), build.join("n.h")] {
            std::fs::write(&p, b"#define N 1").unwrap();
            stamp(&p);
        }

        let store_dir = StoreDir::new(&store_root).unwrap();
        let df =
            DerivedFile::from_encoded(&store_dir, &format!("{}:gen:", store.display())).unwrap();
        refresh_placed_mtimes(&d.join("build"), &store_dir, &[&df]).expect("refreshed");
        assert_eq!(
            std::fs::metadata(build.join("ui_c.h"))
                .unwrap()
                .modified()
                .unwrap(),
            one,
            "a file the build tree held inside a placed tree keeps its time"
        );

        let time = std::fs::metadata(build.join("n.h"))
            .unwrap()
            .modified()
            .unwrap();
        assert!(
            time > one,
            "a header placed as a copy is as new as the rest"
        );

        for placed in ["moc_a.cpp", "sub/moc_b.cpp"] {
            assert!(
                !build.join(placed).is_symlink(),
                "{placed} was placed by us and must become bytes with a real mtime"
            );
        }
        assert_eq!(
            std::fs::read(build.join("moc_a.cpp")).unwrap(),
            b"generated",
            "and the bytes are the ones the link pointed at"
        );
        assert!(
            build.join("alias.cpp").is_symlink(),
            "a link the build made to a sibling is a NAME and stays a link"
        );
        assert_eq!(
            std::fs::read(build.join("kept.cpp")).unwrap(),
            b"the build tree's",
            "and a real file the build tree already held is untouched"
        );
        std::fs::remove_dir_all(&d).ok();
    }
}

#[cfg(test)]
mod placed_mode_tests {
    use super::place_file;
    use std::os::unix::fs::PermissionsExt;

    /// Per test, not per process. Both tests removed the shared directory on
    /// the way out, so whichever finished first deleted the other's file and
    /// the suite failed intermittently - only under the full run, because
    /// that is what schedules them together.
    fn dir(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("nn-wr-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn mode_of(p: &std::path::Path) -> u32 {
        std::fs::metadata(p).unwrap().permissions().mode() & 0o777
    }

    /// The regression. A store object is read-only, and an executable one is
    /// 0555. The restored copy must still be executable, or a generated
    /// script lands unrunnable.
    #[test]
    fn an_executable_store_object_stays_executable() {
        let d = dir("exec");
        let target = d.join("gen.sh");
        std::fs::write(&target, b"#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o555)).unwrap();
        let tmp = d.join("gen.sh.tmp");
        assert!(place_file(&target, &tmp, Some(b"#!/bin/sh\nrestored")).unwrap());
        assert_eq!(std::fs::read(&tmp).unwrap(), b"#!/bin/sh\nrestored");
        assert_eq!(mode_of(&tmp), 0o755, "executable bit lost");
        std::fs::remove_dir_all(&d).ok();
    }

    /// And the half that was there first: the result must be writable, or the
    /// next run cannot replace it in the build tree.
    #[test]
    fn a_read_only_store_object_becomes_writable() {
        let d = dir("ro");
        let target = d.join("config.h");
        std::fs::write(&target, b"x").unwrap();
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o444)).unwrap();
        let tmp = d.join("config.h.tmp");
        assert!(place_file(&target, &tmp, None).unwrap());
        assert_eq!(std::fs::read(&tmp).unwrap(), b"x");
        assert!(!place_file(&d, &tmp, None).unwrap(), "a directory");
        let err = place_file(&d.join("gone"), &tmp, None).unwrap_err();
        assert!(err.to_string().contains("config.h.tmp"), "{err}");
        assert_eq!(mode_of(&tmp), 0o644);
        std::fs::remove_dir_all(&d).ok();
    }
}

/// Puts the collected depfiles into the build directory, as copies and not
/// links: every store file has mtime 1, and `ninja_state` takes a depfile older
/// than the run for one of an earlier run.
///
/// A copy lands with the current mtime, which is what makes the guard mean
/// what it says. Best effort per file: a depfile that fails to copy costs a
/// scan next run, which is the behavior that has always been in force.
pub fn copy_derived_files(
    rpc_client: &BuilderRpcClient,
    store_dir: &StoreDir,
    prefix: &Path,
    derived_files: &[DerivedFile],
    patience: Patience,
) -> Result<usize> {
    let derived_paths: Vec<_> = derived_files
        .iter()
        .map(|df| df.derived_path.clone())
        .collect();
    // PATIENCE is the caller's to choose and the two callers differ, which
    // one Single here got wrong. The depfile pass is best effort by its own
    // contract - a miss costs a rescan. The `-v` transcript is not: CMake's
    // compiler ABI detection parses it for CMAKE_<LANG>_IMPLICIT_LINK_
    // libraries, so an empty one configures a project that records an empty
    // implicit-link list and every later Fortran link fails, three steps
    // from the cause. That is this tree's liblapack blocker 4, and giving
    // the transcript one allowance re-armed it.
    // UNPINNED by any test, said rather than faked: which patience each call
    // site passes needs a daemon that stalls on demand to exercise, and a
    // test reading the source back would pass whatever the code did.
    let store_paths = rpc_client.build_paths(store_dir, &derived_paths, patience)?;

    let files: Vec<_> = derived_files.iter().zip(store_paths).collect();
    let mut dirs: HashMap<PathBuf, bool> = HashMap::default();
    for (df, _) in &files {
        if let Some(dir) = df.build_path.parent().filter(|d| !dirs.contains_key(*d)) {
            let at = prefix.join(dir);
            let made = at.is_dir() || std::fs::create_dir_all(&at).is_ok();
            dirs.insert(dir.to_path_buf(), made);
        }
    }
    let copied = crate::task::in_order_by_workers(&files, 4, |(df, store_path)| {
        let mut src = store_path.to_absolute_path(store_dir);
        if let Some(rel) = &df.rel_path {
            src = src.join(rel);
        }
        let there = df.build_path.parent().is_none_or(|dir| dirs[dir]);
        Ok(there && place_file(&src, &prefix.join(&df.build_path), None).is_ok_and(|c| c))
    })?;
    Ok(copied.into_iter().filter(|c| *c).count())
}

/// A hidden sibling of `dest` to write before renaming into place.
///
/// Unique per process and per call. The first version used `with_extension`,
/// which replaces the extension rather than appending, so `a.o` and `a.c`
/// both produced `a.nn-restore-tmp` and two writes into one directory raced
/// on a single file. The name is kept whole and the discriminator appended.
pub(crate) fn unique_sibling(dest: &Path) -> PathBuf {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let name = dest
        .last_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_else(|| "out".to_string());
    dest.with_file_name(format!(".{name}.nn-tmp.{}.{n}", std::process::id()))
}

#[cfg(test)]
mod copied_depfile_tests {
    use super::place_file;
    use std::os::unix::fs::PermissionsExt;

    /// The mutant the first test did not kill. A plain `fs::copy` onto the
    /// destination, with no temp and no pre-removal, survives a failure
    /// induced at `open` - so it had to be separated from atomicity by a
    /// case only the rename can pass. A store depfile is read-only, and a
    /// previous run leaves one here: copying onto it fails with EACCES,
    /// while renaming over it succeeds because the directory is writable.
    #[test]
    fn a_read_only_destination_is_replaced() {
        let d = std::env::temp_dir().join(format!("nn-ro-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let src = d.join("new.d");
        std::fs::write(&src, b"new\n").unwrap();
        let dest = d.join("old.d");
        std::fs::write(&dest, b"old\n").unwrap();
        std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o444)).unwrap();
        // The fixture must refuse a plain write, or root passes this with
        // the rename replaced by an in-place write.
        assert!(
            std::fs::write(&dest, b"probe").is_err(),
            "0444 does not block this uid (root?), the arm cannot discriminate"
        );

        place_file(&src, &dest, None).expect("rename must replace a read-only file");
        assert_eq!(std::fs::read_to_string(&dest).unwrap(), "new\n");
        std::fs::remove_dir_all(&d).ok();
    }

    /// And it must not land world-writable: `set_readonly(false)` ORs in
    /// every write bit, so a 0444 source produced 0666.
    #[test]
    fn the_copy_is_not_world_writable() {
        let d = std::env::temp_dir().join(format!("nn-ww-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let src = d.join("a.d");
        std::fs::write(&src, b"x").unwrap();
        std::fs::set_permissions(&src, std::fs::Permissions::from_mode(0o444)).unwrap();
        let dest = d.join("b.d");
        place_file(&src, &dest, None).unwrap();
        let m = std::fs::metadata(&dest).unwrap().permissions().mode() & 0o777;
        assert_eq!(m, 0o644, "expected owner-write only, got {m:o}");
        std::fs::remove_dir_all(&d).ok();
    }

    /// The regression. A copy that fails must leave what was there. The
    /// previous form removed the destination and then wrote in place, so a
    /// failure part way through left either nothing or a truncated file
    /// carrying a fresh mtime - and a fresh mtime is exactly what makes the
    /// freshness guard prefer a depfile to the scan.
    ///
    /// The failure is a directory as the source, and then one that is not
    /// there.
    #[test]
    fn a_failed_copy_leaves_the_destination_untouched() {
        let d = std::env::temp_dir().join(format!("nn-cov-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let dest = d.join("main.o.d");
        std::fs::write(&dest, b"main.o: main.c header.h\n").unwrap();
        let bad_src = d.join("a-directory");
        std::fs::create_dir_all(&bad_src).unwrap();

        assert!(!place_file(&bad_src, &dest, None).unwrap());
        assert!(place_file(&d.join("gone"), &dest, None).is_err());
        assert_eq!(
            std::fs::read_to_string(&dest).unwrap(),
            "main.o: main.c header.h\n"
        );
        // and no temp is left behind
        let leftovers: Vec<_> = std::fs::read_dir(&d)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains("nn-tmp"))
            .collect();
        assert!(leftovers.is_empty(), "temp file left behind");
        std::fs::remove_dir_all(&d).ok();
    }

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!(
            "nn-copyover-{name}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A link would read as old as its target, which is mtime 1 in the store.
    #[test]
    fn the_destination_is_a_real_file_not_a_link() {
        let d = tmp("real");
        let src = d.join("src.d");
        std::fs::write(&src, b"a.o: a.c\n").unwrap();
        let dest = d.join("out.d");
        place_file(&src, &dest, None).unwrap();
        assert!(
            !dest.is_symlink(),
            "a symlink here reads the target's mtime"
        );
        assert!(dest.is_file());
        assert_eq!(std::fs::read(&dest).unwrap(), b"a.o: a.c\n");
        std::fs::remove_dir_all(&d).ok();
    }

    /// A previous run's symlink into a read-only store must be replaced, not
    /// written through - writing through it fails, or worse, succeeds against
    /// something that is not ours.
    #[test]
    fn an_existing_symlink_is_replaced_rather_than_followed() {
        let d = tmp("link");
        let victim = d.join("victim");
        std::fs::write(&victim, b"DO NOT TOUCH").unwrap();
        let dest = d.join("out.d");
        std::os::unix::fs::symlink(&victim, &dest).unwrap();

        let src = d.join("src.d");
        std::fs::write(&src, b"new").unwrap();
        place_file(&src, &dest, None).unwrap();

        assert!(!dest.is_symlink());
        assert_eq!(std::fs::read(&dest).unwrap(), b"new");
        assert_eq!(
            std::fs::read(&victim).unwrap(),
            b"DO NOT TOUCH",
            "the symlink target must be untouched"
        );
        std::fs::remove_dir_all(&d).ok();
    }

    /// A copy of a read-only source must be replaceable next run.
    #[test]
    fn the_copy_is_writable_even_when_the_source_is_not() {
        let d = tmp("perm");
        let src = d.join("src.d");
        std::fs::write(&src, b"x").unwrap();
        let mut p = std::fs::metadata(&src).unwrap().permissions();
        p.set_readonly(true);
        std::fs::set_permissions(&src, p).unwrap();

        let dest = d.join("out.d");
        place_file(&src, &dest, None).unwrap();
        assert!(!std::fs::metadata(&dest).unwrap().permissions().readonly());
        std::fs::remove_dir_all(&d).ok();
    }
}

#[cfg(test)]
mod unique_sibling_tests {
    use super::unique_sibling;
    use std::path::Path;

    /// The regression. `with_extension` replaced the extension, so two files
    /// differing only in suffix collided on one temp name.
    #[test]
    fn two_names_differing_only_in_extension_do_not_collide() {
        let a = unique_sibling(Path::new("/b/a.o"));
        let b = unique_sibling(Path::new("/b/a.c"));
        assert_ne!(a, b);
        assert!(a.to_string_lossy().contains("a.o"));
        assert!(b.to_string_lossy().contains("a.c"));
    }

    /// And two calls for the same name must differ, or two writes race.
    #[test]
    fn two_calls_for_one_name_do_not_collide() {
        let p = Path::new("/b/a.o");
        assert_ne!(unique_sibling(p), unique_sibling(p));
    }
}

#[cfg(test)]
mod placed_mtime_tests {
    use super::{place_file, placement_is_ours};

    /// The case the first guard missed, and it is the one brotli actually
    /// has. When the alias is itself a declared output, both sides of a
    /// canonical comparison resolve to the same real library, so comparing
    /// resolved paths says yes and the alias is copied anyway. Only the
    /// source's own type distinguishes a name from a product.
    #[test]
    fn an_alias_that_is_itself_the_placed_output_is_refused() {
        let dir = std::env::temp_dir().join(format!("nn-alias2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // The "store": a real library and an alias beside it, as a link edge
        // stores its three outputs.
        let store = dir.join("store");
        std::fs::create_dir_all(&store).unwrap();
        std::fs::write(store.join("libfoo.so.1.2.3"), b"elf").unwrap();
        let src_alias = store.join("libfoo.so");
        std::os::unix::fs::symlink("libfoo.so.1.2.3", &src_alias).unwrap();
        // The build tree: the placement's own symlink at the alias name.
        let build = dir.join("build");
        std::fs::create_dir_all(&build).unwrap();
        let dest = build.join("libfoo.so");
        std::os::unix::fs::symlink(&src_alias, &dest).unwrap();

        // Both resolve to the same real library, so a resolved-path
        // comparison alone cannot refuse this.
        assert_eq!(
            std::fs::canonicalize(&dest).unwrap(),
            std::fs::canonicalize(&src_alias).unwrap()
        );
        assert!(
            !placement_is_ours(&dest, &src_alias),
            "an output that is a link in the store is a name, not a product"
        );

        // And the real library beside it is still placed.
        let src_real = store.join("libfoo.so.1.2.3");
        let dest_real = build.join("libfoo.so.1.2.3");
        std::os::unix::fs::symlink(&src_real, &dest_real).unwrap();
        assert!(placement_is_ours(&dest_real, &src_real));

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A directory that a step made takes the place of what configure left in it
    /// where the bytes differ, whatever the length. What the run placed under its
    /// own name stays, and so does what the step did not write.
    #[test]
    fn a_made_directory_replaces_what_configure_left() {
        let dir = std::env::temp_dir().join(format!("nn-clear-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
        let began = old + std::time::Duration::from_secs(10);
        let put = |at: &str, text: &str, time: std::time::SystemTime| {
            let at = dir.join(at);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(&at, text).unwrap();
            std::fs::File::open(&at)
                .unwrap()
                .set_modified(time)
                .unwrap();
        };
        for at in ["same", "size", "bytes", "own", "sub/bytes", "kind/file"] {
            put(&format!("tree/{at}"), "new", began);
        }
        put("now/same", "new", old);
        put("now/size", "older", old);
        put("now/bytes", "old", old);
        put("now/own", "mine", began);
        put("now/sub/bytes", "old", old);
        put("now/sub/left", "left", old);
        put("now/kind", "a file where the step has a directory", old);
        super::clear_changed(&dir.join("tree"), &dir.join("now"), began).unwrap();
        let there = |at: &str| dir.join("now").join(at).exists();
        assert!(!there("size") && !there("bytes") && !there("sub/bytes"));
        assert!(there("same") && there("own") && there("sub/left") && there("kind"));
        super::clear_changed(&dir.join("tree"), &dir.join("none"), began).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The alias case, which is a regression this guard exists to prevent.
    /// Without it every versioned shared library in a placed tree becomes
    /// three real files, and the two that should be links keep whatever RPATH
    /// they had before the install rewrite.
    #[test]
    fn a_soname_alias_is_not_ours_and_a_placed_product_is() {
        use std::path::Path;
        let dir = std::env::temp_dir().join(format!("nn-alias-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        // The alias: libfoo.so -> libfoo.so.1.2.3, a sibling.
        let real = dir.join("libfoo.so.1.2.3");
        std::fs::write(&real, b"elf").unwrap();
        let alias = dir.join("libfoo.so");
        std::os::unix::fs::symlink("libfoo.so.1.2.3", &alias).unwrap();
        // `src` is the store object this placement would have copied, and it
        // is not what the alias points at.
        let store_obj = dir.join("store-object.o");
        std::fs::write(&store_obj, b"obj").unwrap();
        assert!(
            !placement_is_ours(&alias, &store_obj),
            "an alias pointing at a sibling must be left alone"
        );

        // The product: a link this placement made, pointing at the store file.
        let placed = dir.join("a.o");
        std::os::unix::fs::symlink(&store_obj, &placed).unwrap();
        assert!(placement_is_ours(&placed, &store_obj));

        // A dangling link answers no rather than panicking.
        let dangling = dir.join("gone.o");
        std::os::unix::fs::symlink(dir.join("nothing-here"), &dangling).unwrap();
        assert!(!placement_is_ours(&dangling, &store_obj));
        assert!(!placement_is_ours(Path::new("/nonexistent/x"), &store_obj));

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A placed product must not read as older than a source, and the check
    /// is `stat` rather than `lstat` because that is what `make` calls.
    /// Pinning the symlink case too: setting the link's own time leaves
    /// `stat` reading 1, so a fix that only touched the placement would pass
    /// an `lstat` assertion and change nothing about the rebuild.
    #[test]
    fn placed_product_is_newer_than_a_store_source() {
        use std::os::unix::fs::MetadataExt;
        let dir = std::env::temp_dir().join(format!("nn-mtime-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let store_file = dir.join("obj.o");
        std::fs::write(&store_file, b"object bytes").unwrap();
        // What nix gives every store file.
        let one = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1);
        filetime_set(&store_file, one);
        assert_eq!(std::fs::metadata(&store_file).unwrap().mtime(), 1);

        let dest = dir.join("placed.o");
        std::os::unix::fs::symlink(&store_file, &dest).unwrap();
        assert_eq!(
            std::fs::metadata(&dest).unwrap().mtime(),
            1,
            "a symlink into the store reads as mtime 1 through stat"
        );

        assert!(place_file(&store_file, &dest, None).unwrap());

        assert!(
            !dest.is_symlink(),
            "the placed product must not be a symlink"
        );
        assert!(
            std::fs::metadata(&dest).unwrap().mtime() > 1,
            "a placed product must be NEWER than a store source, not equal"
        );
        assert_eq!(std::fs::read(&dest).unwrap(), b"object bytes");
        std::fs::remove_dir_all(&dir).ok();
    }

    fn filetime_set(p: &std::path::Path, t: std::time::SystemTime) {
        let f = std::fs::File::options().write(true).open(p).unwrap();
        f.set_times(std::fs::FileTimes::new().set_modified(t))
            .unwrap();
    }
}

#[cfg(test)]
mod placement_wave_tests {
    use super::placement_waves;
    use crate::derived::DerivedFile;
    use harmonia_store_derivation::derived_path::SingleDerivedPath;
    use harmonia_store_path::StorePath;
    use rustc_hash::FxHashMap as HashMap;
    use std::path::PathBuf;

    fn opaque(name: &str) -> SingleDerivedPath {
        SingleDerivedPath::Opaque(
            StorePath::from_base_path(&format!("00000000000000000000000000000000-{name}")).unwrap(),
        )
    }

    fn built(name: &str) -> DerivedFile {
        DerivedFile::new(
            SingleDerivedPath::Built {
                drv_path: std::sync::Arc::new(opaque(&format!("{name}.drv"))),
                output: "out".parse().unwrap(),
            },
            PathBuf::from(name),
            None,
        )
    }

    /// Shallowest first; equal depths share a wave; an output the map does
    /// not name goes last; an opaque (source) path is never realised.
    #[test]
    fn waves_run_shallowest_first() {
        let files = vec![
            built("lib.a"),
            built("a.o"),
            built("unknown"),
            built("gen.h"),
            built("b.o"),
            DerivedFile::new(opaque("src.c"), PathBuf::from("src.c"), None),
        ];
        let depths: HashMap<PathBuf, u32> = [
            ("gen.h", 1),
            ("b.o", 1),
            ("a.o", 2),
            ("lib.a", 3),
            ("src.c", 0),
        ]
        .into_iter()
        .map(|(p, d)| (PathBuf::from(p), d))
        .collect();
        let names: Vec<Vec<String>> = placement_waves(&files, &depths)
            .iter()
            .map(|w| {
                w.iter()
                    .map(|p| match p {
                        SingleDerivedPath::Built { drv_path, .. } => match drv_path.as_ref() {
                            SingleDerivedPath::Opaque(sp) => sp.name().to_string(),
                            _ => unreachable!(),
                        },
                        _ => panic!("an opaque path was put in a wave"),
                    })
                    .collect()
            })
            .collect();
        assert_eq!(
            names,
            vec![
                vec!["gen.h.drv".to_string(), "b.o.drv".to_string()],
                vec!["a.o.drv".to_string()],
                vec!["lib.a.drv".to_string()],
                vec!["unknown.drv".to_string()],
            ]
        );
    }
}
