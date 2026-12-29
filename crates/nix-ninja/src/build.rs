use crate::derived::DerivedFile;
use crate::dyndep;
use crate::local;
use crate::ninja_state;
use crate::task;
use anyhow::bail;
use anyhow::{anyhow, Result};
use harmonia_store_derivation::derived_path::SingleDerivedPath;
use harmonia_store_path::StoreDir;
use n2::densemap::DenseMap;
use n2::graph::{BuildId, FileId, Graph};
use n2::{canon, load, scanner};
use nix_builder_rpc_client::BuilderRpcClient;
use nix_ninja_task::derived_file::header_like;
use rustc_hash::FxHashMap as HashMap;
use rustc_hash::FxHashSet as HashSet;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub struct BuildConfig {
    pub build_dir: PathBuf,
    pub store_dir: StoreDir,
    pub is_output_derivation: bool,
    /// `--allow-host-commands`.
    pub allow_host_commands: bool,
    /// A subtool asked what the driver would emit. `-t drv` and `-t compdb`
    /// answer a question about the graph, so the step they are asked about is
    /// not built and nothing is placed in the outer derivation's output. A
    /// generated header a compile reads is still built, because what it
    /// includes is part of the answer.
    pub emit_only: bool,
    pub jobs: usize,
    pub load_limit: f64,
    /// Ninja's `-v`. The edge declares one more output carrying the command's
    /// transcript, which is the only way it crosses the sandbox.
    pub verbose: bool,
    /// `--system`: overrides `NIX_NINJA_SYSTEM` and the host platform.
    pub system: Option<String>,
}

/// The nix system string for the machine this driver is running on.
///
/// Upstream #14 (aarch64 support). This was the literal `"x86_64-linux"`, and
/// it is stamped into `drv.platform` of every emitted derivation, so on any
/// other host nix-ninja emitted derivations that host could not build. That
/// is one of the things #14 needs and it is not the only one - see
/// `docs/todo.md` for what remains, which is mostly testing this on real
/// hardware.
///
/// `NIX_NINJA_SYSTEM` overrides it, and the `--system` flag overrides that;
/// both are for cross and remote-builder setups that legitimately want a
/// platform that is not the host's.
///
/// The variable reaches a driver started by hand. It does not reach one inside
/// a derivation: a sandbox does not have the caller's environment, and
/// `mkMesonPackage` and `mkCMakePackage` do not pass it on.
///
/// Linux and darwin are mapped: `macos` becomes `darwin` for x86_64 and
/// aarch64. Nothing else is, and an unmapped platform answers a value that
/// names the override. CI tests Linux on x86_64 and aarch64, and nothing tests
/// darwin.
fn host_nix_system() -> String {
    resolve_system(
        None,
        std::env::var("NIX_NINJA_SYSTEM").ok().as_deref(),
        std::env::consts::ARCH,
        std::env::consts::OS,
    )
}

/// The `--system` flag when given and non-empty, otherwise `host_nix_system`.
pub(crate) fn selected_system(flag: Option<&str>) -> String {
    match flag.filter(|s| !s.is_empty()) {
        Some(s) => s.to_string(),
        None => host_nix_system(),
    }
}

/// Resolve the platform with precedence flag > `NIX_NINJA_SYSTEM` > host.
///
/// The flag and environment values are parameters so the precedence and
/// mapping are testable without mutating the process environment. Empty
/// strings are skipped: `NIX_NINJA_SYSTEM=` is `Ok("")`, and an empty string
/// here becomes an empty `drv.platform` in every emitted derivation.
pub fn resolve_system(flag: Option<&str>, env: Option<&str>, arch: &str, os: &str) -> String {
    if let Some(s) = flag.filter(|s| !s.is_empty()) {
        return s.to_string();
    }
    if let Some(s) = env.filter(|s| !s.is_empty()) {
        return s.to_string();
    }
    nix_system_for(arch, os)
}

/// The nix system string for a compile-target arch and OS.
///
/// These are the driver's compile target, not a runtime reading of the
/// machine. They agree for a natively built binary and disagree under binfmt
/// emulation or when a remote builder runs a foreign binary; the override is
/// the escape hatch for those.
pub fn nix_system_for(arch: &str, os: &str) -> String {
    match os {
        "linux" => format!("{arch}-linux"),
        "macos" if arch == "x86_64" || arch == "aarch64" => format!("{arch}-darwin"),
        // Reached only on a platform this has never run on. Naming the
        // override in the value itself means the failure explains its own fix
        // when it surfaces in a derivation that will not build.
        _ => format!("{arch}-{os}-UNSUPPORTED-set-NIX_NINJA_SYSTEM"),
    }
}

/// What a run hands the placement step: the requested outputs, every task
/// output by build path, the graph depth of each it places
/// (`placement_depths`), and how many tasks failed under keep-going: the
/// caller places what was built and then fails (`failed_tasks`).
pub type Built = (
    Vec<DerivedFile>,
    HashMap<PathBuf, DerivedFile>,
    HashMap<PathBuf, u32>,
    usize,
);

/// The error a keep-going run ends with, or nothing when no task failed.
pub fn failed_tasks(failed: usize) -> Result<()> {
    anyhow::ensure!(
        failed == 0,
        "{failed} task(s) failed under keep-going; each is reported above"
    );
    Ok(())
}

/// A manifest read, with what only its graph decides.
struct Manifest {
    loader: load::Loader,
    /// Each dyndep binding, or why the files it could be in did not read.
    bindings: Result<HashMap<String, String>>,
    index: task::ProducerIndex,
    /// The files read, each as it was just before.
    read: Vec<(PathBuf, Option<std::fs::Metadata>)>,
}

impl Manifest {
    fn read(build_filename: &str) -> Result<Self> {
        let path = PathBuf::from(canon::to_owned_canon_path(build_filename));
        let mut read = vec![(path, std::fs::metadata(build_filename).ok())];
        let (path, text) = read_manifest(build_filename)?;
        // A thread is worth its start where there is much to read.
        let little = text.len() < 1 << 16 && !dyndep::includes_a_file(text.as_bytes());
        std::thread::scope(|scope| {
            let bindings = || dyndep::scan_bindings(&path, &text);
            let bindings = match little {
                true => Ok(bindings()),
                false => Err(scope.spawn(bindings)),
            };
            let mut loader = parse_manifest(&path, &text)?;
            read.append(&mut loader.included);
            let index = task::producer_index_of(&loader.graph);
            let bindings = bindings
                .or_else(|thread| thread.join())
                .unwrap_or_else(|_| Err(anyhow!("searching {build_filename} for dyndep files")));
            Ok(Manifest {
                loader,
                bindings,
                index,
                read,
            })
        })
    }

    /// Whether every file read is still the one that was read.
    fn stands(&self) -> bool {
        use std::os::unix::fs::MetadataExt as _;
        let of = |m: &std::fs::Metadata| {
            let written = (m.mtime(), m.mtime_nsec(), m.ctime(), m.ctime_nsec());
            (m.dev(), m.ino(), m.len(), written)
        };
        self.read.iter().all(|(path, was)| {
            let is = std::fs::metadata(path).ok();
            was.is_some() && was.as_ref().map(of) == is.as_ref().map(of)
        })
    }
}

/// The manifest, read on a thread of its own while the caller reads what
/// earlier passes recorded and connects to the daemon.
pub struct ManifestAhead(std::thread::JoinHandle<Result<Manifest>>);

impl ManifestAhead {
    /// None where no thread can be had: the manifest is then read when asked.
    pub fn start(build_filename: &str) -> Option<Self> {
        let name = build_filename.to_string();
        let read = std::thread::Builder::new().spawn(move || Manifest::read(&name));
        read.ok().map(Self)
    }

    /// None where the read failed, or where a file it read has changed since:
    /// a later pass puts configure's files back after this started.
    fn take(self) -> Option<Manifest> {
        let read = self.0.join().ok()?.ok()?;
        read.stands().then_some(read)
    }
}

#[cfg(test)]
mod manifest_ahead_tests;

