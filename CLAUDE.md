Guidance for Claude Code in this repository. Full records with every
measurement and retraction: `local/incidents/<date>-claude-md-full-record.md`
for 2026-09-04, 2026-09-17 and 2026-10-16 (the file this one replaced);
read them before changing any status here.

Reference, read on demand and never imported (the instruction budget is
120 KB across all files): `local/claude-md-detail.md` holds the error
signatures (log line to status row), the long form of every Architecture
bullet below, derivation-JSON reading traps, gate controls and
instruments, counters and variables, verification revisions and consumer
references. Open it when a round fails, a gate needs its control, or a
bullet here is not enough.

## What this is

`nix-ninja` emits one Nix derivation per translation unit: a killed build
costs one object, a binary cache substitutes objects, editing one `.cpp`
rebuilds one TU. This tree continues `pdtpartners/nix-ninja`
and **is the primary project**. The consumer is Saxum, a distribution built
on one workstation, checkout `~/Projects/saxum` (lowercase; the capitalized
spelling broke things), editions `.#saxum-kde`, `.#saxum-xfce`,
`.#saxum-server`. Never open PRs or issues against `upstream`;
`local/upstream/` is history and drafting material, not a queue.
A patch or a defect in any OTHER project (nix, a package) gets a row in
`~/Projects/studio-notes/upstream-pr-queue.md` the day it is established.

## Remotes and branch hygiene

    origin     git@github.com:jdmanring/nix-ninja.git     THE PROJECT; push freely
    upstream   https://github.com/pdtpartners/nix-ninja   FETCH ONLY

Default branch `main`, tracking `origin/main` (never `upstream/main`).
Commits carry no AI attribution; James is sole author. Never `git add -A`
on a PR branch: `/local/` is only ignored on `main`. `.git/info/exclude`
backstops `local/`, `CLAUDE.md`, `.graphifyignore`, `scripts/` on every
branch. `local/` is its own git repository (`rev-parse --show-toplevel`
inside a gate script answers about it); its `origin` is the private
`jdmanring/nix-ninja-local` (Actions off): push freely with `--no-verify`
(James's decision 2026-10-11). `CLAUDE.md` is TRACKED on `main` and
published with it (the exclude line governs untracked files only); it is
mirrored to `local/instructions/CLAUDE.md`, which `claude-md-citations.sh`
compares byte for byte: refresh the mirror in the same change as any edit.

## THE ONE THING TO UNDERSTAND: what an edit costs

Saxum banks hundreds of thousands of per-TU outputs. Two independent tests
decide whether an edit spends them; passing the first is not enough.

1. **Fileset test.** `nix-ninja-task`'s `src` in `modules/flake/overlays.nix`
   is an allowlist: `Cargo.{toml,lock}`, `crates/nix-ninja-task`, and of
   `vendor-n2` only the manifest, `src/lib.rs` and `benches/*.rs` (cargo
   cannot load the workspace without them). An edit inside it (tests included)
   moves the task binary, builder of every PLAIN task derivation, re-keying
   every banked compile. The driver (`crates/nix-ninja`) is outside it, but
   `build_dynamic_task_derivation` makes it the builder of every DYNAMIC
   task derivation, embedding the plain one's JSON: a task-binary move
   re-keys both classes, a driver move the dynamic ones. A local drive (A)
   never keys on the driver.
2. **Emission test.** A driver-only edit is free only if it does not change
   what the driver EMITS: `drv.inputs`, the emitted `$PATH`, `passAsFile`,
   the forwarded environment, the discovered input set. Any of those
   re-keys every emitted derivation whatever the fileset says.

**Price an edit by `local/gates/emission-price.sh`, from this directory,
never by reasoning.** It holds both questions and the controls; the bare
`nix eval` it wraps does not.
`local/gates/emission-price.sh [BASE_REV]` asks both questions against a
revision (A): the task `drvPath` plus the emitted derivation for seven shapes
(compile, `deps = gcc` compile, link, generator, app, discovering compile
with a generated input, LTO compile); three control arms (sensitivity,
determinism, fileset-ctl) run before any price prints. All seven are `-t drv`
emissions, blind to discovery's merge: `emission-price-b.sh` adds
`discgen.o@built`, driven for real and read from `emitted.v1`. Blind
spots, each with its instrument: shapes none of the seven carries (swig,
msgfmt, gir, nasm): unit tests plus real-edge runs; a newly forwarded
variable (drivers run under `env -i`): `local/gates/forwarded-env-price.sh`;
the implicit-input blanket (every shape runs with it off, and no fixture
is a CMake configure): `local/gates/bookkeeping-blanket-price.sh BASE_REV`;
a tool the host resolves outside the store (`which pkg-config` =
`/usr/bin`) reads FREE though inside a build it re-keys every task; a
sandbox-gated effect: `local/gates/emission-price-b.sh [BASE_REV]`
(recursive-nix, both sides at one build path); a task-binary move reads as
GLOBAL RE-KEY unknobbed: price under the knob with
`local/gates/emission-price-knob.sh [BASE_REV]` (base defaults to the
consumer's pin; the published copy requires it; unknobbed control and an ABI change
must move, then the subject decides).

Price against the CURRENT tree's base, never a remembered HEAD, never
through Saxum. `git add` new files first (untracked files are invisible to
the eval and break every `example-*` attribute). Never run a pricer or the
corpus beside other nix work. The implicit-input blanket is gated
`!is_gcc_task`, so a change confined to it never moves a compile. Never put
an unpriced cost clause in a commit body.

**What a pin bump re-keys in the consumer is read from the CONSUMER.** A
package derivation re-derives on a bump only if it names a fork store path,
as hook content or as an input. The consumer's hooks (`nnCcHook`,
`nixNinjaHook`) export the stable mounts `/nn-driver` and `/nn-task`
(driver support since `779a742`) and `withNixNinjaAttrs` adds only the nix
package, so a bump moves the daemon mapping (both halves) and any task
derivation the knob does not protect. Check before pricing a bump: the
DECIDING reading is one hook-carrying package's `drvPath` unchanged under
`--override-input nix-ninja <rev>`; a move means a carrier is back and every
cc-route package re-derives. A search for `${nixNinja}` or
`${nixNinjaTask}` under `~/Projects/saxum/site` only screens: a carrier
added through another wrapper passes it. The toolchain half of the stable hook (`nnWireToolchain`) is
WITHDRAWN by measurement (5 to 1594 refusals); do not re-propose it.
Dynamic task derivations key on the DRIVER; plain
ones on the task binary and EMITTED BYTES, so an emission-free driver bump
costs a re-derivation whose expensive half substitutes (0.11% dynamic, by
BUILDER, not name). `nix derivation show` on these needs
`dynamic-derivations`, `ca-derivations` and `recursive-nix` TOGETHER
(missing one exits 1 printing only the refusal).

