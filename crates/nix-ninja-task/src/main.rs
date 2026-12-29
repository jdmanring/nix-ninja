#![cfg_attr(all(not(test), target_os = "linux", target_env = "gnu"), no_main)]

use anyhow::{Context as _, Result};
use harmonia_store_path::StoreDir;
use nix_ninja_task::derived_file::{
    copy_tree, copy_tree_keeping_links, create_symlinks_with, materialize_store_links,
    split_encoded_list, store_output, DerivedFile, Made,
};
use nix_ninja_task::patchelf;
use nix_ninja_task::prelude;
use std::env;
use std::ffi::OsString;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// What a step is asked to do. The driver writes these arguments
/// (`build_task_derivation`), and a step is started for each, so they are read
/// here and by no library.
#[derive(Debug, PartialEq)]
struct Cli {
    /// The Nix store directory: `--store-dir`, or `NIX_STORE`.
    store_dir: StoreDir,

    /// Directory prefix to recreate sources via symlinks. Without it
    /// `$NIX_BUILD_TOP/source/build`, or `/build/source/build` when
    /// `NIX_BUILD_TOP` is not set.
    build_dir: Option<PathBuf>,

    /// Optional build target description.
    description: Option<String>,

    /// A tree to copy, links kept and files writable, to the build
    /// directory's parent before the inputs are placed over it: the source
    /// tree as configuring left it, which an install command reads by
    /// absolute path. Inputs then replace what the copy holds.
    source: Option<PathBuf>,

    /// After the command, replace each link under this directory that names
    /// a store path outside it with a copy of what it names. An install
    /// command copies a placed input as the link it is.
    materialize: Option<PathBuf>,

    /// Command to run.
    cmdline: String,
}

impl Cli {
    /// Reads `--name value` and `--name=value`, and the command, which is the
    /// one argument that is no option. `store` is what `NIX_STORE` holds.
    fn read(args: impl Iterator<Item = OsString>, store: Option<String>) -> Result<Self> {
        let mut args = args.map(|arg| {
            let not_text = |arg| anyhow::anyhow!("argument {arg:?} is not UTF-8");
            arg.into_string().map_err(not_text)
        });
        let mut store = store.unwrap_or_else(|| "/nix/store".to_string());
        let (mut build_dir, mut description) = (None, None);
        let (mut source, mut materialize, mut cmdline) = (None, None, None);
        while let Some(arg) = args.next().transpose()? {
            if !arg.starts_with('-') {
                anyhow::ensure!(cmdline.is_none(), "a second command: {arg}");
                cmdline = Some(arg);
                continue;
            }
            let (name, given) = match arg.split_once('=') {
                Some((name, value)) => (name, Some(value.to_string())),
                None => (arg.as_str(), None),
            };
            let value = || match given {
                Some(value) => Ok(value),
                None => {
                    (args.next()).unwrap_or_else(|| Err(anyhow::anyhow!("{name} has no value")))
                }
            };
            match name {
                "--store-dir" => store = value()?,
                "--build-dir" => build_dir = Some(value()?.into()),
                "--description" => description = Some(value()?),
                "--source" => source = Some(value()?.into()),
                "--materialize" => materialize = Some(value()?.into()),
                _ => anyhow::bail!("unexpected argument {arg}"),
            }
        }
        Ok(Cli {
            store_dir: (store.parse()).with_context(|| format!("store directory {store}"))?,
            build_dir,
            description,
            source,
            materialize,
            cmdline: cmdline.context("no command to run")?,
        })
    }
}

/// Resolve an attr that may arrive inline or via passAsFile. Absence of
/// both is an error, not an empty list: a task with no inputs at all is
/// a malformed derivation, and treating it as empty would let a plumbing
/// regression read as a clean build.
fn inline_or_pass_as_file(name: &str) -> Result<String> {
    if let Ok(v) = env::var(name) {
        return Ok(v);
    }
    let path_var = format!("{name}Path");
    match env::var(&path_var) {
        Ok(p) => Ok(fs::read_to_string(&p)
            .map_err(|e| anyhow::anyhow!("reading {path_var}={p}: {e}"))?),
        Err(_) => Err(anyhow::anyhow!(
            "neither {name} nor {path_var} is set; the driving nix-ninja and this nix-ninja-task disagree about attr passing"
        )),
    }
}

/// An attr that may be absent and may ride passAsFile: `None` only when
/// neither the variable nor its `Path` twin is set. A `Path` that cannot be
/// read is an ERROR, not an absent list: read as absent, it drops every
/// entry in silence and the task fails later naming something else.
fn optional_inline_or_pass_as_file(name: &str) -> Result<Option<String>> {
    if env::var_os(name).is_none() && env::var_os(format!("{name}Path")).is_none() {
        return Ok(None);
    }
    inline_or_pass_as_file(name).map(Some)
}

fn leading_ups(p: &std::path::Path) -> usize {
    p.components()
        .take_while(|c| matches!(c, std::path::Component::ParentDir))
        .count()
}

nix_ninja_task::start!(|| {
    let done = run();
    if let Err(err) = &done {
        eprintln!("Error: {err:?}");
    }
    done.is_ok()
});

