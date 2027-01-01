# Release policy

One version number describes the tree, and its parts move under different rules.

A version number is a claim about what has been delivered, and nothing else. No
number names a milestone until that milestone is met, and the release that meets
it takes the number: `0.3.0` when `0.3`'s exit criteria are met, `1.0.0` when
`1.0`'s are. A version of unfinished work carries no milestone number in any
field, not even as a suffix, because a suffix still puts the number on a build
that has not earned it.

So the version in `Cargo.toml` carries the last milestone actually delivered,
and a count of the deliveries made since. `0.3.0` is delivered; delivery 12
inside `0.4` is `0.3.0-dev.12`. The commit that meets `0.4` sets the manifest
to `0.4.0` and carries the `v0.4.0` tag in the same commit, so a reader who
checks out the tag finds the number in the manifest. The criteria and completion
state of each milestone live in [the roadmap](ROADMAP.md).

The delivery count is a pre-release identifier in [SemVer's
form](https://semver.org/#spec-item-9), and it sorts before the release it leads
to: `0.3.0-dev.12` is below `0.4.0`. It counts verified deliverables of every
kind, features and fixes alike. [CHANGELOG.md](../CHANGELOG.md) has one row per
delivery, newest first; a row is added only after its work is verified, and it
names the commit and the gate, test or measured run that supports it.

This rule dates from 2026-12-29. It replaced a rule that named the milestone in
progress in the first two fields, so the tree named a milestone it had not
delivered: the work for `0.3` carried the open milestone's own number with a
delivery count, and the release that met `0.3` would have had to say `0.4.0`.

Every row of [CHANGELOG.md](../CHANGELOG.md) is written in this rule, including
the deliveries made before it existed. A record from that period names a
delivery by the milestone then in progress with the count in the third field;
read the count as the pre-release and the milestone as the one actually
delivered, so the last such row, the 188th delivery of the work for `0.3`, is
`0.2.0-dev.188`. No row keeps its earlier number. A column carrying two schemes
cannot be read, and the two rows it would confuse are opposites: a delivery of
an unreleased `0.3`, and a change made after `0.3.0` was met. Store paths,
build logs and run directories from before 2026-12-29 keep the names they were
built with; the step just above carries a version out of one and into this
table.

`Cargo.toml` and the newest row carry the same number, so a reader of either knows
where the tree is. The consumer pins by revision, so the shape of the number
changes nothing it does. For the consumer, a re-key, or configurations A, B
and C, [the terms table](design.md#terms) says what this project means.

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
  (`0.3.0-dev.12`). SemVer uses that field as a stability marker, where here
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
commits that met it. It met its exit criteria and carried no tag, so `v0.2.0`
was placed on that commit (`e0428a6`) on 2026-12-29, to correct the record.

`v0.3.0` was placed on 2026-10-13, before this rule, on a documentation commit
(`c96031f`) that names no changelog row. It marked the start of the `0.3`
work, which is the claim the rule forbids, so it was withdrawn on 2026-12-29
rather than left to be read as `0.3` met; no release shipped under it. That
withdrawal, and the correction described below, are the exceptions this page
records to the rule that a pushed tag is never moved or deleted.

The name was placed again on 2026-12-30, on a commit whose manifest said
`0.3.0` while the four lock entries that inherit it still said the delivery
before it, the vendored `n2` keeping its own version (`0d80f2c3`). The crane
build passes `--locked`, so that tree is a refusal and not a warning: CI lint
and packages-arm legs said so a minute after the tag was pushed. A name is not
the claim; what the tag sits on is.

That placement is the cost the order above prevents, recorded here because the
rule offers the check and this is what it returned. The order is inspect the
pushed-head result and THEN tag. The release commit carries `0.3.0` in the
manifest and in all four lock entries; `gates/manifest-lock.sh` compares them
as text, so the same disagreement fails before a tag can be placed; and the
tag is placed on a head whose CI result has been read.

The tag names the commit that builds. Moving it there is an exception this
page records to the rule that a pushed tag is never moved or deleted. It was
first placed on `0d80f2c3`, whose manifest said `0.3.0` while its four lock
entries disagreed, so a reader who checked it out got a tree that refuses to
build. Nothing had consumed that tag: the consumer pins by revision, so no
build existed whose bytes the move could contradict. It names the release
commit: the commit whose `Cargo.toml` says `0.3.0`, whose `Cargo.lock` agrees,
and whose pushed-head CI result was read green before the tag was placed
there. `git rev-parse v0.3.0^{commit}` in a clone reads which commit that is,
so no hash is written on this page that a later commit can make wrong.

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
- what the driver prints on stdout, which is data: `--version`,
  `--nix-ninja-version`, `-t list`, `-t drv`'s JSON, `-t compdb`'s JSON, and a
  `-v` build's step output; and the prefixed messages it keeps on stderr. The
  split is gated, and
  [the command line page](cli.md#what-is-data-and-what-is-a-message) carries
  what the tree does not hold yet;
- the `NIX_NINJA_*` environment variables a user or a consumer's hook sets;
- the shape of an emitted derivation. A change here re-keys outputs already
  built, so it is priced before it lands and its price is recorded, whatever
  the version.
