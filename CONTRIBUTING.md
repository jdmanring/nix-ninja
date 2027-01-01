# Contributing

Contributions should be made via pull requests. Pull requests will be reviewed
by one or more maintainers and merged when acceptable.

Work is tracked in [the roadmap](./docs/ROADMAP.md), which lists the open items
and the known faults. [Project status](./docs/STATUS.md) says what a clone lets
you check, and [the release policy](./docs/RELEASE_POLICY.md) what a version
number means. For a bug, [open an
issue](https://github.com/jdmanring/nix-ninja/issues/new/choose); the template
asks for the failing derivation and its log. For a question, or before a large
change, start a
[discussion](https://github.com/jdmanring/nix-ninja/discussions).

A change belongs in a pull request with one purpose. A fix comes with a test
that fails without it.

By taking part you agree to
[the project's code of conduct](./CODE_OF_CONDUCT.md).

## A first fix: a file that a tool reads

This is the most common fault. A package builds with ninja, and with nix-ninja a
step stops with a missing file, although the file is there. The command read it
and the build file does not say so. The driver has to find it: the part that does
this for one tool is called a reader.

1. Find the step. The `nix-ninja: FAILED <output>` line names it, and its last
   word decides how: `(derivation <path>)` means `nix log <path>` shows the
   command and the file that is missing, and `(no derivation was produced)` means
   the driver refused to derive the step, so the `caused by:` lines are all there
   is. `nix-ninja: ABORTED` names no derivation; it gives the count.
2. Look whether the tool has a reader. They are in `crates/nix-ninja/src/task/`,
   a group of tools to a file, and the older ones in `task.rs`. Each is
   called from `new_task` in `task.rs`. With the name of your tool in place of
   `flatc`, `grep -rn 'fn flatc_' crates/nix-ninja/src/task` names its readers
   and their tests.
3. Read the tool's own documentation, or run it under `strace`, for the order in
   which it searches directories. Do not guess it from one package.
4. Write the reader as two functions, as `protoc_invocation` and
   `protoc_referenced_paths` do: one takes the command apart, the other names the
   files. In `new_task`, push its result into the `referenced` vector, which is
   what the rest of the function reads. A name is relative to the directory the
   command runs in. A name in the Nix store, or outside the project, is dropped
   without a message.
5. Add a unit test in `crates/nix-ninja`, and a case for the tool in
   `gates/reader-tool-conformance.sh`. That gate runs the real tool and compares
   the files it opened with those the driver gives to the step.
6. Build the package that failed.

A file that a command writes and does not declare is the same in the other
direction: see `undeclared_outputs` in `task.rs`.

### How to read the evidence in rows and logs

A changelog row names the package in which a fault was seen. The fix is for the
fault, and helps every package that has it. A store hash in the text shows that
two derivations are equal, and says nothing else about the package. A path that
begins with `local/` is in the private repository. You do not need it to check a
row: each names a commit, and a gate or a test that is here.

The words these documents use in a sense of their own (configuration A, B and C,
the consumer, re-key, knob, reader) are defined in
[the design notes](./docs/design.md#terms). The driver's own options and
subtools are in [the command line](./docs/cli.md).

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

These three are the fast loop, and CI's build job runs the same three.
`nix develop` gives the Rust version the project pins; another one may format
differently.

```sh
nix develop --command cargo test --workspace
nix develop --command cargo clippy --all-targets -- --deny warnings
nix develop --command cargo fmt --all
```

Its lint job runs one command instead, `nix flake check`, which covers more: it
builds the documentation, runs clippy with `--deny warnings` over every target,
the Rust and toml format checks, shellcheck over the scripts, the dependency
audit and the license check, the tests under nextest, and the VM tests. It needs
the daemon described below and takes a long time. `nix flake show` lists every
check it runs.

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
gates/changelog-citations.sh                 # cited commits and row dates, against the default branch
gates/status-contract.sh                     # the status page against the tree
gates/changelog-versions.sh                  # the changelog's version sequence
gates/manifest-lock.sh                       # Cargo.lock records the manifest version
gates/gate-repo-lookup.sh                    # every gate finds the repository from any directory
gates/doc-paths.sh                           # the paths, pages and settings the documents name
gates/inventory.sh                           # gates/README.md lists every gate
```

Each prints a verdict line. `duplicate-predicate-sweep.sh` exits non-zero when
it finds pairs. Each pair is for you to read and need not be a fault, so CI
looks at the text of a verdict and not at the exit status.
`changelog-citations.sh` covers every tracked Markdown document, so a stale
commit citation fails before it lands. `gates/daemon-gap-cpu-probe.sh` is a
diagnostic, not a gate: it samples running nix-daemon workers and prints no
`PASS` or `FAIL`, so it is run by hand.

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
5. If several checks feed one verdict line, add a `--self-test` that breaks a
   copy of the gate's subject once per check and requires a refusal for each,
   as `gates/doc-paths.sh` does. One check that has stopped firing is
   invisible from outside, and the self-test is what keeps it visible.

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

Builds in this store have no sandbox: it has no group of build users and runs as
you, so they see the whole file system. That is fine for iteration
and wrong for anything anyone else will consume; do not push results from it.

```sh
contrib/devstore.sh selftest        # prove the store works
contrib/devstore.sh run -- cargo test
contrib/devstore.sh stop
```

Two settings are required and both fail by appearing to blame the client:

- `trusted-users` must name you in the daemon's configuration. Without it the daemon
  discards client settings and reports `experimental Nix feature
  'ca-derivations' is disabled`, which reads as the client missing a feature
  it actually has.
- `--extra-experimental-features` must be on the daemon's own command line. It does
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

So `gh run list` and `gh issue list` show the runs and issues of the original,
without saying so. Pass `--repo jdmanring/nix-ninja` on
every `gh` call, or `gh repo set-default jdmanring/nix-ninja` once. The GitHub
web UI is unaffected; only the CLI.

## Conventions

- Use proper Rust error handling with `anyhow::Result` types.
- Each crate declares its own dependencies. The workspace root carries none:
  it holds `[workspace.dependencies]` for version pinning only, and a version
  there is inherited, never used at the root.
- Employ strong typing for concepts like Nix store paths and hashes rather than
  passing `String` or `PathBuf` around.
- A comment gives the reason the code cannot show, in normal sentences. When it
  was found out, and by whom, is in git.
- A commit message says what was wrong, what the fault caused, and what the
  change does, in that order, and carries no attribution trailer and no date.
  `git log` shows the shape.
- A deliberate simplification that cuts a real corner is marked in the code as
  `DEFER(<the trigger that makes it worth doing>): <what was deferred>` or
  `ponytail: <ceiling and upgrade path>`, never as a bare `TODO`. A deferral
  without a named trigger is rot, and the two markers are harvested by
  different commands, so use the one that fits rather than translating between
  them.
- A fence holding commands is tagged `sh`, one holding settings to paste into
  a config file is tagged `ini`, and one holding output, an error, or a line
  quoted out of a log is left untagged, so a reader knows whether to type it.
  Steps are numbered in the order they are run, and a page that says `step 4`
  carries a step 4. Emphasis is carried by the wording of the sentence, never
  by capitals or by a heading that lost its level. `gates/doc-paths.sh` refuses
  an untagged block of commands, a step that points at nothing, and a run of
  capitals in prose.

## Implementation notes

- See [the roadmap] for remaining work.
- See `DEFER(...)` and `ponytail:` comments in code for open questions and the
  conditions that would reopen them; `TODO:` survives in a few inherited
  comments and is not the mechanism this project uses.

[the roadmap]: ./docs/ROADMAP.md