fn run() -> Result<()> {
    let started = std::time::Instant::now();
    let cli = Cli::read(env::args_os().skip(1), env::var("NIX_STORE").ok())?;

    let raw_inputs = inline_or_pass_as_file("NIX_NINJA_INPUTS")?;
    let raw_outputs = inline_or_pass_as_file("NIX_NINJA_OUTPUTS")?;

    let mut inputs = Vec::new();
    for encoded in split_encoded_list(&raw_inputs) {
        // println!("Processing input {}", encoded);
        let input = DerivedFile::from_encoded(&cli.store_dir, encoded)?;
        inputs.push(input);
    }

    let mut outputs = Vec::new();
    for encoded in split_encoded_list(&raw_outputs) {
        // println!("Processing output {}", encoded);
        let output = DerivedFile::from_encoded(&cli.store_dir, encoded)?;
        outputs.push(output);
    }

    // SELF-DEFENDING depth: the driver computes a mirrored build dir from
    // the inputs it can see, but discovered and dynamically-added inputs
    // climb too, and every driver path that under-computed the depth sent
    // a `..`-heavy input escaping the writable tree (mkdir /src, EACCES).
    // The task knows its final input list, so it deepens its own build
    // dir with synthetic components until every climb stays under its build
    // root (`build_root`: /build in a sandbox, NIX_BUILD_TOP without one).
    //
    // The measure is where a climb lands, not how far it climbs. When the
    // driver hands over the real build dir (`/build/<src>/build`, the
    // drop-in case), inputs arrive as the model's absolute-path alias,
    // `../../../../../build/<src>/tests/x`: more `..` than the dir is deep,
    // because the chain was compensated for a `cd <subdir>` the input is
    // not resolved from. Under POSIX a `..` at `/` is a no-op, so that
    // alias resolves to `/build/<src>/tests/x` - exactly where the file
    // belongs - and deepening the dir to "absorb" the climb is what moved
    // it away (qtsvg: cwd became `build/nnd0` and CMake's
    // autogen plan, rewritten against the cwd, lost its sources). Resolve
    // each input with the root clamped and deepen only for one that ends
    // outside the build root, which is the case the defence was written for.
    // A climb that lands exactly on the root counts too: `root` itself is no
    // answer, so the shallowest a build dir is ever deepened to is one under
    // it, and `under_root` clamps there, where `Path::join` would climb out.
    let root = build_root(env::var_os("NIX_BUILD_TOP"));
    let cli_build_dir = task_build_dir(cli.build_dir.clone(), &root);
    let build_dir = {
        let escapes = |dir: &std::path::Path| -> bool {
            inputs
                .iter()
                .any(|i| !under_root(dir, &i.build_path).starts_with(&root))
        };
        let max_up = inputs
            .iter()
            .map(|i| leading_ups(&i.build_path))
            .max()
            .unwrap_or(0);
        let below_build = cli_build_dir
            .strip_prefix(&root)
            .map(|r| r.components().count())
            .unwrap_or(usize::MAX);
        let mut b = cli_build_dir.clone();
        if below_build != usize::MAX && max_up >= below_build && escapes(&b) {
            for i in 0..(max_up - below_build) {
                b.push(format!("nnd{i}"));
            }
            println!(
                "nix-ninja-task: deepened build dir to {} (inputs climb {max_up}, caller gave {below_build})",
                b.display()
            );
        }
        b
    };

    if let Some(source) = &cli.source {
        let parent = cli_build_dir.parent().ok_or_else(|| {
            anyhow::anyhow!("--source: {} has no parent", cli_build_dir.display())
        })?;
        copy_tree_keeping_links(source, parent)?;
        eprintln!(
            "nix-ninja-task: copied {} to {}",
            source.display(),
            parent.display()
        );
    }

    fs::create_dir_all(&build_dir)
        .map_err(|e| anyhow::anyhow!("create_dir_all({}): {e}", build_dir.display()))?;
    std::env::set_current_dir(&build_dir)
        .map_err(|e| anyhow::anyhow!("set_current_dir({}): {e}", build_dir.display()))?;

    // Python resolves a script symlink when computing sys.path[0]
    // (getpath realpaths it), so a wrapper script materialized as a
    // symlink to a single-file store object cannot import its sibling
    // modules - python looks inside the store object's directory, which
    // holds one file. Prepend every .py input's build-dir-relative
    // directory to PYTHONPATH; the symlink directories hold all the
    // sibling symlinks, so imports resolve there.
    let py_parents: Vec<std::path::PathBuf> = {
        let mut v = Vec::new();
        for input in &inputs {
            if input.build_path.extension().is_some_and(|e| e == "py") {
                if let Some(parent) = input.build_path.parent() {
                    if !v.iter().any(|p| p == parent) {
                        v.push(parent.to_path_buf());
                    }
                }
            }
        }
        v
    };

    // The source directory of the derivation needs to have all build inputs
    // symlinked while preserving the original directory hierarchy of the
    // sources. This ensures relative includes and other path-dependent
    // references remain valid.
    // A directory this task both receives and declares as an output is a tree
    // the command edits in place - ExternalProject's patch step runs `patch`
    // inside SOURCE_DIR. Placed as links into the read-only store, patch
    // refuses every file ("is not a regular file -- refusing to patch",
    // measured on B). Partition those inputs out and copy them, writable,
    // after the links, so the command edits real files and the edited tree
    // is what the output captures.
    // A file this task both receives and declares as an output is in the
    // same position as the directory above, and the reason is the same: the
    // command writes it. `create_symlinks` would place it as a link into the
    // read-only store, and the write then fails. Measured on mesa-libclc
    // 22.1.8.3, where CMake declares the transformed depfile
    // `CMakeFiles/d/<hash>.d` as both an input of the compile edge and one of
    // its outputs: the command's second half,
    // `cmake -E cmake_transform_depfile ... <raw .d> <CMakeFiles/d/<hash>.d>`,
    // tried to write through the store link and exited **2 with no output at
    // all**, so the task reported `Failed with exit code 2` over an empty
    // transcript and the failure looked like a reader or a race. It is
    // neither: it is a 0444 file. Reproduced from the kept tree - the same
    // command returns 2 against the link and 0 against a writable file.
    //
    // Only a directory was diverted before (`is_dir()`), because the case
    // that motivated the partition was ExternalProject's patch step, which
    // edits a tree. A single FILE with the same in-and-out collision fell
    // through to `create_symlinks`.
    let declared: std::collections::HashSet<&std::path::Path> =
        outputs.iter().map(|o| o.build_path.as_path()).collect();
    let (edit_in_place, inputs): (Vec<DerivedFile>, Vec<DerivedFile>) =
        partition_edit_in_place(inputs, &declared);
    // A file a `cmake -P` script asks `file()` to archive. `file(ARCHIVE_CREATE
    // FORMAT raw)` refuses anything that is not a regular file, and an input
    // this task places is a symlink into the store: qtbase 6.11.2's rcc step
    // died `CMake Error: archive_write_header: Raw format only supports filetype
    // AE_IFREG` and took the Qt cluster behind it. Same family as the `$ORIGIN`
    // executable and the script and header arms - a consumer that needs a
    // resolved or regular file rather than a link - but the signal is on the
    // command line rather than in the file's name, so it is computed here.
    //
    // Narrow by construction: the command must run `cmake -P <script>`, the
    // script must name the file in an `ARCHIVE_CREATE ... PATHS` call, and the
    // file must be one this task received. Measured on the failing task: of 466
    // inputs exactly two are named on the command line and one is archived.
    let mut archive_copy =
        archived_by_cmake_script(&cli.cmdline, &inputs, &build_dir, &cli.store_dir);
    // A command that reopens a link by its resolved name (xkeyboard-config's
    // rules generator, `Option.resolve`, and 2.47's options script) reads a
    // store link as a file named for its store path. The driver names such a
    // task (`NIX_NINJA_COPY_INPUTS`) and every input is placed as a copy; an
    // alias input is itself a link object and `copy_not_link` keeps it as
    // link text. Measured on 2.48 with the real generator: copies with the
    // aliases as link text reproduce the plain tree's rules byte for byte;
    // store links fail, and so does a directory placed by `link_tree`.
    if env::var_os("NIX_NINJA_COPY_INPUTS").is_some() {
        archive_copy.extend(inputs.iter().map(|i| i.build_path.clone()));
    }
    // The command may write over whatever is in a directory that it fills.
    archive_copy.extend(below_any(&inputs, &outputs).cloned());
    // Over a copied source tree an input replaces the configure-time file.
    // Named from the build directory, which this process is in: the kernel looks
    // up a full path from the root for each.
    let mut made = create_symlinks_with(
        Path::new(""),
        &cli.store_dir,
        &inputs,
        cli.source.is_some(),
        &archive_copy,
    )
    .with_context(|| format!("placing inputs in {}", build_dir.display()))?;
    // An output can be in a directory that another step filled, and there it is
    // a link into the store until the command writes it.
    for output in below_any(&outputs, &inputs) {
        let output = &under_root(&build_dir, output);
        match fs::read_link(output) {
            Ok(from) if from.is_absolute() && from.is_file() => writable_copy(&from, output)?,
            _ => {}
        }
    }
    for tree in &edit_in_place {
        let dst = build_dir.join(&tree.build_path);
        let src = tree.absolute_path(&cli.store_dir);
        // A directory is copied whole; a file is copied as itself. The tree
        // case needs `copy_tree` because the command edits files inside it;
        // a single file needs only a writable copy of its own bytes.
        if src.is_dir() {
            copy_tree(&src, &dst, |from, to| std::fs::copy(from, to))?;
        } else if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| anyhow::anyhow!("create_dir_all({}): {e}", parent.display()))?;
            writable_copy(&src, &dst)?;
        }
    }

    // Configure-time alias symlinks the driver harvested from the build
    // dir (meson SONAME aliases: no ninja edge produces them, so input
    // materialization cannot). Recreated after create_symlinks so the
    // relative target resolves against whatever this task materialized;
    // a dangling one is harmless, exactly as it is in a real build dir
    // before the library links. Encoding is `link=target`,
    // space-separated; the driver refused any path carrying ' ' or '='.
    // Directories the driver asks for, created after create_symlinks so a
    // staged input's own parent is never raced. Two populations: a generator
    // may write a side product into a build-tree directory that exists empty
    // (rdma-core's pandoc-prebuilt cache) and nothing else here would create
    // it, and a compile names include directories the build declares whose
    // files it opens none of. Relative and confined, as the driver emits
    // them; anything else is refused.
    if let Some(raw) = optional_inline_or_pass_as_file("NIX_NINJA_MAKE_DIRS")? {
        // A climbing spelling is admitted while it stays in the tree, because
        // a source tree sits above the build directory and a directory there
        // is as absent from a sandbox as one below it. The categorical
        // refusal of `..` that stood here made every such spelling
        // unreachable whatever the driver carried, and glib's gio compiles
        // name both spellings of one subproject. The predicate is the
        // driver's too, imported rather than written twice.
        let cwd = env::current_dir().unwrap_or_default();
        for d in split_encoded_list(&raw) {
            let p = std::path::Path::new(d);
            if !nix_ninja_task::derived_file::confined_relative_dir(&cwd, p) {
                continue;
            }
            let _ = made.dir(p);
        }
    }
    let aliases = optional_inline_or_pass_as_file("NIX_NINJA_ALIASES")?;
    if let Some(raw) = &aliases {
        for pair in split_encoded_list(raw) {
            let Some((link, target)) = pair.split_once('=') else {
                continue;
            };
            let link = std::path::Path::new(link);
            // Defense in depth: the driver only emits relative, confined
            // pairs; refuse anything else that reaches this env var.
            if link.is_absolute() || std::path::Path::new(target).is_absolute() {
                continue;
            }
            if let Some(parent) = link.parent() {
                let _ = made.dir(parent);
            }
            match std::os::unix::fs::symlink(target, link) {
                Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => println!(
                    "nix-ninja-task: alias symlink {} -> {target}: {e}",
                    link.display()
                ),
                _ => {}
            }
        }
    }
    // Links a package's own build made inside its outer output. nixpkgs'
    // NetworkManager runs `ln -s $PWD/src/libnm-client-impl/libnm.so.0
    // $out/lib/libnm.so.0` in preBuild: its patched gobject-introspection
    // writes the library's installed, absolute path into the typelib, and
    // the docs generators load the typelib before anything is installed. A
    // task sees the outer output only as the driver's same-length stand-in,
    // which does not exist here, so the driver sends each such link under
    // the stand-in and it is made in this sandbox's store directory, which
    // the build user may write. Only a path that names nothing yet.
    if let Some(raw) = optional_inline_or_pass_as_file("NIX_NINJA_OUTER_LINKS")? {
        let store = PathBuf::from(env::var("NIX_STORE").unwrap_or_else(|_| "/nix/store".into()));
        for pair in split_encoded_list(&raw) {
            let Some((link, target)) = nix_ninja_task::derived_file::outer_link(pair, &store)
            else {
                continue;
            };
            if link.symlink_metadata().is_ok() {
                continue;
            }
            if let Some(parent) = link.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if let Err(e) = std::os::unix::fs::symlink(target, &link) {
                eprintln!(
                    "nix-ninja-task: outer link {} -> {target}: {e}",
                    link.display()
                );
            }
        }
    }
    // A `..`-spelled path in the command needs its INTERMEDIATE
    // directory to exist: the kernel resolves `..` component-wise, so
    // `-I/build/source/build/cmake/../../lib` first walks into
    // build/cmake, and when no input materializes anything under it the
    // whole path is ENOENT even though the normalized target
    // (../lib/lz4.h) was materialized. gcc then reports the header
    // missing, which sends a reader to the scanner - the scanner was
    // right (lz4 0.4.42's cmake spells every include dir through
    // build/cmake/../..). Pre-create the prefix before the
    // first `..` for every build-dir path token; an empty directory is
    // exactly what the real build dir has there, and creating one that
    // ends up unused costs nothing. Confined to the sandbox: only
    // relative tokens and absolutes under $NIX_BUILD_TOP or /build.
    for pp in dotdot_prefixes(&cli.cmdline, env::var("NIX_BUILD_TOP").ok().as_deref()) {
        let _ = fs::create_dir_all(&pp);
    }
    // The same need from a place the command line cannot show. A `..` spelled
    // inside a generated SOURCE reaches the compiler without ever appearing
    // as a token here, so the loop above has nothing to key on. openblas
    // writes 2,602 one-line kernels of the form
    //     #include "<src>/kernel/x86_64/../generic/imatcopy_ct.c"
    // and every one of them died ENOENT on a file that was declared and was
    // materialized at the path the `..` resolves to. What was missing is the
    // directory before it, which no input creates.
    //
    // The driver's scanner is the only thing that sees the raw spelling, so
    // it sends the directories here rather than this re-deriving them.
    // Space-separated, relative or absolute-under-/build only; the driver
    // drops anything carrying whitespace.
    if let Ok(raw) = env::var("NIX_NINJA_MKDIRS") {
        let top = env::var("NIX_BUILD_TOP").ok();
        for d in raw.split_whitespace() {
            let p = std::path::Path::new(d);
            // Confined for the same reason dotdot_prefixes is: an absolute
            // path outside the sandbox is either already there or not ours
            // to create.
            let confined = p.is_relative()
                || p.starts_with("/build")
                || top.as_deref().is_some_and(|t| p.starts_with(t));
            if confined {
                let _ = fs::create_dir_all(p);
            }
        }
    }
    println!(
        "nix-ninja-task: Setup source directory in {}",
        build_dir.display()
    );

    // PYTHONPATH is assembled after the tree is materialized, because the
    // package-root climb reads __init__.py off the filesystem - run
    // before create_symlinks it sees an empty tree and every check
    // answers false (measured: mojom/parse/ stayed on the path and its
    // ast.py shadowed stdlib ast under python 3.14). Never put a
    // package's INTERNALS on sys.path: a dir with __init__.py climbs to
    // its package root first, which is also the semantically correct
    // entry - `import jinja2` wants third_party/, never
    // third_party/jinja2/.
    {
        let mut py_dirs: Vec<String> = Vec::new();
        for parent in &py_parents {
            // A package internal contributes nothing here. Adding it
            // directly shadowed stdlib ast (mojom/parse/ carries an
            // ast.py); climbing to its package root instead exposed the
            // root's child as an importable name and shadowed a
            // namespace package elsewhere (flatbuffers' src/python, a
            // regular package, beat perfetto's python/ namespace
            // package, measured). Scripts are copied into the tree, so
            // sys.path[0] and each script's own sys.path inserts cover
            // package imports; only plain script directories belong on
            // the path.
            if parent.join("__init__.py").is_file() {
                continue;
            }
            let d = parent.to_string_lossy().into_owned();
            if !d.is_empty() && !py_dirs.contains(&d) {
                py_dirs.push(d);
            }
        }
        if !py_dirs.is_empty() {
            let mut pp = py_dirs.join(":");
            if let Ok(existing) = env::var("PYTHONPATH") {
                pp.push(':');
                pp.push_str(&existing);
            }
            env::set_var("PYTHONPATH", &pp);
            println!("nix-ninja-task: PYTHONPATH={pp}");
        }
    }

    // Outputs are written to the same directory structure as the build
    // directory because if the output is a shared library the filename must
    // match the soname and it must be in a directory to add to the linking
    // binary's RUNPATH.
    create_output_dirs(&outputs, &mut made)?;

    // Ninja rspfile: the runner contract says this file exists before
    // the command runs. Content may arrive inline or via passAsFile
    // (rsp files exist because their content outgrows command lines).
    if let Ok(rsp_path) = env::var("NIX_NINJA_RSPFILE_PATH") {
        let content = inline_or_pass_as_file("NIX_NINJA_RSPFILE_CONTENT")?;
        let rsp = PathBuf::from(&rsp_path);
        if let Some(parent) = rsp.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| {
                    anyhow::anyhow!("create_dir_all({}) for rspfile: {e}", parent.display())
                })?;
            }
        }
        // An rspfile is a CARRIER of configure-time absolute paths, and
        // rewriting the command line does not reach inside it. Qt's syncqt
        // args file is the case that proves it: it names
        //     -sourceDir  /build/src/src/svg
        //     -headers    /build/src/src/svg/qsvghelper_p.h  ... x26
        // as the paths CMake saw when it configured, in a different
        // derivation with a different root. Inside a task those resolve
        // nowhere, so syncqt runs, exits zero, and generates forwarding
        // headers for none of them - an include tree missing every private
        // header. Every translation unit then fails on QtSvg/private/*, with
        // nothing in the syncqt task's own log to say why.
        //
        // The mapping comes from the file itself, the way the autogen plan's
        // does. `-binaryDir` names the rspfile's own directory in
        // configure-time absolute form, and the rspfile's path tells us that
        // directory's actual location now. Pairing them, and then their
        // parents up the chain, converts every prefix the file can carry.
        let before = content.len();
        let content = rewrite_rsp_roots(&content, &rsp);
        // Syncqt silently ignores relative paths, and that is the whole of
        // why no Qt module could build through this tool.
        //
        // Reproduced outside nix, same binary, same source tree, same
        // argument list, differing only in path form:
        //     absolute -> 36 files, include/<M>/<ver>/<M>/private populated
        //     relative ->  6 files, no private tree at all
        // Both exit 0 and neither prints a word. The driver's rewrite makes
        // every path in an rspfile relative - correct and necessary for a
        // compiler, which resolves them from its working directory - and
        // syncqt discards them instead of resolving them. A translation unit
        // three tasks later then fails on QtSvg/private/*, which is the
        // first visible symptom of an argument list thrown away here.
        //
        // So put them back, for this tool only. The base is where the command
        // will actually run: the cd prologue's target if it has one, the
        // build dir otherwise. Absolutizing every rspfile would be wrong -
        // a compiler's rsp is correct as it stands and store paths must not
        // move - which is why this is gated on the tool that needs it.
        let content = if cli.cmdline.contains("syncqt") {
            absolutize_rsp(&content, &cli.cmdline)
        } else {
            content
        };
        // Fired or not, once per rspfile. A rewrite that returns its input
        // unchanged and a rewrite that never ran produce the same file, and
        // the failure they cause is identical and appears three tasks later.
        println!(
            "nix-ninja-task: rsp root rewrite: {} -> {} bytes, binaryDir={:?}",
            before,
            content.len(),
            content
                .split_whitespace()
                .skip_while(|t| *t != "-binaryDir")
                .nth(1)
        );
        fs::write(&rsp, &content)
            .map_err(|e| anyhow::anyhow!("writing rspfile {rsp_path}: {e}"))?;
        println!(
            "nix-ninja-task: wrote rspfile {rsp_path} ({} bytes)",
            content.len()
        );
        // The argument list syncqt ran with, verbatim. Every syncqt
        // failure so far has been "exit 0, wrong files", with the cause
        // in the rspfile and nothing in the log saying what it held.
        if cli.cmdline.contains("syncqt") {
            for l in content.lines() {
                println!("nix-ninja-task: rsp| {l}");
            }
            // syncqt skips a header that is a symlink, silently. It
            // weakly_canonical()s every header (qtbase 6.11
            // src/tools/syncqt/main.cpp:1687), which resolves our store
            // symlink to /nix/store/..., then asks whether that string
            // starts with -sourceDir (:824, :852); it never does, so the
            // header is "outside the sync directories", no forwarding
            // header is written, and it exits 0. Reproduced outside nix,
            // same binary, same rspfile, differing only in whether the
            // headers are files or links: 14 files against 6. So for this
            // one consumer the inputs it names are materialized as copies.
            // Narrow on purpose: everything else reads through a link.
            let n = dereference_rsp_headers(&content)?;
            println!("nix-ninja-task: syncqt: {n} symlinked header(s) replaced by copies");
            // No inherited staging state. syncqt reads `<includeDir>/
            // .syncqt_staging` to decide the sync is already done, and a
            // materialized one (from a prior run's tree, via the build-dir
            // blanket) makes it skip and succeed generating nothing. The
            // tree output now carries the staging dir because the install
            // rule needs it, so the guard moves here: whatever arrived is
            // removed before the tool runs, and what it writes is its own.
            let mut it = content.split_whitespace();
            while let Some(t) = it.next() {
                if t == "-includeDir" {
                    if let Some(inc) = it.next() {
                        let staging = Path::new(inc).join(".syncqt_staging");
                        if staging.symlink_metadata().is_ok() {
                            fs::remove_dir_all(&staging)
                                .or_else(|_| fs::remove_file(&staging))
                                .map_err(|e| {
                                    anyhow::anyhow!("removing inherited {}: {e}", staging.display())
                                })?;
                            println!(
                                "nix-ninja-task: syncqt: removed inherited {}",
                                staging.display()
                            );
                        }
                    }
                    break;
                }
            }
        }
    }

    // CMake's AUTOGEN plan carries configure-time absolute paths, and no
    // rewrite reaches them. See rewrite_autogen_info. What it rewrote is put
    // back once the command is done: the plan sits inside the step's own
    // output tree, so a rewritten one is what the store keeps and what a
    // later run reads.
    let mut plans = rewrite_autogen_info(&cli.cmdline, &build_dir)?;

    // What the command can see of a source tree above the build dir. An
    // input materialized at `../src/...` and a command told to look at
    // `../../../src/...` from a subdirectory resolve to the same place only
    // if the depth compensation is right, and when it is not the tool finds
    // an empty directory rather than a missing one: syncqt then generates
    // forwarding headers for nothing, exits zero, and says nothing.
    if cli.cmdline.contains("syncqt") {
        for probe in ["../src", "src"] {
            let n = fs::read_dir(probe)
                .map(|rd| rd.flatten().count())
                .unwrap_or(usize::MAX);
            println!(
                "nix-ninja-task: probe {probe}: {}",
                if n == usize::MAX {
                    "absent".to_string()
                } else {
                    format!("{n} entries")
                }
            );
        }
        for probe in ["../src/svg", "src/svg"] {
            let n = fs::read_dir(probe)
                .map(|rd| {
                    rd.flatten()
                        .filter(|e| e.path().extension().is_some_and(|x| x == "h"))
                        .count()
                })
                .unwrap_or(usize::MAX);
            println!(
                "nix-ninja-task: probe {probe}: {}",
                if n == usize::MAX {
                    "absent".to_string()
                } else {
                    format!("{n} header(s)")
                }
            );
        }
    }

    // Spawn cmdline process via sh like ninja upstream does.
    // In one piece: each line written wakes the daemon that reads it.
    let mut running = String::new();
    if let Some(desc) = &cli.description {
        running += &format!("nix-ninja-task: {desc}\n");
    }
    println!(
        "{running}nix-ninja-task: Running: /bin/sh -c \"{}\"",
        cli.cmdline
    );
    // A prelude the build supplies is sourced first, for settings that must
    // be computed when the task runs (a thread count from NIX_BUILD_CORES)
    // rather than fixed in the derivation.
    let prelude = env::var(prelude::TASK_PRELUDE_VAR)
        .ok()
        .filter(|p| !p.is_empty());
    if let Some(prelude) = &prelude {
        eprintln!("nix-ninja-task: Sourcing prelude {prelude}");
    }
    let command_started = std::time::Instant::now();
    let exit_code = spawn_process(Path::new("."), &cli.cmdline, prelude.as_deref())?;
    let command_secs = command_started.elapsed().as_secs_f64();
    // Configure's plan, as it was before the rewrite above: a later run must
    // read the roots the tree has on the host, and cmake has already resolved
    // every path it needed. A command that left the plan as the rewrite made
    // it is the only one replaced, so a plan the command wrote itself stays.
    for line in restore_autogen_info(&mut plans) {
        eprintln!("{line}");
    }
    if exit_code != 0 {
        println!("nix-ninja-task: Failed with exit code {exit_code}");
        std::process::exit(exit_code);
    }

    // A CMAKE custom-target stamp is a declared output no command writes.
    // cmake's ninja generator gives every add_custom_target an output named
    // CMakeFiles/<target>, and under real ninja the file simply never
    // exists - the edge re-runs every build, which is the always-run
    // semantics custom targets have. A task collects its declared outputs,
    // so the absent stamp failed the task after the command had succeeded
    // (svt-av1's EbVersionHeaderGen, reproduced minimally).
    // Create the empty stamp for exactly this shape - exit 0, path under
    // CMakeFiles/, extensionless basename - and keep every other missing
    // output the loud error it must be: a compile whose .o is absent is a
    // broken build, and rule-of-polarity says only the stamp class may be
    // quietly satisfied.
    let is_custom_target_stamp = nix_ninja_task::is_custom_target_stamp;
    // A custom target's byproduct is also allowed to be absent. cmake lists
    // `BYPRODUCTS` as further outputs of the stamp's edge, and a script may
    // decide at run time not to write one: doxygen's git_watcher.cmake
    // writes generated_src/git_state only on a run that finds the
    // previous run's gitversion.cpp, so a first run declares it and never
    // writes it. Real ninja tolerates the absent file because the edge
    // re-runs every build. The edge is recognized by its stamp; an
    // `add_custom_command` OUTPUT has no stamp and stays the loud error
    // (raptor2's turtle_parser.tab.c is a package defect and must fail).
    //
    // Unless a later step reads it. A byproduct some command takes as an
    // explicit or implicit input is content, and an empty stand-in lets
    // that command succeed on nothing: a hipify edge declaring
    // `units/scale.hip`, a header and a stamp would hand the compile an
    // empty source when the script failed to write it. The driver lists
    // such outputs in NIX_NINJA_REQUIRED_OUTPUTS, only on the edges that
    // have one, and a missing one fails the task here. The stamp itself is
    // never listed: an input naming it is an ordering marker that real
    // ninja satisfies while the file is absent.
    let custom_target = outputs
        .iter()
        .any(|o| is_custom_target_stamp(&o.build_path));
    let required: Vec<PathBuf> = optional_inline_or_pass_as_file("NIX_NINJA_REQUIRED_OUTPUTS")?
        .map(|raw| split_encoded_list(&raw).map(PathBuf::from).collect())
        .unwrap_or_default();
    let mut unwritten_required = Vec::new();
    let mut maybe_trees = Vec::new();
    for output in &outputs {
        let bp = &output.build_path;
        // A link whose target is elsewhere was written: `exists` follows it,
        // and the stand-in below would be written through it.
        let written = fs::symlink_metadata(bp);
        let absent = written.is_err();
        if written.is_ok_and(|md| !md.is_file()) {
            maybe_trees.push(output);
        }
        if absent && required.contains(bp) {
            unwritten_required.push(bp);
            continue;
        }
        if absent && (is_custom_target_stamp(bp) || custom_target) {
            if let Some(parent) = bp.parent() {
                let _ = fs::create_dir_all(parent);
            }
            // Say so on failure too. On success this printed; on failure
            // it printed nothing, and the task then died on a missing
            // declared output with no hint that the stamp was attempted.
            match fs::write(bp, b"") {
                Ok(()) => println!(
                    "nix-ninja-task: created empty custom-target {} {}",
                    if is_custom_target_stamp(bp) {
                        "stamp"
                    } else {
                        "byproduct"
                    },
                    bp.display()
                ),
                Err(e) => println!(
                    "nix-ninja-task: could not create custom-target stamp {} ({e}); \
                     the task will fail on the missing declared output",
                    bp.display()
                ),
            }
        }
    }
    if !unwritten_required.is_empty() {
        for bp in &unwritten_required {
            eprintln!(
                "nix-ninja-task: Error: the command did not write {}, which a later \
                 step reads; not creating an empty stand-in",
                bp.display()
            );
        }
        std::process::exit(1);
    }

    // Fix ELF RPATH to ensure it's linked against /nix/store paths rather
    // than relative path binaries in the build dir.
    patchelf::fix_rpaths(cli.store_dir.to_path(), &outputs, |placed| {
        patchelf::copied_input_location(&build_dir, &inputs, &cli.store_dir, placed)
    })?;

    // Outputs must be created in build directory and then copied out because
    // ninja build rules can have implicit outputs that we have no way of
    // knowing. For example, a custom command that doesn't leverage the `$out`
    // implicit variable in the ninja evaluation context.
    println!(
        "nix-ninja-task: Finished! Copying {} build outputs to derivation output paths",
        outputs.len(),
    );
    // What a directory output actually holds, before it is copied out. A
    // tree output is the only output whose contents are not knowable from the
    // graph, so it is the only one where "the task succeeded" and "the task
    // produced what its consumers need" come apart silently. syncqt exits
    // zero having written five forwarding headers or five hundred, and the
    // difference does not surface until a translation unit three tasks later
    // fails on a header nobody can trace back here.
    for output in maybe_trees {
        if output.build_path.is_dir() {
            let mut n = 0usize;
            // An unreadable entry MANUFACTURES a low count, and a low count
            // is this block's alarm - it exists to catch "syncqt exited 0
            // having written 5 headers instead of 500". Swallowing the error
            // silently produces the very symptom it watches for, so count
            // the failures and say so beside the total.
            let mut unreadable = 0usize;
            let mut sample: Vec<String> = Vec::new();
            let mut stack = vec![output.build_path.clone()];
            while let Some(d) = stack.pop() {
                match fs::read_dir(&d) {
                    Ok(rd) => {
                        for e in rd.flatten() {
                            let q = e.path();
                            // A link is an entry, also one to a directory.
                            match e.file_type() {
                                Ok(t) if t.is_dir() => stack.push(q),
                                Ok(_) => {
                                    n += 1;
                                    if sample.len() < 6 {
                                        sample.push(q.display().to_string());
                                    }
                                }
                                Err(_) => unreadable += 1,
                            }
                        }
                    }
                    Err(_) => unreadable += 1,
                }
            }
            println!(
                "nix-ninja-task: tree output {} holds {} file(s){}: {}",
                output.build_path.display(),
                n,
                if unreadable > 0 {
                    format!(" ({unreadable} entr(y/ies) unreadable, so this count is a FLOOR)")
                } else {
                    String::new()
                },
                sample.join(" ")
            );
        }
    }
    copy_outputs_to_placeholders(&cli.store_dir, &outputs)?;
    producer_alias_symlinks(&cli.store_dir, &outputs, aliases.as_deref());
    if let Some(dir) = &cli.materialize {
        let root = fs::canonicalize(dir)
            .map_err(|e| anyhow::anyhow!("--materialize {}: {e}", dir.display()))?;
        let n = materialize_store_links(cli.store_dir.to_path(), &root)?;
        eprintln!(
            "nix-ninja-task: replaced {n} link(s) into the store under {} with copies",
            root.display()
        );
        // The step outputs this install read, by store path name: an
        // installed copy must not keep loading libraries from them.
        let step_outputs = inputs
            .iter()
            .filter_map(|input| {
                let path = input.absolute_path(&cli.store_dir);
                let rest = path.strip_prefix(cli.store_dir.to_path()).ok()?;
                Some(rest.components().next()?.as_os_str().to_os_string())
            })
            .collect();
        let fixed = patchelf::fix_installed_rpaths(cli.store_dir.to_path(), &root, &step_outputs)?;
        if fixed > 0 {
            eprintln!("nix-ninja-task: fixed RPATH on {fixed} installed file(s)");
        }
    }

    let done = summary_line(
        started.elapsed().as_secs_f64(),
        command_secs,
        children_peak_rss_kib(),
    );
    // Standard error is not buffered: `eprintln!` would write the end of the
    // line by itself.
    std::io::stderr().write_all((done + "\n").as_bytes())?;
    // Nothing left has an end of its own to come to, only memory to free.
    std::process::exit(0)
}