**Derivation JSON** traps are in the detail file. One costs a wrong price
every time: the task `drvPath` does not move for ANY edit to
`crates/nix-ninja`: it prices the fileset, blind to the driver.
Deps are `entry["inputs"]["drvs"]`; a `ninja-build` name is generic.

**The stable-builder knob.** Both binaries sit in every task derivation as
`builder` and in `drv.inputs` though outputs do not change when they move
(early cutoff works ABOVE an unchanged output; the cost is at the LEAVES).
`NIX_NINJA_TASK_BUILDER`/`NIX_NINJA_DRIVER_BUILDER` take builder paths from
the environment, drop the binaries from the inputs and key on
`NIX_NINJA_TASK_ABI`, mapped by daemon `sandbox-paths`
(`local/pending/stable-task-builder-proposal.md`). Rules:
- UNSET, every emitted derivation is byte for byte unchanged. The ABI
  reaches emission only with a stable builder (`emitted_abi` over
  `abi_in_key`); a non-absolute path is REFUSED; a path without the ABI is
  refused at `builder_path`. The driver prints `task keys name builder`
  once per process on stderr, nothing when unset. The ABI VALUE is the
  consumer hook's (`task_abi()` reads the environment).
- The entries live in `/etc/nix/nix.conf`, verified AGAINST THE DAEMON; the
  rpc client does not forward `--option extra-sandbox-paths` and a client
  option cannot substitute; without a daemon entry every task fails loudly.
- THE MAPPING TRACKS THE PIN, not HEAD: it moves in the SAME change as a
  pin bump and at no other time. A stale mapping fails SILENTLY while the
  old path is resident; BOTH halves move (driver every driver commit, task
  any fileset change). A change altering what a task WRITES moves the ABI
  and pays once; a fix to a previously FAILING task moves nothing.
- THE KNOB PROTECTS ONLY DERIVATIONS CREATED AFTER IT: one carrying
  `builder: /nn-task/bin/nix-ninja-task` and no task path in `srcs` is
  protected; an older one re-keys on a task-binary move. Read the failing
  drv's `builder` and `srcs` before calling a move free; store-path
  `builder` with the ABI unset means the mapping is inert.