/// Runs one invocation's build: parses `build_filename`, resolves the
/// requested targets, builds every dyndep file first and applies it (a
/// module's consumer is ordered after its producer only through them), then
/// schedules the wanted closure (`Scheduler::run`), each edge handed to
/// [`task::Runner::start`]. Returns what placement needs ([`Built`]).
pub fn build(
    build_filename: &str,
    ahead: Option<ManifestAhead>,
    targets: Vec<String>,
    config: BuildConfig,
    rpc_client: &Arc<BuilderRpcClient>,
) -> Result<Built> {
    // The build-dir walk is off for a one-edge compile. The compiler drop-in
    // (a `cc` shim) starts one driver per `cc -c` under
    // make's own -j, and every file in the tree registered as an opaque
    // input, per driver, is both the cost that dominates a small compile and
    // a race: libtool's transient `x.loT` vanished between the walk listing
    // it and canonicalize (alsa-lib). A gcc task takes no
    // implicit-input blanket, so the walk bought it nothing; its headers
    // arrive through deps = gcc.
    let walk = std::env::var_os("NIX_NINJA_NO_BUILD_DIR_SCAN").is_none();
    // Listed while the manifest is still being read. Its errors wait for
    // their turn.
    let listed = (walk && ahead.is_some()).then(|| {
        task::time_phase(task::Phase::BuildDirWalk, || {
            task::ListedBuildDir::read(&config.build_dir)
        })
    });
    let manifest = task::time_phase(task::Phase::Parse, || {
        match ahead.and_then(ManifestAhead::take) {
            Some(read) => Ok(read),
            None => Manifest::read(build_filename),
        }
    })?;
    let Manifest {
        mut loader,
        bindings,
        index,
        ..
    } = manifest;
    let Some(targets) = targets_to_build(targets, build_filename, &loader)? else {
        return Ok((Vec::new(), HashMap::default(), HashMap::default(), 0));
    };

    // The compiler route: one edge, whose file is placed after this returns.
    if !walk && loader.graph.builds.all_ids().count() == 1 {
        deps_infer::c_include_parser::all_stands(&config.build_dir, task::outer_output_paths());
        // The step's thread allocates while this one waits for it: a heap of
        // its own would be 2 MiB cleared for a few hundred KiB.
        #[cfg(all(target_os = "linux", target_env = "gnu"))]
        // SAFETY: sets a number.
        unsafe {
            libc::mallopt(libc::M_ARENA_MAX, 1)
        };
    }

    let tools = task::Tools::new(&config.store_dir)?;
    // Kept because `config.store_dir` is moved into the runner below and
    // the dyndep pass still needs it to realise the dyndep files.
    let store_dir = config.store_dir.clone();
    let build_dir = config.build_dir.clone();

    let mut runner = task::Runner::new(
        tools,
        rpc_client.clone(),
        task::RunnerConfig {
            system: selected_system(config.system.as_deref()),
            build_dir: config.build_dir,
            store_dir: config.store_dir.clone(),
            is_output_derivation: config.is_output_derivation,
            allow_host_commands: config.allow_host_commands,
            emit_only: config.emit_only,
            jobs: config.jobs,
            // Ninja's own per-edge concurrency classes. The parser has always
            // produced these and the runner never received them.
            pools: loader.pools.iter().map(|(k, v)| (k.clone(), *v)).collect(),
            load_limit: config.load_limit,
            verbose: config.verbose,
        },
    )?;
    if walk {
        task::time_phase(task::Phase::BuildDirWalk, || {
            let listed = listed.unwrap_or_else(|| task::ListedBuildDir::read(&build_dir))?;
            runner.read_build_dir(&mut loader.graph, listed)
        })?;
    }

    // The static producer index, built before the schedule starts and
    // shared read-only with the worker threads. A miss that an unordered
    // producer answers defers the task instead of emitting a derivation
    // that would fail in the sandbox; the index is the static answer.
    runner.build_producer_index(&loader.graph, index);
    runner.note_installed_outputs(&loader.graph)?;

    let mut scheduler = Scheduler::new(&mut loader.graph, &mut runner);

    // Dyndep, and it has to happen before any real target is wanted.
    //
    // A dyndep file is produced by one edge and amends others: a Fortran
    // compile that writes `mymodule.mod` declares it as an implicit
    // output there, and the sibling that consumes it declares it as an
    // implicit input. Neither fact is in build.ninja.
    //
    // Ninja loads each dyndep file when an edge bound to it becomes
    // ready. That is not enough here, and the ground truth says why: the
    // consuming edge's only order-only input is its own dyndep file, so
    // nothing orders it after the dyndep file of the target that produces
    // the module. Loading lazily would let a consumer be scheduled while
    // `mymodule.mod` still has no producing edge, and a module with no
    // producer looks exactly like a source file that is simply missing.
    //
    // So every dyndep file is built first, in its own pass, and applied
    // before the real schedule starts. That is affordable because dyndep
    // files are cheap by construction - a scan of preprocessed sources,
    // never a compile - and it removes the ordering question entirely
    // rather than answering it per generator.
    let bindings = bindings?;
    if !bindings.is_empty() {
        scheduler.load_all_dyndep(rpc_client, &store_dir, &bindings)?;
    }
    // After dyndep, whose implicit inputs are reads too. The dyndep edges
    // themselves ran with the set empty; they write scan results, never a
    // custom target's byproduct.
    scheduler.note_command_reads();

    // `ninja a b c` is ordinary usage. The idea is from upstream's PR 43.
    let mut target_fids: Vec<(String, FileId)> = Vec::with_capacity(targets.len());
    for name in &targets {
        let fid = scheduler
            .lookup(name)
            .ok_or_else(|| anyhow!("unknown path requested: {}", name))?;
        target_fids.push((name.clone(), fid));
    }
    // Local mode scans a generated source once it is built and defers its
    // compile on a header it misses. DRV mode never sees the source.
    if config.is_output_derivation {
        let fids: Vec<FileId> = target_fids.iter().map(|(_, fid)| *fid).collect();
        let waiting = order_after_generated_headers(scheduler.graph, &fids, &build_dir);
        if waiting > 0 {
            eprintln!(
                "nix-ninja: {waiting} compile(s) of generated sources wait for generated headers no edge ties to them"
            );
        }
    }
    for (_, fid) in &target_fids {
        // Was `let _ = scheduler.want_file(fid)`. want_file is what detects a
        // dependency cycle, so discarding its Result turned the one error it
        // exists to raise into a build that proceeds and fails later
        // somewhere else.
        scheduler.want_file(*fid)?;
    }
    // The want phase just walked the full closure, so the schedule's own
    // size is known here and not before: every stats line from this point
    // prints `resolved n/total` against it. The heap baseline is the same
    // moment's allocator pair, so the per-tick delta separates
    // resolve-phase growth from what the run started with.
    let total = scheduler.total_wanted() as u64;
    task::set_total_tasks(total);
    task::record_heap_baseline();
    let limit = task::heap_limit_mib();
    if limit == u64::MAX {
        eprintln!("nix-ninja: schedule {total} tasks (heap limit none)");
    } else {
        eprintln!("nix-ninja: schedule {total} tasks (heap limit {limit} MiB)");
    }
    task::time_phase(task::Phase::SourcesAhead, || {
        scheduler.upload_sources_ahead()
    });
    let failed = scheduler.run()?;
    // Only a local run has files to place beside a failure: an output
    // derivation must not be submitted incomplete, and a query has its answer.
    if config.is_output_derivation || config.emit_only {
        failed_tasks(failed)?;
    }

    // Persist the cross-run caches at end of run, not only on the
    // 500-task tick: a drop-in driver runs one task per invocation and
    // so never reached the tick, which left the resolve cache and the
    // NAR stamp cache inert for exactly the mode with the most restarts.
    if let Err(e) = task::persist_resolve_caches(rpc_client, &config.store_dir) {
        eprintln!("nix-ninja: end-of-run cache flush failed: {e}");
    }

    // The run's own totals, printed once. See report_progress_final: until
    // now the accounting appeared only on 500-task boundaries, so short
    // builds reported nothing and long ones reported everything except
    // their last few hundred tasks.
    task::report_progress_final();

    // Deduplicated by build_path, because two targets legitimately share
    // outputs - ask for a phony and one of the files it aliases and the file
    // arrives twice - and a duplicate here becomes a duplicate symlink
    // operation at the CLI. Sorted so the output is a function of the target
    // SET rather than of the order it was typed in, which is what makes it
    // comparable between runs.
    let mut outputs: Vec<DerivedFile> = Vec::new();
    let mut seen: HashSet<PathBuf> = HashSet::default();
    for (name, fid) in target_fids {
        let mut resolved = runner.resolve_target(fid);
        if resolved.is_empty() && failed > 0 {
            for f in phony_members(&loader.graph, fid) {
                resolved.extend(runner.resolve_target(f));
            }
        }
        if resolved.is_empty() {
            // An empty phony target is a successful no-op, not a missing
            // file. A header-only CMake project emits `build all: phony`
            // with zero inputs (opencl-headers 2026.05.29: every real edge
            // is a utility target outside `all`), and real ninja exits 0
            // having done nothing. Only a target that is not a phony and
            // still resolved to nothing is the defect this error names.
            if runner.is_phony(fid) {
                eprintln!("nix-ninja: target {name} is an empty phony; nothing to build");
                continue;
            }
            if runner.is_kept(fid) {
                continue;
            }
            // The failed task's own output, or one that needed it.
            if failed > 0 {
                continue;
            }
            return Err(anyhow!(
                "Missing derived file {:?} for target {}",
                fid,
                name
            ));
        }
        for df in resolved {
            if seen.insert(df.build_path.clone()) {
                outputs.push(df);
            }
        }
    }
    // Every task output, not only the requested targets', when asked. The
    // drop-in's install step runs in the outer derivation: CMake's
    // cmake_install.cmake copies libraries, plugins, the syncqt include
    // tree and generated .pri files out of the build dir by absolute path,
    // and `ninja install` through this driver cannot do that - a task
    // sandbox has no $out and no view of the other tasks' outputs
    // (qtsvg: "file INSTALL cannot find .../lib/libQt6Svg.so.6.11.1",
    //). So the build dir has to look built before the installer
    // runs, and `all` alone leaves every intermediate absent. Opt-in by
    // environment because it is what the ninja drop-in wants and not what
    // a plain `nix-ninja <target>` caller expects to find on disk.
    if std::env::var_os("NIX_NINJA_MATERIALIZE_ALL").is_some() {
        let mut extra: Vec<DerivedFile> = runner
            .derived_files
            .values()
            .filter(|df| matches!(df.derived_path, SingleDerivedPath::Built { .. }))
            .filter(|df| seen.insert(df.build_path.clone()))
            .cloned()
            .collect();
        extra.sort();
        eprintln!(
            "nix-ninja: NIX_NINJA_MATERIALIZE_ALL: {} further task output(s) will be linked",
            extra.len()
        );
        outputs.extend(extra);
    }
    outputs.sort();
    // After the sort: placement merges trees first writer first, so the newest
    // keeps a file that two of them hold.
    let outputs = runner.with_sibling_trees(outputs);

    // The edges real ninja would consult for this tree: every non-phony build
    // whose outputs are all in the placed set. The CLI writes ninja's state for
    // them once placement succeeds (`ninja_state`).
    let placed: HashSet<&Path> = outputs.iter().map(|df| df.build_path.as_path()).collect();
    let edges: Vec<ninja_state::Edge> = loader
        .graph
        .builds
        .all_ids()
        .filter_map(|id| {
            let b = &loader.graph.builds[id];
            let cmd = b.cmdline.as_ref()?;
            let outs = b.dependencies.outs().iter();
            let mut outs = outs.map(|f| loader.graph.file(*f).path());
            if outs.len() == 0 || !outs.clone().all(|o| placed.contains(o)) {
                return None;
            }
            let outs: Vec<PathBuf> = outs.by_ref().map(Path::to_path_buf).collect();
            let command = match &b.rspfile {
                Some(r) if !r.content.is_empty() => format!("{cmd};rspfile={}", r.content),
                _ => cmd.clone(),
            };
            Some(ninja_state::Edge {
                outputs: outs,
                command,
                depfile: b.depfile.as_ref().map(PathBuf::from),
                deps_gcc: b.deps.as_deref() == Some("gcc"),
            })
        })
        .collect();
    ninja_state::collect(edges);

    // Every task output by build path, for the placement step: a placed
    // output that is a LINK to a sibling (a versioned library's alias) is
    // useless without the sibling, and the sibling is not a requested
    // target when only the alias is (openfec: `all` names the alias phony,
    // the installer copies through it, and the library it pointed at was
    // never placed; configuration B).
    let all: HashMap<PathBuf, DerivedFile> = std::mem::take(&mut runner.derived_files)
        .into_values()
        .map(|df| (df.build_path.clone(), df))
        .collect();
    // Nothing is placed where the outputs are the derivation's own.
    let depths = if config.is_output_derivation {
        HashMap::default()
    } else {
        placement_depths(&loader.graph, &placed)
    };
    // The process ends soon and gives all of it back at once. To take the
    // graph, the steps and the client's stamps and connections apart first
    // is work for nothing.
    std::mem::forget((runner, loader, rpc_client.clone()));
    Ok((outputs, all, depths, failed))
}