/// The one line a successful task ends with: its whole time, the command's
/// share of it, and the largest resident set any process it waited for
/// reached, which is what a memory budget for the step needs.
fn summary_line(total_secs: f64, command_secs: f64, peak_kib: Option<u64>) -> String {
    let peak = peak_kib.map_or_else(|| "unknown".to_string(), |k| format!("{} MiB", k / 1024));
    format!(
        "nix-ninja-task: done in {total_secs:.2} s (command {command_secs:.2} s), peak RSS {peak}"
    )
}

/// `ru_maxrss` over the waited-for children: the peak of the largest one,
/// in KiB on Linux. None if the call fails.
fn children_peak_rss_kib() -> Option<u64> {
    let mut usage = std::mem::MaybeUninit::<libc::rusage>::zeroed();
    // SAFETY: getrusage writes a whole rusage into the pointer it is given.
    let rc = unsafe { libc::getrusage(libc::RUSAGE_CHILDREN, usage.as_mut_ptr()) };
    // SAFETY: rc == 0 means the struct was written.
    (rc == 0).then(|| unsafe { usage.assume_init() }.ru_maxrss.max(0) as u64)
}

/// The producer side of the SONAME-alias class. The build-dir aliases
/// above make a consumer's sandbox look like a real build dir, but a
/// consumer whose RUNPATH was rewritten to the absolute store path of
/// this task's output (nix's cc-wrapper does that at link time) never
/// looks in its build dir at all: the loader opens
/// `<store-object>/orc/` and finds only the real versioned file,
/// because meson's configure-time symlinks are no task's declared
/// output. Measured on orc 0.4.42: `tools/orcc` NEEDs
/// `liborc-0.4.so.0`, RUNPATH names the liborc output object, and the
/// object holds only `liborc-0.4.so.0.42.0` - exit 127 with every
/// input present. So after copying a file output, recreate any alias
/// whose (same-dir, single-component) target chain ends at that file,
/// inside the output object, where the relative link resolves against
/// the real file sitting beside it.
fn producer_alias_symlinks(store_dir: &StoreDir, outputs: &[DerivedFile], raw: Option<&str>) {
    let Some(raw) = raw else {
        return;
    };
    let aliases = same_dir_aliases(raw);
    if aliases.is_empty() {
        return;
    }
    for output in outputs {
        let target_path = output.absolute_path(store_dir);
        if target_path.is_dir() {
            continue;
        }
        let (Some(out_dir), Some(name)) = (target_path.parent(), output.build_path.file_name())
        else {
            continue;
        };
        let build_rel_dir = output
            .build_path
            .parent()
            .unwrap_or_else(|| Path::new(""))
            .to_path_buf();
        for (link_name, target) in alias_closure(&build_rel_dir, &name.to_string_lossy(), &aliases)
        {
            let link_abs = out_dir.join(&link_name);
            if link_abs.exists() || link_abs.is_symlink() {
                continue;
            }
            match std::os::unix::fs::symlink(&target, &link_abs) {
                Ok(()) => println!(
                    "nix-ninja-task: output alias {} -> {target}",
                    link_abs.display()
                ),
                Err(e) => println!(
                    "nix-ninja-task: output alias {} -> {target}: {e}",
                    link_abs.display()
                ),
            }
        }
    }
}