- The dynamic class is covered transitively (`example-dynamic-deps`). Local
  mode (A, B, the consumer's route) never builds a dynamic derivation
  (gated on `config.is_output_derivation`); it re-adds the PLAIN one via
  `update_derivation_with_discoveries`. Only `sandbox_adddrv_calls` says a
  dynamic derivation was created (`example-arm-census.sh --build`).

**Reading the mapping: FROM THE PIN, NEVER FROM THIS FILE.** The pin is
`.nodes["nix-ninja"].locked.rev` in the consumer's `flake.lock`. Read
binaries by revision, tracked files only:

    nix eval "git+file:///home/james/Projects/nix-ninja?rev=<full-rev>#packages.x86_64-linux.<attr>.outPath"

NEVER from `builtins.getFlake (toString ./.)` or any path-based eval
(including paths REPORTED to the consumer): the driver's `src` is a GLOB
that sweeps in untracked cargo artifacts, giving a driver hash Saxum never
builds. `local/gates/stable-builder-mapping-read.sh` reads the
pin, evaluates its pair by revision and ends `CURRENT` (0), `STALE
task:`/`STALE driver:` (1) or `NO ANSWER` (2); safe during a round but
blind to time: re-read before acting. `nix config show` prints the FILES,
not the daemon's loaded config. A daemon restart is proved by the socket
owner/mtime (`/nix/var/nix/daemon-socket/socket`), the s6-supervise
MASTER's start time following the conf's mtime, or the `--daemon` hash
probe (a BUILD with a nonce, so in a gap); never by `ps` on a pid or
children existing. Mapped targets are read at daemon
start: collecting one makes EVERY sandbox setup fail (`getting attributes
of path ...: No such file or directory`) until repointed AND restarted, so
both mapped targets stay rooted (`~/.cache/nix-ninja-mapping-roots/`);
rooted, a collect is safe. A stub line
(any resident pair) is safe to build under, not correct long-term (gate
reads `STALE`); replacing it is a conf edit plus restart between rounds.
Dated readings go in `local/pending/next-rekey-batch.md`.

**The pin floor.** `local/gates/pin-floor.sh` answers `SAFE` (0), `BAD PIN`
(1: in the recorded-bad window, an ancestor of the floor, or DIVERGENT) or
`NO ANSWER` (2); seconds, safe during a round. It reads git ANCESTRY, so it
`NO ANSWER`s outright in a shallow clone rather than reading the truncation
as divergence (measured 2026-11-16: a 409-of-1082-commit clone reported the
live pin `BAD PIN ... not on this line at all` where the full tree reads
`SAFE`; the same shape made `gates/changelog-citations.sh` PASS over 61
citations it could not see). A question that needs history must check it has
one. Run it before any pin
question and beside a boundary. `34038d2` and `e93c9da` MUST NOT BE PINNED
(junk-tree `-B` reader; ungated in `e93c9da`); the consumer takes `425778a`
or later. The consumer's `scripts/test_upstream_status.py`
`_REV_HISTORICAL` is the complementary hand list; both run. A new
MUST-NOT-PIN revision goes here, in that gate, and in the consumer's table
in the SAME change. A global re-key was taken at pin `b00dfaf`
(2026-09-29). What the next bump costs is the ledger's latest price
against the pin, never this file: a derivation rename re-keys every task
even under the knob. Never assume the fileset axis is quiet: read the task
`drvPath`.

**Re-key cost never holds work in this tree** (James, 2026-12-16): Saxum
conforms to nix-ninja's progress. Price every change and record the price;
the consumer pays it once, at a bump boundary of its choosing (re-keys
reaching a running round one at a time have lost days). Build leftovers are DISPOSABLE and the disk has a budget:
at every boundary measure the store, its database and any binary cache in
ON-DISK bytes (`du -x`; a NAR sum counts every hard-linked file once per
path and overstated the store by 1.7 TiB) and collect. Nix's whole-store
collector walks a dead component whole before deleting any of it, and
`keep-outputs = true` fuses the per-TU graph into one component: 22 GB of
RSS and zero deletions (`local/incidents/2026-12-08-store-bloat.md`). Never
start a build without stating its cost and that it has started; never build
without first establishing you are ready. THE WORK LANDS ON `main`; no
batch branch. Record every price, both before landing, in
`local/pending/next-rekey-batch.md` (append-only).

**Gate inputs.** A hard-coded store path in a gate is a NO ANSWER waiting
for the next GC: resolve by revision or attribute, or build the subject.
Sole exception: `round-intercept-sweep.sh`'s NOT DERIVABLE literal
`-rustc-1.98.1.drv` (a retained round's leaf log), acceptable ONLY with a
loud `NO ANSWER ... (collected?)`, exit 2. The corpus's latest result is in
the ledger.

## How Saxum consumes this

By revision from GitHub (`github:jdmanring/nix-ninja/<rev>`), never `path:`:
commit, push to `origin`, bump the rev in Saxum's flake. Unpushed work does
not exist to the consumer.

THE PIN PROTOCOL (2026-10-03, written while every driver bump re-keyed
the cc route; what a bump costs now is read as above): (a) the consumer bumps only at a CAMPAIGN BOUNDARY, never
mid-build, except for a fix to a failure inside the running build; (b)
before any hours-long build it asks for the complete in-flight list
(`git log <pin>..origin/main`, `git status` of both trees, the queue in
`local/pending/next-rekey-batch.md`); everything ready rides one bump; (c)
between boundaries this tree pushes freely; (d) a mid-build fix arrives
with the failing drv and its price (emission vs the pin, task `drvPath`)
before it lands; (e) a failure sent here carries the failing task's drv and
leaf log, never a round summary line; (f) the mapping moves at the SAME
boundary, and the daemon restarts only when it serves nothing
(`nix store ping` answers, no `nixbld` processes, no orphaned `nix-daemon`
with PPID 1): a mid-build restart orphans workers and `nix-daemon-srv`'s
run script then refuses every NEW client until that build ends; (g) a fix
for a refused package goes back only after the consumer's
`scripts/preflight-sweep.sh <kept-tree> <driver-dir> <outdir>` drives every
edge class of its configured tree (outer and every nested ninja graph)
with zero refusals and zero `; skipped` lines, counts in the message, plus
a control aimed at each class that actually failed; one passing edge is
not readiness; a class is called apparatus only after a control run with
the round's own environment (the outer edge's `cmake -E env`) still fails,
never by inspection; `refuse-unswept.py` refuses a relaunch without a
clean sweep for the mapped driver. Never argue for a pin bump against the
no-global-rebuild order; report facts. Brief peers proactively; flag state
changes at once.

Consumer shims in `~/Projects/saxum/scripts`: `nn-cc-shim.sh` (cc drop-in,
one-edge build.ninja per TU; each `passthrough` call in it names a case it
hands to the real compiler, an absolute `-o` among them) and `nn-ninja-shim.sh`
(real ninja for `-t` and `-n`; `NIX_NINJA_MATERIALIZE_ALL=1` on `test`,
`install` and plain branches; its `ctest`/`meson test` branches drop the
hook's flag variables, an open consumer-side class). Moving the shims here
is James's call; a shim is hook content, so a comment in it re-keys that
route. `nn-cc: drop-in active` is the HOOK's banner and proves no
interception: read `nn-cc: N intercepted, M passed through` or count
`$NIX_BUILD_TOP/.nn-cc/*.ninja`.

`nnOptOut` (`site/base/default.nix`): an opt-out needs a named defect and a
route to removing it, never a fix. `ccPreferred` (reroutes): each entry
carries a `DEFER` naming the driver defect; count it from the file every
time; one `git merge-base --is-ancestor` per entry says whether its fix is
in the pin; a fired trigger still earns one build on B before removal.
Driver defects are fixed HERE: never propose a reroute as a fix (it gives
up resumability). A rerouted package is MASKED: a green round over it, or
a fix for what it hits on its NEW route, says nothing about the defect
that rerouted it; whether an entry's defect still stands is read from its
status row and one build on B, never from this file. `withNixNinjaAttrs` appends the nix package (`nixPkg`) to
every routed package (cc branch: `pkgs-gaming.nix`), so a failing nix
build kills every routed package and surfaces under an unrelated name:
read a nix-shaped failure first. The nix
boost-URL patch wiring and the consumer resumability gate's reading traps
are in the detail file (consumer-side references).

## Three build configurations

    A  local mode outside any derivation            most historical drives
    B  local mode inside ordinary recursive-nix     THE CONSUMER'S ROUTE
       daemon Recursive: builds allowed, SubmitOutput refused
    C  DRV mode inside builder-rpc-v0               the legacyPackages examples
       daemon RecursiveSubmitted: SubmitOutput allowed, no builds

Per-derivation flag (`requiredSystemFeatures`), so B and C are exclusive.
ninja `dyndep` realises a file before scheduling, so Fortran and C++20
modules FAIL under C (`Operation 46 not allowed`) and WORK under B. A
verification is a claim about its configuration: say which letter or do not
write it down. When a package fails, build its shape on both. An A
reduction cannot reach a mirror-only class (A relativizes paths), so an
A-only verification of a B-witnessed class is about the wrong
configuration. Driving a package on A: `local/second-run.sh`;
`generator-edge-execution-b.sh` with `NN_PROBE_FULL=1` builds any package
on B without a pin bump.

## Architecture

- `crates/nix-ninja`, the DRIVER: parses build.ninja via `vendor-n2`;
  `task.rs` turns every edge into a derivation (the emission test is about
  this file). `NIX_NINJA_DRV` selects submit-to-daemon or symlink into the
  build dir (`local.rs`). `dyndep.rs`; `resolve_cache.rs` (memo;
  `persistence_enabled` is `!in_nix_build`). Both binaries resolve off PATH
  only where their store path is keyed (`Tools::new`, `779a742`); with the
  builder knobs set nothing looks on PATH. Read any package shelling out to
  either by BARE NAME before dropping the inputs.
- `nix-ninja -t dynamic-task` (`subtool/dynamic_task.rs`): builder of
  dynamic task derivations; discovers (`discover_dynamic_dependencies`,
  `scan_seeds`) and resubmits. A `deps = gcc` edge in local mode discovers
  here too with `built_paths` (REALISED), not `virtual_paths`.
  `discover_c_includes` has three callers (static, dynamic, moc:
  `task.rs` twice, `subtool/dynamic_task.rs` once).
- `crates/nix-ninja-task`: builder of every task; materializes inputs
  (`derived_file.rs`, `create_symlinks`), runs, patches rpaths
  (`patchelf.rs`, `assemble_rpath`). `crates/deps-infer`: include scanner
  (`retrieve_c_includes_checked`, `canonicalize_cached`), outside the
  task fileset since the trim; a
  header reached through a link is declared canonical AND as spelled
  (`resolve_includes`), store spellings excepted; a compile is then given the
  links to directories themselves and the files below once (`keep_dir_links`).
  `crates/nix-builder-rpc-client`: `builder-rpc-v0`.
- `modules/flake/pkgs/mkMesonPackage`, `mkCMakePackage` set
  `NIX_NINJA_DRV=true` and `builder-rpc-v0`, and hand CMake
  `ninja-dispatch.nix` (meson through `NINJA`): every build the
  builders' phases send it is configure-time (any try_compile) and runs
  under real ninja; `--version` and `-t` (meson's own calls among them)
  go to nix-ninja. A nested nix-ninja under
  `NIX_NINJA_DRV` submits the outer output; the build phase runs
  nix-ninja by name. Every
  `legacyPackages` example is built with them; the consumer's own route is
  not (its only caller is a measurement harness,
  `scripts/rung2-meson.sh`), so an edit to them moves the examples and
  no consumer package. `packages` holds the
  `mkRecursivePackage` examples (B), `legacyPackages` the DRV-mode ones (C);
  spell them in full (`.#legacyPackages.x86_64-linux.example-dynamic-deps`)
  and count them from the `attrNames` of both sets, never from this file or
  the directory listing.

Mechanisms, cited by symbol because line numbers rot. Each bullet is the
binding rule; the long form is the detail file's mechanism notes.
- **Emitted PATH**: every entry gated, every entry an emission change
  (`make` for an LTO link, `gcc-ar`/`gcc-nm`/`gcc-ranlib` when named,
  `SCRIPT_TOOLS`, per-edge `script_bare_programs`, the compiler wrapper
  only where `task_needs_cc`). A "needs cc" fix belongs in `task_needs_cc`;
  `cc_lookup_is_implied` decides only whether an ABSENT compiler is REFUSED
  (`require_cc`). Never widen `SCRIPT_TOOLS` (every task; its `DEFER`
  trigger is a round failure naming a missing tool); never make
  `names_only_absolute_toolchain` true when nothing is named (drops `cc`
  from `dtrace`'s PATH). A refused edge emits NO derivation: read its
  `refused command:` line, never a sibling. `command_program` steps over
  assignments, `:`, `&&`, a `cd` pair and `env`. A bare-name tool an input
  ships is found by asking the inputs (`input_shipping`), never by
  store-name matching.
- **Implicit-input blanket**: `build_dir_inputs` (from `read_build_dir`)
  swept into every task gated `!is_gcc_task && len <=
  NIX_NINJA_IMPLICIT_INPUTS_LIMIT`; the walk skips produced nodes, state
  files (`build_dir_disposition`) and declared depfiles.
- **Compile vs link**: `is_compile_task` = `deps == gcc` plus
  `object_shaped_outputs`; discovery gates on `-c` on the command line,
  never output name; a `-c` directly after a shell is rejected (`f381c92`).
  An allowlist is safe gating what a build carries, unsafe gating what
  correctness needs. A depfile is adopted on the command's generation flag,
  not `deps = gcc` (`a7a5f4a`).
- **Generated files** hit resolve (`virtual_paths`), scan and upload;
  fixing one leaves the next fatal.
- **Produced grds** are realised before their consumer resolves members
  (`produced_grds`, `local::build_derived_files`, ONE AT A TIME; a failure
  bails naming `df.build_path`). Members are read from the REALISED COPY
  against the grd's TREE place (`grd_references_at`), never the store
  copy's directory; an unregistered produced grd DEFERS through the qrc
  machinery; an absolute value or a climb past the grd's directory is
  dropped, never joined.
- **Environment**: `forwarded_to_tasks` is an allowlist of four
  predicates, and their members are read from them, not listed here:
  `forwarded_to_every_task` (exact names and wrapper prefixes, never
  `NIX_*` at large: `NIX_NINJA_*` knobs reach no task; a name added here
  re-keys every task of every build that sets it, as `SOURCE_DATE_EPOCH`
  did), `link_scoped` (a task that links), `cc_scoped` (a task carrying
  the compiler wrapper) and `command_scoped` (one tool's key, reaching a
  task whose COMMAND names the consumer or whose INPUTS carry it by file
  name); a lone compile (`is_lone_cc_compile`) gets nothing in
  `unread_by_a_compile`; values go through `outer_rewrite_map`, whose store
  paths become inputs. Forwarding everything bakes `$out` into every key. A task runs no
  stdenv setup hooks. The self-rpath pair in `NIX_LDFLAGS` is a name-keyed
  placeholder (`outer_output_names`).
- **Readers** for undeclared reads (a file the COMMAND reads that no edge
  declares). If real ninja succeeds (it reads the shared filesystem; the
  sandbox only DECLARED inputs) the fix is in the DRIVER whatever the CMake
  rule's `DEPENDS` says. A reader that reads a file must also declare it
  (`-P` script). They sit beside `cmake_script_referenced_paths`
  (`swig_invocation`, `msgfmt_invocation`, `flatc_invocation` the closure
  walker: includer's own dir BEFORE the `-I` roots, seen set keyed
  LEXICALLY). No name, binding shape or call site finds every reader,
  and no search reliably finds the gate for one: read `new_task`'s callees in the
  semantic index, plus `start`, `build_task_derivation` and
  `add_produced_qrc_members`, and a reader with no arm in
  `reader-wiring-drv-repro.sh` is ungated until a gate is shown to drive
  it. A reader's RULES are held to the real tool by
  `reader-tool-conformance.sh` (strace against `-t drv`): a new rule gets a
  case there before its unit test, and an entry in
  `parser_robustness_tests.rs`. Source text is read with `read_text`,
  never `read_to_string` (one Latin-1 byte hid every include). Readers rebase with a
  LEADING `cd` only and resolve against the directory the command RUNS in.
  A trigger handles every real flag spelling (a stripped flag can be
  empty: protoc's `-I .`) and parses to the delimiter; count the real
  population before writing the fixture, which uses the argv shape
  production passes.
- **Undeclared OUTPUTS**: ask `install_sources.rs` before writing a reader.
  A file CMake's install scripts name, undeclared and not left by configure,
  is given to the ONE command naming it (`note_installed_outputs`) and is
  REQUIRED of it. Only an edge with a command declares: CMake writes a phony
  at `<dir>/<target>`. A directory several steps fill is placed from all of
  them (`with_sibling_trees`).
- **Reader WIRING, three steps; step two is the trap.** (1) a RELATIVE
  candidate is rebased by `rebase_post_cd`; (2) an ABSOLUTE one is dropped
  by `p.starts_with(store_dir)` and `!same_project_tree(build_dir, p)`;
  (3) later readers adopt earlier pushes. EMIT RELATIVE SPELLINGS
  (`include_dirs_as_given`) or the input drops in silence (nasm excepted:
  it emits absolute in-tree paths). A store-path datadir needs the
  `inputSrcs` route. Drop a climb to a STORE dir before it forms
  (`macro_arm_include_dirs`), or the task deepens out of its tree.
- **Deferral candidates** (`find_unresolved_miss`, `preprocessor_confirmed`):
  a failed confirming run CONFIRMS NOTHING and keeps its candidates
  (`-M -MG` exits 1 exactly when the header is absent). A kept candidate
  costs one resolve, logs `deferral on ... added nothing`, cannot loop
  (`suppress_defer`); a deferral refuses to emit, so nothing re-keys.
- **Liveness lines**: the pre-resolve watchdog (`resolve_watch`,
  `ResolveWatch`, `RESOLVE_SECTION`; a step thread with no step looks, `resolve_tick`) is the
  only heartbeat printing while a resolve still runs
  (`nix-ninja: resolve still running for <edge> ...`, once past
  `RESOLVE_STALL_MS`, naming the section); `Runner::wait` prints
  `nix-ninja: still waiting on N edge(s) ...` every 300 s and fails loudly
  naming missing edges if every sender dies; `JobPermits` announces
  `nix-ninja: waiting for job permits (...)` after 30 s.
- **What the include walk keeps** for the process (`c_include_parser.rs`):
  a record of each path it reached (`Reached`, leaked, so passes compare its
  number or its address) and what each file's directives resolve to, by its
  list of include dirs (`RESOLVED`). An answer is given again only for the same
  text (`Resolved::holds`) and the same files of the build under its names
  (`made`). A path outside the store is asked about once in a discovery
  (`OneLook`), and once in a period only where no step's writing can reach it
  (`standing_for`). A new question about a header goes through these or a memo
  keyed as fully.
- **A run of one step** (the compiler route; `all_stands`, `is_one_step`):
  the build directory stands too, since the driver writes there only after its
  last question, and one malloc heap serves both threads. The drivers of a
  build share three files in `$NIX_BUILD_TOP`: upload stamps
  (`.nix-ninja-nar-stamps.v1`), where PATH has its tools
  (`.nix-ninja-path-*.v1`, `found_on_path.rs`) and what a header's scan found
  (`.nix-ninja-scans-*.v1`, `kept_scans.rs`). Each ADDS its lines in one
  write, the last line for a file counts, and an entry is believed only while
  the file has its size and time; the stamps are replaced whole only once more
  of them is outdated than not. Measure this route with
  `local/tools/qemu-host/one-compile.sh`, and inside a build with
  `one-compile-b` beside it.
- **A held-back upload**: the client works out a file's store path and sends
  the file only when a request names the path (`hold_back`, `send_held_back`).
  Whatever gives the daemon a store path by another way (text with no
  references, a saved answer) has to send what it names first.
- **Macro arms** (`macro_arm_headers`): keep an arm only if it resolves to
  a REGULAR FILE through the command's own include dirs; a single quoted
  arm skipped, a single angle arm carried. `include_dirs_named` is for dirs
  a task CREATES, not RESOLVES.
- **Which header gcc reads** is asked of gcc, not reasoned:
  `local/tools/fuzz/compile-inputs.py OLD NEW TASK CASES SEED` makes random
  trees of links, climbs and mixed include flags, and holds each step to what
  `gcc -M` opens and to the text gcc makes where only the step's inputs are.
  Run it after any change to the include walk, its memos or the shared files.
- **Aliases**: co-outputs expand at resolution (`co_outputs`); a symlink
  output naming a sibling is placed as LINK TEXT
  (`copy_outputs_to_placeholders`, `create_symlinks`); a dangling link in a
  store output is DESIGNED (`alias_link_target`); a link to a store path the
  task lacks keeps its text, and placement restores an outer path in it.
  `soname_links` ride only a library reached TRANSITIVELY.
- **RPATH**: the build-tree rewrite (`assemble_rpath`) preserves every
  entry, empty and `$ORIGIN` included, because CMake's install looks for
  them; the post-install rewrite of delivered files
  (`fix_installed_rpaths`) puts the installation's `$ORIGIN` entries first.
- **Uploads** are named after the file itself, where its path leads, without
  a store object's hash (`opaque_upload_name`): the memo is by real path, so a
  name from the path asked about depended on which was asked first; rewritten uploads are
  temp copies (`upload_temp_done`). Caps (`DIR_UPLOAD_CAP`, `DATA_DIR_CAP`,
  `PYTHON_DEP_DIR_CAP`, `CLOSURE_DIR_CAP`) REFUSE when exceeded, never skip;
  `dir_exceeds_files` passes over an oversized dir only where it is not
  read and only when it would refuse.
- **Output names** (`normalize_output`, `fold_long_output_name`) are a
  LOSSY LABEL; the collision guard is at `drv.outputs.insert`. The daemon's
  realisation refusal is not a name problem nor a driver defect (detail
  file); do not re-propose an injective name or a client in-flight guard.
- **Scope**: `evaluate_and_read_file` fallback chain; `include` leak-back
  is a known gap.
- **Build-dir walk** (`read_build_dir`, `build_dir_disposition`) asks the
  PATH, not the entry; feeds `NIX_NINJA_ALIASES` and `NIX_NINJA_MAKE_DIRS`.
  `local.rs` places products as symlinks, then `refresh_placed_mtimes`
  makes fresh-mtime copies (aliases stay links; depfiles are COPIES); a
  placed link pulls in its target (`link_targets_to_place`). Encoded lists
  ride `passAsFile`, named in its value only where carried (an
  unconditional name re-keys every task).
- **Placeholders**: restore happens at PLACEMENT (`symlink_derived_files`)
  or the outer-stage copy, never in the task; audit residue only where a
  path is FINAL. `residue_in` scans `RESIDUE_WINDOW` (8 chars),
  inflating `SHF_COMPRESSED` sections; placement refuses residue after the
  whole-path swap (a piece repair was withdrawn). In local mode a compile's
  object is asked first, once it is built (`carries_split_placeholder`), and
  one in pieces is compiled again on the raw arm (`Task::raw_outer`). Scan by
  hand with the same window on stand-in and control; the `out` stand-in is
  `hjbdq8s5j5dkn2a110sy8zlhfcs4lxsx`.
- **Outer-output staging**: `-I$out/...` and outputs inside the outer
  output are staged under `.nn-outer` (`outer_stage_outputs`) and copied
  out via `copy_restoring`; `new_task`, `normalized_task_outputs` and
  `add_derived_file` must agree. Refused on the output-derivation path.
- **Edit-in-place**: an input also declared as an output is COPIED writable
  (`copy_tree`; file: `mode() | 0o200`, never `set_readonly(false)`).
  ExternalProject trees ride their stamp edges
  (`external_project_extract_dirs`, `external_project_step`; the `-B` dir,
  every `cmake --build` dir via `external_project_build_dir`, the install
  dir from the mkdirs script and `<name>-cfgcmd.txt`). A tree is replaced
  only by a task that STARTED from it (`consumed_trees`,
  `tree_heads_after`); every other writer's tree at the path stays, and a
  reader takes exactly the trees of the writers it depends on
  (`reached_tree_inputs`, counted as `tree_sibling_readers`) plus the
  configure-time files under them (`files_left_in_trees`). The `-B` and
  `--build` readers are gated at the CALL to cmake step edges.
- **Placement: link or COPY.** `copy_not_link` is the one list (`.py`,
  `.mjs`, `.js`, `.cjs`, `node_modules`, `header_like`,
  `origin_relative_executable`, a `cmake -P` `ARCHIVE_CREATE` input);
  aliases are asked BEFORE it; hard links are EXDEV. Add a member only on
  finding a consumer that resolves its own or a sibling's location (or
  needs a regular file); never answer with `LD_LIBRARY_PATH` or a wider
  PATH. A command that reopens a link by its RESOLVED name (the xkb
  generators) needs every input as a copy: its reader sets `copy_inputs`
  and the driver emits `NIX_NINJA_COPY_INPUTS`; the task binary matches
  no command line, so a new such tool is a driver change only.
- **Build-dir deepening** (`main.rs`, `escapes`): the task deepens until
  every climb stays under `/build`; a host path or store dir is dropped on
  the INPUT side, or every real input resolves one name too deep.
- **Response files**: `@rsp` positions count from the argv END
  (`respell_rsp_args`). **`-v`** writes task output to stdout via an extra
  declared output (CMake's ABI detection parses it). A failed step has no
  outputs: where Nix's quote is short, `failed_output.rs` runs the command
  once more for its transcript, with an exit trap in the prelude.
- **Ninja state** (`ninja_state`): edges with ALL outputs placed are
  recorded (`.ninja_log` v7, `.ninja_deps` v4), stamped with the run START
  (`mark_start`); errors read DIRTY, never clean.
- **Later passes** (`configure_state`; B): a pass after the first rewinds
  earlier placements (`Rewind`, `placed.v1`) and REUSES each recorded
  derivation (`emitted.v1`), deriving unrecorded edges, those whose
  inputs changed (`inputs_changed`), and consumers of replaced outputs
  (`replaced_outputs`). A reused edge is not prepared where the record says
  what it left beside its declared outputs (`left.v1`, `Left`); the first edge
  that has to be derived prepares all of them first (`prepare_skipped`), since
  preparing teaches the runner about files the graph does not declare. An edge
  that edits a tree in place has no such record. Every later-pass exit prints
  `nix-ninja: later-pass reused R task(s), derived M fresh, F fallback, S
  stale: ...; re-derived N: ...`, counting recorded edges derived AGAIN (in neither R
  nor M). The tripwire stops on F>0 or S>0. A corrupt or other-configure
  record, or another invocation (`-v`, builder knobs), is a hard error; a
  record differing ONLY in `driver=` reuses NOTHING (`driver_moved`);
  configure's and the invocation's records with no task record are a first
  pass killed before its exit, and the next pass runs as the first
  (`begin_pass`); configure's record without the invocation's (the
  output-derivation route) still stops. Gate `install-pass-reuse-repro.sh`;
  open gaps in the queue (2026-10-18 14:40).
- **When a step is built** (local mode): in its own thread, under its permit
  (`realise_at_task`), so placement asks for nothing. A link weighs its
  linked bytes (`linked_bytes`, `LINKED_BYTES_PER_WEIGHT`); an LTO link or
  one with an unbuilt input takes the whole budget and runs alone. One
  connection per job, up to one per GiB available (`connection_ceiling`).
  `name_built_inputs` writes each built input as its store path: the
  derivation Nix's own resolution writes, so nothing re-keys, and
  `nix derivation show` on a step names no producing step. Gate
  `realise-at-task-repro.sh` (arm `same` proves the identity).
  A failed step surfaces in `Scheduler::run`, which counts it (`Built`);
  under keep-going the CLI places what was built and then fails
  (`failed_tasks`). A builder that prints nothing is not a stalled daemon:
  between its start and stop frames silence counts only after 11,100 s
  (`follow_frames` on a host; in a build `idle_ladder`, which waits that long
  whatever the frames say).
- **A deferral's "added nothing" is not waste to remove**: it also turns the
  producer index off for the edge, so the second search of the same resolve
  (the one over realised inputs) does not defer. Two attempts to skip it made
  nss slower (`local/audits/2026-12-22-speed-ranked.md`).
- **Daemon exchanges** are bounded (`bounded`; `BuilderRpcClient::pool` is
  a `BoundedPool`, deadline-only acquire). The host route (`in_drv` false,
  or `NIX_NINJA_RPC_HOST_ROUTE=1`) uses `new_reaped` (`reaped`/`recycled`
  in `nix-ninja-stats`); a retired worker drops its temp roots, so never
  collect beside a host-route drive.

## Failure classes

The status table (every class, fix commits, gate, measurements) is
`local/claude-md-status-table.md`; read the row before reopening,
re-diagnosing or "fixing" a class (log line to row: the detail file's error
signatures). Every entry has a gate arm or a named reason it cannot.
"Verified" names a configuration; "free" means driver only, task `drvPath`
unmoved, every priced shape identical; "B full" is
`generator-edge-execution-b.sh` full mode. A "fixed" row covers the half its
gate MODELS until a package says otherwise; ancestry says whether a fix is
in the pin, never whether the package builds.

Reading rules: a passing reduction is evidence about the reduction; built
means thousands of log lines, substituted a handful; a round's failure
count counts PACKAGE derivations (a task drv carries no package name); a
failing `try_compile` probe is its answer. Some classes are unreachable on
the compiler route (links are never narrowed; nss reaches both). A route
with no working example has no gate. `Cannot build '<pkg>'` over
`N dependencies failed` is not a leaf: count leaves, read the
`Last N log lines` block, read each leaf's own drv before disposing of it.
`builder` in `nix derivation show` names the layer (`nix-ninja-task` =
task; bash/stdenv = the package's own phase).

## Gates

`local/gates/emission-price.sh` is a PRICER: run it before landing any
driver edit and before any pin bump. `local/gates/run-all.sh` is THE corpus
a pin bump must satisfy: builds both binaries once, runs A arms then B arms
inside recursive-nix, one tally; never run A alone and read it as the
tree's state. Arm zero `cargo test --workspace` in the pinned dev shell, as
CI runs it, re-run single-threaded on the poisoned-lock signature; a host
cargo can lay test binaries out differently, and n2's e2e harness finds `n2`
by that layout (`n2_binary`); arm one `local/gates/registered.sh` (a gate's
verdict text and its registration change together); then the runner's own
`--self-test` (both scorers, the arm count, the guard and the verdict
against literal stub outcomes, seconds, no nix). NO ANSWER is scored apart
from FAIL and exits non-zero in both configurations; a skip does not. A
runner must not re-decide a gate's precondition. A
discovery-mechanism gate switches off every other route
(`NIX_NINJA_IMPLICIT_INPUTS_LIMIT=0`). Both scorers read the exit status
before the verdict text, so a gate that prints its PASS line and then fails
scores FAIL; the text still has to match when the gate succeeded. Gates must
therefore also exit non-zero on failure; the B half FAILS a non-executable
arm. An arm whose control does not FAIL on the defect is excluded, not
registered (`mesa-macro-include-ccshim-repro.sh`); so is a RED-BY-DESIGN
gate.

In run-all: `stable-task-builder-repro.sh`, `logging-contract-repro.sh`,
`shim-intercept-count-repro.sh`, `round-intercept-sweep.sh --self-test`,
`shim-plain-materializes-repro.sh`, `shim-forced-include-repro.sh` (the
last four read the consumer's shims; missing shim = NO ANSWER).
`example-arm-census.sh --build` (in no runner) is the only arm asserting `drv_bytes` non-zero: run it beside a pin
bump. Owed: `gcc-reproducibility-probe.sh` (James's). Run
`second-pass-placement-repro.sh` after any change to placement, the walk or
readers, and the whole corpus after any change that widens what a reader or
`script_bare_programs` carries: a fixture's premise ("the driver cannot see
this name") is voided silently and the arm reads as a regression.
`generator-edge-execution-b.sh` takes `NN_PROBE_PKG=dtc|orc` and
demands `--run`. Indexed only here: `stdout-contract-sweep.sh`,
`ninja-flag-surface.sh` (every ninja option accepted or listed refused),
`relative-include-base-repro.sh` (scipy `_zeros.pyx`). Controls are in the
detail file. After editing this file run `local/gates/claude-md-citations.sh`
(cite symbols, not lines); after editing `docs/ROADMAP.md`, `CHANGELOG.md`
or the status table run `local/gates/roadmap-numbers.sh`. After editing any
published page, or adding a `NIX_NINJA_*` variable, run `gates/doc-paths.sh`. Nothing lands on
`main` unless `local/gates/land-ready.sh VERIFY_DIR AUDIT_REPORT`, run from
the tree that lands, PASSes. The tools for a
series (`round-status.py`, `per-commit.sh`, `mutate-series.sh`,
`compare-outputs.py`, `gate-links.sh`) are in the detail file, "Tools for a
series".

## Commands

    cargo check -p nix-ninja / -p nix-ninja-task        seconds, warm cache
    nix develop --command cargo test --workspace        PINNED cargo, as CI;
                                                        count it, never quote
    cargo test -p nix-ninja --test include_dir_shadow
    cargo clippy --all-targets -- --deny warnings       what the gate applies
    nix develop --command cargo fmt --all               the PINNED rustfmt
    nix flake check                                     clippy, fmt, taplo,
                                                        audit, deny, VM tests
    nix build .#checks.x86_64-linux.nix-ninja-fmt
    local/mutate.sh FILE 'from' 'to' [cargo args]       one mutation, run,
                                                        revert; refuses a
                                                        dirty file
    ./bench/e2e.sh example-dotdot-source-include        stage its record after
    nix build --extra-experimental-features \
      'nix-command flakes dynamic-derivations ca-derivations recursive-nix' \
      .#example-dotdot-source-include

Never bypass `.cargo/config.toml`'s `target-dir`
(`~/.cache/cargo-target/nix-ninja`). Green tests and clippy say nothing
about formatting; a pushed commit is green only once its CI run is read.
Tests live in `crates/nix-ninja` reaching `pub` functions (a test under the
fileset spends every banked compile); fixtures build their own store
objects, never name resident paths; locks over process-global state live
at FILE SCOPE (`CHDIR_LOCK`, `OUT_ENV_LOCK`, `RESOLVE_LOCK`); a control
reads a different source than its subject. Pin the WIRING: mutation-check
that reverting the guard fails a test that runs it; a flag-pair predicate's
negative control carries the pair. Export a predicate rather than writing
it twice; prefer a compiler-enforced type over a source-counting test. No
compatibility wrappers. Commit before mutating.

## Daemon, logging, concurrency

The daemon (`builder-rpc-v0`) needs `dynamic-derivations`,
`ca-derivations`, `recursive-nix` in ITS nix.conf as well as the client's
(the error blames the client). Three nix versions are independent: the
daemon pinned by literal store path in its s6 run script (read the version
FROM THE DAEMON: `nix store info` prints `Version:`, and the supervised
process's command line names the path; never from this file, and never
from `/etc/s6/sv/nix-daemon-srv/run` alone: that SOURCE copy and the
compiled database can disagree with the live
`/run/s6-rc/servicedirs/nix-daemon-srv/run.user`, and the live copy is
rebuilt from the compiled one at boot and at `s6 live install`, so a daemon
swapped only in the live copy reverts silently; GC-rooted; a daemon bump is
a third moving part at a boundary, root edit plus restart), this tree's
nix input (daemon and client in the VM tests; the client where an arm
builds its PATH from the input), the consumer's client (rounds). A gate's
outer `nix build`/`nix eval` lines run the HOST's `nix`, not the input's.
A gate proves one client/daemon pair; say which. Compatibility is only
established empirically; no pair is named here because it rots: the pairs
exercised are dated in `local/pending/next-rekey-batch.md`.

`/tmp` is tmpfs: export `TMPDIR` to disk before a large copy (scratch there
is James's to delete). Never write to `/mnt/storage` (backup drive). Daemon
stderr: `/var/log/nix-daemon/current` (a crash names the worker pid). A
transport error can be a build failure: serialize before blaming the
daemon. A recursive round is one long-lived worker with a thread per inner
connection; parent-log silence is not inactivity; stalls synchronize on
purpose. HTTP 429 from a substituter looks identical by state.
`--keep-failed` misses a recursive build's inner tree; `keep-failed = true`
(set here) opens a daemon segfault in `cleanupBuild`, so a crashed worker
looks like the failure it supervised; crashes also hit an unpriced
evaluation window: read the crash delta around a run. A daemon refusing
connections while burning CPU at PPID 1 is WEDGED (cgroup rmdir loop);
recovery is root and James's
(`local/incidents/2026-10-14-nix-daemon-cgroup-rmdir-loop.md`).

Logging (`logging-contract-repro.sh`): stdout is data (`--version`, `-t
list`, `-t drv` JSON, a `-v` build's task output); all else is stderr
prefixed `nix-ninja:`/`nix-ninja-task:`/`nix-ninja-dynamic-task:`. `FAILED`
is per edge (C), `ABORTED` per invocation (A, B; names the derivation); no
count line exists at zero, so absence of `FAILED` is a count claim. Nothing
per file or task without a gate. Round logs are torn: read the raw line.
`-t drv` on an aborting edge exits 1 with empty stdout: branch on rc.

Concurrency: `concurrent compilers = packages in flight x cores`: `cores`
sets the driver's `-j` (`resolved_jobs`) and each local step is one request
for one derivation, under its permit (`realise_at_task`); `cores` is ALSO
threads per build. Only with `NIX_NINJA_REALISE_AT_TASK=0` do requests carry
many derivations and `max-jobs` multiply. Size through Saxum's
governor, never literals. Realise latency is the daemon's single SQLite
mutex: answer throughput by closure and realise counts per task, never
cores; a `-j` sweep on a busy machine measures the daemon. `build_paths`
realises DERIVED FILES only, never shared store inputs, and its `realised`
memo is per process: a cold per-TU driver sends one first-time realise plus
uncacheable drv and text uploads, so a persisted realise memo is refuted
(queue, 2026-10-16). Read a daemon window as worker CPU DELTA
(`daemon-gap-cpu-probe.sh`, also counts crashes), never load average.
`DaemonStalled` is NO ANSWER, not busyness: crashed workers produce it in
milliseconds
(`local/audits/2026-09-07-daemonstalled-is-a-worker-crash-loop.md`;
`forced-include-source-header-repro.sh` reproduces it). Linux 7.3's
`cgroup_mode` renumbers every figure here.

Stats `file adds N s/M calls (H s on cache hits)`: stamp-cache hits
(`nar_stamp_hit`, ~97%) vs real uploads (the only part a change reaches);
THREAD TIME under `new_opaque_files`; store-add calls must equal the NAR
total (`counter_disagreement`). The cache persists across local drives
(`nar_stamps_to_save`, `seed_nar_stamps`), cold in a sandbox. Realise
minutes are single-path BUILDS of first-time tasks (memo ~96%); releasing
handles or depsets are refuted fixes.

## Counting and evidence rules that cost a day each

- A zero is the instrument until proven otherwise: capture status and
  output, anchor globs, `find | head` is not a sample, a package-prefixed
  grep cannot see a task's log, an optional prefix defeats a `^` anchor, a
  `tail` discards the phase you would count. Never glob `/nix/store`: into
  an exec it overruns ARG_MAX and reads ZERO; the expansion alone stalled a
  live round (77 GB RSS, 2026-10-17). Gates use `store_find` (a streamed
  `find -maxdepth 1`, first hit); say so in every subagent brief.
- Any claim supported by the absence of matching lines is a count; a
  success path that prints nothing needs a counter, not a log grep.
- A `grep -c` for the rejoined form does not verify a backtick repair; use
  `awk '{n=gsub(/`/,"`"); if (n%2) print NR}' FILE` and iterate to zero.
- Verify every fix on one small package on B before it reaches a closure:
  A GATE MODELS THE HALF ITS FIXTURE HAD; the package carries both.
- Read the failing task's own derivation and the LEAF derivation's log
  before naming a class (a `.drv` names its dependencies even when its log
  is `not available`); a class read from the error text has been wrong
  here repeatedly. Re-read a proposed fix against the log that motivated
  it. A `strings` hit proves text exists, not that a path runs. A subagent
  transcript names the requested model, not the resolved one.

## Where things are

| subject | file |
|---|---|
| design | `docs/design.md`, `docs/dynamic-deps.md`, `docs/dynamic-derivations.md`; dyndep/Fortran/modules in the header of `crates/nix-ninja/src/dyndep.rs` |
| history | the three full records above; `local/incidents/`; `local/daemon-wedge.md` |
| n2 patches, ledger | `local/upstream/`, `local/upstream-ledger.py` (run on `main`) |
| fixture-shape sweep; opt-out triage | `local/audits/2026-09-03-fixture-shape-sweep.md`; `local/opt-out-triage.md` |
| inherited issues; conventions; benchmarks | `docs/todo.md`; CONTRIBUTING's Conventions section; `bench/e2e.sh`, `crates/nix-ninja/benches/generate.rs` |
| terms (A/B/C, re-key, knob, reader), every `NIX_NINJA_*` variable | `docs/design.md` (Terms; Environment variables) |
| Saxum's record | `~/Projects/saxum/docs/hand-run-ledger.md`; the recovery ledger moved here as `local/history/nix-ninja-recovery.md` |
| nix daemon patches | `~/Projects/saxum/patches/nix-*.patch`, applied in the order `workstation/nix-multiuser-setup/daemon.nix` lists there; never a copy here. Patches not yet in Saxum, with their measurements: `local/pending/nix-patches/`. The 2.36 stack's record: `local/pending/nix-daemon-stack-4d4c7633ab/` |
