# TODO

The open items below are the inherited issue list and this project's notes
against it. The milestone ladder, the exit criteria and the gates are in
[the roadmap](./ROADMAP.md), which is the plan; this file is the record of the
issues that came with the project.

- [x] Patchelf support
  - Either use patchelf as subprocess or a crate like `object` to look at all
    linked objects, find the ones not in /nix/store and patch them to their
    canonical path.
  - Reason is source is symlinked in by nix-ninja-task so it gets linked
    against symlinks even though the .so files are in /nix/store
  - Unwise to try to detect linking rule and modify inputs at the ninja build
    graph layer.
- [x] Move away from LazyBuild n2 branch
  - Did a bunch of work to make n2 lazy evaluate the graph to allow me to
    modify $in and $out the rule evaluates against. E.g. change $in and $out to
    refer to /nix/store paths.
  - Turned out to be the wrong approach as there are custom targets generated
    by meson that just don't use $in and $out in practice.
  - Only fool proof way is to source symlink in, and copy outputs into
    content-addressed output placeholders after
- [x] Phony target support (upstream #5)
  - Resolution: `resolve_target_in` follows phony aliases transitively to
    concrete outputs; `target_resolution_tests` covers chains, a cycle and
    an edge's other outputs.
  - Materialisation: `derived_file.rs::link_tree` walks a tree file by file,
    keeping directories REAL so a separately declared output can still land
    in them. Three tests added 2026-08-30, verified failing first.
  - Multiple CLI targets: supported, adopted from upstream PR 43.
  - Left undone deliberately, both cosmetic: `DerivedFile` has no `name`
    field, and the symlink logic is a free function rather than a method on
    `DerivedFile`. Neither changes behavior and the issue asks for neither.
- [x] Depfile support (upstream #17) - three parts, exercised end to end
  - [x] If depfile defined, add that as an additional output. Gated on
    `deps = gcc` rather than on `depfile` alone: a declared output the command
    does not produce fails the task, and `depfile` on its own is a path ninja
    would read IF one appeared, not a statement that anything writes it.
  - [x] Install the collected depfiles into the build directory. Built as
    direct materialization rather than a virtual phony target: the driver
    records each accepted depfile output and local mode copies them in after
    the requested targets. They are COPIED, not symlinked - a symlink into the
    store carries mtime 1, which the freshness guard below reads as older than
    every source, so a symlinked depfile disables the read-back entirely.
  - [x] Read the depfile to skip inference when one exists. Guarded on
    freshness against the TU sources AND against every header the depfile
    names, since it is the headers it speaks for: editing a header to add an
    include does not touch the .c file, and checking only the sources lets a
    stale depfile under-declare silently. Fails toward the scan.
  - [x] Exercised end to end 2026-08-30: two local-mode runs of a two-task
    meson project. Run 1 scans (`scan 2/6 parsed`) and collects one depfile;
    run 2 reads it back and scans NOTHING (`scan 0/0 parsed`). Both exit 0 and
    the binary runs.
  - The second run is what found the defect the first could not: the command
    line names the depfile (`-MF ...`), so once the file exists the driver
    resolved the task's own declared output as one of its inputs and
    materialized it read-only over the path the compiler writes. A path an
    edge declares as an output is now never resolved as an input.
- [x] mkMesonPackage do configure caching
  - [x] Separate out configure and build into two derivations, behind an
    opt-in `useConfigureCache`. Opting out leaves the emitted derivation
    byte-identical. Measured caveat: a source edit still re-runs configure,
    because `src` is an input of the configure derivation, so the split as
    described does not cache across the common case. Narrowing the configure
    derivation's source is what would make it pay.
  - [x] Put source into one output path (content-addressed `configureSrc` stub tree)
  - [x] Put build_dir_inputs into one output path
  - [x] The same option for mkCMakePackage. CMake writes absolute paths, so
    the stub tree records the name its source unpacks to and the configure
    derivation unpacks under it; the configure derivation's setup hook is
    made to compute the flags it would in the ninja derivation (prefix,
    install directories, doc name). The read check lists what the
    `RERUN_CMAKE` edge of build.ninja names; a `file(READ)` CMake does not
    track is not in it. Gate: `gates/cmake-configure-cache-reads.sh`.
- [ ] Writing derivation caching for local mode
  - Need to adopt something similar to n2's db or ninja's deps cache
  - Scheduler needs to do mtime dirtying to write derivations
- [x] Dynamic derivation to infer dependencies
  - Support dep_infer for SingleDerivedPathBuilt, i.e. .cc files that were
    generated by another derivation.
- [x] Make `nix store add` async - SHIPPED in 0.2.0, and it was the biggest
  perf bottleneck. Uploads now run concurrently in `new_opaque_files`, a NAR
  streams rather than being materialised, and a stamp map persists across runs.
  Measured on a 345 task project: 35,435 store adds, 34,371 answered by the
  stamp map for under a second between them; 25 s cold against 4 s warm over
  the 1,064 that genuinely upload. This box stayed unchecked for six weeks
  after the work landed, which is what an unchecked box does.
- [x] Add github actions CI
- [x] Add benchmarks for generating derivations
  - `crates/nix-ninja/benches/generate.rs` (upstream #4). Covers the phases
    that run without a daemon; the per-task daemon round trip is not in it.
- [x] Add benchmarks for end-to-end compilation, for perf work upstream
  - `bench/e2e.sh` (upstream #7). Runs one target end to end and records wall
    clock plus the driver's own counters as JSON. Its subjects so far are
    `example-hello` and `example-dynamic-deps`; the NixOS/Nix-scale number is
    expected from a full distribution build rather than a dedicated run here.
- [x] `inputs.nix` cannot build against a nixpkgs carrying both boost/context
  patches
  - `packaging/dependencies.nix` in the `nix` input passes `patches` to
    `pkgs.boost.override`. That argument is PREPENDED to the list nixpkgs
    builds, not substituted for it: `generic.nix:168` reads `patches = patches
    ++ ...`. nixpkgs' two fetched boostorg/context patches survive, one
    position later, and the second's hunk at `fiber_fcontext.hpp:87` no longer
    applies.
  - So the remedy is to pass NO `patches` argument, not to pass the right
    ordered list. nixpkgs already orders them correctly; the override only has
    to stop displacing them.
  - Reaches us at `modules/flake/overlays.nix:96` and `:100`, which build
    `inputs.nix.packages.<sys>.nix`, and at the NixOS test in
    `modules/nixos/tests/nix-build.nix:87`.
  - REPRODUCED HERE 2026-08-29, by `nix flake check`. The six NixOS VM checks
    fail because `boost-1.89.0` fails, and the log is unambiguous: nix's
    patch applies, `cmake-paths-188` applies, then nixpkgs' `0921b9fd` fails
    "Hunk #1 FAILED at 87" in `boost/context/fiber_fcontext.hpp`. This entry
    previously said the mechanism was read and not reproduced; that is no
    longer the weaker claim it was.
  - And the patch nix prepends is REDUNDANT, which is stronger than the
    ordering argument this entry used to make. Its header reads
    `From 5883212311535a0046031d74d1568ae173c1e35b` - the same commit nixpkgs
    already fetches as its second context patch. nixpkgs applies `0921b9fd`
    first because it adds `BOOST_NOINLINE` to the very lines `5883212` then
    rewrites; nix prepending `5883212` breaks that order and adds nothing,
    because nixpkgs was going to apply it anyway.
  - Not fixable from this flake. `inputs.nix.inputs.nixpkgs.follows =
    "nixpkgs"`, but nix's flake imports that nixpkgs itself, so an overlay
    here never reaches the `pkgs.boost` its `dependencies.nix` calls
    `.override` on. Checked on the forge the same day: NixOS/nix master still
    carries the override, so an input bump does not fix it either.
  - Consequence to state plainly rather than work around: at the pin of record
    on 2026-08-29 the six NixOS VM checks could not pass until upstream nix
    dropped that patches argument or nixpkgs stopped carrying `5883212`, and the
    seven code-quality checks were unaffected.
  - THAT CONSEQUENCE IS NO LONGER TRUE, measured 2026-10-13. The nixpkgs pin has
    moved since (now `494ce7fd23ff`, 2026-10-04), and all ten NixOS VM checks pass
    both in CI and via `nix flake check`: `nix-build-hello` runs `nix run
    .#test-nix-build-hello`, boots `qemu-for-vm-tests-11.1.1` and reports `test
    script finished in 28.00s`. Ten of ten integration jobs are green on the
    release commit. The mechanism above was measured and is kept because it
    explains what happened; the CONSEQUENCE was a dated reading that went stale
    when the pin moved, which is the failure mode this project keeps finding.
  - It is nix's bug rather than nixpkgs'. If it recurs it belongs upstream at
    NixOS/nix rather than here.
- [ ] `dyn` is 82% of a campaign's wall clock and its instrument names none of it
  - `handle_derivation_result`'s four sub-timers - realize, discover, update,
    adddrv - all live INSIDE the `!built_inputs.is_empty()` branch. The
    `DynDiscoveryTimer` Drop guard at `:2929` spans the whole function, so
    `dyn` also accumulates every task that takes the other branch, and that
    branch is untimed.
  - The other branch is `:3048`, and it is three lines: one
    `rpc_client.add_drv_to_store(...)` per task, a daemon round trip, with no
    timer around it. The dynamic branch times exactly this call at `:3039`
    and the ordinary branch does not.
  - This accounts for the reading taken from three full distribution builds
    on 2026-08-29: `dyn` growing linearly at 0.084 s/task with realize,
    discover, update and adddrv all reading zero and `realise 0/0 sent` on
    every line. 84 ms is a daemon round trip. It is corroborated by `nar` and
    `scan` freezing at the 2000-task line while `dyn` keeps climbing: tasks
    that send no NAR and parse no scan still cost 0.084 s each, and the only
    thing left in their path is that call.
  - The in-code comment at `:3040` already names the fix class for the dynamic
    copy of this call - "a memo or a batch, not depsets". The same fix applies
    to the ordinary one, which is the one that runs on every task.
  - The timers LANDED. There turned out to be THREE `add_drv_to_store` call
    sites in `handle_derivation_result` and only one was counted: the ordinary
    arm (`DYN_PLAIN_ADDDRV_*`, `e285861`) and the in-sandbox dynamic arm
    (`DYN_SANDBOX_ADDDRV_*`), added after `example-dynamic-deps` reported
    `dyn 53 ms` against `plain adddrv 37 ms` and left 16 ms unaccounted. The
    third, on the local-discovery arm, already had `DYN_ADDDRV_*`.
    Printed as `plain adddrv N s/N calls, sandbox adddrv N s/N calls`. No run has produced a number from
    it yet, so the 0.084 s/task figure is still an elimination rather than a
    measurement, and this entry stays open until a build prints one.
  - Do NOT fix the call before reading that number. The comment at `:3040`
    names two candidate fixes with different shapes - a memo and a batch - and
    this campaign has twice tuned the wrong one by picking before measuring.
- [ ] The driver retains ~74 KiB per task and never releases it
  - Measured on the largest of those builds, same logs: rss 118 MiB at 1000 tasks rising
    monotonically to 339 MiB at 4000, heap 318 MiB live against 404 MiB
    retained at the final line. Slope 0.074 MiB/task, clean and linear, and it
    continues after `nar` and `scan` have stopped moving.
  - At the ~30,000 TUs of the package that burned a night that projects to
    roughly 2.2 GiB of driver RSS. The driver runs in the user session rather
    than the build cgroup, so nothing bounds it.
  - NOT diagnosed. Nothing in this tree has been read that accounts for it,
    and the candidates - the resolve cache's `unvalidated` map, the retained
    `Derivation` per task - are guesses until somebody profiles. Do not write
    a fix against this entry, write a measurement.
  - One large retained term on the consumer's route was found since, and it is
    NOT this slope: `uploaded_drvs` holds one ATerm per task, is never evicted,
    and measured 16,020 MiB at 20,000 tasks of qtwebengine. `ba02a6a` decides
    retention at connect, so the callers that never read a drv back keep none.
    This entry's 0.074 MiB/task is a separate reading from small builds and is
    still open.
- [x] ~~The dynamic task copies the whole source tree~~ - RETIRED 2026-08-29,
  and the retirement is worth more than the entry was
  - `copy_dir_all` in `dynamic_task.rs` really does copy the whole tree per
    dynamic task, and the code is unchanged. But `realise 0/0 sent` on every
    resolved line of all three edition logs means no dynamic task was ever
    built in those runs, so it cost nothing there. Zero sent out of zero
    REQUESTED is the signature of the `deps == "gcc"` and Built-input gate
    never firing, checked rather than assumed.
  - The 1.2 GiB alsa-lib figure and the 44 TiB qtwebengine extrapolation are
    both withdrawn. They were built on a per-TU multiplier that is wrong.
  - It stays a latent defect for the codegen-heavy packages that DO emit
    dynamic tasks, and it should be fixed when that path is next touched. It
    is not the cost anybody has measured.
- [ ] #14 aarch64: the literal is fixed, the hardware is not
  - `build.rs` stamped `"x86_64-linux"` into `drv.platform` of every
    emitted derivation. It now comes from the host, with `NIX_NINJA_SYSTEM`
    overriding, so anybody can reproduce the aarch64 emission path without an
    aarch64 machine. Two tests, one of which asserts the value is UNCHANGED on
    x86_64 - a replacement for a literal is only free if it returns the same
    string.
  - Still owed, and none of it is code in this crate: `systems` in `flake.nix`
    is `[ "x86_64-linux" ]`, and adding `aarch64-linux` makes `nix flake
    check` try to BUILD six NixOS VM tests for a platform with no builder
    here. Do not add it until there is a builder or the checks are made
    per-system.
  - Also unverified: whether `nix-ninja-task`'s patchelf pass and the
    `deps-infer` scanner behave on aarch64. Nothing suggests they do not, and
    nothing has run there. Say that rather than implying the platform works.
- [ ] #6 snix backend: not today, and the gap is specific
  - The requirement is the surface in `nix-builder-rpc-client`: 13 public
    entry points, of which the load-bearing ones are `add_drv_to_store`
    (adding a derivation from INSIDE a build), `build_paths` over
    `SingleDerivedPath`, and `submit_output`, which is `builder-rpc-v0` and is
    unreleased even in nix - 2.36.0pre has it, 2.35.2 does not.
  - Read from `cachix/snix` on 2026-08-29, the development fork of
    git.snix.dev: `snix/nix-daemon/src/lib.rs` implements THREE store
    operations - `query_path_info`, `query_path_from_hash_part`,
    `add_to_store_nar`. No build operation, no derived paths, nothing about
    dynamic derivations. Their own `snix/docs/src/TODO.md` does not mention
    dynamic derivations, ca-derivations or recursive evaluation either.
  - The instrument matters here: `gh search code` returned empty for every
    query INCLUDING a positive control that had to match, so it is not
    indexing that repo and its nulls prove nothing. The findings above come
    from reading files through the contents API instead.
  - So the honest answer to "is it possible" is: not against snix as it
    stands, and the gap is a build protocol rather than a missing convenience.
    Worth saying to the maintainer with those specifics, because "we looked
    and here is what is missing" retires the question better than silence.
- [ ] #16 configure caching: feasible, and the hazard is not what it looks like
  - What the issue asks: cache `meson setup build`, put the build directory in
    one content-addressed output, and replace `build_dir_inputs` with that
    single derived path.
  - The win is bigger than caching. `Runner::new_task` walks the build
    directory and calls `new_opaque_file` PER FILE, so every
    configured artefact is its own NAR upload and its own map entry. One
    directory output replaces N uploads with one, for every package.
  - The hazard people assume - meson baking absolute paths into build.ninja -
    is NOT the blocker. `docs/design.md:144-162` shows real meson output using
    relative spellings (`src/libexpr/...`, `../src/libexpr/parser.y`).
  - The actual blocker is that this is a COORDINATED change across both
    binaries. `build_dir_inputs` is consumed in `Runner::new_task` when
    resolving an argument to a task input, and `nix-ninja-task` materialises
    inputs by symlinking build paths individually. Moving to one directory
    output changes what the task binary receives, so driver and task must land
    together or nothing builds. That is the reason this is not an afternoon.
  - **The blast radius is narrower than it looks, measured rather than
    guessed.** The code graph ranks `new_opaque_file()` a hub at 20 edges,
    which reads as "this is everywhere". Degree conflates fan-in with fan-out,
    so the number that matters is the caller set, and the semantic index gives
    nine call sites across seven enclosing symbols:

        Runner::read_build_dir            <- the ONLY one #16 is about
        Runner::start                     generate_grd input files
        Runner::new_task (x3)             task input resolution
        build_task_derivation             stale/fresh regrouping
        new_opaque_files                  the parallel wrapper
        upload_referenced_file
        upload_python_closure_uncached

    Only `read_build_dir` walks the configured build directory. The other
    eight upload files for unrelated reasons and must keep working unchanged,
    so #16 replaces one caller rather than a hub. That is a smaller change
    than the earlier note implied and it is the difference between a design
    task and a rewrite.