/// Parse NIX_NINJA_ALIASES down to the pairs this mechanism can carry:
/// a link whose target is a bare filename, i.e. a sibling in the same
/// directory. Anything else (a `..` target, an absolute path) cannot
/// resolve inside a single output object and is left to the build-dir
/// half above.
fn same_dir_aliases(raw: &str) -> Vec<(PathBuf, String, String)> {
    let mut out = Vec::new();
    for pair in split_encoded_list(raw) {
        let Some((link, target)) = pair.split_once('=') else {
            continue;
        };
        let link = Path::new(link);
        if link.is_absolute() || target.is_empty() || target.contains('/') {
            continue;
        }
        let Some(name) = link.file_name() else {
            continue;
        };
        out.push((
            link.parent().unwrap_or_else(|| Path::new("")).to_path_buf(),
            name.to_string_lossy().to_string(),
            target.to_string(),
        ));
    }
    out
}

/// Every alias in `dir` reachable by target-chains ending at `filename`:
/// `liborc-0.4.so.0 -> liborc-0.4.so.0.42.0` first, then
/// `liborc-0.4.so -> liborc-0.4.so.0` once the first exists. Returns
/// (link filename, symlink target) in creation order.
fn alias_closure(
    dir: &Path,
    filename: &str,
    aliases: &[(PathBuf, String, String)],
) -> Vec<(String, String)> {
    let mut present: Vec<String> = vec![filename.to_string()];
    let mut created: Vec<(String, String)> = Vec::new();
    loop {
        let mut advanced = false;
        for (adir, link, target) in aliases {
            if adir == dir
                && present.iter().any(|p| p == target)
                && !present.iter().any(|p| p == link)
            {
                present.push(link.clone());
                created.push((link.clone(), target.clone()));
                advanced = true;
            }
        }
        if !advanced {
            break;
        }
    }
    created
}

#[cfg(test)]
mod producer_alias_tests {
    use super::*;

    #[test]
    fn the_orc_chain_lands_and_a_foreign_dir_does_not() {
        // One entry per line, which is the encoded-list contract. This
        // fixture was space separated and is what caught the separator
        // change, since a space-joined list now reads as a single entry.
        let raw = [
            "orc/liborc-0.4.so=liborc-0.4.so.0",
            "orc/liborc-0.4.so.0=liborc-0.4.so.0.42.0",
            "orc-test/liborc-test-0.4.so.0=liborc-test-0.4.so.0.42.0",
            "bad/esc=../out.so",
            "bad/abs=/nix/store/x.so",
        ]
        .join(nix_ninja_task::derived_file::ENCODED_LIST_SEP);
        let raw = raw.as_str();
        let aliases = same_dir_aliases(raw);
        // the `..` target and the absolute target are refused at parse
        assert_eq!(aliases.len(), 3);
        // the full chain, in dependency order
        let got = alias_closure(Path::new("orc"), "liborc-0.4.so.0.42.0", &aliases);
        assert_eq!(
            got,
            vec![
                (
                    "liborc-0.4.so.0".to_string(),
                    "liborc-0.4.so.0.42.0".to_string()
                ),
                ("liborc-0.4.so".to_string(), "liborc-0.4.so.0".to_string()),
            ]
        );
        // same filename in a dir with no aliases: nothing
        assert!(alias_closure(Path::new("tools"), "liborc-0.4.so.0.42.0", &aliases).is_empty());
        // an output that is not any alias target: nothing
        assert!(alias_closure(Path::new("orc"), "orcc", &aliases).is_empty());
    }

    /// Each refusal reached alone. The arm above refuses `../out.so` and
    /// `/nix/store/x.so` through the one test they share, `contains('/')`,
    /// so the absolute-link and empty-target guards were exercised by
    /// nothing and could be deleted with that arm green.
    #[test]
    fn each_refusal_is_the_only_reason_its_input_is_dropped() {
        // control: the plain shape is admitted
        assert_eq!(same_dir_aliases("orc/l.so=l.so.1").len(), 1);
        // an absolute link with a clean target: only `is_absolute` refuses it
        assert!(same_dir_aliases("/abs/l.so=l.so.1").is_empty());
        // an empty target: only `is_empty` refuses it
        assert!(same_dir_aliases("orc/l.so=").is_empty());
        // a target with a separator: only `contains('/')` refuses it
        assert!(same_dir_aliases("orc/l.so=sub/l.so.1").is_empty());
    }
}

/// Where an encoded `build_path` lands under `root`, with `..` clamped at `/`
/// and an absolute path treated as relative to `root`. `Path::join` does
/// neither: it drops `root` on an absolute path and walks up on `..`, so a
/// `build_path` read from the environment reached outside the build dir.
fn under_root(root: &Path, build_path: &Path) -> PathBuf {
    let mut p = root.to_path_buf();
    for c in build_path.components() {
        match c {
            std::path::Component::ParentDir => {
                p.pop(); // false at "/" and that is the clamp
            }
            std::path::Component::RootDir | std::path::Component::CurDir => {}
            other => p.push(other),
        }
    }
    p
}

/// The paths of `files` that are below one of `dirs`.
fn below_any<'a>(
    files: &'a [DerivedFile],
    dirs: &'a [DerivedFile],
) -> impl Iterator<Item = &'a PathBuf> {
    use std::os::unix::ffi::OsStrExt as _;
    let below = |path: &[u8], dir: &[u8]| {
        path.len() > dir.len() && path[dir.len()] == b'/' && path.starts_with(dir)
    };
    files.iter().map(|i| &i.build_path).filter(move |p| {
        let p = p.as_os_str().as_bytes();
        dirs.iter()
            .any(|d| below(p, d.build_path.as_os_str().as_bytes()))
    })
}

/// Puts a copy of `src` at `dst` that the command can write. What is there can
/// be a link to `src`, through which `fs::copy` would write into the store, so it
/// goes first; and the copy takes the store's mode, which nobody may write.
/// `set_readonly(false)` would let everybody.
fn writable_copy(src: &Path, dst: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    if fs::symlink_metadata(dst).is_ok() {
        fs::remove_file(dst).map_err(|e| {
            anyhow::anyhow!(
                "remove_file({}) before copying its input: {e}",
                dst.display()
            )
        })?;
    }
    fs::copy(src, dst)
        .map_err(|e| anyhow::anyhow!("copy({} -> {}): {e}", src.display(), dst.display()))?;
    let mut perms = fs::metadata(dst)?.permissions();
    perms.set_mode(perms.mode() | 0o200);
    fs::set_permissions(dst, perms)?;
    Ok(())
}

/// Split the inputs into the ones the command edits in place and the rest.
///
/// A path this task both receives and declares as an output is one the command
/// writes. `create_symlinks` would place it as a link into the read-only
/// store, and the write then fails. Two shapes, and they were found one at a
/// time:
///
/// - a DIRECTORY: ExternalProject's patch step runs `patch` inside
///   `SOURCE_DIR`, which refuses a link into the store ("is not a regular
///   file -- refusing to patch"). It is copied whole so the command edits real
///   files and the edited tree is what the output captures.
/// - a FILE: mesa-libclc 22.1.8.3 declares the transformed depfile
///   `CMakeFiles/d/<hash>.d` as both an input of the compile edge and one of
///   its outputs, and the command's own second half,
///   `cmake -E cmake_transform_depfile ... <that path>`, writes it. Through the
///   0444 link cmake exits **2 with no output at all**, which the task
///   propagates, so the failure is a silent 4-line log that reads as a reader
///   defect or a race.
///
/// The test is the collision, not the kind. The earlier version asked
/// `declared && is_dir()`, so the FILE case fell through to the symlink path.
/// The caller still branches on kind when it copies - `copy_tree` for a
/// directory, a writable single-file copy otherwise - because that decision is
/// about how to copy, not about whether to.
fn partition_edit_in_place(
    inputs: Vec<DerivedFile>,
    declared: &std::collections::HashSet<&std::path::Path>,
) -> (Vec<DerivedFile>, Vec<DerivedFile>) {
    inputs
        .into_iter()
        .partition(|i| declared.contains(i.build_path.as_path()))
}

/// The directory in which the task recreates the build directory.
///
/// Combines `nix_build_top` with `source/build`, falling back to
/// /build/source/build when it is unset.
/// The directory a task's build tree lives under: NIX_BUILD_TOP when it is
/// set and non-empty, else `/build`. Inside a sandbox the two agree; a build
/// run without one (no sandbox, or a platform without it) has a
/// NIX_BUILD_TOP elsewhere and cannot write `/build`.
fn build_root(nix_build_top: Option<std::ffi::OsString>) -> PathBuf {
    nix_build_top
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/build"))
}

/// The build dir a task runs in. The driver names `/build/...`, the sandbox
/// path, whenever it passes one; that path is moved under root, so a build
/// without a sandbox runs where it can write. With root `/build` every path
/// is returned as given. A path outside `/build` is the caller's and is kept.
fn task_build_dir(given: Option<PathBuf>, root: &Path) -> PathBuf {
    match given {
        None => root.join("source/build"),
        Some(dir) => match dir.strip_prefix("/build") {
            Ok(rest) if root != Path::new("/build") => root.join(rest),
            _ => dir,
        },
    }
}

fn copy_outputs_to_placeholders(store_dir: &StoreDir, outputs: &[DerivedFile]) -> Result<()> {
    for output in outputs {
        let target_path = output.absolute_path(store_dir);
        if let Some(parent) = target_path.parent() {
            fs::create_dir_all(parent).map_err(|e| {
                anyhow::anyhow!("create_dir_all({}) for output: {e}", parent.display())
            })?;
        }
        store_output(&output.build_path, &target_path)?;
    }
    Ok(())
}

fn create_output_dirs(outputs: &[DerivedFile], made: &mut Made) -> Result<()> {
    for output in outputs {
        if let Some(parent) = output.build_path.parent() {
            made.dir(parent).map_err(|e| {
                anyhow::anyhow!(
                    "create_dir_all({}) for output {}: {e}",
                    parent.display(),
                    output.build_path.display()
                )
            })?;
        }
    }
    Ok(())
}

/// Rewrite configure-time absolute roots in an rspfile to where the tree
/// actually sits now.
///
/// Keyed on `-binaryDir`, which names the rspfile's own directory as the
/// configure step saw it; the rspfile's current path gives the same directory
/// now. Pairing the two and walking both up together converts the build root,
/// the source root above it, and anything else the file spells with those
/// prefixes.
///
/// Returns the content unchanged when the key is absent or is not absolute -
/// an rspfile that carries no configure-time root needs no rewrite, and
/// guessing one would corrupt a file that was already correct.
fn rewrite_rsp_roots(content: &str, rsp: &Path) -> String {
    let mut toks = content.split_whitespace();
    let mut binary_dir: Option<&str> = None;
    while let Some(t) = toks.next() {
        if t == "-binaryDir" {
            binary_dir = toks.next();
            break;
        }
    }
    let (Some(bd), Some(actual)) = (binary_dir, rsp.parent()) else {
        return content.to_string();
    };
    if !bd.starts_with('/') {
        return content.to_string();
    }
    let actual = match actual.canonicalize() {
        Ok(a) => a,
        Err(_) => actual.to_path_buf(),
    };
    // Longest first, and through placeholders, because each pair's
    // replacement contains the shorter pairs' text - the same nesting that
    // made two sequential replaces corrupt each other in the autogen plan.
    let mut pairs: Vec<(String, String)> = Vec::new();
    let mut from = Some(Path::new(bd));
    let mut to = Some(actual.as_path());
    while let (Some(f), Some(t)) = (from, to) {
        if f.components().count() < 3 || t.components().count() < 3 {
            break;
        }
        pairs.push((
            f.to_string_lossy().into_owned(),
            t.to_string_lossy().into_owned(),
        ));
        from = f.parent();
        to = t.parent();
    }
    let mut out = content.to_string();
    for (i, (f, _)) in pairs.iter().enumerate() {
        out = out.replace(f.as_str(), &format!("\0NNR{i}\0"));
    }
    for (i, (_, t)) in pairs.iter().enumerate() {
        out = out.replace(&format!("\0NNR{i}\0"), t.as_str());
    }
    out
}