/// The files a phony target stands for, through phonies inside it. The runner
/// knows a phony only once it completes, and one with a failed member never
/// does.
fn phony_members(graph: &Graph, target: FileId) -> Vec<FileId> {
    let mut out = Vec::new();
    let mut seen = HashSet::default();
    let mut worklist = vec![target];
    while let Some(fid) = worklist.pop() {
        if !seen.insert(fid) {
            continue;
        }
        match graph.file(fid).input.map(|b| &graph.builds[b]) {
            Some(b) if b.cmdline.is_none() => worklist.extend(b.dependencies.ordering_ins()),
            _ => out.push(fid),
        }
    }
    out
}

/// The depth in the graph of each edge output in `placed`: 1 + the deepest
/// producer among the edge's ordering and discovered inputs; a phony edge adds
/// nothing. Placement realises shallowest first (`local::realise_in_waves`), so a request goes
/// in over inputs that are already valid: a request over an UNBUILT
/// closure peaks the daemon worker at about twice the valid one's memory
/// (fan-in fixture: 5,654 against 2,631 MiB). A cycle member's
/// back edge is ignored rather than followed.
pub fn placement_depths(graph: &Graph, placed: &HashSet<&Path>) -> HashMap<PathBuf, u32> {
    // 0 for an edge not come to, 1 for one its own inputs are asked for, else
    // two more than its depth.
    let mut known: DenseMap<BuildId, u32> = DenseMap::new_sized(graph.builds.next_id(), 0);
    let producers = |id: BuildId| {
        let d = &graph.builds[id].dependencies;
        d.ordering_ins()
            .iter()
            .chain(d.discovered_ins())
            .filter_map(|f| graph.file(*f).input)
    };
    let mut out = HashMap::default();
    let mut stack = Vec::new();
    for root in graph.builds.all_ids() {
        let outs = graph.builds[root].dependencies.outs().iter();
        let mut outs = outs
            .map(|f| graph.file(*f).path())
            .filter(|path| placed.contains(path))
            .peekable();
        if outs.peek().is_none() {
            continue;
        }
        stack.push((root, false));
        while let Some((id, expanded)) = stack.pop() {
            if expanded {
                let below = producers(id).map(|p| known[p].saturating_sub(2));
                let own = u32::from(graph.builds[id].cmdline.is_some());
                known[id] = below.max().unwrap_or(0) + own + 2;
            } else if known[id] == 0 {
                known[id] = 1;
                stack.push((id, true));
                stack.extend(producers(id).filter(|p| known[*p] == 0).map(|p| (p, false)));
            }
        }
        out.extend(outs.map(|path| (path.to_path_buf(), known[root] - 2)));
    }
    out
}

/// The targets a run builds: the named ones less the loaded manifest; where
/// none was named those of the `default` statements, and without any, as ninja
/// does, each output that no other step takes. `None` when that is the manifest
/// alone, or nothing.
pub fn targets_to_build(
    named: Vec<String>,
    manifest: &str,
    loader: &load::Loader,
) -> Result<Option<Vec<String>>> {
    let any_named = !named.is_empty();
    let named = without_loaded_manifest(named, manifest);
    if any_named && named.is_empty() {
        return Ok(None);
    }
    let targets = requested_targets(named, loader)?;
    if !targets.is_empty() {
        return Ok(Some(targets));
    }
    let roots = roots(&loader.graph);
    if roots.is_empty() && loader.graph.builds.all_ids().next().is_some() {
        bail!("every output is the input of another step, so no target can be chosen");
    }
    let roots = without_loaded_manifest(roots, manifest);
    Ok((!roots.is_empty()).then_some(roots))
}

/// The outputs that are no step's input, in the order of the file.
fn roots(graph: &Graph) -> Vec<String> {
    let outs = |id| graph.builds[id].dependencies.outs().iter();
    let files = graph.builds.all_ids().flat_map(outs);
    let files = files.map(|f| graph.file(*f));
    let roots = files.filter(|f| f.dependents.is_empty());
    roots.map(|f| f.name.clone()).collect()
}

