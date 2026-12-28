# Contributing

Contributions should be made via pull requests. Pull requests will be reviewed
by one or more maintainers and merged when acceptable.

Work is tracked in [the roadmap](./docs/ROADMAP.md), which lists the open items
and what each one needs before it can be started. [Project status](./docs/STATUS.md)
is the concise account of what a reader can verify from a public checkout. The
detailed class ledger is private development material: it is not in a clone of
this repository and nothing here requires it. [Release policy](./docs/RELEASE_POLICY.md)
defines how milestone completion, version changes and tags relate. For a bug, [open an
issue](https://github.com/jdmanring/nix-ninja/issues/new/choose); the template
asks for the failing derivation and its leaf log, which is what turns a report
into a fix. For a question, or a design space that is still wide, use
[discussions](https://github.com/jdmanring/nix-ninja/discussions) before writing
code.

### How to read the evidence in rows and logs

A CHANGELOG row or status line names the package that carried the measured
case (often a large Chromium-family build); the fix it records is the
mechanism, never the package. A store hash in prose proves byte-identity
between two derivations, not a fact about the package beside it. A "leaf
log" is `nix log <drv>` on the failing derivation. Paths under `local/`
name the private development half (round logs, price records); they are
never required to verify a public claim, which always cites a commit and a
gate or test in this repository.

The words these documents use in a sense of their own (configuration A, B and C,
the consumer, re-key, knob, reader) are defined in
[the design notes](./docs/design.md#terms).

## Project Structure

The implementation is split into four crates, plus a vendored dependency:

1. deps-infer: Dependency inference for C/C++
  - Ninja depends on gcc to infer header includes but in Nix we need to know
    explicitly all the header inputs upfront.
  - Parses all the include flags from the ninja build rule
  - BFS scans in threads for an include regex to infer header includes
  - Will include more headers than gcc because we match everything instead of
    processing ifdef, etc.

2. nix-builder-rpc-client: Client for the daemon's `builder-rpc-v0` protocol
  - The dynamic task reads its own derivation back and resubmits it with the
    dependencies it discovered, which is what a dynamic derivation build is.

3. nix-ninja: Ninja compatible build system using Nix backend
  - Translate the Ninja build graph to Nix derivations
  - Generate individual derivations for each build target
  - Parse `build.ninja` through the vendored n2, and drive the build

4. nix-ninja-task: Nix derivation builder for `nix-ninja`
  - Since our generated derivations don't depend on `stdenv.mkDerivation` it is
    easier to maintain a builder as a Rust binary.
  - Prepares the source directory, runs the ninja build rule, and copies
    build outputs into Nix placeholders.

`vendor-n2/` is [n2](https://github.com/evmar/n2) by Evan Martin, vendored
rather than depended on because this project patches it. It is a workspace
member so it builds with the rest, and it carries its own Apache-2.0 license.
`vendor-n2/VENDORING.md` records the revision it was taken from and the changes
made to it.

## Developing locally

These three have to pass before a pull request, and CI runs them. `nix develop`
gives the Rust version the project pins; another one may format differently.

```sh
nix develop --command cargo test --workspace
nix develop --command cargo clippy --all-targets -- --deny warnings
nix develop --command cargo fmt --all
```

### The gates

`gates/` holds the published gate scripts. Most reproduce one driver defect
each and need the experimental features, a store and minutes: run the one for
the class a change touches. A few need no nix and no build. Run those before
opening a pull request; CI runs them on every push, and
[project status](./docs/STATUS.md) lists the set.

```sh
gates/stdout-contract-sweep.sh               # stdout writes against the logging contract
gates/duplicate-predicate-sweep.sh           # any predicate implemented twice
gates/cmake-byproducts-target-expression.sh  # a cmake legality question
gates/changelog-citations.sh                 # cited commits reachable from the default branch
gates/status-contract.sh                     # the status page against the tree
gates/changelog-versions.sh                  # the changelog's version sequence
gates/gate-repo-lookup.sh                    # every gate finds the repository from any directory
gates/doc-paths.sh                           # the paths, pages and settings the documents name
gates/inventory.sh                           # gates/README.md lists every gate
```

Each prints a verdict line. `duplicate-predicate-sweep.sh` exits non-zero when
it finds pairs: they are a candidate set to READ, not a failure, which is why
CI matches each gate's verdict text rather than its exit status.
`changelog-citations.sh` covers every tracked Markdown document, so a stale
commit citation fails before it lands. `gates/daemon-gap-cpu-probe.sh` is a
diagnostic, not a gate: it samples running nix-daemon workers and prints no
verdict, so it is run by hand.

The gates that stay private need the consumer's tree or the maintainer's
machine. Item 1 of [the roadmap] is to publish the rest.

To add a gate:

1. Put the script in `gates/`. Its first comment line is the question it
   answers, and it exits 0 for PASS, 1 for FAIL and 2 for NO ANSWER.
2. Show that it fails on the revision before the fix, and say in the pull
   request which revision that was.
3. Run `gates/inventory.sh --write`, which adds it to `gates/README.md`.
4. Raise the number of scripts in `docs/STATUS.md`; `gates/status-contract.sh`
   compares it with the directory. If the gate needs only a clone, add it to the
   list there and to `.github/workflows/ci.yml`.

### A daemon to develop against

The examples and most gates need a daemon that carries `dynamic-derivations`,
`ca-derivations` and `recursive-nix` in its own configuration and advertises
`builder-rpc-v0`. The nix this tree is developed against is its `nix` flake
input; read the revision from `flake.lock`, because it moves. Either make that
nix your system daemon, or use the throwaway store below and leave the system
alone.

### Iterating without touching your system nix

`contrib/devstore.sh` runs a daemon on a throwaway store as your own user, so
you can iterate without making a patched nix your system daemon. The daemon
comes from this repository's own `nix` flake input - the version already
pinned here, rather than one the script picked - built or substituted once
like any other input.

Builds in this store are UNSANDBOXED - it has no build users group and runs as
you - so the host filesystem is visible to them. That is fine for iteration
and wrong for anything anyone else will consume; do not push results from it.

```
contrib/devstore.sh selftest        # prove the store works
contrib/devstore.sh run -- cargo test
contrib/devstore.sh stop
```

Two settings are required and both fail by appearing to blame the client:

- `trusted-users` must name you in the DAEMON's config. Without it the daemon
  discards client settings and reports `experimental Nix feature
  'ca-derivations' is disabled`, which reads as the client missing a feature
  it actually has.
- `--extra-experimental-features` must be on the DAEMON's own argv. It does
  not read them from the `experimental-features` line of the config file it
  was pointed at, and the error is the same one as above.

The selftest also checks that the daemon advertises `builder-rpc-v0`, which
every dynamic task requires. A daemon without it otherwise fails much later
with a message that does not name the cause.

### The `gh` CLI reads the wrong repository here

A checkout with two remotes has `origin`, which is this project, and `upstream`,
the original it was forked from. `gh` resolves a repository from the remotes it
finds and picks `upstream`, so a bare `gh` command answers about the original:

    $ gh repo view --json nameWithOwner
    pdtpartners/nix-ninja      # not this project

That is silent and it is wrong in a way that reads as a real answer: `gh run
list` shows upstream's workflow history, `gh issue list` upstream's issues,
and neither is this repository's. Pass `--repo jdmanring/nix-ninja` on
every `gh` call, or `gh repo set-default jdmanring/nix-ninja` once. The GitHub
web UI is unaffected; only the CLI.

## Conventions

- Use proper Rust error handling with `anyhow::Result` types.
- Each crate declares its own dependencies. The workspace root carries none:
  it holds `[workspace.dependencies]` for version pinning only, and a version
  there is inherited, never used at the root.
- Employ strong typing for concepts like Nix store paths and hashes rather than
  passing `String` or `PathBuf` around.
- A deliberate simplification that cuts a real corner is marked in the code as
  `DEFER(<the trigger that makes it worth doing>): <what was deferred>` or
  `ponytail: <ceiling and upgrade path>`, never as a bare `TODO`. A deferral
  without a named trigger is rot, and the two markers are harvested by
  different commands, so use the one that fits rather than translating between
  them.

## Implementation notes

- See [the roadmap] for remaining work.
- See `DEFER(...)` and `ponytail:` comments in code for open questions and the
  conditions that would reopen them; `TODO:` survives in a few inherited
  comments and is not the mechanism this project uses.

[the roadmap]: ./docs/ROADMAP.md