/// Replace every symlinked path named under `-headers` / `-generatedHeaders`
/// in a syncqt rspfile with a regular-file copy of its target, mode kept.
/// Returns how many were replaced. A path that is not a symlink, or not a
/// file, is left alone; a copy that fails is an error, because a header
/// silently left as a link is exactly the failure this exists to stop.
fn dereference_rsp_headers(content: &str) -> Result<usize> {
    let mut n = 0usize;
    let mut in_headers = false;
    for tok in content.lines().map(str::trim) {
        if tok.starts_with('-') {
            in_headers = tok == "-headers" || tok == "-generatedHeaders";
            continue;
        }
        if !in_headers || tok.is_empty() {
            continue;
        }
        let p = Path::new(tok);
        let Ok(md) = fs::symlink_metadata(p) else {
            continue;
        };
        if !md.file_type().is_symlink() {
            continue;
        }
        let target = fs::canonicalize(p)
            .map_err(|e| anyhow::anyhow!("canonicalize({}) for syncqt header: {e}", p.display()))?;
        if !target.is_file() {
            continue;
        }
        let perms = fs::metadata(&target)?.permissions();
        fs::remove_file(p)
            .map_err(|e| anyhow::anyhow!("remove_file({}) for syncqt header: {e}", p.display()))?;
        fs::copy(&target, p).map_err(|e| {
            anyhow::anyhow!(
                "copy({} -> {}) for syncqt header: {e}",
                target.display(),
                p.display()
            )
        })?;
        fs::set_permissions(p, perms)?;
        n += 1;
    }
    Ok(n)
}

/// Make an rspfile's relative paths absolute against the directory the
/// command will run in. Only paths: a flag, a bare word with no separator, an
/// already-absolute path and anything that does not resolve are all left
/// alone, so a token that is not a path cannot be turned into one.
fn absolutize_rsp(content: &str, cmdline: &str) -> String {
    let base = match cd_prologue_dir(cmdline) {
        Some(d) => PathBuf::from(d),
        None => PathBuf::from("."),
    };
    let base = match base.canonicalize() {
        Ok(b) => b,
        Err(_) => return content.to_string(),
    };
    let mut out = String::with_capacity(content.len() * 2);
    let mut n = 0usize;
    // A `-...Dir` flag's VALUE is a directory syncqt may be about to create,
    // so existence cannot decide for it. `-privateIncludeDir` names the tree
    // that does not exist until syncqt makes it, and leaving that one
    // relative is enough on its own to lose every private forwarding header
    // while the header list is absolute and correct - measured, 30 paths
    // absolutized and still no private tree. Positional, because the value
    // is the next token whatever it looks like.
    let mut prev_is_dir_flag = false;
    for line in content.split_inclusive('\n') {
        let tok = line.trim_end_matches(['\n', '\r']);
        let tail = &line[tok.len()..];
        let is_dir_value = prev_is_dir_flag;
        prev_is_dir_flag = tok.starts_with('-') && tok.ends_with("Dir");
        if tok.starts_with('-') || tok.starts_with('/') || !tok.contains('/') {
            out.push_str(line);
            continue;
        }
        if is_dir_value {
            let joined = lexical_normalize(&format!("{}/{}", base.display(), tok));
            out.push_str(&joined);
            out.push_str(tail);
            n += 1;
            continue;
        }
        // Existence decides, as it does everywhere else in this tool. A
        // relative token that resolves to nothing is not a path we can
        // repair, and inventing an absolute spelling for it would replace a
        // silent miss with a confident wrong answer.
        let joined = lexical_normalize(&format!("{}/{}", base.display(), tok));
        if Path::new(&joined).exists() {
            out.push_str(&joined);
            out.push_str(tail);
            n += 1;
        } else {
            out.push_str(line);
        }
    }
    // What the rewritten list actually points at. A count of rewritten
    // tokens says the rewrite ran; it does not say the result resolves, and
    // syncqt answers both cases the same way - exit 0, no output, no headers.
    // Report the two values everything else depends on, and whether the
    // source directory it names holds anything.
    let val_after = |flag: &str| -> Option<String> {
        let mut it = out.split_whitespace();
        while let Some(t) = it.next() {
            if t == flag {
                return it.next().map(|s| s.to_string());
            }
        }
        None
    };
    for flag in ["-sourceDir", "-privateIncludeDir"] {
        match val_after(flag) {
            Some(v) => {
                let hdrs = fs::read_dir(&v)
                    .map(|rd| {
                        rd.flatten()
                            .filter(|e| e.path().extension().is_some_and(|x| x == "h"))
                            .count() as i64
                    })
                    .unwrap_or(-1);
                println!("nix-ninja-task: {flag} = {v} ({hdrs} header(s), -1 means absent)");
            }
            None => println!("nix-ninja-task: {flag} ABSENT from the rewritten rspfile"),
        }
    }
    let heads = out
        .split_whitespace()
        .skip_while(|t| *t != "-headers")
        .filter(|t| t.ends_with(".h"))
        .count();
    let heads_ok = out
        .split_whitespace()
        .skip_while(|t| *t != "-headers")
        .filter(|t| t.ends_with(".h") && Path::new(t).exists())
        .count();
    println!(
        "nix-ninja-task: absolutized {n} rspfile path(s) for syncqt; \
         {heads_ok} of {heads} header path(s) resolve"
    );
    out
}

/// The directory a `cd <dir> && ...` prologue names, when it is relative.
/// Returns None for a command with no prologue and for an absolute target,
/// which is not ours to create.
fn cd_prologue_dir(cmdline: &str) -> Option<&str> {
    let after = cmdline.strip_prefix("cd ")?;
    let (dir, _) = after.split_once(" && ")?;
    // An absolute target is a sandbox escape unless it is under /build,
    // which is this task's own writable tree: under the exact mirror the
    // driver ships the original command line, whose cd target is the
    // configure-time `/build/<src>/src/...` (qtsvg: "can't cd
    // to /build/.../src/plugins/iconengines/svgiconengine").
    if dir.is_empty() || (dir.starts_with('/') && !dir.starts_with("/build/")) {
        return None;
    }
    Some(dir)
}

/// A `cd` target is not an input, so nothing materializes it. The task
/// creates directories for its declared outputs and materializes the files
/// it declares as inputs; a directory that merely has to exist for the shell
/// to enter it is in neither set. CMake's out-of-source layout produces
/// exactly that: a custom command cds into a source subdirectory while every
/// file it touches lives under the build tree, so the target holds no input
/// and is never created.
///
/// The failure is `/bin/sh: cd: can't cd to ../src/svg: No such file or
/// directory`, which reads as a missing SOURCE tree - a packaging problem -
/// rather than as a directory nobody was asked to make.
///
/// Creating it is safe because the command's own paths are already rewritten
/// to resolve from it: the cwd's content is not what the command reads, only
/// its position. An absolute target is left alone - that is a path outside
/// the task's tree and creating it would be the sandbox escape the path
/// rewriting exists to prevent.
fn ensure_cd_target(base: &Path, cmdline: &str) -> Result<()> {
    if let Some(dir) = cd_prologue_dir(cmdline) {
        let target = base.join(dir);
        if !target.is_dir() {
            fs::create_dir_all(&target)
                .map_err(|e| anyhow::anyhow!("create_dir_all({dir}) for a cd prologue: {e}"))?;
        }
    }
    Ok(())
}

/// The value of a top-level `"KEY" : "value"` in a JSON text, without a JSON
/// parser. CMake writes one key per line and never escapes a path, so this is
/// exact for the file it is used on and deliberately narrow: it returns None
/// the moment the shape is not what it expects, and the caller then leaves the
/// file alone rather than half-rewriting it.
fn json_string_value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("\"{key}\"");
    let after = &text[text.find(&needle)? + needle.len()..];
    let after = after.trim_start();
    let after = after.strip_prefix(':')?.trim_start();
    let after = after.strip_prefix('"')?;
    let end = after.find('"')?;
    Some(&after[..end])
}

/// CMAKE'S AUTOGEN plan is a third CARRIER of absolute paths, and until this
/// existed nothing rewrote it.
///
/// nix-ninja rewrites absolute ancestor prefixes in the command line, and it
/// rewrites and re-ships rspfile content. A Qt module's automoc step reads
/// neither: cmake writes `AutogenInfo.json` at configure time with the paths
/// it saw then, and a task materializes the same tree at a different root, so
/// every path in the file dangles. cmake reports it as
///
///     The header file "SRC:/build/include/QtSvg/qtsvgexports.h" does not exist.
///
/// which reads as a missing generated header while the header is present in
/// the task's own tree under a different prefix.
///
/// Absolute-to-absolute, not absolute-to-relative: the file's consumer is
/// cmake's own autogen driver, which resolves these against nothing in
/// particular, and a relative spelling would depend on a working directory
/// this code does not own.
///
/// The mapping comes from the file itself. `CMAKE_BINARY_DIR` is what the
/// build dir was called at configure time and `build_dir` is what it is now;
/// `CMAKE_SOURCE_DIR` keeps its relationship to the binary dir, so the same
/// relative step from the new binary dir lands on the new source dir. Deepest
/// prefix first, because a shallower one is a prefix of it.
///
/// The rewritten file replaces the materialized symlink, so the command line
/// needs no change and nothing else has to learn a second spelling.
fn rewrite_autogen_info(cmdline: &str, build_dir: &Path) -> Result<Vec<(PathBuf, String, String)>> {
    let mut rewritten = Vec::new();
    if !cmdline.contains("cmake_autogen") {
        return Ok(rewritten);
    }
    // The path is written to resolve from the command's own cwd, which is the
    // cd prologue's target when there is one.
    let base = match cd_prologue_dir(cmdline) {
        Some(d) => build_dir.join(d),
        None => build_dir.to_path_buf(),
    };
    for tok in cmdline.split_whitespace() {
        let tok = tok.trim_matches('"');
        if !tok.ends_with("AutogenInfo.json") {
            continue;
        }
        let path = base.join(tok);
        let text = match fs::read_to_string(&path) {
            Ok(t) => t,
            // Not ours to diagnose: the command is about to run and will
            // report a missing plan far better than this would.
            Err(_) => continue,
        };
        let (jb, js) = match (
            json_string_value(&text, "CMAKE_BINARY_DIR"),
            json_string_value(&text, "CMAKE_SOURCE_DIR"),
        ) {
            (Some(b), Some(s)) if b.starts_with('/') && s.starts_with('/') => {
                (b.to_string(), s.to_string())
            }
            _ => {
                println!(
                    "nix-ninja-task: {} has no absolute CMAKE_BINARY_DIR/CMAKE_SOURCE_DIR pair, \
                     leaving it alone",
                    path.display()
                );
                continue;
            }
        };
        let actual_b = build_dir.to_string_lossy().into_owned();
        // The source dir's relationship to the binary dir is preserved.
        let rel = pathdiff_lexical(&js, &jb);
        let actual_s = lexical_normalize(&format!("{actual_b}/{rel}"));
        // One pass, via a placeholder, because two sequential replaces
        // corrupt each other here. The source dir is a PREFIX of the binary
        // dir (`/build/src` and `/build/src/build`), and the replacement for
        // the binary dir contains the source dir's text - measured:
        //     /build/src/build/include/x.h
        //   -> /build/source/build/src/build/include/x.h   (binary dir done)
        //   -> /build/source/build/source/build/src/build/include/x.h
        // once the source-dir replace runs over the result. cmake then
        // reports the header as missing relative to a mangled binary dir,
        // which reads as the rewrite not having happened at all.
        // The placeholder cannot occur in a path, so the second replace
        // cannot see the first's output.
        let out = rewrite_nested_roots(&text, &jb, &js, &actual_b, &actual_s);
        // The materialized input is a read-only store symlink; replace it.
        let _ = fs::remove_file(&path);
        fs::write(&path, &out).map_err(|e| anyhow::anyhow!("rewriting {}: {e}", path.display()))?;
        println!(
            "nix-ninja-task: rewrote autogen plan {} ({} bytes)",
            path.display(),
            out.len()
        );
        rewritten.push((path, text, out));
    }
    Ok(rewritten)
}

/// Puts back what `rewrite_autogen_info` rewrote, each plan to the bytes it
/// had before the rewrite. A plan the command wrote again is left as the
/// command wrote it: only the rewrite's own output is undone. Returns the
/// lines to report on stderr, so the caller prints them and a test can read
/// them.
fn restore_autogen_info(plans: &mut Vec<(PathBuf, String, String)>) -> Vec<String> {
    let mut said = Vec::new();
    for (path, was, made) in plans.drain(..) {
        // A plan the command wrote again is the command's to keep. One that
        // still holds the rewrite, and cannot be put back, is said: the next
        // run would read the wrong roots and the run that caused it is the
        // only place that knows. A plan the command deleted is said too: the
        // next run finds none where the rewrite left one.
        match fs::read(&path) {
            Ok(now) if now == made.as_bytes() => {}
            Ok(_) => continue,
            Err(e) => {
                said.push(format!(
                    "nix-ninja-task: could not restore autogen plan {} (unreadable: {e}); \
                     a later run reads whatever is there",
                    path.display()
                ));
                continue;
            }
        }
        match fs::write(&path, &was) {
            Ok(()) => said.push(format!(
                "nix-ninja-task: restored autogen plan {} ({} bytes)",
                path.display(),
                was.len()
            )),
            Err(e) => said.push(format!(
                "nix-ninja-task: could not restore autogen plan {}: {e}; a later run \
                 will read the paths this one rewrote",
                path.display()
            )),
        }
    }
    said
}

