# Inherited issues

The issues that came with the project from upstream, and what became of each.
This is not the list of open work: the plan is [the roadmap](./ROADMAP.md), and
this page only says where each inherited issue stands. Issue numbers are
upstream's. Local mode, DRV mode and the consumer are defined in
[the terms table](design.md#terms).

## Open

- **Derivation caching for local mode.** A driver in local mode derives every
  step again instead of reading a persisted graph. It would take something like n2's
  database or ninja's deps log, and mtime dirtying in the scheduler. Item 6 of
  the roadmap has the first action.
- **Where a campaign's wall clock goes.** Three full distribution builds on
  2026-08-29 showed `dyn`, the driver's time in `handle_derivation_result`, at 82
  percent of the wall clock, growing by 0.084 s a task, with every timer inside
  it at zero. Three `add_drv_to_store` calls were untimed; they now print as
  `plain adddrv`, `sandbox adddrv` and `adddrv`. On the one large build read
  since, those calls were 4.6 percent of `dyn` and include discovery 80 percent,
  so the 0.084 s of the smaller builds is still an elimination and not a
  measurement. Item 6 has the figures.
- **Memory the driver keeps for each task.** In the largest of those builds
  resident memory rose from 118 MiB at 1,000 tasks to 339 MiB at 4,000, which is
  0.074 MiB a task, and it went on rising after uploads and scans had stopped.
  At 30,000 steps that projects to about 2.2 GiB. The holder is not known. Two
  larger ones found since on qtwebengine are fixed and are not this slope: a
  memo of Python imports (`15a67d4`), and the text of every derivation, kept for
  callers that never read it back (`ba02a6a`). The next action is a heap
  profile, not another candidate.
- **#14, aarch64.** The driver stamped `x86_64-linux` into every derivation. The
  value now comes from the host, or from `NIX_NINJA_SYSTEM`. The flake lists
  `aarch64-linux` since `78a34bd`, and CI builds the driver, runs its tests and
  passes every VM test there. No real package has been built on it (item 5).
- **#6, a snix backend.** Not possible with snix as read on 2026-08-29. The
  driver needs three operations of the daemon that
  `crates/nix-builder-rpc-client` wraps: adding a derivation from inside a build
  (`add_drv_to_store`), building derived paths (`build_paths`), and
  `submit_output`, which is `builder-rpc-v0`. snix's daemon crate had path
  queries and NAR uploads, no build operation, and no notion of a derived path.
- **The dynamic task copies the source tree.** `copy_dir_all` in
  `dynamic_task.rs` copies the whole tree for each dynamic task. Only DRV mode
  has dynamic tasks, and no build measured so far had enough of them for it to
  matter. It is to be fixed when that path is next changed.

## Done

- **Patchelf support.** Sources reach a task as links, so a linker records the
  links' directories. The task binary rewrites each output's RPATH to the store
  paths of the libraries it needs (`patchelf.rs`).
- **The lazy n2 branch is gone.** Rewriting `$in` and `$out` to store paths
  failed because generated commands often use neither. Inputs are placed at
  their build paths instead, and outputs are copied out afterwards.
- **#5, phony targets.** `resolve_target_in` follows aliases to files, and
  `link_tree` keeps directories real so that two outputs can share one. Several
  targets on one command line work, taken from upstream's pull request 43.
- **#17, depfiles.** A declared depfile is an output of its step. Local mode
  copies it into the build directory, and a later run reads it in place of the
  scan while it is newer than every source and header it names. It is a copy
  because a link into the store has an mtime of 1, which reads as older than
  everything.
- **#16, configure caching.** `useConfigureCache` on `mkMesonPackage` and
  `mkCMakePackage` configures in a derivation of its own. That derivation sees a
  stub source, in which only build-system files keep their contents, so an edit
  to a source file leaves it cached.

  Item 3 of [the record](history/roadmap-record.md) has the reasoning.
- **Dependencies of generated sources** ([dynamic dependency
  inference](./dynamic-deps.md)).
- **Concurrent store uploads**, in `0.2.0`. On a project of 345 tasks, 34,371 of
  35,435 store adds were answered from the driver's own record, and the 1,064
  real uploads took 25 s cold and 4 s warm.
- **CI**, on GitHub Actions.
- **#4 and #7, benchmarks.** `crates/nix-ninja/benches/generate.rs` times the
  phases that need no daemon, and `bench/e2e.sh` a whole build. The comparison
  with ninja is in [the roadmap](./ROADMAP.md#07-the-comparison).
- **Nix would not build against nixpkgs' boost.** Nix's flake prepended a boost
  patch that nixpkgs already applied, out of order, and the VM checks failed from
  2026-08-29 until the nixpkgs pin moved in October. If it returns, the fix
  belongs in Nix.
