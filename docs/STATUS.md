# Project status

This page records what a reader can verify from the public repository and what
remains deliberately outside it. Milestone criteria and ordered work live in
[the roadmap](ROADMAP.md); delivered work and its verification live in
[the changelog](../CHANGELOG.md). Engineering background is in
[design notes](design.md), [dynamic dependency inference](dynamic-deps.md), and
[dynamic derivations](dynamic-derivations.md).

## Current direction

The development version is **0.3.182**, the one `Cargo.toml` carries and the
newest changelog row. `nix-ninja --nix-ninja-version` prints it and `--version`
answers `1.10.0`, the ninja version meson and CMake read to decide what they generate
(the reasoning is beside `run` in `crates/nix-ninja/src/cli.rs`). The
inherited `0.1` correctness and `0.2` performance
milestones are complete; `0.3` real-package resilience is in progress. The
first two numbers name the milestone and the third counts verified deliverables
inside it; a high number says much of `0.3` is done, not that `0.3` is met. The
tagged release is `v0.3.0`; the tree carries commits after it. See
[the release policy](RELEASE_POLICY.md).

The public command for an end-to-end check is:

    nix flake check

It runs the workspace tests, formatting and lint checks, and the NixOS example
checks. `cargo test --workspace` runs the Rust tests directly. CI also runs the
example tests individually and the source gates described below. CI status is
published at [github.com/jdmanring/nix-ninja](https://github.com/jdmanring/nix-ninja/actions/workflows/ci.yml).

## Public verification surface

`gates/` carries 113 scripts. Most are per-class arms: each reproduces one
driver defect and fails on the revision before its fix, which is why they are
the evidence a closed class carries rather than prose about it. They build
what they need, so they take minutes and a working nix, and they are meant to
be run for the class being changed rather than all at once.

Nine run in CI, on a clone with nothing installed, and print a verdict:

- `gates/stdout-contract-sweep.sh` checks the logging contract.
- `gates/duplicate-predicate-sweep.sh` reports predicates implemented twice.
- `gates/cmake-byproducts-target-expression.sh` checks a CMake output rule.
- `gates/changelog-citations.sh` checks that tracked-document commit citations
  are reachable from the default branch.
- `gates/status-contract.sh` checks this page against the tree.
- `gates/changelog-versions.sh` checks the changelog's version sequence.
- `gates/gate-repo-lookup.sh` checks that every published gate finds the
  repository from any working directory.
- `gates/doc-paths.sh` checks that every repository path a tracked document
  names exists, that another document links every page in `docs/`, and that the
  design notes name every `NIX_NINJA_*` variable the code reads.
- `gates/inventory.sh` checks that `gates/README.md` lists every gate.

`gates/daemon-gap-cpu-probe.sh` is a diagnostic rather than a gate: it samples
live daemon workers, prints no verdict, and is run by hand during a watchdog
gap.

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

The detailed failure-class ledger and the wider gate corpus live in a separate
private repository that a clone of this one does not contain. `docs/ROADMAP.md`
states the plan to publish the corpus and records the class families at
narrative level. The class-by-class table, its per-class gates and their round
logs are not in this repository, so a reader cannot audit an individual closed
class here yet. Nothing on this page should be read as a per-class verdict.

The private ledger is currently 323 rows. It holds the failure classes the
driver has met, closed or open, and the inherited issues. It is not copied into this page
because copying it would create a second live record with different test
preconditions, round logs and consumer details.

## What is supported

| | tested | not tested, or refused |
|---|---|---|
| Nix | the revision `flake.lock` pins: the VM tests run its daemon and the package builders its client. The release 2.36.0, by hand on 2026-12-22: zlib through `mkRecursivePackage` and `mkCMakePackage`, `example-hello`'s source through `mkMesonPackage` | 2.35.6 fails: its daemon lacks the `add-to-store-scanning` feature the driver needs. No release before it was tried |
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
- Real-package and distribution-scale measurements remain limited. The roadmap
  distinguishes measured results from projections.
- The private corpus and status table are development evidence, not public
  dependencies. A reader must not need a private path to reproduce a public
  claim.

## Authority

`Cargo.toml` holds the development version. `CHANGELOG.md` records delivered
work. `docs/ROADMAP.md` owns milestone criteria and planned work. This page
indexes their public meaning and states the public verification surface; it does
not replace any of them.