/// Replace the binary dir and the source dir in one pass through a
/// placeholder. The source dir is a prefix of the binary dir and the
/// binary dir's replacement contains the source dir's text, so two
/// sequential replaces corrupt each other. The test calls this function,
/// so inverting the order here fails it; a test that reimplemented the
/// three replaces locally stayed green against any order in production.
fn rewrite_nested_roots(text: &str, jb: &str, js: &str, actual_b: &str, actual_s: &str) -> String {
    const HOLD: &str = "\u{0}NN_BINDIR\u{0}";
    text.replace(jb, HOLD)
        .replace(js, actual_s)
        .replace(HOLD, actual_b)
}

/// The `../` chain and remainder from `base` to `path`, both absolute and
/// both already normalized by cmake. Falls back to `path` itself when they
/// share no root, which the caller then normalizes to an absolute result.
fn pathdiff_lexical(path: &str, base: &str) -> String {
    let pc: Vec<&str> = path.split('/').filter(|c| !c.is_empty()).collect();
    let bc: Vec<&str> = base.split('/').filter(|c| !c.is_empty()).collect();
    let common = pc.iter().zip(bc.iter()).take_while(|(a, b)| a == b).count();
    let mut out: Vec<String> = vec!["..".into(); bc.len() - common];
    out.extend(pc[common..].iter().map(|s| (*s).to_string()));
    if out.is_empty() {
        ".".into()
    } else {
        out.join("/")
    }
}

