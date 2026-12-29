# Release policy

One version number describes the tree, and its parts move under different rules.

A version number is a claim about what has been delivered, and nothing else. No
number names a milestone until that milestone is met, and the release that meets
it takes the number: `0.3.0` when `0.3`'s exit criteria are met, `1.0.0` when
`1.0`'s are. A version of unfinished work carries no milestone number in any
field, not even as a suffix, because a suffix still puts the number on a build
that has not earned it.

So the version in `Cargo.toml` carries the last milestone actually delivered,
and a count of the deliveries made since. `0.2.0` is delivered; delivery 188
inside `0.3` is `0.2.0-dev.188`. The commit that meets `0.3` sets the manifest
to `0.3.0` and carries the `v0.3.0` tag in the same commit, so a reader who
checks out the tag finds the number in the manifest. The criteria and completion
state of each milestone live in [the roadmap](ROADMAP.md).

The delivery count is a pre-release identifier in [SemVer's
form](https://semver.org/#spec-item-9), and it sorts before the release it leads
to: `0.2.0-dev.188` is below `0.3.0`. It counts verified deliverables of every
kind, features and fixes alike. [CHANGELOG.md](../CHANGELOG.md) has one row per
delivery, newest first; a row is added only after its work is verified, and it
names the commit and the gate, test or measured run that supports it.

This rule dates from 2026-12-29. It replaced a rule that named the milestone in
progress in the first two fields, under which the release declaring `0.3` met
would have carried `0.4.0` and the release declaring `1.0` met `1.1.0`, which
claims a milestone nobody had delivered.

The rows of [CHANGELOG.md](../CHANGELOG.md) shipped before this rule keep the
number they were built under, `0.3.187` and `0.3.188` among them, along with
their dates. A changelog records what was released; a row rewritten to a number
nobody built is a fabricated record. A reader of those rows should count their
third field as the delivery count it was.

`Cargo.toml` and the newest row carry the same number, so a reader of either knows
where the tree is. The consumer pins by revision, so the shape of the number
changes nothing it does.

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

- The second part names a milestone, and only the version that delivers it
  carries it. `0.3.0` is `0.3` met; nothing before it says `0.3`.
- The third part is zero in an unreleased version and holds only the count of
  deliveries since the last milestone, in the pre-release identifier
  (`0.2.0-dev.188`). SemVer uses that field as a stability marker, where here
  it is a delivery count.
- A version below the last delivered milestone's number would read as older to
  a tool that compares versions. Nothing here does: the consumer pins by
  revision, and no release is published to a registry.

At 1.0 the number's meanings become SemVer's for the interfaces listed below,
because 1.0 is the state where the remaining work is maintenance: a fix after
`1.0.0` is `1.0.1`, and a delivery inside a later milestone is
`X.Y.0-dev.N` until `X.Y.0` ships.

## Tags

Tags mark intentional releases, not every version change in the working tree.
A milestone is tagged `vX.Y.0` on the commit that meets its exit criteria,
which is the same commit that sets `Cargo.toml` to `X.Y.0`: tag and manifest
move together, so a reader who checks out the tag finds the number in the
manifest. A delivery inside an open milestone is not tagged; a consumer pins by
revision. A tag is annotated, names the changelog row it releases, and is never
moved or deleted once pushed; a correction after a release is a new number.
Before tagging, run the checks required by the milestone, inspect the changelog
citations and the pushed-head CI result, then tag the reviewed commit. A
consumer pin change is a separate campaign-boundary decision; a release tag
does not authorize one or move the daemon's stable-builder mapping.

`0.2` was met on 2026-09-05, and the changelog row of that date names the
commits that met it. No tag was placed then, and a milestone's tag belongs on
the commit that carries `X.Y.0` in the manifest, so `v0.2.0` is not yet on
`origin`. Until it is, a reader finds the milestone by the row; the tag is what
has to follow, not an existing record the policy describes.

`v0.3.0` (2026-10-13, on `c96031f`) was placed before this rule, when the tree
was first published, on a documentation commit. It names no changelog row and it
marks the start of the `0.3` work rather than `0.3` met, which is the claim this
rule forbids. It stays where it is, because a pushed tag is never moved; the
commit that really meets `0.3` carries `0.3.0` in its manifest, and
[the roadmap](ROADMAP.md#milestones-at-a-glance) lists what that waits for.

## Which versions receive fixes

Only the default branch. A fix lands there as the next delivery, and no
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