/// The named targets less the manifest this run loaded.
///
/// A request for the loaded manifest is already answered. qemu 11.1.2's
/// GNUmakefile runs `ninja build.ninja` to refresh a stamp, and real ninja
/// answers "no work to do" because configure has just written the file. The
/// driver judges no freshness, so it built meson's regeneration edge as a
/// task, whose command (`build/pyvenv/bin/meson`) the sandbox does not carry:
/// exit 127, and make then built nothing. Every edge producing the loaded
/// manifest is a regeneration edge, so the path alone identifies it. Inside a
/// build the manifest is always the one configure wrote; nothing here
/// regenerates it, which is what real ninja does when the file is current.
// shortcut: compares canonical spellings, so an absolute name for a relative
// manifest still schedules the edge; resolve both against the cwd if a
// caller spells it that way.
pub fn without_loaded_manifest(named: Vec<String>, manifest: &str) -> Vec<String> {
    let manifest = canon::to_owned_canon_path(manifest);
    named
        .into_iter()
        .filter(|t| {
            let is_manifest = canon::to_owned_canon_path(t.as_str()) == manifest;
            if is_manifest {
                eprintln!(
                    "nix-ninja: {t} is the manifest this run loaded; configure wrote it, \
                     so it is current and is not rebuilt"
                );
            }
            !is_manifest
        })
        .collect()
}

fn requested_targets(named: Vec<String>, loader: &load::Loader) -> Result<Vec<String>> {
    if !named.is_empty() {
        return Ok(named);
    }
    let defaults: Vec<String> = loader
        .default
        .iter()
        .map(|id| loader.graph.file(*id).name.clone())
        .collect();
    // n2 makes a node for any name a `default` spells, where ninja refuses an
    // unknown one at parse time; without this a typo surfaces only after
    // every other default resolved, as an internal file id.
    if let Some(id) = loader
        .default
        .iter()
        .find(|id| loader.graph.file(**id).input.is_none())
    {
        return Err(anyhow!(
            "`default` names {}, which no build statement produces",
            loader.graph.file(*id).name
        ));
    }
    Ok(defaults)
}

pub(crate) fn load_file(build_filename: &str) -> Result<load::Loader> {
    let (path, text) = read_manifest(build_filename)?;
    parse_manifest(&path, &text)
}

fn read_manifest(build_filename: &str) -> Result<(PathBuf, String)> {
    let path = PathBuf::from(canon::to_owned_canon_path(build_filename));
    match scanner::read_file_with_nul(&path) {
        Ok(text) => Ok((path, text)),
        Err(e) => bail!("read {}: {}", path.display(), e),
    }
}

fn parse_manifest(path: &Path, text: &str) -> Result<load::Loader> {
    let mut loader = load::Loader::new();
    // The manifest is a file of its own graph.
    loader
        .graph
        .files
        .id_from_canonical(path.to_string_lossy().into_owned());
    loader.parse(path.to_path_buf(), text)?;
    Ok(loader)
}

/// Every file `bid` transitively orders after: its ordering inputs, those of
/// their producers, and so on. A local edge's command reads all of them from
/// the build dir.
fn input_closure(graph: &Graph, bid: BuildId) -> Vec<FileId> {
    let mut seen_builds: HashSet<BuildId> = HashSet::from_iter([bid]);
    let mut seen_files: HashSet<FileId> = HashSet::default();
    let mut out = Vec::new();
    let mut queue = vec![bid];
    while let Some(b) = queue.pop() {
        for &fid in graph.builds[b].ordering_ins() {
            if !seen_files.insert(fid) {
                continue;
            }
            out.push(fid);
            if let Some(producer) = graph.files.by_id[fid].input {
                if seen_builds.insert(producer) {
                    queue.push(producer);
                }
            }
        }
    }
    out
}

/// The files whose change makes an edge run again: its inputs without the
/// order-only ones, a phony standing for its own.
fn dirtying_files(graph: &Graph, bid: BuildId) -> Vec<FileId> {
    let mut seen: HashSet<FileId> = HashSet::default();
    let mut out = Vec::new();
    let mut queue = vec![bid];
    while let Some(b) = queue.pop() {
        for &fid in graph.builds[b].dirtying_ins() {
            if !seen.insert(fid) {
                continue;
            }
            match graph.files.by_id[fid].input {
                Some(p) if graph.builds[p].cmdline.is_none() => queue.push(p),
                _ => out.push(fid),
            }
        }
    }
    out
}

/// Make each compile of a generated source wait for the generated headers in
/// its include directories that no edge ties to it, and return how many
/// compiles wait.
///
/// The source does not exist when DRV mode resolves the graph, so an include
/// it makes of a header another edge writes is first seen by the dynamic task,
/// which has no graph to ask. ninja builds such a compile when the header's
/// edge happens to run first, so only the edges these targets already need
/// count. The scan still decides which of the headers the compile reads.
///
/// Each such compile walks the graph below it, and once more for each header
/// it might wait for.
/// DEFER(a DRV-mode graph of many thousand generated sources): share the walks.
fn order_after_generated_headers(graph: &mut Graph, targets: &[FileId], build_dir: &Path) -> usize {
    let place = |name: &str| task::resolved_lexical(&build_dir.join(name));
    let mut wanted: HashSet<BuildId> = HashSet::default();
    let mut files: Vec<FileId> = targets.to_vec();
    while let Some(fid) = files.pop() {
        if let Some(bid) = graph.files.by_id[fid].input.filter(|b| wanted.insert(*b)) {
            files.extend(graph.builds[bid].ordering_ins());
        }
    }
    // Graph order, so that a run repeats: an edge added for one compile can
    // rule out one for the next.
    let wanted: Vec<BuildId> = graph
        .builds
        .all_ids()
        .filter(|b| wanted.contains(b))
        .collect();
    let (headers, places): (Vec<FileId>, Vec<PathBuf>) = wanted
        .iter()
        .flat_map(|bid| graph.builds[*bid].outs())
        .map(|fid| (*fid, place(&graph.files.by_id[*fid].name)))
        .filter(|(_, p)| header_like(p))
        .unzip();
    // Each with its place in graph order. What lies in one directory is one
    // run of the sorted list.
    let mut places: Vec<(PathBuf, usize)> = places.into_iter().zip(0..).collect();
    places.sort();
    let mut waiting = 0;
    for bid in wanted {
        let build = &graph.builds[bid];
        let name = |fid: &FileId| graph.files.by_id[*fid].name.as_str();
        let Some(cmdline) = build.cmdline.as_deref() else {
            continue;
        };
        let sources: Vec<PathBuf> = build
            .explicit_ins()
            .iter()
            .filter(|fid| graph.files.by_id[**fid].input.is_some())
            .map(|fid| place(name(fid)))
            .collect();
        if sources.is_empty()
            || !task::is_compile_task(build.deps.as_deref(), build.outs().iter().map(name))
        {
            continue;
        }
        let dirs: Vec<PathBuf> = task::include_dirs_as_given(cmdline)
            .iter()
            .map(|d| place(d))
            .chain(
                sources
                    .iter()
                    .filter_map(|s| Some(s.parent()?.to_path_buf())),
            )
            .collect();
        // What the task carries already: its inputs, and a phony's in place of
        // the phony. A header that only a producer of them waits for exists by
        // then and is still not in the compile's sandbox.
        let mut carried: HashSet<FileId> = HashSet::default();
        let mut files = build.ordering_ins().to_vec();
        while let Some(fid) = files.pop() {
            let phony = graph.files.by_id[fid]
                .input
                .filter(|b| graph.builds[*b].cmdline.is_none());
            if let (true, Some(b)) = (carried.insert(fid), phony) {
                files.extend(graph.builds[b].ordering_ins());
            }
        }
        let mut new: Vec<usize> = dirs
            .iter()
            .flat_map(|d| {
                let from = places.partition_point(|(p, _)| p < d);
                places[from..]
                    .iter()
                    .take_while(move |(p, _)| p.starts_with(d))
            })
            .map(|(_, at)| *at)
            .filter(|at| !carried.contains(&headers[*at]))
            .collect();
        new.sort();
        new.dedup();
        let new: Vec<FileId> = new.into_iter().map(|at| headers[at]).collect();
        let (new, _) = task::split_cyclic(graph, bid, &new);
        waiting += usize::from(!new.is_empty());
        for fid in new {
            dyndep::add_implicit_input(graph, bid, fid);
        }
    }
    waiting
}

#[cfg(test)]
mod generated_header_order_tests;

/// Build steps go through this sequence of states.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BuildState {
    /// Default initial state, for Builds unneeded by the current build.
    Unneeded,
    /// Builds are in the topological sort of the desired targets.
    Want,
    /// Builds whose dependencies are all ready.
    Ready,
    /// Derivation for the build task is being written.
    Running,
    /// Derivation has been written to the Nix store.
    Done,
}