/// Resolve `.` and `..` textually in an absolute path.
fn lexical_normalize(p: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for c in p.split('/') {
        match c {
            "" | "." => {}
            ".." => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    format!("/{}", out.join("/"))
}

/// The inputs a `cmake -P` SCRIPT will hand to `file(ARCHIVE_CREATE ... PATHS ...)`,
/// which refuses anything that is not a regular file.
///
/// A symlink into the store is not a regular file to cmake's archiver, so the
/// task must copy these rather than link them. qtbase 6.11.2's rcc step is the
/// witness: `file(ARCHIVE_CREATE FORMAT raw COMPRESSION GZip PATHS
/// <mimetypes xml>)` died `archive_write_header: Raw format only supports
/// filetype AE_IFREG`, and every Qt package and the KDE stack behind them
/// aborted. Proven by difference on the real file: the same `cmake -P` call
/// against a symlink reproduces the error and against a regular file writes the
/// archive.
///
/// Why the task and not the driver: the signal is composed at run time from
/// values only the command line carries. `QtCompressMimeDatabase.cmake` does
/// `set(qmimeprovider_db_data_file "${INPUT_FILE}")` then
/// `file(ARCHIVE_CREATE OUTPUT "${qmimeprovider_db_data_file}" PATHS
/// "${mimetypes_resource_file_minified}")`, and both variables arrive as `-D`
/// values. The task has the cmdline and the script bytes, so it resolves them
/// itself; pushing a list from the driver would re-key every derivation.
///
/// Deliberately conservative: it returns the files it can PROVE are archived,
/// and a script it cannot parse yields an empty set, which is the placement
/// every task had before this arm existed.
/// The script a `cmake -P <script>` invocation runs, as spelled on the line.
fn cmake_p_script(cmdline: &str) -> Option<String> {
    let toks: Vec<&str> = cmdline.split_whitespace().collect();
    let prog = toks
        .iter()
        .find(|t| t.rsplit('/').next() == Some("cmake"))?;
    let _ = prog;
    let i = toks.iter().position(|t| *t == "-P")?;
    let script = toks.get(i + 1)?;
    Some(script.to_string())
}

/// `-DNAME=VALUE` pairs from the command line, in order.
fn cmake_d_definitions(cmdline: &str) -> Vec<(String, String)> {
    cmdline
        .split_whitespace()
        .filter_map(|t| t.strip_prefix("-D"))
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// Whether the script calls `file(ARCHIVE_CREATE ...)` at all, which is what
/// makes a `-D`-named input archivable. The call's own `PATHS` value is not
/// followed: it is composed from variables the script sets (qtbase's is
/// `${mimetypes_resource_file_minified}`, set from `${INPUT_FILE}` through a
/// macro), so a one-step expansion resolves nothing and drops the file in
/// silence. The command line's own `-D` values are the reliable source.
fn cmake_archives_something(text: &str) -> bool {
    cmake_call_bodies(text, "file")
        .iter()
        .any(|b| b.contains("ARCHIVE_CREATE"))
}

/// `body` of each `name(...)` call, quote-stripped, in file order. Textual and
/// shallow on purpose: a nested parenthesis ends the body early, which yields a
/// SHORTER candidate list rather than a wrong one.
fn cmake_call_bodies(text: &str, name: &str) -> Vec<String> {
    let needle = format!("{name}(");
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find(&needle) {
        rest = &rest[i + needle.len()..];
        let Some(j) = rest.find(')') else { break };
        out.push(rest[..j].replace('"', ""));
        rest = &rest[j..];
    }
    out
}

/// The input a command-path spelling names, matched by tail rather than by root.
///
/// The command spells the host path while the task runs under its own root, and
/// that is why the first three versions of this arm carried nothing. Measured on
/// qtbase 6.11.2: the task's `build_dir` is `/build/source/build`, the command's
/// `-D` value spells `/build/qtbase-everywhere-src-6.11.2/src/corelib/...`, and
/// the input's own `build_path` is `../src/corelib/...`. Resolving the input
/// under the task's root gives `/build/source/src/corelib/...`; resolving the
/// spelling under the same root gives `/build/qtbase-.../src/corelib/...`. The
/// two differ only in their root, because the sandbox tree MIRRORS the source
/// tree, so the trailing components are the identity.
///
/// A diagnostic found this, not reading: the arm printed an empty set while its
/// own script-path lookup resolved correctly, and the printed `build_dir` named
/// the wrong root. Instrument a predicate that matches on paper but does not
/// fire, rather than reasoning about it a fourth time.
///
/// The longest match wins, and one trailing component is not enough: two trees
/// can both hold a `config.h`.
fn find_input_by_command_spelling<'a>(
    inputs: &'a [DerivedFile],
    build_dir: &Path,
    spelling: &str,
) -> Option<&'a DerivedFile> {
    let want_norm = lexical_normalize(spelling);
    let want: Vec<&str> = want_norm.split('/').filter(|c| !c.is_empty()).collect();
    let mut best: Option<(&DerivedFile, usize)> = None;
    for input in inputs {
        let here = lexical_normalize(&format!(
            "{}/{}",
            build_dir.display(),
            input.build_path.display()
        ));
        let comps: Vec<&str> = here.split('/').filter(|c| !c.is_empty()).collect();
        let mut n = 0;
        while n < comps.len().min(want.len())
            && comps[comps.len() - 1 - n] == want[want.len() - 1 - n]
        {
            n += 1;
        }
        // Two or more, the smallest run that names a file in a directory rather
        // than a bare basename.
        if n >= 2 && best.is_none_or(|(_, bn)| n > bn) {
            best = Some((input, n));
        }
    }
    best.map(|(i, _)| i)
}

fn archived_by_cmake_script(
    cmdline: &str,
    inputs: &[DerivedFile],
    build_dir: &Path,
    store_dir: &StoreDir,
) -> std::collections::HashSet<PathBuf> {
    let mut out = std::collections::HashSet::new();
    // `cmake -P <script>` is the only shape that runs a script, so a task that
    // does not run one is untouched whatever its inputs are named.
    let Some(script) = cmake_p_script(cmdline) else {
        return out;
    };
    // Read the script from its store path, not its build path. At this point
    // nothing is placed on disk yet - `create_symlinks_with` runs immediately
    // after - so `build_dir.join(script)` is a path to a file that does not
    // exist, the read fails, and the arm returns an empty set in silence. That
    // is what the first two versions of this did, and the diagnostic that found
    // it printed `archive_copy={}` with the script path resolving correctly.
    // The script is one of the inputs, so its store path is what to open; its
    // build path is only how the COMMAND spells it.
    // The same tail match the candidates use, because the script's spelling
    // differs from its input the same way: the command names it under the host
    // root while the input's build path is relative to the task's.
    let Some(src) = find_input_by_command_spelling(inputs, build_dir, &script) else {
        return out;
    };
    let Ok(bytes) = std::fs::read(src.absolute_path(store_dir)) else {
        return out;
    };
    // A comment in another encoding must not hide the archive call.
    let text = String::from_utf8_lossy(&bytes);
    // A script that archives nothing needs no copy, whatever its `-D` values
    // name. This is what keeps the arm from copying a file a script merely
    // reads.
    if !cmake_archives_something(&text) {
        return out;
    }
    // What to copy, and why the `PATHS` value cannot be followed to it.
    // The archive call names its input through a variable the script composes -
    // qtbase's is `PATHS ${mimetypes_resource_file_minified}`, set from
    // `${INPUT_FILE}` by a macro through `PARENT_SCOPE` - so expanding the
    // `PATHS` text against the `-D` values in one step resolves nothing and the
    // candidate is dropped in silence. That is exactly what the first version of
    // this reader did, and the real task still failed with it: measured on
    // qtbase 6.11.2, `tika-mimetypes.xml` stayed a symlink and CMake aborted.
    //
    // So the rule is the command line's own values, which is a WEAKER claim and
    // a SAFER one: a `-D` value that resolves to a file this task RECEIVED is a
    // file the command hands to cmake, and a script that calls
    // `ARCHIVE_CREATE` may archive any of them. Measured on the failing task:
    // of four `-D` values exactly one resolves to a received input, and it is
    // the file that gets archived. The `ARCHIVE_CREATE` requirement is what
    // keeps a `-P` script that merely reads a file from copying it.
    let defs = cmake_d_definitions(cmdline);
    for (_, value) in &defs {
        if value.is_empty() {
            continue;
        }
        // The command spells the host path while the task runs under its own
        // root, so the two are matched by tail: see
        // `find_input_by_command_spelling` for the measurement. Only a file
        // this task RECEIVED can be copied; a generated one is not here yet,
        // and its absence is not this arm's business.
        if let Some(input) = find_input_by_command_spelling(inputs, build_dir, value) {
            out.insert(input.build_path.clone());
        }
    }
    out
}

/// Run cmdline under `/bin/sh -c` in DIR, sourcing PRELUDE first when given.
///
/// The `cd` prologue is read from the bare command, before the prelude line
/// is composed in front of it: `cd_prologue_dir` recognizes a prologue only
/// at the start of the string, so reading the composed one found none and a
/// step that enters a directory no input creates failed only when a prelude
/// was set.
fn spawn_process(dir: &Path, cmdline: &str, prelude: Option<&str>) -> Result<i32> {
    ensure_cd_target(dir, cmdline)?;
    let composed = prelude::command_with_prelude(cmdline, prelude.is_some());
    let cmdline = composed.as_str();
    // Under ninja's `-v` the driver declares one more output and names it
    // here, and the command's transcript has to reach it. An output is how
    // the text crosses the sandbox: the driver sees no stream of this process,
    // and the build result it receives carries no command output. The driver's
    // `task.rs` records why the daemon's own log is not the route.
    if let Some(log_path) = env::var_os("NIX_NINJA_VERBOSE_LOG") {
        return spawn_process_teed(dir, cmdline, prelude, Path::new(&log_path));
    }
    let mut cmd = shell_command(dir, cmdline);
    cmd.stdout(Stdio::inherit()).stderr(Stdio::inherit());
    if let Some(p) = prelude {
        cmd.env(prelude::TASK_PRELUDE_VAR, p);
    }

    let output = cmd.status()?;
    Ok(exit_code(output))
}

/// `/bin/sh -c CMDLINE` in DIR. The directory is named only where it is not
/// the one this process is in: a command given one is started by a fork, which
/// copies this process's page tables, and one without by `posix_spawn`, which
/// does not.
fn shell_command(dir: &Path, cmdline: &str) -> Command {
    let mut cmd = Command::new("/bin/sh");
    cmd.args(["-c", cmdline]);
    if dir != Path::new(".") {
        cmd.current_dir(dir);
    }
    cmd
}

/// Run the command with its output copied to `log_path` as well as to this
/// process's own streams.
///
/// Both, not one. The derivation's log stays what it was, which is what a
/// person reads when a build fails, and the file is what the driver reads.
/// Sending the output only to the file would empty every task log under
/// `-v`, trading one blind reader for another.
///
/// stdout and stderr are merged into one pipe deliberately: a compiler writes
/// its `-v` banner to stderr and its own diagnostics to both, and CMake parses
/// the two as one stream because that is what an inherited terminal gives it.
/// Splitting them here would interleave differently than the build did.
fn spawn_process_teed(
    dir: &Path,
    cmdline: &str,
    prelude: Option<&str>,
    log_path: &Path,
) -> Result<i32> {
    use std::io::{Read, Write};

    if let Some(parent) = log_path.parent() {
        fs::create_dir_all(parent).map_err(|e| {
            anyhow::anyhow!(
                "create_dir_all({}) for the transcript: {e}",
                parent.display()
            )
        })?;
    }
    let (mut from_command, to_command) = std::io::pipe()?;
    let mut cmd = shell_command(dir, cmdline);
    cmd.stdout(to_command.try_clone()?).stderr(to_command);
    if let Some(p) = prelude {
        cmd.env(prelude::TASK_PRELUDE_VAR, p);
    }
    let mut child = cmd.spawn()?;
    // It holds this process's writing ends, and the read ends only when every
    // one is closed.
    drop(cmd);
    let mut text = Vec::new();
    from_command.read_to_end(&mut text)?;
    let status = child.wait()?;

    let _ = std::io::stdout().write_all(&text);
    let _ = std::io::stdout().flush();
    fs::write(log_path, &text)
        .map_err(|e| anyhow::anyhow!("write({}) for the transcript: {e}", log_path.display()))?;
    Ok(exit_code(status))
}

/// The status to exit with, a death by signal as the shell reports it: 128
/// and the signal, so a command the kernel killed for memory reads as 137.
fn exit_code(status: std::process::ExitStatus) -> i32 {
    use std::os::unix::process::ExitStatusExt;
    status.code().unwrap_or_else(|| {
        let signal = status.signal().unwrap_or(0);
        eprintln!("nix-ninja-task: the command was killed by signal {signal}");
        128 + signal
    })
}

#[cfg(test)]
mod cd_prologue_tests {
    use super::cd_prologue_dir;

    #[test]
    fn reads_a_relative_target_and_refuses_the_rest() {
        assert_eq!(
            cd_prologue_dir("cd ../src/svg && cmake -P x.cmake"),
            Some("../src/svg")
        );
        assert_eq!(cd_prologue_dir("cd src/core && tool a"), Some("src/core"));
        // Negative controls, and the absolute one is the important half: a
        // path outside the task's tree is not ours to create, and doing so
        // would be the sandbox escape the path rewriting exists to prevent.
        assert_eq!(cd_prologue_dir("/nix/store/x/bin/cc -c a.cpp"), None);
        assert_eq!(cd_prologue_dir("cd /work/qt/src && tool a"), None);
        // A `cd` with no `&&` is not a prologue - it is the whole command,
        // and it changes nothing for the process that follows it.
        assert_eq!(cd_prologue_dir("cd src/svg"), None);
    }

    #[test]
    fn a_death_by_signal_keeps_its_number() {
        let run = |c| super::spawn_process(std::path::Path::new("."), c, None).unwrap();
        assert_eq!(run("kill -9 $$"), 137);
        assert_eq!(run("exit 3"), 3);
    }

    /// Naming the directory the process is already in would bring back the
    /// fork; leaving out another one would run the command in the wrong place.
    #[test]
    fn a_command_names_only_a_directory_that_is_not_this_one() {
        let dir = |d: &str| {
            let cmd = super::shell_command(std::path::Path::new(d), ":");
            cmd.get_current_dir().map(|d| d.to_path_buf())
        };
        assert_eq!(dir("."), None);
        assert_eq!(dir("/tmp"), Some("/tmp".into()));
    }

    #[test]
    fn a_transcript_keeps_the_order_of_both_streams() {
        let log = std::env::temp_dir().join(format!("nn-teed-{}", std::process::id()));
        let cmd = "echo one; echo two >&2; echo three; exit 3";
        let rc = super::spawn_process_teed(std::path::Path::new("."), cmd, None, &log).unwrap();
        let text = std::fs::read_to_string(&log).unwrap();
        std::fs::remove_file(&log).unwrap();
        assert_eq!((rc, text.as_str()), (3, "one\ntwo\nthree\n"));
    }

    /// A prelude is composed in FRONT of the command, so a prologue read from
    /// the composed string is never found and the step fails to enter a
    /// directory no input creates. Run through `spawn_process` itself, with
    /// and without a no-op prelude, in a directory holding nothing.
    #[test]
    fn a_prelude_keeps_the_cd_prologue() {
        let root = std::env::temp_dir().join(format!("nn-cd-prelude-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (case, prelude) in [("bare", false), ("prelude", true)] {
            let dir = root.join(case);
            std::fs::create_dir_all(&dir).unwrap();
            let p = dir.join("prelude.sh");
            std::fs::write(&p, ":\n").unwrap();
            let prelude = prelude.then(|| p.to_str().unwrap().to_owned());
            let rc =
                super::spawn_process(&dir, "cd sub/dir && touch ok", prelude.as_deref()).unwrap();
            assert_eq!(rc, 0, "{case}: the step must enter its cd target");
            assert!(
                dir.join("sub/dir/ok").is_file(),
                "{case}: ran in the target"
            );
        }
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod autogen_rewrite_tests {
    use super::{json_string_value, lexical_normalize, pathdiff_lexical, rewrite_nested_roots};

    #[test]
    fn reads_a_key_and_maps_the_source_dir_across() {
        let text = r#"{
  "CMAKE_SOURCE_DIR" : "/build/src",
  "CMAKE_BINARY_DIR" : "/build/src/build",
  "HEADERS" : [ [ "/build/src/build/include/QtSvg/x.h", "Mu", null ] ]
}"#;
        assert_eq!(
            json_string_value(text, "CMAKE_BINARY_DIR"),
            Some("/build/src/build")
        );
        assert_eq!(
            json_string_value(text, "CMAKE_SOURCE_DIR"),
            Some("/build/src")
        );
        // Negative control: an absent key must return None, because the
        // caller leaves the file untouched on None and half-rewriting it
        // would be worse than not rewriting it at all.
        assert_eq!(json_string_value(text, "CMAKE_NOT_A_KEY"), None);

        // The source dir keeps its relationship to the binary dir.
        assert_eq!(pathdiff_lexical("/build/src", "/build/src/build"), "..");
        assert_eq!(lexical_normalize("/a/b/src/build/.."), "/a/b/src");
        // And a sibling layout, which is the other shape cmake produces.
        assert_eq!(pathdiff_lexical("/w/src", "/w/build"), "../src");
    }

    #[test]
    fn nested_prefixes_do_not_rewrite_each_other() {
        // The source dir is a PREFIX of the binary dir in every out-of-source
        // CMake layout, so two sequential replaces corrupt each other: the
        // binary dir's replacement contains the source dir's text. This is
        // the exact pair measured on qtsvg.
        let jb = "/build/src/build";
        let js = "/build/src";
        let actual_b = "/build/source/build/src/build";
        let actual_s = "/build/source/build/src";
        let text = "\"/build/src/build/include/QtSvg/x.h\" \"/build/src/svg/y.cpp\"";

        let out = rewrite_nested_roots(text, jb, js, actual_b, actual_s);
        assert_eq!(
            out,
            "\"/build/source/build/src/build/include/QtSvg/x.h\" \"/build/source/build/src/svg/y.cpp\""
        );

        // Negative control: the naive two-replace order produces the mangled
        // path this guards against. If this ever stops differing, the
        // placeholder is unnecessary and the bug it fixes was impossible.
        let naive = text.replace(jb, actual_b).replace(js, actual_s);
        assert_ne!(naive, out);
        assert!(naive.contains("/build/source/build/source/"));
    }

    /// The rewritten plan is put back after the command, so the tree a later
    /// run reads names the host's roots. A plan the command wrote again is
    /// left alone: the condition is what the rewrite left, not the path. A
    /// plan the command deleted is named, since nothing will put it back.
    #[test]
    fn a_rewritten_plan_is_put_back_and_one_the_command_wrote_is_not() {
        use super::restore_autogen_info;
        let dir = std::env::temp_dir().join(format!("nn-restore-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let plan = dir.join("AutogenInfo.json");
        let host = "\"/host/build/include/x.h\"".to_string();
        let rewritten = "\"/build/source/build/include/x.h\"".to_string();
        let one = |p: &std::path::Path| vec![(p.to_path_buf(), host.clone(), rewritten.clone())];

        // The rewrite ran, the command left it: the host bytes come back.
        std::fs::write(&plan, &rewritten).unwrap();
        let said = restore_autogen_info(&mut one(&plan));
        assert_eq!(std::fs::read_to_string(&plan).unwrap(), host);
        assert_eq!(said.len(), 1);
        assert!(said[0].contains("restored autogen plan"), "{said:?}");

        // The command wrote a plan of its own: it stays as written, silently.
        let own = "\"/command/said/this.h\"".to_string();
        std::fs::write(&plan, &own).unwrap();
        let said = restore_autogen_info(&mut one(&plan));
        assert_eq!(std::fs::read_to_string(&plan).unwrap(), own);
        assert!(said.is_empty(), "{said:?}");

        // The command deleted the plan: nothing can be put back, and the
        // next run is told so rather than finding it gone with no word.
        std::fs::remove_file(&plan).unwrap();
        let said = restore_autogen_info(&mut one(&plan));
        assert!(!plan.exists());
        assert_eq!(said.len(), 1);
        assert!(said[0].contains("unreadable"), "{said:?}");

        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod rsp_root_tests {
    use super::rewrite_rsp_roots;
    use std::path::Path;

    #[test]
    fn maps_configure_time_roots_onto_the_current_tree() {
        let content = "-module QtSvg -sourceDir /build/src/src/svg \
-binaryDir /build/src/build/src/svg -headers /build/src/src/svg/a_p.h \
/build/src/build/include/QtSvg/x.h";
        let rsp = Path::new("/work/t/src/build/src/svg/Svg_syncqt_args");
        let out = rewrite_rsp_roots(content, rsp);
        // The build root and the source root above it both move, and neither
        // replacement is re-rewritten by the other.
        assert!(out.contains("-sourceDir /work/t/src/src/svg"), "{out}");
        assert!(out.contains("/work/t/src/src/svg/a_p.h"), "{out}");
        assert!(out.contains("/work/t/src/build/include/QtSvg/x.h"), "{out}");
        // A precise negative, not a substring hunt. "/build/src" appears
        // inside the correct answer - /work/t/src/build/src/svg - so
        // asserting its absence fails on a passing rewrite. What must be
        // gone is the configure-time SOURCE root as a whole path.
        assert!(!out.contains("/build/src/src/svg"), "{out}");
        assert!(!out.contains("/build/src/build"), "{out}");

        // Negative controls: no key, and a relative key. An rspfile carrying
        // no configure-time root needs no rewrite, and inventing one would
        // corrupt a file that was already correct.
        assert_eq!(rewrite_rsp_roots("-flag value", rsp), "-flag value");
        assert_eq!(
            rewrite_rsp_roots("-binaryDir src/svg -x y", rsp),
            "-binaryDir src/svg -x y"
        );
    }
}

/// The confined prefix-before-`..` of every path token in a command.
/// See the call site for why these directories must exist.
fn dotdot_prefixes(cmdline: &str, build_top: Option<&str>) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for tok in cmdline.split_whitespace() {
        let t = tok
            .trim_matches('"')
            .trim_start_matches("-I")
            .trim_start_matches("-iquote")
            .trim_start_matches("-isystem")
            .trim_start_matches("-idirafter");
        let Some(dotdot) = t.find("/..") else {
            continue;
        };
        let prefix = &t[..dotdot];
        if prefix.is_empty() || prefix.contains('=') {
            continue;
        }
        let pp = std::path::Path::new(prefix);
        let confined = !pp.is_absolute()
            || pp.starts_with("/build")
            || build_top.map(|top| pp.starts_with(top)).unwrap_or(false);
        if confined {
            out.push(pp.to_path_buf());
        }
    }
    out
}

#[cfg(test)]
mod dotdot_prefix_tests {
    use super::{dotdot_prefixes, under_root};
    use std::path::{Path, PathBuf};

    #[test]
    fn the_lz4_include_and_the_refusals() {
        // The measured case: cmake spells the include dir through a
        // directory no input materializes.
        assert_eq!(
            dotdot_prefixes("gcc -I/build/source/build/cmake/../../lib -c x.c", None),
            vec![PathBuf::from("/build/source/build/cmake")]
        );
        // Relative form counts too.
        assert_eq!(
            dotdot_prefixes("gcc -Isub/dir/../inc -c x.c", None),
            vec![PathBuf::from("sub/dir")]
        );
        // An absolute path outside the sandbox is refused unless
        // NIX_BUILD_TOP names it.
        assert!(dotdot_prefixes("gcc -I/nix/store/x/../y", None).is_empty());
        assert_eq!(
            dotdot_prefixes("gcc -I/tmp/top/a/../b", Some("/tmp/top")),
            vec![PathBuf::from("/tmp/top/a")]
        );
        // A -D define carrying dots is not a path to create.
        assert!(dotdot_prefixes("gcc -DFOO=a/../b -c x.c", None).is_empty());
        // No `..` anywhere: nothing to do.
        assert!(dotdot_prefixes("gcc -I/build/source/lib -c x.c", None).is_empty());
    }

    /// A `build_path` read from the environment is resolved by this, never by
    /// `Path::join`, which drops the root on an absolute path and climbs out
    /// on `..`. The control is the ordinary shape, which must land unchanged.
    #[test]
    fn a_build_path_lands_under_its_root_or_is_clamped() {
        let root = Path::new("/build");
        assert_eq!(
            under_root(root, Path::new("a/b")),
            PathBuf::from("/build/a/b")
        );
        // One climb goes up into the root and stops there.
        assert_eq!(
            under_root(root, Path::new("../src/x")),
            PathBuf::from("/src/x")
        );
        assert_eq!(
            under_root(root, Path::new("a/../b")),
            PathBuf::from("/build/b")
        );
        assert_eq!(
            under_root(root, Path::new("/etc/x")),
            PathBuf::from("/build/etc/x")
        );
        assert_eq!(
            under_root(root, Path::new("../../../../../../etc/x")),
            PathBuf::from("/etc/x")
        );
    }
}

#[cfg(test)]
mod edit_in_place_tests {
    use super::{partition_edit_in_place, DerivedFile};
    use std::collections::HashSet;
    use std::path::Path;

    /// Built through the same constructor the task uses, so the fixture cannot
    /// drift from the real encoding.
    fn df(build_path: &str) -> DerivedFile {
        let store_dir: crate::StoreDir = "/nix/store".parse().unwrap();
        DerivedFile::from_encoded(
            &store_dir,
            &format!("/nix/store/00000000000000000000000000000000-x:{build_path}"),
        )
        .unwrap()
    }

    /// What is below a directory, and not what only begins as its name does. The
    /// copy of a file that a link leads to is the command's own.
    #[test]
    fn a_file_below_an_output_is_the_command_s_own() {
        let files = ["pages/one", "pages/sub/x", "pages", "pagesx/one", "one"].map(df);
        let below = super::below_any(&files, std::slice::from_ref(&files[2]));
        let below: Vec<_> = below.map(|p| p.to_str().unwrap()).collect();
        assert_eq!(below, ["pages/one", "pages/sub/x"]);

        let dir = std::env::temp_dir().join(format!("nn-own-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (store, at) = (dir.join("store"), dir.join("one"));
        std::fs::write(&store, "first").unwrap();
        let mode = std::os::unix::fs::PermissionsExt::from_mode(0o444);
        std::fs::set_permissions(&store, mode).unwrap();
        std::os::unix::fs::symlink(&store, &at).unwrap();
        super::writable_copy(&store, &at).unwrap();
        std::fs::write(&at, "second").unwrap();
        assert_eq!(std::fs::read_to_string(&store).unwrap(), "first");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A file that is both an input and a declared output is written by the
    /// command, so it must be diverted and copied writable. mesa-libclc's
    /// `CMakeFiles/d/<hash>.d` is exactly this, and the old test
    /// (`declared && is_dir()`) let it fall through to the read-only symlink,
    /// where `cmake -E cmake_transform_depfile` exited 2 with no output.
    ///
    /// The negative control is the second arm: a plain input that no output
    /// declares must not be diverted, or every input would be copied and the
    /// symlink materialization the whole design rests on would be gone.
    #[test]
    fn a_file_declared_as_an_output_is_diverted_and_a_plain_input_is_not() {
        let depfile = "CMakeFiles/d/3bbd087b.d";
        let source = "clc/lib/generic/relational/clc_isnan.cl";
        let outputs = [Path::new(depfile)];
        let declared: HashSet<&Path> = outputs.iter().copied().collect();

        let (edited, linked) = partition_edit_in_place(vec![df(depfile), df(source)], &declared);

        let names = |v: &[DerivedFile]| -> Vec<String> {
            v.iter()
                .map(|d| d.build_path.display().to_string())
                .collect()
        };
        assert_eq!(
            names(&edited),
            vec![depfile.to_string()],
            "the declared output that is also an input must be copied writable"
        );
        assert_eq!(
            names(&linked),
            vec![source.to_string()],
            "a plain input must still be materialized as a symlink"
        );
    }
}

#[cfg(test)]
mod arguments_tests {
    use super::Cli;

    #[test]
    fn the_arguments_the_driver_writes_are_read() {
        let read = |args: &[&str], store: Option<&str>| {
            Cli::read(args.iter().map(Into::into), store.map(String::from))
        };
        let plain = |cmdline: &str| Cli {
            store_dir: "/nix/store".parse().unwrap(),
            build_dir: None,
            description: None,
            source: None,
            materialize: None,
            cmdline: cmdline.into(),
        };
        assert_eq!(read(&["cc -c a.c"], None).unwrap(), plain("cc -c a.c"));
        // As `build_task_derivation` and `collect` write them.
        let args = [
            "cc a=b",
            "--description=CXX a=b.o",
            "--build-dir",
            "/build/s/b",
        ];
        let all = Cli {
            build_dir: Some("/build/s/b".into()),
            description: Some("CXX a=b.o".into()),
            ..plain("cc a=b")
        };
        assert_eq!(read(&args, Some("/nix/store")).unwrap(), all);
        let args = [
            "--source",
            "/nix/store/s",
            "--materialize=/o ut",
            "--store-dir",
            "/s",
            "c",
        ];
        let all = Cli {
            store_dir: "/s".parse().unwrap(),
            source: Some("/nix/store/s".into()),
            materialize: Some("/o ut".into()),
            ..plain("c")
        };
        assert_eq!(read(&args, Some("/nix/store")).unwrap(), all);
        for bad in [
            &["--build-dir"][..],
            &[],
            &["a", "b"],
            &["a", "--inputs=x"],
            &["-x"],
        ] {
            assert!(read(bad, None).is_err(), "{bad:?}");
        }
    }
}

#[cfg(test)]
mod optional_pass_as_file_tests {
    use super::optional_inline_or_pass_as_file;
    use std::env;

    // Each test owns its variable names, so parallel tests cannot race.
    #[test]
    fn neither_spelling_set_is_absent() {
        assert_eq!(
            optional_inline_or_pass_as_file("NN_OPT_T_ABSENT").unwrap(),
            None
        );
    }

    #[test]
    fn an_unreadable_path_is_an_error_not_an_absent_list() {
        env::set_var("NN_OPT_T_BADPath", "/nonexistent/nn-opt-t-bad");
        assert!(optional_inline_or_pass_as_file("NN_OPT_T_BAD").is_err());
    }

    #[test]
    fn a_readable_path_and_an_inline_value_are_both_read() {
        let f = env::temp_dir().join(format!("nn-opt-t-{}", std::process::id()));
        std::fs::write(&f, "a\nb").unwrap();
        env::set_var("NN_OPT_T_FILEPath", &f);
        let got = optional_inline_or_pass_as_file("NN_OPT_T_FILE").unwrap();
        let _ = std::fs::remove_file(&f);
        assert_eq!(got.as_deref(), Some("a\nb"));
        env::set_var("NN_OPT_T_INLINE", "x");
        assert_eq!(
            optional_inline_or_pass_as_file("NN_OPT_T_INLINE")
                .unwrap()
                .as_deref(),
            Some("x")
        );
    }
}

#[cfg(test)]
mod cmake_archive_tests {
    use super::{
        archived_by_cmake_script, cmake_archives_something, cmake_call_bodies, cmake_d_definitions,
        cmake_p_script, DerivedFile,
    };
    use std::path::{Path, PathBuf};

    /// Only a script that archives gets its `-D` files as copies, and an odd
    /// byte in a comment does not hide the call.
    #[test]
    fn an_archiving_script_gets_its_input_as_a_copy() {
        let root = std::env::temp_dir().join(format!("nn-archive-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let store: crate::StoreDir = root.to_str().unwrap().parse().unwrap();
        let file = |hash: char, build_path: &str, text: &[u8]| {
            let path = root.join(format!("{}-x", hash.to_string().repeat(32)));
            std::fs::write(&path, text).unwrap();
            DerivedFile::from_encoded(&store, &format!("{}:{build_path}", path.display())).unwrap()
        };
        let archives = b"# J\xfcrgen\nfile(ARCHIVE_CREATE OUTPUT o PATHS ${IN})\n";
        let inputs = [
            file('0', "s/a.cmake", archives),
            file('1', "s/r.cmake", b"file(READ ${IN} x)\n"),
            file('2', "d/a.xml", b""),
            file('3', "d/b.xml", b""),
        ];
        let copies = |cmd: &str| archived_by_cmake_script(cmd, &inputs, Path::new("/b"), &store);
        let got = copies("cmake -DIN=/h/d/a.xml -DX= -P /h/s/a.cmake");
        let read = copies("cmake -DIN=/h/d/a.xml -P /h/s/r.cmake");
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(got, [PathBuf::from("d/a.xml")].into());
        assert!(read.is_empty(), "{read:?}");
    }

    /// The real script, verbatim from `QtCompressMimeDatabase.cmake` in qtbase
    /// 6.11.2: the archive call names its input through a variable the script
    /// composes, which is why following `PATHS` resolves nothing.
    const QT_SCRIPT: &str = r#"
        set(qmimeprovider_db_data_file "${INPUT_FILE}")
        file(ARCHIVE_CREATE OUTPUT "${qmimeprovider_db_data_file}"
            PATHS "${mimetypes_resource_file_minified}"
            FORMAT raw
            COMPRESSION ${cmake_compression_type}
        )
"#;

    /// An archive call is detected, and a script that only reads is not. This is
    /// the gate that keeps the arm from copying a file a script merely opens.
    #[test]
    fn a_script_that_archives_is_told_from_one_that_only_reads() {
        assert!(cmake_archives_something(QT_SCRIPT));
        assert!(!cmake_archives_something(r#"file(READ "${INPUT_FILE}" x)"#));
        assert!(!cmake_archives_something(r#"file(GLOB g "*.c")"#));
        assert!(!cmake_archives_something(""));
    }

    /// The command that runs a script, with the negative controls: a cmake
    /// invocation that runs no script, and a program that is not cmake.
    #[test]
    fn the_script_is_taken_from_a_dash_capital_p() {
        assert_eq!(
            cmake_p_script("/nix/store/x-cmake/bin/cmake -DINPUT_FILE=/b/a.xml -P /b/s.cmake"),
            Some("/b/s.cmake".to_string())
        );
        assert_eq!(
            cmake_p_script("/nix/store/x-cmake/bin/cmake -E touch y"),
            None
        );
        assert_eq!(cmake_p_script("gcc -c a.c"), None);
    }

    /// The candidates come from `-D`, because the `PATHS` value cannot be
    /// followed. On the real task four `-D` values are present and exactly one
    /// resolves to a received input, which is the file archived.
    #[test]
    fn the_definitions_come_from_the_command_line() {
        let defs = cmake_d_definitions(
            "/nix/store/x-cmake/bin/cmake -DINPUT_FILE=/b/tika.xml -DOUTPUT_FILE=/b/o.cpp -P /b/s.cmake",
        );
        assert_eq!(
            defs,
            vec![
                ("INPUT_FILE".to_string(), "/b/tika.xml".to_string()),
                ("OUTPUT_FILE".to_string(), "/b/o.cpp".to_string()),
            ]
        );
        assert!(cmake_d_definitions("cmake -DFOO -P s.cmake").is_empty());
    }

    /// The shallow body scan yields each call, and a nested parenthesis
    /// truncates rather than inventing text.
    #[test]
    fn a_call_body_ends_at_the_first_parenthesis() {
        let bodies = cmake_call_bodies("file(A B)\nfile(C D)", "file");
        assert_eq!(bodies, vec!["A B".to_string(), "C D".to_string()]);
    }
}

#[cfg(test)]
mod default_build_dir_tests {
    use super::{build_root, leading_ups, task_build_dir, under_root};
    use std::ffi::OsString;
    use std::path::{Path, PathBuf};

    #[test]
    fn the_root_is_nix_build_top_when_set_and_non_empty() {
        assert_eq!(
            build_root(Some(OsString::from("/tmp/scratchpad"))),
            PathBuf::from("/tmp/scratchpad")
        );
        assert_eq!(build_root(None), PathBuf::from("/build"));
        // Set but empty would make every task path relative.
        assert_eq!(build_root(Some(OsString::new())), PathBuf::from("/build"));
    }

    #[test]
    fn defaults_to_source_build_under_the_root() {
        assert_eq!(
            task_build_dir(None, Path::new("/tmp/scratchpad")),
            PathBuf::from("/tmp/scratchpad/source/build")
        );
        assert_eq!(
            task_build_dir(None, Path::new("/build")),
            PathBuf::from("/build/source/build")
        );
    }

    /// The driver names the sandbox path; without a sandbox it moves under
    /// the root, and inside one (root `/build`) nothing changes.
    #[test]
    fn a_driver_given_build_path_moves_under_the_root() {
        let given = || Some(PathBuf::from("/build/source/build/nnd0"));
        assert_eq!(
            task_build_dir(given(), Path::new("/tmp/nb")),
            PathBuf::from("/tmp/nb/source/build/nnd0")
        );
        assert_eq!(
            task_build_dir(given(), Path::new("/build")),
            PathBuf::from("/build/source/build/nnd0")
        );
        // Outside /build it is the caller's path, kept as given; and a
        // prefix is a whole component, so /buildx is not under /build.
        for kept in ["/work/b", "/buildx/b"] {
            assert_eq!(
                task_build_dir(Some(PathBuf::from(kept)), Path::new("/tmp/nb")),
                PathBuf::from(kept)
            );
        }
    }

    /// A build dir the caller gives as the root itself is deepened to one
    /// under it when an input climbs onto the root, and left alone when
    /// nothing does; the second arm is the control, and it is the qtsvg case
    /// the rule was narrowed for (a climb past the root is clamped, not
    /// absorbed).
    #[test]
    fn a_climb_onto_the_root_deepens_a_root_build_dir() {
        let root = Path::new("/build");
        let deepen = |build_path: &str, dir: &str| -> PathBuf {
            let max_up = leading_ups(Path::new(build_path));
            let below_build = Path::new(dir)
                .strip_prefix(root)
                .map(|r| r.components().count());
            let escapes = !under_root(Path::new(dir), Path::new(build_path)).starts_with(root);
            let mut b = PathBuf::from(dir);
            if let Ok(n) = below_build {
                if max_up >= n && escapes {
                    for i in 0..(max_up - n) {
                        b.push(format!("nnd{i}"));
                    }
                }
            }
            b
        };
        assert_eq!(deepen("../x", "/build"), PathBuf::from("/build/nnd0"));
        assert_eq!(
            deepen("../../x", "/build"),
            PathBuf::from("/build/nnd0/nnd1")
        );
        assert_eq!(
            deepen("a/b", "/build/source/build"),
            PathBuf::from("/build/source/build")
        );
    }
}
