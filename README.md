<div align="center">

# nix-ninja

**Every translation unit is a content-addressed Nix derivation.** A killed build
keeps every object it finished. Editing one `.cpp` compiles one object and links
again. Another store takes the objects it lacks from an ordinary binary cache.

Incremental compilation of [Ninja build files][ninja-build] using
[Nix Dynamic Derivations][dynamic-derivations]. Choosing ninja as the build
graph representation lets us support any build system that outputs ninja like
CMake, meson, premake, gn, etc.

This tree is maintained here, alongside upstream rather than in place of
it. See [Origins](#origins) for the lineage.

[![Demo](docs/demo.gif)](https://asciinema.org/a/711344)

*An incremental rebuild driven by nix-ninja. The recording is the project's
original demonstration and shows an earlier layout;
`nix build .#legacyPackages.x86_64-linux.example-hello` is the current
equivalent.*

[![CI](https://github.com/jdmanring/nix-ninja/actions/workflows/ci.yml/badge.svg)](https://github.com/jdmanring/nix-ninja/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/jdmanring/nix-ninja)](https://github.com/jdmanring/nix-ninja/releases)

[Key features](#key-features) •
[Getting started](#getting-started) •
[Packaging](docs/packaging.md) •
[Roadmap](docs/ROADMAP.md) •
[Status](docs/STATUS.md) •
[Release policy](docs/RELEASE_POLICY.md) •
[Design notes][design notes] •
[Ask a question](https://github.com/jdmanring/nix-ninja/discussions) •
[Contributing](CONTRIBUTING.md)

</div>

## Key features

> [!IMPORTANT]
> nix-ninja depends on experimental features of Nix: 2.36.0 is the oldest
> release known to work, and the flake pins a newer revision.
> The tree is under active development and the roadmap is in
> [docs/ROADMAP.md](docs/ROADMAP.md).

> [!WARNING]
> macOS: there is no macOS attribute to build. This flake declares
> `systems = [ "x86_64-linux" "aarch64-linux" ]`, so `nix build .#example-hello` on a Mac fails
> with `does not provide attribute 'packages.aarch64-darwin.example-hello'`, or
> the `x86_64-darwin` form on an Intel Mac.
> See [multi-arch support](docs/ROADMAP.md#the-next-concrete-work-item-by-item),
> item 5, and [the destination](docs/ROADMAP.md#06-the-destination) for what is
> deliberately outside the scope.
>
> If you hit `experimental Nix feature '...' is disabled` while passing
> `--extra-experimental-features`, that is a separate and not macOS-specific
> problem: a multi-user daemon reads its own `/etc/nix/nix.conf`, so the
> features must be listed there and the daemon restarted
> (`sudo launchctl kickstart -k system/org.nixos.nix-daemon` on macOS). A
> stock multi-user install leaves them out on any platform. Being in
> `trusted-users` does not substitute for it.

- Parses `build.ninja` files and generates a derivation per compilation unit.
- Stores build inputs & outputs in content-addressed derivations for granular
  and Nix-native incrementality.
- Compatible CLI for ninja, so if you set `$NINJA` to `nix-ninja` then meson
  just works.
- Supports running locally (which runs `nix build` on your behalf), or inside a
  Nix derivation (which creates dynamic derivations).

## Getting started

`dynamic-derivations` and `ca-derivations` are experimental and their interface
moves, so the tree is developed against Nix master, which is what its `nix`
flake input pins. [Project status](docs/STATUS.md#what-is-supported) says which
releases have been tested. Enable the following experimental features:

```sh
export NIX_CONFIG="experimental-features = flakes nix-command dynamic-derivations ca-derivations recursive-nix"
```

Verify by running:
```
$ nix config show | grep experimental-features
experimental-features = ca-derivations dynamic-derivations fetch-tree flakes nix-command recursive-nix
```

Then you can try building the examples. The examples are dynamic derivations,
so they are exposed under `legacyPackages` and only instantiate when
`dynamic-derivations` is enabled:

```sh
# Builds a basic main.cpp, which prints one line when run.
nix build .#legacyPackages.x86_64-linux.example-hello
/nix/store/*-example-hello-hello/hello      # prints: Hello dynamic derivations!

# Builds a basic main.cpp with dependency inference for its header.
nix build .#legacyPackages.x86_64-linux.example-header
/nix/store/*-example-header-hello/hello     # prints: Hello header example!

# The CMake route, end to end.
nix build .#legacyPackages.x86_64-linux.example-cmake-hello
/nix/store/*-example-cmake-hello-hello/hello  # prints: Hello dynamic derivations!
```

To build a project of your own, read [Packaging with nix-ninja](docs/packaging.md).
It covers the host's configuration, the three package builders and what each
failure means.

`example-nix`, which builds Nix itself per translation unit, is the largest
example. It builds in DRV mode and its `nix --version` runs. It is too slow for
a pull request, so CI builds it weekly.

If a build fails with `does not provide attribute ... example-hello`, the
experimental features are not enabled in the DAEMON's configuration; the
`legacyPackages` set is empty without them.

Without cloning, every attribute works through the flake URL
(`nix build github:jdmanring/nix-ninja#legacyPackages.x86_64-linux.example-hello`);
the clone form is used throughout because it is what a contributor runs.

To iterate without touching the system daemon, use the throwaway store
(`contrib/devstore.sh selftest`, then `contrib/devstore.sh run -- <cmd>`);
see [CONTRIBUTING](CONTRIBUTING.md). It builds against the repository's
pinned nix and never syncs back to the global store.

You can also try running `nix-ninja` outside of Nix, but you'll need both
`nix-ninja` and `nix-ninja-task` to be in your `$PATH`. Make sure
`nix-ninja-task` is from the `/nix/store` as it is needed inside derivations
`nix-ninja` generates.

```sh
export NIX_NINJA=$(nix build --print-out-paths)
export PATH="${NIX_NINJA}/bin:$PATH"
# Meson respects this environment variable and uses it as if its ninja.
export NINJA="${NIX_NINJA}/bin/nix-ninja"
```

Point it at any project that emits a ninja file. The examples live under
`modules/flake/examples/`. A few are ORDINARY derivations rather than dynamic
ones, so they sit under `packages` and build without the feature-gated set:

```sh
nix build .#example-fortran-module-recursive
nix build .#example-dotdot-source-include
```

`modules/flake/packages.nix` names both sets, and the sources are under
`modules/flake/examples/`. The two Fortran examples also have `-recursive`
variants under `packages`: ninja's `dyndep` realises a file before it
schedules, which DRV mode refuses and an ordinary recursive-nix build allows.

## Documentation

| to find out | read |
|---|---|
| how to build a package, and what an error means | [Packaging](docs/packaging.md) |
| what is supported and tested today | [Status](docs/STATUS.md) |
| what a term such as re-key, knob or configuration B means | [Terms](docs/design.md#terms) |
| how the driver works, and the variables it reads | [Design notes][design notes] |
| how headers of generated sources are found | [Dynamic dependency inference](docs/dynamic-deps.md) |
| what a Nix dynamic derivation is | [Dynamic derivations][dynamic-derivations] |
| whether it is faster than ninja, with the measurements | [The comparison](docs/ROADMAP.md#07-the-comparison) |
| what is open, what comes next, and what `v0.4.0` waits for | [Roadmap](docs/ROADMAP.md#milestones-at-a-glance) |
| what each version changed | [Changelog](CHANGELOG.md) |
| what a version number promises | [Release policy](docs/RELEASE_POLICY.md) |
| how an AI assistant should use or change this project | [AGENTS.md](AGENTS.md) |
| which gate to run for a change, and how to add one | [The gates](gates/README.md) |
| what a source tree you do not trust can do, and how to report a vulnerability | [Security policy](SECURITY.md) |

## Contributing

The work is tracked in [docs/ROADMAP.md](docs/ROADMAP.md), which states each
milestone's exit criterion and the gate that says whether it is met. Bugs and
questions have their own channels: [open an
issue](https://github.com/jdmanring/nix-ninja/issues/new/choose) for a failure,
with the failing derivation and its leaf log, or start a
[discussion](https://github.com/jdmanring/nix-ninja/discussions) for a question
or a wide design space before writing code.

Pull requests are welcome and reviewed. Please read [CONTRIBUTING](CONTRIBUTING.md)
and the [design notes] so you understand the big picture and prior art.

## What works today

[docs/STATUS.md](docs/STATUS.md) says what is tested and what is refused.

`0.1` and `0.2`, the two milestones this project inherited, are complete.

`0.1` is correctness. A CMake project builds end to end through the driver.
Phony aliases expand transitively, a phony over no file is tolerated, and a
source file that the generator also marks as a phony output still reaches the
task that needs it.

`0.2` is performance. Benchmarks cover generation and end-to-end compilation,
and a configure step can be cached in its own derivation. A task's depfile is a
declared output that the driver reads back, so a compile reports the headers it
opened and not only those a scanner inferred. Files are added to the store
concurrently, and a file whose path, length and mtime are unchanged is not sent
again. On a 345-task project that skipped 34,412 of 35,569 files;
[the record](bench/records/README.md) has the run.

`0.3`, building packages the driver was not written against, is in progress.

## Beyond the inherited milestones

Most of the work here came from driving real packages, which showed failures no
roadmap had listed: headers a package stages into its own output, soname aliases
whose targets never reach the sandbox, linker scripts written by one step and
named by another, manifests that list their inputs in their own markup. Each is
closed against a gate, a script that fails on the revision before the fix. The
gates run both outside any derivation and inside an ordinary recursive-nix
build, because a result on one says nothing about the other.

Every task derivation is a cache key, so an edit to the driver costs nothing
only when it emits the same bytes for work it was not aimed at. That is measured
before a change lands.

Both of this project's binaries are part of every task's key, although the same
compile driven by two revisions of the task binary gives the same object, byte
for byte. Three environment variables replace them in the key with a declared
generation, so that an update of either binary rebuilds nothing until the
generation moves. They need a matching `sandbox-paths` entry in the daemon's
configuration; unset, nothing changes. The
[design notes](docs/design.md#keying-a-task-on-a-generation-rather-than-on-the-builder)
have the contract.

## Layout

- `crates/nix-ninja` is the driver. It reads a `build.ninja`, turns each edge
  into a derivation, and drives the build.
- `crates/nix-ninja-task` is the builder of those derivations. It materializes
  inputs, runs the edge's command, and places outputs.
- `crates/deps-infer` infers the headers a translation unit opens, which Nix
  needs declared upfront.
- `crates/nix-builder-rpc-client` speaks the daemon's `builder-rpc-v0` protocol.
- `vendor-n2/` is n2, by Evan Martin, vendored rather than depended on. It
  carries its own Apache-2.0 `LICENSE`, and `vendor-n2/VENDORING.md` records the
  revision it was taken from and the changes made to it.
- `gates/` holds the gate scripts. Most reproduce one driver defect each and
  need Nix with the experimental features. Some run against a clone with nothing
  installed, and CI runs those on every push. [gates/README.md](gates/README.md)
  lists each one with what it asks. A few more stay private because they are
  tied to one machine or to the consumer; the roadmap's work item 1 says which.
- `bench/` holds the end-to-end and generation benchmarks, the comparison with
  plain ninja, and the records they wrote. `bench/records/README.md` says what
  each record is and which published figures have none.
- `contrib/` holds a throwaway-store development script, which `CONTRIBUTING.md`
  describes.

The MIT license below covers the source developed for nix-ninja. It does not
cover `vendor-n2/`, which is Apache-2.0 and carries its own license file.

## Origins

nix-ninja was started by [PDT Partners][pdt] as
[pdtpartners/nix-ninja][upstream], and this repository continues it independently.
The original design, the `0.1` and `0.2` milestones, and the choice of n2 as the
parser are theirs, and their MIT license is retained in `LICENSE` below.

As of December 2026, upstream's main branch last moved in July 2026, when its
newest commit landed (that commit's author date is May 2026). Development has
continued independently here, where it is active. The lineage matters for the
parts that were inherited; the roadmap and everything after `0.2` are this
project's. The intention of this project is to provide progress back upstream if
it is desired. Otherwise this fork will be maintained on its own.

## License

The source code developed for nix-ninja is licensed under MIT License.

[design notes]: docs/design.md
[dynamic-derivations]: docs/dynamic-derivations.md
[pdt]: https://github.com/pdtpartners
[upstream]: https://github.com/pdtpartners/nix-ninja
[ninja-build]: https://ninja-build.org/
