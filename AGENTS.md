# AGENTS.md

For AI assistants. Part 1 is for helping someone use nix-ninja, part 2 for
changing its code. Follow the steps in order and run the commands as written.

## What it is

nix-ninja builds C and C++ projects with Nix, one Nix build per source file.
After an edit only the changed files compile again, and a build that was killed
goes on from the files it had finished. It takes the place of `ninja`, so it
works with CMake, meson and whatever else writes a `build.ninja`.

It does not fit when the person

- is on macOS or Windows: only Linux is supported (`x86_64`, `aarch64`);
- has no Nix, or a Nix older than 2.36.0;
- wants the fastest build from scratch: plain ninja is faster there.

If one of these holds, say so and stop. Do not try to work around it.

## Part 1: using it

### Step 1: is the machine ready?

```sh
nix store info                      # "Version:" must be 2.36.0 or newer
```

nix-ninja needs experimental features of Nix, and they must be in the
configuration of the Nix DAEMON. Passing them on the command line is not enough,
and `nix config show` may not show what the daemon has. So first run step 2. If
it works, the machine is ready. If it fails, set the machine up like this and
run step 2 again:

- NixOS: import `nix-ninja.nixosModules.default` and set
  `nix-ninja.enable = true;`.
- Other Linux: add these two lines to `/etc/nix/nix.conf`, then restart the
  Nix daemon. Both need root: show them to the person and let them decide.
  [Step 2 of the README](README.md#start) has the restart command for systemd
  and for s6, and says why the daemon has to be idle for it.

  ```ini
  extra-experimental-features = nix-command flakes dynamic-derivations ca-derivations recursive-nix
  extra-system-features = builder-rpc-v0 recursive-nix
  ```

### Step 2: does the example build?

Each command here works by itself. Copy it whole: a setting made in one shell
is lost if your next command runs in another.

```sh
"$(nix --extra-experimental-features "nix-command flakes dynamic-derivations ca-derivations recursive-nix" build --no-link --print-out-paths github:jdmanring/nix-ninja#legacyPackages.x86_64-linux.example-cmake-hello)/hello"
```

It builds an example, runs the program `hello` in what was built, and ends with
`Hello dynamic derivations!`. Without that line it did not work or is still
running; do not go on.

On ARM write `aarch64-linux`. The first run also builds nix-ninja, which takes
minutes. Go on only when this works: a failure here is the machine's setup, not
the person's project.

### Step 3: build the project

First look at the files at the top of the project. They decide BUILDER:

| there is a file | BUILDER is |
|---|---|
| `CMakeLists.txt` | `mkCMakePackage` |
| `meson.build` | `mkMesonPackage` |
| either, and the project has Fortran modules or C++20 modules | `mkRecursivePackage`; it takes other arguments, so read [Packaging](docs/packaging.md#which-builder) first |

Then find the libraries the project needs: `find_package(...)` and
`pkg_check_modules(...)` in `CMakeLists.txt`, `dependency(...)` in
`meson.build`. Each has to be in LIBRARIES, with its name in nixpkgs:
`pkgs.zlib`, `pkgs.openssl`. Leave LIBRARIES empty if there are none.

Put this in `flake.nix` at the top of the project. Replace the three words in
capitals; the text does not work without that. NAME is a name you choose. On an
ARM machine write `aarch64-linux` in place of `x86_64-linux`.
For a meson project "packer" that needs zlib, the three lines become
`(pkgs.mkMesonPackage {`, `name = "packer";` and `buildInputs = [ pkgs.zlib ];`.
For a CMake project "packer" that needs zlib, `(pkgs.mkCMakePackage {`,
`name = "packer";` and the same `buildInputs`. `nativeBuildInputs` is copied as
it stands: `pkg-config` is harmless when the project does not call it, so there
is nothing to remove.

`mkRecursivePackage` differs from those two in three ways, and the snippet
above does not work for it unchanged. It has no `.target` attribute, so the
line ends `})` and not `}).target`; it takes a `target` argument that has no
default, which is the name of the target to build, as `"all"` or a program's
name; and `install` is a shell command rather than a boolean, defaulting to
`mkdir -p $out/bin && cp <target> $out/bin/`. The snippet's `install = true;`
has to go: here that argument is a string, and a boolean in its place stops the
build on a coercion error.
[Packaging](docs/packaging.md#arguments) has its rows.

```nix
{
  inputs.nix-ninja.url = "github:jdmanring/nix-ninja";
  outputs = { self, nix-ninja }:
    let
      system = "x86_64-linux";
      pkgs = import nix-ninja.inputs.nixpkgs {
        inherit system;
        overlays = [ nix-ninja.overlays.internal ];
      };
    in {
      legacyPackages.${system}.default-package = (pkgs.BUILDER {
        name = "NAME";
        src = ./.;
        install = true;
        nativeBuildInputs = [ pkgs.pkg-config ];
        buildInputs = [ LIBRARIES ];
      }).target;
    };
}
```

Run these in the top directory of the project. It has to be a git repository,
and the files the build reads have to be added to it: Nix copies the tree git
tracks, so a `CMakeLists.txt` left untracked is not there, and the build says the
source directory holds no CMakeLists.txt. `git init` is needed once in a project
that is in no repository yet. What follows `#` names the thing to build, as
`flake.nix` calls it: keep it.

```sh
git init    # once, in a project that is in no repository yet
git add .   # flake.nix, and every file the build reads
nix --extra-experimental-features "nix-command flakes dynamic-derivations ca-derivations recursive-nix" build --print-out-paths .#default-package
```

It prints the path of what was built, and `result` in the same directory is a
link to it. Programs are in `bin/` there. The project's build file has to say
what is installed: `install(TARGETS ...)` for CMake, `install: true` for meson.
A project that installs nothing is given one target instead, with
`target = "NAME";` in place of `install = true;`. That result holds the one
file at its build path, not under `bin/`.

[Packaging](docs/packaging.md#arguments) lists every argument. Do not guess one.

### When it fails

| the message has | the cause | do this |
|---|---|---|
| `does not provide attribute` | the command was not copied whole, `flake.nix` has another name than the command, or Nix kept an evaluation made before the features were on | copy it whole and compare the names, then step 1. If it stays, add `--no-eval-cache` to the command, which rules out the cached evaluation |
| `experimental Nix feature '...' is disabled` | it is missing in the daemon's configuration | step 1, then restart the daemon |
| `builder-rpc-v0` and a missing system feature | the daemon does not list it, or is too old | step 1 |
| `Operation 46 not allowed` | Fortran or C++20 modules | `mkRecursivePackage` |
| `Cannot build '...-ninja-build-NAME.drv'` | the step that makes `NAME` failed; the source may have an error | read the compiler's error above it, or run the `nix log` line it prints |
| `Dependency "..." not found` or `Could NOT find ...` | a library is missing in LIBRARIES | step 3 |
| `BUILDER` or `LIBRARIES` | a word in capitals was not replaced | step 3 |
| `is not tracked by Git` | the files were not added, or the directory is in no repository | `git init` once, `git add .`, then build again |
| `does not appear to contain CMakeLists.txt`, or a file of the project is missing | only `flake.nix` was added, so Nix's copy of the tree lacks the rest | `git add .`, then build again |
| `--materialize ...: No such file or directory` | the project installs nothing | name one target instead: `target = "NAME";` in place of `install = true;`, where NAME is what `add_executable` or the meson target calls it. Or ask the person whether to add the install line of step 3 to the build file |
| `1 dependency failed` | an earlier step failed | find that step's own error, higher up |
| `resolved to a path outside the Nix store` | the driver looked up a tool it needs and PATH found it outside the store. Six it cannot run without: `bash`, `coreutils`, `nix`, `patchelf`, and its own two programs `nix-ninja` and `nix-ninja-task` where the builder knobs are unset. For a step that names a compiler it also needs `cc`; the rest it uses only when they are there (`sed`, `awk`, `grep`, `m4`, `xxd`, `nm`, `readelf`, `ldd`) and an unresolved one contributes nothing. This happens only outside a derivation, from a shell | run the driver from a `nix shell` that provides it (see "Without a package" in Packaging), or build inside the package |
| `Failed to find NAME: cannot find binary path` | `NAME` is a tool the DRIVER needs and PATH does not have, which is the same fault as the row above from the other side | run it from the `nix shell` of Packaging's "Without a package" |
| `No such file or directory` for a file the project has, inside a step | the build file does not declare that file, so the step never received it | see below |
| a file not found in a step, though the project has it | perhaps a defect of nix-ninja | see below |

These warnings are harmless. Do not try to fix them: `Ignoring dynamic
derivation`, `srcOnly: stdenv not provided`, `'system' has been renamed`,
`Git tree ... is dirty`.

If the project builds with plain `ninja` and not with nix-ninja, that is a
defect here. Do not patch the project to hide it. Offer the person to
[open an issue](https://github.com/jdmanring/nix-ninja/issues/new/choose) with
the failing `.drv` path and its `nix log`, and let them send it.

### Do not

- turn off the Nix sandbox, or use `--allow-host-commands`, to get past an error;
- run `nix-collect-garbage` during a build or before it is finished: it deletes
  the finished steps;
- report `nix-ninja --version` as the version: it answers `1.10.0` on purpose,
  the ninja version that CMake and meson ask for. Use
  `nix-ninja --nix-ninja-version`;
- say what is supported from memory: [the status page](docs/STATUS.md) says it.

## Part 2: changing the code

```sh
nix develop --command cargo test --workspace
nix develop --command cargo clippy --all-targets -- --deny warnings
nix develop --command cargo fmt --all
```

All three have to pass. Then read [CONTRIBUTING](CONTRIBUTING.md) before opening
a pull request: a fix comes with a test that fails without it.

| to change | look in |
|---|---|
| how a build step becomes a Nix build | `crates/nix-ninja` |
| what runs inside a step | `crates/nix-ninja-task` |
| how included headers are found | `crates/deps-infer` |
| which other files a tool such as `protoc` or `moc` reads | `crates/nix-ninja/src/task/`, one file for each family of tools; `grep -rnE 'fn [a-z0-9_]*protoc' crates/nix-ninja/src` finds one tool, here `protoc` |
| what is placed in the build directory at the end | `crates/nix-ninja/src/local.rs` |
| how it talks to the Nix daemon | `crates/nix-builder-rpc-client` |
| the package builders | `modules/flake/pkgs` |

- Every page this repository publishes is listed in [README's Documents
  table](README.md#documents). Start there when a question is not answered
  below.
- An edit to `crates/nix-ninja-task` makes every user build everything again.
  Make one only where the change cannot be in `crates/nix-ninja`.
- `vendor-n2` is another project's code, under its own license.
- [The path of a build](docs/design.md#the-path-of-a-build) names the function for
  each step from the `build.ninja` to the finished file. The same page explains
  the terms.
- [The known faults](docs/ROADMAP.md#known-faults) are the list to compare a
  failure with before you look for a new cause.
- [The driver's command line](docs/cli.md) says what its own options and
  subtools do, and which of them change nothing.
- To say which test script a change needs, read [the gates](gates/README.md);
  a fix comes with a gate that fails without it.
- If you use the `gh` CLI here, pass `--repo jdmanring/nix-ninja` on every
  call: with two remotes it otherwise answers about the original project
  ([CONTRIBUTING](CONTRIBUTING.md#the-gh-cli-reads-the-wrong-repository-here)
  says why).