/// BuildStates is a state machine for build targets.
///
/// It tracks the progress of each build and lets the Scheduler know when a
/// build is ready to be started.
struct BuildStates {
    states: DenseMap<BuildId, BuildState>,

    /// Total number of builds that haven't had a derivation generated yet.
    total_pending: usize,

    /// Edges with a command the want phase reached: the denominator
    /// `resolved n/total` prints against. Counted separately from
    /// `total_pending` because phonies never resolve (tasks only counts
    /// the resolve path in `start` that phonies return before), so a
    /// denominator that included them could never converge.
    total_wanted: usize,

    /// Builds in the ready state, stored redundantly for quick access.
    ready: VecDeque<BuildId>,

    /// How many of a waiting build's inputs, from the first, `inputs_done`
    /// found done. A build stays done, so it goes on from there: a link of
    /// thousands of objects is asked about after each of them.
    done_ahead: HashMap<BuildId, usize>,
}

impl BuildStates {
    fn new(size: BuildId) -> Self {
        BuildStates {
            states: DenseMap::new_sized(size, BuildState::Unneeded),
            total_pending: 0,
            total_wanted: 0,
            ready: VecDeque::new(),
            done_ahead: HashMap::default(),
        }
    }

    /// Whether every build that writes an input of `bid` is done.
    fn inputs_done(&mut self, graph: &Graph, bid: BuildId) -> bool {
        let ins = graph.builds[bid].ordering_ins();
        let ahead = self.done_ahead.entry(bid).or_default();
        while let Some(fid) = ins.get(*ahead) {
            // Only generated inputs contribute to readiness.
            let writer = graph.files.by_id[*fid].input;
            if writer.is_some_and(|b| self.states[b] != BuildState::Done) {
                return false;
            }
            *ahead += 1;
        }
        self.done_ahead.remove(&bid);
        true
    }

    fn get(&self, bid: BuildId) -> BuildState {
        self.states[bid]
    }

    fn set(&mut self, bid: BuildId, state: BuildState) {
        let prev = std::mem::replace(&mut self.states[bid], state);

        if prev == BuildState::Unneeded {
            self.total_pending += 1;
        }

        match state {
            BuildState::Ready => {
                self.ready.push_back(bid);
            }
            BuildState::Done => {
                self.total_pending -= 1;
            }
            _ => {}
        }
    }

    fn unfinished(&self) -> bool {
        self.total_pending > 0
    }

    fn total_wanted(&self) -> usize {
        self.total_wanted
    }

    fn want_file(&mut self, graph: &Graph, stack: &mut Vec<FileId>, fid: FileId) -> Result<bool> {
        let file = &graph.files.by_id[fid];
        let Some(bid) = file.input else {
            return Ok(true);
        };
        // The producer of a file on the stack has no state until its inputs
        // are walked. Its validations are walked after that and may use what
        // it makes, as in ninja, so that is no cycle.
        let state = self.get(bid);
        if state != BuildState::Unneeded {
            return Ok(state == BuildState::Done);
        }

        // Check for a dependency cycle.
        if let Some(cycle) = stack.iter().position(|&sid| sid == fid) {
            let mut err = "dependency cycle: ".to_string();
            for &fid in stack[cycle..].iter() {
                err.push_str(&format!("{} -> ", graph.files.by_id[fid].name));
            }
            err.push_str(&file.name);
            anyhow::bail!(err);
        }

        stack.push(fid);
        let state = self.want_build(graph, stack, bid)?;
        stack.pop();
        Ok(state == BuildState::Done)
    }

    fn want_build(
        &mut self,
        graph: &Graph,
        stack: &mut Vec<FileId>,
        bid: BuildId,
    ) -> Result<BuildState> {
        let state = self.get(bid);
        if state != BuildState::Unneeded {
            return Ok(state); // Already visited.
        }

        let build = &graph.builds[bid];
        let mut state = BuildState::Want;

        // Any Build whose inputs are all ready is ready.
        let mut ready = true;
        for &fid in build.ordering_ins() {
            if !self.want_file(graph, stack, fid)? {
                ready = false;
            }
        }
        if ready {
            state = BuildState::Ready;
        }

        self.set(bid, state);
        // First visit only (the early return above skips the visited):
        // an edge with a command is one `start` will resolve and tasks
        // will count, so the denominator converges with the numerator.
        if build.cmdline.is_some() {
            self.total_wanted += 1;
        }

        for &fid in build.validation_ins() {
            let _ = self.want_file(graph, stack, fid)?;
        }

        Ok(state)
    }

    pub fn pop_ready(&mut self) -> Option<BuildId> {
        self.ready.pop_front()
    }
}

/// Topological scheduler of a Ninja build graph.
///
/// Calls out to Runner to start a build task when all its dependencies are
/// ready.
struct Scheduler<'a> {
    graph: &'a mut Graph,
    runner: &'a mut task::Runner,
    build_states: BuildStates,
}

impl<'a> Scheduler<'a> {
    fn new(graph: &'a mut Graph, runner: &'a mut task::Runner) -> Self {
        let build_count = graph.builds.next_id();

        Scheduler {
            graph,
            runner,
            build_states: BuildStates::new(build_count),
        }
    }

    pub fn lookup(&self, name: &str) -> Option<FileId> {
        self.graph.files.lookup(&canon::to_owned_canon_path(name))
    }

    pub fn want_file(&mut self, fid: FileId) -> Result<()> {
        let mut stack = Vec::new();
        self.build_states.want_file(self.graph, &mut stack, fid)?;
        Ok(())
    }

    pub fn total_wanted(&self) -> usize {
        self.build_states.total_wanted()
    }

    /// The declared inputs of every wanted build, handed to
    /// `Runner::upload_sources_ahead`.
    fn upload_sources_ahead(&mut self) {
        let fids = self
            .graph
            .builds
            .all_ids()
            .filter(|&bid| self.build_states.get(bid) != BuildState::Unneeded)
            .flat_map(|bid| self.graph.builds[bid].ordering_ins().to_vec())
            .collect();
        self.runner.upload_sources_ahead(&self.graph.files, fids);
    }

    // Given a build that just finished generating its derivation, check
    // whether its dependent builds are now ready.
    fn ready_dependents(&mut self, bid: BuildId) {
        let build = &self.graph.builds[bid];
        self.build_states.set(bid, BuildState::Done);

        let mut dependents = HashSet::default();
        for &fid in build.outs() {
            for &bid in &self.graph.files.by_id[fid].dependents {
                if self.build_states.get(bid) != BuildState::Want {
                    continue;
                }
                dependents.insert(bid);
            }
        }

        for bid in dependents {
            if self.build_states.inputs_done(self.graph, bid) {
                self.build_states.set(bid, BuildState::Ready);
            }
        }
    }

    /// Build every dyndep file, then fold what they say into the graph.
    ///
    /// `bindings` maps an edge's first explicit output to the dyndep file
    /// it named. The edges are recovered from the graph rather than
    /// trusted from the file, so a dyndep file that names an edge which
    /// never asked for it is refused instead of silently amending
    /// something unrelated.
    fn note_command_reads(&mut self) {
        self.runner.note_command_reads(self.graph);
    }

