# Release policy

One version number describes the tree, and its parts move under different rules.

The version in `Cargo.toml` has three parts. The first two name the milestone
currently in progress; they advance only after the preceding milestone's exit
criterion is met and its named gate passes on a clean tree, and before 1.0 they
say nothing about stability, so `0.3` means `0.1` and `0.2` are complete and
`0.3` is still underway. The criteria and completion state live in
[the roadmap](ROADMAP.md).

The third part is a point release counted in [CHANGELOG.md](../CHANGELOG.md): it
advances once per verified deliverable inside the milestone, so `0.3.1` is the
first `0.3` deliverable and the highest number in the table is the newest. A row
is added only after its work is verified, and it names the commit and the gate,
test or measured run that supports it.

`Cargo.toml` and the newest row carry the same number, so a reader of either knows
where the tree is.

A new number makes both programs new, since `Cargo.toml` is part of their source.
Without [the stable-builder variables](design.md#keying-a-task-on-a-generation-rather-than-on-the-builder)
that builds every step again. With them, as the consumer has it, it costs a build
of the two programs and a restart of the daemon, and no finished step. Other
changes in the same update can cost more; each changelog row says what its change
costs. Nothing is paid before a user moves to the new version.

## How this differs from Semantic Versioning

The number has SemVer's shape and, below 1.0, stays inside what SemVer allows,
where anything may change at any version. It differs in what the parts mean,
and a reader who assumes SemVer's meanings will misread it:

- The second part names a milestone in progress, not a feature release. `0.3`
  is work toward `0.3`, and `0.4.0` is the first version after `0.3` is met.
- The third part counts verified deliverables of every kind, features and
  fixes alike, not bug fixes alone. `0.3.166` is the 166th.

At 1.0 the meanings change to SemVer's for the interfaces listed below, because
1.0 is the state where the remaining work is maintenance.

## Tags

Tags mark intentional releases, not every version change in the working tree.
Every milestone declaration is tagged `vX.Y.0`, and a point release is tagged
only when it is released to someone (a consumer that pins by tag rather than
by revision). A tag is annotated, names the changelog row it releases, and is
never moved or deleted once pushed; a correction is a new version. Do not tag a
milestone while its criterion is open. Before a release, run the checks
required by the milestone, inspect the changelog citations and the pushed-head
CI result, then tag the reviewed commit. A consumer pin change is a separate
campaign-boundary decision; a release tag does not authorize one or move the
daemon's stable-builder mapping.

The one tag that exists, `v0.3.0` (2026-10-13, on `c96031f`), predates this
rule. It was placed when the tree was first published, on a documentation
commit, names no changelog row, and marks the start of the `0.3` work rather
than `0.3` met. It stays where it is, because a pushed tag is never moved; the
first tag made under this rule is `v0.4.0`, and
[the roadmap](ROADMAP.md#milestones-at-a-glance) lists what it waits for.

## Which versions receive fixes

Only the default branch. A fix lands there as the next point release, and no
earlier version is patched; a consumer takes a fix by moving its pin. Before
1.0 nothing older is supported.

## Toolchain and Nix

The tree is built and tested with the Rust toolchain of the nixpkgs the flake
locks (`flake.lock`), through crane; fenix's `complete` profile is used only
for the coverage build, which needs `llvm-tools`. The crates are edition 2021
and use no unstable language feature. No minimum stable Rust version has been
measured for the workspace, so none is promised; it is an open decision in
[the roadmap](ROADMAP.md#open-decisions). The vendored `vendor-n2` crate
declares `rust-version = "1.81.0"` in its own manifest, which is n2's claim
for n2 and not a measurement of this workspace.

The driver needs Nix's `dynamic-derivations`, `ca-derivations` and
`recursive-nix` features, enabled in the daemon's configuration as well as the
client's. The flake tracks Nix master through its own `nix` input, and that is
the Nix the VM tests run as client and daemon. Other client and daemon pairs
are not promised: compatibility with experimental features is established by
running a pair, so a pair is supported once a recorded run has used it.

The flake lists `x86_64-linux` and `aarch64-linux`. On every push, CI builds the
driver, runs its tests and runs the VM tests on machines of both kinds; the
`aarch64` runners have no KVM, so there the virtual machines are emulated.
Every price, corpus run and real-package build recorded in this repository was
made on `x86_64-linux`, so `aarch64-linux` is tested and not yet measured.

## What a change to an interface costs

Below 1.0 any of these may change, or be removed, in any version, with no
notice period. Each change is named in the changelog row of the version that
makes it, so a reader can find when an interface they depend on moved:

- the command line, including the `-t` subtools;
- what the driver prints on stdout, which is data (`--version`, `-t list`,
  `-t drv`'s JSON, a `-v` build's task output); everything else goes to stderr
  with a `nix-ninja:` prefix, and that split is gated;
- the `NIX_NINJA_*` environment variables a user or a consumer's hook sets;
- the shape of an emitted derivation. A change here re-keys outputs already
  built, so it is priced before it lands and its price is recorded, whatever
  the version.
