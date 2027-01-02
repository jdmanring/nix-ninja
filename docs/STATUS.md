# Project status

This page records what a reader can verify from the public repository and what
remains deliberately outside it. Milestone criteria and ordered work live in
[the roadmap](ROADMAP.md); delivered work and its verification live in
[the changelog](../CHANGELOG.md). Engineering background is in
[design notes](design.md), [dynamic dependency inference](dynamic-deps.md),
and [dynamic derivations](dynamic-derivations.md). The consumer, configuration
B and DRV mode are this project's own terms;
[the terms table](design.md#terms) defines them.

## Current direction

The tree reports **0.5.0** from `nix-ninja --nix-ninja-version`, the one
`Cargo.toml` carries and the newest changelog row; `--version` answers
`1.10.0`, the ninja version meson and CMake read to decide what they generate
(the reasoning is beside `run` in `crates/nix-ninja/src/cli.rs`). The
inherited `0.1` correctness and `0.2` performance milestones are met, and so
is `0.3` real packages: every package the consumer routes around the driver
built through it on configuration B at the tagged revision, and every file of
every output matched the nixpkgs build. A version number is a claim about what
was delivered, so the number moving is the claim; `0.4`, the cost of a change,
is met as well, both of its criteria read on both halves of the key at
`53b3e67c`. `0.5`, whether a reader of this repository can run what catches a
regression, is met too: `nix flake check` passed on a clean clone at
`c4fee26a`, and each of the 22 private scripts carries a written reason. `0.6`,
adoption, is the milestone in progress, and a delivery inside it carries a
count of deliveries since (`0.5.0-dev.N`). See
[the release policy](RELEASE_POLICY.md).

The public command for an end-to-end check is:

    nix flake check

It runs the workspace tests, formatting and lint checks, and the NixOS example
checks. `cargo test --workspace` runs the Rust tests directly. CI also runs the
example tests individually and the source gates described below. CI status is
published at [github.com/jdmanring/nix-ninja](https://github.com/jdmanring/nix-ninja/actions/workflows/ci.yml).

## Public verification surface

`gates/` carries 120 scripts. Most are per-class arms: each reproduces one
driver defect and fails on the revision before its fix, which is why they are
the evidence a closed class carries rather than prose about it. They build
what they need, so they take minutes and a working nix, and they are meant to
be run for the class being changed rather than all at once.

Ten run in CI, on a clone with nothing installed, and print a verdict:

- `gates/stdout-contract-sweep.sh` checks the logging contract.
- `gates/duplicate-predicate-sweep.sh` reports predicates implemented twice.
- `gates/cmake-byproducts-target-expression.sh` checks a CMake output rule.
- `gates/changelog-citations.sh` checks that tracked-document commit citations
  are reachable from the default branch, and that every changelog row carries
  the date of the latest commit it cites.
- `gates/status-contract.sh` checks this page against the tree.
- `gates/changelog-versions.sh` checks the changelog's version sequence.
- `gates/manifest-lock.sh` checks that `Cargo.lock` records the version
  every workspace member's manifest states, which the builders' `--locked`
  turns into a refusal.
- `gates/gate-repo-lookup.sh` checks that every published gate finds the
  repository from any working directory.
- `gates/doc-paths.sh` reads the pages the way a reader meets them. It checks:
  - that every repository path a tracked document names exists, and that every
    relative link and `#anchor` resolves;
  - that another document links every page this repository publishes, and that
    the README's index lists each page, since that table is where a reader
    starts: a page reachable only from somewhere deeper is found by somebody
    already inside the tree;
  - that the design notes name every variable the code reads that this project
    owns (`NIX_NINJA_*` and `NN_*`) and the Nix names it reads for its own
    behavior;
  - that a documented feature list matches the one CI installs, and uses the
    `extra-` form that adds to it rather than the bare key that replaces it;
  - that every flag the parser accepts is on the command line page, the ones
    `--help` never shows included;
  - that a page saying `step 4` has a step 4, and that a page giving the gates
    to run before a pull request gives the ones the workflow runs;
  - that a page names a delivery the way the changelog does, since the table
    states one name per row and an older spelling sends a reader to a name no
    row carries, while a store path or a run directory keeps the spelling it
    was built with;
  - that every page parses as it reads: no heading level skipped, no table row
    with a cell count its header does not have, no code block left open, no
    block of commands left untagged, and no run of capitals set in prose as
    emphasis.

  A script named without a directory has to be one of the `gates/` that are
  published, so a private one has to say where it lives.
- `gates/inventory.sh` checks that `gates/README.md` lists every gate.

`gates/daemon-gap-cpu-probe.sh` is a diagnostic rather than a gate: it samples
live daemon workers, prints a table rather than a `PASS` or a `FAIL`, and is run
by hand during a watchdog gap.

Two of the CI gates read git history, so a full clone is required:
`duplicate-predicate-sweep.sh` rebuilds a control from an older commit and
reports NO ANSWER when that commit is outside the history it has, and
`changelog-citations.sh` asks whether each cited commit is on the default
branch history, which it refuses to judge in a shallow repository. That last
check is why a branch cannot cite a commit it has not pushed: a row pointing at
an unpushed commit reports DANGLING until the commit is on the default branch,
which is the same state a reader would meet. CI checks out with full history
for the history-reading gates.

The public repository also carries the workspace tests, format and lint checks,
and the NixOS example tests. Their current result is not restated here: read
the newest pushed-head CI run. The changelog records the evidence for each
delivered change.

## What remains private

A private repository holds a table of every fault found so far, fixed or open,
with its evidence, and 22 test scripts are in a private repository beside it:
21 whose name is in no published `gates/`, because they need the consumer's tree
or the maintainer's machine, and the knob pricer's wrapper, which supplies the
consumer's pin to the published script of that name. The table has 356 rows. So
a reader can run the published gates and see that a fault is fixed, but cannot
check the whole list. [Item 1 of the roadmap](ROADMAP.md#1-publish-the-test-scripts) is to
publish the scripts. The faults that are open are public, in
[the roadmap](ROADMAP.md#known-faults).

## What is supported

| | tested | not tested, or refused |
|---|---|---|
| Nix | the development version of 2.37 that `flake.lock` pins: the VM tests run its daemon, and the package builders use its client. The release 2.36.0, by hand on 2026-12-22: zlib through `mkRecursivePackage` and `mkCMakePackage`, `example-hello`'s source through `mkMesonPackage` | 2.35.6 fails: its daemon lacks the `add-to-store-scanning` feature the driver needs. No release before it was tried |
| platform | `x86_64-linux`: every check, the gates and the package builds. `aarch64-linux`: the tests and the VM tests | macOS: the flake has no attribute for it |
| `mkMesonPackage`, `mkCMakePackage` | meson and CMake projects of C and C++ | a build that generates a file ninja must read before it can order the work (`dyndep`: Fortran modules, C++20 modules) fails with `Operation 46 not allowed` |
| `mkRecursivePackage`, or the driver in your own derivation with `recursive-nix` | the same, Fortran modules included | |
| the driver outside a derivation | the same, reading the source tree with your permissions | not a sandbox: see [the security policy](../SECURITY.md) |
| ninja's command line | the options of ninja 1.10 that meson and CMake use, and `-t` tools; the driver answers `1.10.0` to `--version` for that reason | an option it does not implement is refused with a message |

The driver runs in a Nix build with no setting. The ones a
user is likely to want, memory limits among them, are in the environment table
of [the design notes](design.md).
`--allow-host-commands` lets a step that runs a program from outside the store
leave the sandbox, on a daemon with `sandbox = relaxed`; such a step's result
depends on the machine it ran on, so nothing built with it belongs in a shared
cache.

## Limits

- The flake declares `x86_64-linux` and `aarch64-linux`. CI runs the tests and
  the VM tests on both; every price, corpus run and real-package build recorded
  here is from `x86_64-linux`. macOS is outside the current scope.
- `example-nix` builds in DRV mode. No pull request builds it; a weekly job
  does.
- From scratch it is slower than ninja on each of the three small projects
  measured, by 6.3, 2.1 and 1.5 times; a killed build in a sandbox loses no
  finished step, where ninja starts again. [The
  comparison](ROADMAP.md#07-the-comparison) has the table.
- No whole distribution has been compared with a build by ninja.

## Authority

`Cargo.toml` holds the development version. `CHANGELOG.md` records delivered
work. `docs/ROADMAP.md` owns milestone criteria and planned work. This page
indexes their public meaning and states the public verification surface; it does
not replace any of them.