    fn load_all_dyndep(
        &mut self,
        rpc_client: &Arc<BuilderRpcClient>,
        store_dir: &StoreDir,
        bindings: &HashMap<String, String>,
    ) -> Result<()> {
        // dyndep file -> the edges that named it.
        let mut by_file: HashMap<FileId, HashSet<BuildId>> = HashMap::default();
        for (out, dd) in bindings {
            let Some(out_fid) = self.lookup(out) else {
                continue;
            };
            let Some(bid) = self.graph.files.by_id[out_fid].input else {
                continue;
            };
            let dd_fid = self
                .lookup(dd)
                .ok_or_else(|| anyhow!("dyndep file {dd} is not in the build graph"))?;
            by_file.entry(dd_fid).or_default().insert(bid);
        }
        if by_file.is_empty() {
            return Ok(());
        }

        eprintln!(
            "nix-ninja: dyndep: building {} file(s) before scheduling",
            by_file.len()
        );
        for &dd_fid in by_file.keys() {
            self.want_file(dd_fid)?;
        }
        failed_tasks(self.run()?)?;

        for (dd_fid, bound) in &by_file {
            let name = self.graph.files.by_id[*dd_fid].name.clone();
            let derived = self.runner.resolve_target(*dd_fid);
            if derived.is_empty() {
                bail!("dyndep file {name} produced no output");
            }
            let built = local::build_derived_files(rpc_client, store_dir, &derived)?;
            let host = built
                .get(&derived[0].build_path)
                .ok_or_else(|| anyhow!("dyndep file {name} was not materialized"))?;
            let bytes = std::fs::read(host)
                .map_err(|e| anyhow!("reading dyndep file {name} at {}: {e}", host.display()))?;
            let entries = dyndep::parse_dyndep(&bytes)
                .map_err(|e| anyhow!("parsing dyndep file {name}: {e}"))?;

            for (out, entry) in &entries {
                let Some(out_fid) = self.lookup(out) else {
                    // A dyndep file may name edges outside the requested
                    // target set; those are simply not our concern.
                    continue;
                };
                let Some(bid) = self.graph.files.by_id[out_fid].input else {
                    continue;
                };
                if !bound.contains(&bid) {
                    bail!(
                        "dyndep file {name} amends {out}, which did not name it; \
                         refusing rather than applying dependencies to an edge \
                         that never asked for them"
                    );
                }
                dyndep::apply_entry(self.graph, bid, entry)
                    .map_err(|e| anyhow!("applying dyndep file {name}: {e}"))?;
                self.build_states.done_ahead.remove(&bid);
            }
        }

        Ok(())
    }

    /// The deferral graph edit: add the producer's fids as implicit inputs
    /// of the consumer, move the edge from Running back to Want, and make
    /// it Ready at once if `inputs_done` now passes. A producer that
    /// already depends on the consumer is left out and named: waiting for
    /// it would never end.
    fn handle_deferred_input(
        &mut self,
        consumer: BuildId,
        defer: &task::DeferMiss,
        new: &[n2::graph::FileId],
    ) -> Result<()> {
        task::uncount_deferred_resolve();
        // The cycle guard, before any graph edit. A candidate can be a
        // spelling in a branch the build never takes, kept because the
        // confirming preprocessor run could not finish, so a cycle through
        // its producer is no reason to stop a build real ninja completes. A
        // header the compile does read fails its own task, by name.
        let (new, cyclic) = task::split_cyclic(self.graph, consumer, new);
        for fid in &cyclic {
            eprintln!(
                "nix-ninja: deferral refused: header {} names a producer that already depends on this edge ({}); building the edge without it",
                defer.header, self.graph.files.by_id[*fid].name
            );
        }
        if new.is_empty() {
            // Nothing new to add: the re-run missed again with the producer's
            // output already an input, so that output does not supply the
            // header (a dead `#if` spelling inside a module tree). The task
            // did not emit, so returning here would leave the edge Running
            // forever. Build it once more with no index, exactly as without
            // deferral: never worse than before the feature.
            self.runner.suppress_defer(consumer);
            self.build_states.set(consumer, BuildState::Want);
            self.build_states.set(consumer, BuildState::Ready);
            if cyclic.is_empty() {
                eprintln!(
                    "nix-ninja: deferral on {} added nothing; building the edge without it",
                    defer.header
                );
            }
            return Ok(());
        }
        // Add the inputs using the same graph edit a dyndep entry makes,
        // so the implicit-input run and the counts stay in step.
        for fid in &new {
            dyndep::add_implicit_input(self.graph, consumer, *fid);
        }
        // Want the producer. A target-only run (`nix-ninja <one object>`)
        // never wanted an edge outside that object's closure, and an
        // Unneeded producer is never scheduled: the consumer would wait in
        // Want forever and the run would stop with it unbuilt.
        for fid in &new {
            let mut stack = Vec::new();
            self.build_states.want_file(self.graph, &mut stack, *fid)?;
        }
        // A deferral can want edges the first walk never reached, so the
        // denominator moves with it; otherwise `resolved n/total` freezes
        // against a stale total for the rest of the run.
        task::set_total_tasks(self.total_wanted() as u64);
        let label = self.graph.builds[consumer]
            .outs()
            .first()
            .map(|fid| self.graph.files.by_id[*fid].name.clone())
            .unwrap_or_default();
        eprintln!(
            "nix-ninja: deferred {label} until the producer of {} has built",
            defer.header
        );
        // Move the edge back to Want. It is Running now, and the implicit
        // input lands inside that run, so the edge's ordering inputs are no
        // longer all Done. `set` updates `total_pending` only on the
        // Unneeded->X transition; a Running->Want move keeps the counters
        // untouched, which is correct: the edge is still one the build owes.
        self.build_states.set(consumer, BuildState::Want);
        // Make it Ready at once if the producer is already done; otherwise
        // `ready_dependents` re-checks it when the producer completes,
        // through the file's `dependents` list `add_implicit_input` updated.
        self.build_states.done_ahead.remove(&consumer);
        if self.build_states.inputs_done(self.graph, consumer) {
            self.build_states.set(consumer, BuildState::Ready);
        }
        Ok(())
    }

    /// Run every wanted edge. Answers how many failed, which is above zero
    /// only under keep-going.
    fn run(&mut self) -> Result<usize> {
        // NIX_NINJA_KEEP_GOING=1 is ninja's -k: a failed task abandons its
        // dependents (they stay unready forever) while every independent
        // subtree drains, so one run surfaces every distinct failure -
        // built for the qtwebengine campaign, where each run otherwise
        // costs a round trip per undeclared-input convention. The run
        // still exits nonzero, with the failure count.
        let keep_going = std::env::var("NIX_NINJA_KEEP_GOING").as_deref() == Ok("1");
        let mut running = 0usize;
        let mut failed = 0usize;
        while self.build_states.unfinished() {
            let mut made_progress = false;
            while let Some(bid) = self.build_states.pop_ready() {
                let build = &self.graph.builds[bid];
                self.build_states.set(bid, BuildState::Running);
                // Ready means every ordering input is Done, order-only
                // included; the runner realises them before the edge runs.
                if let Some(member) = self.runner.local_edge_member(&self.graph.files, build) {
                    let closure = input_closure(self.graph, bid);
                    let dirtying = dirtying_files(self.graph, bid);
                    self.runner.start_local_edge(
                        &mut self.graph.files,
                        bid,
                        build,
                        member,
                        &closure,
                        &dirtying,
                    )?;
                } else {
                    self.runner
                        .start(&mut self.graph.files, &self.graph.builds, bid)?;
                }
                running += 1;
                made_progress = true;
            }

            if made_progress {
                continue;
            }

            // Nothing ready and nothing running: every remaining Want is
            // downstream of a failure, since success always readies
            // dependents. Without a failure it is a scheduler defect, which
            // must not end as a build that succeeded.
            if running == 0 {
                anyhow::ensure!(
                    failed > 0,
                    "{} edge(s) were never built and none failed: a defect in the scheduler",
                    self.build_states.total_pending
                );
                break;
            }

            let (bid, ok, defer) = task::time_phase(task::Phase::SchedulerWait, || {
                self.runner.wait(&mut self.graph.files)
            })?;
            running -= 1;
            if ok {
                if let Some(defer) = defer {
                    // A discovered deferral: the task's own miss was answered
                    // by the producer index before any store write, so the
                    // edge is re-queued with the producer's node added as an
                    // implicit input. The re-run resolves that input like
                    // any declared one and co-output expansion carries the
                    // tree. `new_ids` is empty when the task already
                    // carries everything the miss answers, which is the
                    // no-op case; the cycle guard leaves out a producer
                    // that would order the edge after itself.
                    let build = &self.graph.builds[bid];
                    let new = defer.new_ids(build);
                    if let Err(e) = self.handle_deferred_input(bid, &defer, &new) {
                        failed += 1;
                        eprintln!("nix-ninja: deferred input {e}");
                        if !keep_going {
                            anyhow::bail!(
                                "a deferral failed (set NIX_NINJA_KEEP_GOING=1 to collect all failures in one run)"
                            );
                        }
                    }
                } else {
                    self.ready_dependents(bid);
                }
            } else {
                failed += 1;
                if !keep_going {
                    anyhow::bail!("a task failed (set NIX_NINJA_KEEP_GOING=1 to collect all failures in one run)");
                }
            }
        }

        Ok(failed)
    }
}

#[cfg(test)]
mod system_tests {
    use super::{host_nix_system, nix_system_for, resolve_system, selected_system};

    /// The point of this one is that it must FAIL if the refactor changed what
    /// gets stamped into `drv.platform` on the machine everything was built
    /// on. `host_nix_system()` replaced a literal, and a replacement for a
    /// literal is only free if it returns the same string.
    // Both tests mutate one process-wide variable, and cargo runs them as
    // threads in one process. Without this lock they interleave and the
    // platform guard reads "aarch64-linux" and fails - intermittently, which
    // is the worst outcome for a test whose entire job is to fail loudly if
    // the emitted platform ever moves. Under nextest each test gets its own
    // process and it passes, so `nix flake check` would stay green while
    // `cargo test` flaked. c_include_parser's SCAN_TEST_LOCK does the same.
    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    #[cfg(target_arch = "x86_64")]
    fn unchanged_on_the_platform_this_tree_is_built_on() {
        let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        std::env::remove_var("NIX_NINJA_SYSTEM");
        assert_eq!(host_nix_system(), "x86_64-linux");
    }

    #[test]
    fn the_override_wins_but_only_outside_a_derivation() {
        let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        std::env::set_var("NIX_NINJA_SYSTEM", "aarch64-linux");
        assert_eq!(host_nix_system(), "aarch64-linux");
        // Set but empty must not become an empty drv.platform.
        std::env::set_var("NIX_NINJA_SYSTEM", "");
        assert_ne!(host_nix_system(), "");
        std::env::remove_var("NIX_NINJA_SYSTEM");
    }

    #[test]
    fn the_flag_beats_the_env_override_beats_the_host() {
        let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        std::env::remove_var("NIX_NINJA_SYSTEM");
        let host = host_nix_system();
        assert_eq!(selected_system(Some("aarch64-linux")), "aarch64-linux");
        // An empty flag falls through to the host rather than an empty platform.
        assert_eq!(selected_system(Some("")), host);
        std::env::set_var("NIX_NINJA_SYSTEM", "aarch64-linux");
        assert_eq!(selected_system(Some("x86_64-linux")), "x86_64-linux");
        assert_eq!(selected_system(None), "aarch64-linux");
        std::env::remove_var("NIX_NINJA_SYSTEM");
    }

    #[test]
    fn darwin_is_mapped_from_macos() {
        assert_eq!(nix_system_for("x86_64", "macos"), "x86_64-darwin");
        assert_eq!(nix_system_for("aarch64", "macos"), "aarch64-darwin");
        assert_eq!(nix_system_for("aarch64", "linux"), "aarch64-linux");
        assert_eq!(
            nix_system_for("wasm32", "wasi"),
            "wasm32-wasi-UNSUPPORTED-set-NIX_NINJA_SYSTEM"
        );
    }

    #[test]
    fn precedence_is_flag_then_env_then_host() {
        assert_eq!(
            resolve_system(
                Some("x86_64-linux"),
                Some("aarch64-linux"),
                "x86_64",
                "linux"
            ),
            "x86_64-linux"
        );
        assert_eq!(
            resolve_system(None, Some("aarch64-linux"), "x86_64", "linux"),
            "aarch64-linux"
        );
        assert_eq!(
            resolve_system(None, None, "x86_64", "linux"),
            "x86_64-linux"
        );
        // Empty strings fall through both rungs.
        assert_eq!(
            resolve_system(Some(""), Some(""), "aarch64", "macos"),
            "aarch64-darwin"
        );
    }
}

/// The deferral requeue, run on the production state machine without a
/// Runner. `handle_deferred_input` is the scheduler half; it needs a
/// `Scheduler`, which needs a `Runner`, which needs a store. What the
/// design pins here is the state the graph edit must leave behind, and
/// that is all `BuildStates`: a Running edge moves back to Want with
/// `total_pending` untouched (it is still one the build owes), the
/// implicit input lands inside the implicit run (the same edit
/// `add_implicit_input` makes), and the edge is Ready at once when its
/// producer is Done. A cycle refuses loudly rather than waiting forever.
///
/// The graph edit itself (`add_implicit_input`) is pinned in dyndep's own
/// tests; the deferral filter (`new_ids`) and the cycle predicate
/// (`producer_cycle`) are pinned in task's tests. This module pins the
/// transition what `run` performs between them.
#[cfg(test)]
mod deferred_input_tests {
    use super::{BuildState, BuildStates};
    use n2::graph::BuildId;

    /// A Running edge moves back to Want with the pending count
    /// untouched, and then to Ready, which queues it. The mutant this
    /// catches: `set` decrementing `total_pending` on Running->Want (the
    /// run would end early, abandoning the edge) or skipping the Ready
    /// push (the edge would never run).
    #[test]
    fn a_deferred_edge_returns_to_want_and_runs_again() {
        let mut states = BuildStates::new(BuildId::from(1));
        states.set(BuildId::from(0), BuildState::Want);
        states.set(BuildId::from(0), BuildState::Ready);
        assert_eq!(states.pop_ready(), Some(BuildId::from(0)));
        // The edge is picked up and starts running.
        states.set(BuildId::from(0), BuildState::Running);
        // The miss is answered: back to Want. total_pending is untouched -
        // the edge was never Done, so nothing was owed and repaid.
        states.set(BuildId::from(0), BuildState::Want);
        assert!(states.unfinished());
        // The producer is done, so the edge is Ready at once.
        states.set(BuildId::from(0), BuildState::Ready);
        assert_eq!(states.pop_ready(), Some(BuildId::from(0)));
        // And the second run completes normally.
        states.set(BuildId::from(0), BuildState::Done);
        assert!(!states.unfinished());
    }

    /// An input that leads back is a cycle, and a validation that uses what
    /// its own build makes is not.
    #[test]
    fn a_validation_may_use_what_it_validates_and_an_input_may_not() {
        let want = |edges: &str| {
            let mut loader = n2::load::Loader::new();
            let text = format!("rule r\n  command = r\n{edges}\n\0");
            loader.parse("build.ninja".into(), &text).unwrap();
            let graph = &loader.graph;
            let a = graph.files.lookup("a").unwrap();
            let mut states = BuildStates::new(graph.builds.next_id());
            let wanted = states.want_file(graph, &mut Vec::new(), a);
            wanted
                .map(|_| states.total_wanted())
                .map_err(|e| e.to_string())
        };
        assert_eq!(want("build a: r |@ v\nbuild v: r a"), Ok(2));
        let cycle = "dependency cycle: a -> v -> a".to_string();
        assert_eq!(want("build a: r v\nbuild v: r a"), Err(cycle.clone()));
        assert_eq!(want("build a: r || v\nbuild v: r a"), Err(cycle));
    }

    /// The answer after each finished input, and after an input is added in
    /// front of ones already found done.
    #[test]
    fn a_build_is_ready_when_the_last_of_its_inputs_is_done() {
        let mut loader = n2::load::Loader::new();
        let text =
            "rule r\n  command = r\nbuild a: r\nbuild b: r\nbuild c: r\nbuild all: r src a b\n\0";
        loader.parse("build.ninja".into(), text).unwrap();
        let graph = &mut loader.graph;
        let of = |graph: &n2::graph::Graph, name: &str| {
            let fid = graph.files.lookup(name).unwrap();
            (fid, graph.files.by_id[fid].input.unwrap())
        };
        let [a, b, c, all] = ["a", "b", "c", "all"].map(|n| of(graph, n));
        let mut states = BuildStates::new(graph.builds.next_id());
        for (_, bid) in [a, b, c, all] {
            states.set(bid, BuildState::Want);
        }
        assert!(!states.inputs_done(graph, all.1));
        states.set(a.1, BuildState::Done);
        assert!(!states.inputs_done(graph, all.1));
        crate::dyndep::add_implicit_input(graph, all.1, c.0);
        states.done_ahead.remove(&all.1);
        states.set(b.1, BuildState::Done);
        assert!(!states.inputs_done(graph, all.1), "c is not done");
        states.set(c.1, BuildState::Done);
        assert!(states.inputs_done(graph, all.1));
        assert!(states.done_ahead.is_empty());
    }

    /// The `set` bookkeeping the transition above rests on: only
    /// Unneeded->* grows the pending count, only *->Done shrinks it. A
    /// Running->Want move keeps both counters, which is what makes the
    /// requeue free.
    #[test]
    fn only_unneeded_grows_and_only_done_shrinks_the_pending_count() {
        let mut states = BuildStates::new(BuildId::from(1));
        // Unneeded -> Want grows.
        states.set(BuildId::from(0), BuildState::Want);
        assert!(states.unfinished());
        // Want -> Running keeps.
        states.set(BuildId::from(0), BuildState::Running);
        assert!(states.unfinished());
        // Running -> Want keeps (the deferral requeue).
        states.set(BuildId::from(0), BuildState::Want);
        assert!(states.unfinished());
        // Want -> Ready keeps, and queues.
        states.set(BuildId::from(0), BuildState::Ready);
        assert!(states.unfinished());
        assert_eq!(states.pop_ready(), Some(BuildId::from(0)));
        // Only Done shrinks.
        states.set(BuildId::from(0), BuildState::Done);
        assert!(!states.unfinished());
    }
}

#[cfg(test)]
mod requested_targets_tests {
    use super::requested_targets;
    use n2::load::Loader;
    use std::path::PathBuf;

    fn loader(ninja: &str) -> Loader {
        let mut l = Loader::new();
        let bytes = format!("{ninja}\0"); // the scanner's terminator, as read_file_with_nul adds it
        l.parse(PathBuf::from("build.ninja"), &bytes).unwrap();
        l
    }

    const GRAPH: &str = "rule cp\n  command = cp $in $out\n\
                         build a: cp src\nbuild b: cp src\nbuild c: cp src\n";

    /// With no target named, the `default` statements decide, in file
    /// order, across statements; ninja does the same.
    #[test]
    fn no_target_builds_the_defaults() {
        let l = loader(&format!("{GRAPH}default b a\ndefault c\n"));
        assert_eq!(requested_targets(vec![], &l).unwrap(), ["b", "a", "c"]);
    }

    /// A named target wins over the defaults.
    #[test]
    fn a_named_target_ignores_the_defaults() {
        let l = loader(&format!("{GRAPH}default b\n"));
        assert_eq!(requested_targets(vec!["c".into()], &l).unwrap(), ["c"]);
    }

    /// No target and no default: what no other step takes, the manifest's own
    /// step left out. Where every output is taken nothing can be chosen.
    #[test]
    fn no_target_and_no_default_builds_the_roots() {
        let build = |text: &str| super::targets_to_build(vec![], "build.ninja", &loader(text));
        let more = format!("{GRAPH}build d: cp a | b\nbuild build.ninja: cp src\n");
        assert_eq!(build(&more).unwrap().unwrap(), ["c", "d"]);
        assert_eq!(build("").unwrap(), None);
        let round = "rule r\n  command = x\nbuild a: r b\nbuild b: r a\n";
        assert!(build(round).is_err());
    }

    /// A default naming a file no edge produces (a typo, or an input) is
    /// refused by name before anything resolves.
    #[test]
    fn a_default_no_edge_produces_refuses_by_name() {
        for name in ["typo", "src"] {
            let l = loader(&format!("{GRAPH}default a {name}\n"));
            let e = requested_targets(vec![], &l).unwrap_err().to_string();
            assert!(e.contains(&format!("names {name},")), "{e}");
        }
    }

    /// meson's regeneration edge, in the shape qemu 11.1.2's graph carries it:
    /// the manifest is an output of a generator edge whose program lives in
    /// the build tree.
    const REGEN: &str = "rule REGENERATE_BUILD\n  \
                         command = build/pyvenv/bin/meson --internal regenerate .. .\n  \
                         generator = 1\n\
                         build build.ninja: REGENERATE_BUILD ../meson.build\n";

    /// Naming only the loaded manifest builds nothing, as real ninja answers
    /// "no work to do" for a manifest configure has just written. Reverting
    /// the filter schedules the regeneration edge and this fails.
    #[test]
    fn naming_only_the_loaded_manifest_builds_nothing() {
        let l = loader(&format!("{GRAPH}{REGEN}"));
        for spelling in ["build.ninja", "./build.ninja"] {
            let got = super::targets_to_build(vec![spelling.into()], "build.ninja", &l).unwrap();
            assert_eq!(got, None, "{spelling}");
        }
    }

    /// The manifest is dropped and every other named target kept, in order.
    #[test]
    fn the_manifest_is_dropped_beside_other_targets() {
        let l = loader(&format!("{GRAPH}{REGEN}"));
        let got = super::targets_to_build(
            vec!["c".into(), "build.ninja".into(), "a".into()],
            "build.ninja",
            &l,
        )
        .unwrap();
        assert_eq!(got, Some(vec!["c".to_string(), "a".to_string()]));
    }

    /// Control: a manifest under another name is not this one, and a named
    /// target that merely contains the name is kept; with nothing named the
    /// defaults still decide.
    #[test]
    fn only_the_loaded_manifest_is_dropped() {
        let l = loader(&format!("{GRAPH}{REGEN}default b\n"));
        let other = super::targets_to_build(vec!["build.ninja".into()], "sub/build.ninja", &l);
        assert_eq!(other.unwrap(), Some(vec!["build.ninja".to_string()]));
        let near = super::targets_to_build(vec!["build.ninja.stamp".into()], "build.ninja", &l);
        assert_eq!(near.unwrap(), Some(vec!["build.ninja.stamp".to_string()]));
        let none = super::targets_to_build(vec![], "build.ninja", &l);
        assert_eq!(none.unwrap(), Some(vec!["b".to_string()]));
    }
}

#[cfg(test)]
mod placement_depth_tests {
    use super::placement_depths;
    use n2::load::Loader;
    use std::path::PathBuf;

    fn depths(ninja: &str) -> rustc_hash::FxHashMap<PathBuf, u32> {
        let mut l = Loader::new();
        let bytes = format!("{ninja}\0");
        l.parse(PathBuf::from("build.ninja"), &bytes).unwrap();
        let all = l.graph.builds.all_ids();
        let outs = all.flat_map(|b| l.graph.builds[b].dependencies.outs());
        let outs: Vec<_> = outs.map(|f| l.graph.file(*f).path()).collect();
        let every = placement_depths(&l.graph, &outs.iter().copied().collect());
        // One asked for alone is as deep, and no other is answered for.
        for (path, depth) in &every {
            let one = placement_depths(&l.graph, &[path.as_path()].into_iter().collect());
            assert_eq!(one, [(path.clone(), *depth)].into_iter().collect());
        }
        every
    }

    /// An archive over objects over a generated header: each edge sits one
    /// wave above its deepest producer, through every input kind, and a phony
    /// in between adds no wave. The archive reaches the header's generator
    /// only through an ORDER-ONLY phony, as GN's inputdeps does (libhid.a).
    #[test]
    fn each_edge_sits_above_its_deepest_producer() {
        let d = depths(
            "rule r\n  command = r $out\n\
             build gen.h: r src.in\n\
             build a.o: r a.c | gen.h\n\
             build b.o: r b.c\n\
             build deps: phony gen.h\n\
             build lib.a: r a.o || deps\n\
             build top: r b.o lib.a\n",
        );
        let at = |p: &str| d[&PathBuf::from(p)];
        assert_eq!(at("gen.h"), 1);
        assert_eq!(at("b.o"), 1);
        assert_eq!(at("a.o"), 2, "implicit input gen.h");
        assert_eq!(at("deps"), 1, "a phony adds no wave");
        assert_eq!(at("lib.a"), 3);
        assert_eq!(at("top"), 4);
        assert!(
            !d.contains_key(&PathBuf::from("src.in")),
            "a source is no output"
        );
    }

    /// An order-only input orders like any other: dropped from the walk, an
    /// archive whose only deep input is order-only would go in a wave with
    /// the producers it needs.
    #[test]
    fn an_order_only_input_orders() {
        let d = depths(
            "rule r\n  command = r $out\n\
             build g: r s\nbuild h: r g\nbuild x: r s || h\n",
        );
        assert_eq!(d[&PathBuf::from("x")], 3);
    }
}

#[cfg(test)]
mod dirtying_files_tests {
    use super::dirtying_files;
    use std::path::PathBuf;

    /// ninja's rule: an explicit or implicit input makes an edge run again,
    /// an order-only one does not, and a phony counts as what it names.
    #[test]
    fn order_only_inputs_do_not_count_and_a_phony_is_what_it_names() {
        let mut l = n2::load::Loader::new();
        l.parse(
            PathBuf::from("build.ninja"),
            "rule r\n  command = r $out\n\
              build made: r deep.in\n\
              build inner: phony named.in || later.in\n\
              build outer: phony inner\n\
              build x: r a.in made | b.in outer || c.in\n\0",
        )
        .unwrap();
        let x = l.graph.files.lookup("x").unwrap();
        let bid = l.graph.files.by_id[x].input.unwrap();
        let mut got: Vec<String> = dirtying_files(&l.graph, bid)
            .iter()
            .map(|f| l.graph.files.by_id[*f].name.clone())
            .collect();
        got.sort();
        assert_eq!(got, ["a.in", "b.in", "made", "named.in"]);
    }
}
