# Packaging with nix-ninja

Three functions build a package through the driver. They are in the flake's
overlay, `overlays.internal`, and every example in this repository is built with
them. This page says which one to use, what each takes, and what a failure
looks like. How the driver works is in [the design notes](design.md).

## The host

On NixOS, import the module this flake exports:

```nix
{
  imports = [ nix-ninja.nixosModules.default ];
  nix-ninja.enable = true;
}
```

It sets the features below and takes the Nix revision this flake pins. The VM
tests boot a machine configured with it and nothing else. A machine that is not
NixOS needs the same lines in the daemon's own `nix.conf`, and the daemon
restarted; a client that passes the features on its command line does not
supply them.

```ini
extra-experimental-features = nix-command flakes dynamic-derivations ca-derivations recursive-nix
extra-system-features = builder-rpc-v0 recursive-nix
```

[The status page](STATUS.md#what-is-supported) says which Nix versions have
been tested.

### Settings that make builds faster

Every compile and link is a Nix build of its own, so what Nix does once per
build counts. It matters for a package of many short steps, and little for one
whose compiles take seconds.

- `build-poll-interval = 1`. Nix locks a step's output, lets go and locks it
  again, and when a builder started in between still holds the first lock it
  sleeps this long. The default is 5 s, which shows in a
  package of many short steps. The NixOS module sets it.
- `substituters`: Nix asks every cache listed about every step it has not
  built, and waits for the answer. cache.nixos.org never has one, and
  asking it can take longer than a short step itself. A cache you fill yourself
  is worth asking. For a large build whose toolchain is
  already in the store, name only that one.
- `cores` is how many steps a package runs at once, and `max-jobs` how many
  packages build at once. Their product is the number of compilers.

## Which builder

| | `mkMesonPackage` | `mkCMakePackage` | `mkRecursivePackage` |
|---|---|---|---|
| build system | meson | CMake | CMake |
| needs | `builder-rpc-v0` | `builder-rpc-v0` | `recursive-nix` |
| the package derivation | writes the build graph and ends; Nix builds the tasks after it | the same | stays open while its tasks build, then installs |
| result | the `target` attribute | the `target` attribute | the package itself |
| evaluating the result needs | `dynamic-derivations` | `dynamic-derivations` | nothing beyond a stock Nix |
| Fortran modules, C++20 modules | refused | refused | built |
| installing | `install = true` | `install = true` | a shell snippet you write |

Start with the builder for your build system. Use `mkRecursivePackage` when the
project generates a file that ninja has to read before it can order the build
(`dyndep`, which Fortran and C++ modules use): the first two may not build
anything while they write the graph, so they fail there with
`Operation 46 not allowed`.

A package that wants neither can set `NINJA` or `CMAKE_MAKE_PROGRAM` to
`nix-ninja` in its own derivation with `requiredSystemFeatures =
[ "recursive-nix" ]`. `mkRecursivePackage` does this for a
CMake project, adds the tools a step needs, and builds one target.

## A package

```nix
{
  inputs.nix-ninja.url = "github:jdmanring/nix-ninja";
  outputs = { self, nix-ninja }:
    let
      pkgs = import nix-ninja.inputs.nixpkgs {
        system = "x86_64-linux";
        overlays = [ nix-ninja.overlays.internal ];
      };
    in {
      legacyPackages.x86_64-linux.hello = (pkgs.mkCMakePackage {
        name = "hello";
        src = ./.;
        install = true;
      }).target;
    };
}
```

From that directory, where the attribute above now lives:

    nix build .#legacyPackages.x86_64-linux.hello

The attribute goes under `legacyPackages` because it is an output of a
derivation that does not exist until the build runs, which `nix flake check`
does not accept under `packages`. A `mkRecursivePackage` result is an ordinary
derivation and can go under either.

A source of `./.` is copied by Nix from Git, so the tree has to be a
Git repository and every file the build reads has to be added to it. A
`CMakeLists.txt` left untracked makes the build say the source directory
holds none. An archive is unpacked instead, and its single top-level
directory becomes the source.

## Without a package

To use the driver in a source tree of your own, as you would use ninja, open a
shell that has both of its programs and the tools of the build. Run this in the
clone of nix-ninja:

```sh
nix shell .#nix-ninja .#nix-ninja-task \
  nixpkgs#{bash,coreutils,patchelf,binutils,gcc,meson}
export NINJA=nix-ninja
```

Then build the project, here with meson:

```sh
meson setup build
meson compile -C build
```

For CMake, take `cmake` in place of `meson`, and name the driver when you
configure:

```sh
cmake -G Ninja -DCMAKE_MAKE_PROGRAM=nix-ninja -B build
cmake --build build
```

Every tool has to come from the Nix store, `nix` itself among them. For another
the driver stops with `resolved to a path outside the Nix store`. A tool that is
not there at all gives `cannot find binary path`.

## Arguments

All three pass what they do not use on to `stdenv.mkDerivation`, so
`buildInputs`, `patches`, `postPatch` and the rest work as usual.

`mkMesonPackage` and `mkCMakePackage`:

| argument | meaning |
|---|---|
| `name`, or `pname` and `version` | the package's name |
| `src` | the source, a path or an archive |
| `target` | one ninja target that makes one file. The result is a directory holding that file at its build path |
| `targets` | a list of targets, phony ones included. The result holds their files, each at its build path |
| `install` | `true` builds `all` and runs the project's own install into the result |
| `nativeBuildInputs` | added to the tools the builder supplies |
| `preConfigure` | runs after the builder's own, so it can override what that exports |
| `useConfigureCache` | `true` configures in a derivation of its own, so a source edit does not run configure again. Default `false` |
| `configureSourceFilter` | with the cache: a function from `src` to the source configure sees. The default keeps every file name and empties the files that are not build-system files; a package whose configure reads another file needs this |
| `cmakeFlags`, `mesonFlags` | as in nixpkgs. For CMake they follow the builder's own, and a later `-D` wins |

Set exactly one of `target`, `targets` and `install`; anything else is refused
at evaluation. The configure cache is refused, with the reason, for a package
that replaces the configure phase, builds somewhere the two derivations do not
share, or chooses its own source root:

| builder | refused, with the reason |
|---|---|
| both | `configurePhase`, which the cached path replaces |
| `mkMesonPackage` | `dontUseMesonConfigure`, which leaves the configure derivation no build directory; an absolute `mesonBuildDir` |
| `mkCMakePackage` | `dontUseCmakeConfigure`, for the same reason; `dontUseCmakeBuildDir`, which builds inside the source tree; a `cmakeBuildDir` that is absolute or climbs out of the tree; `sourceRoot` or `setSourceRoot`, since CMake writes the source root's absolute path into every file it generates |

`mkRecursivePackage` takes `name` (required: there is no `pname` and `version`
fallback), `src`, `target`, `nativeBuildInputs`, `preConfigure` and
`cmakeFlags` with the same meaning, and `install`, which here is the shell
text of the install phase (default: copy `target` into `$out/bin`).

Settings the driver reads from the environment are derivation attributes here:
`NIX_NINJA_PASS_ENV = "MY_VAR"` on the package reaches the driver that builds
it. [The design notes](design.md#environment-variables-the-driver-reads) list
them.

## When a build is killed

Run the same command again. Each finished step is already in the store, so Nix
does not build it again; only the steps that were running are lost. A package
that was still open starts over: it unpacks, configures and writes its steps
again, which on a large project takes minutes. `mkRecursivePackage` stays open
until its last step is built, the other two only until their steps are written.
A garbage collection in between can delete the
finished steps, since nothing refers to them until the package is built.

`NIX_NINJA_DISCOVERY_CACHE_DIR` shortens that second start. It names a directory
that outlives the build, where the driver keeps the headers it found and the
steps it wrote. Inside a Nix build the directory has to be one the daemon maps
into the sandbox.

## When it fails

- **`does not provide attribute`** for a name under `legacyPackages`: the
  evaluating Nix lacks `dynamic-derivations`. It also remembers the answer for
  that revision of the source: once the feature is on, evaluate with
  `--no-eval-cache`, or the message stays. A user's own
  `~/.config/nix/nix.conf` replaces the features of `/etc/nix/nix.conf`.
- **`experimental Nix feature '...' is disabled`** although the client passes
  it: the daemon's own `nix.conf` lacks it.
- **A required system feature is missing**, with `builder-rpc-v0` in the
  message: the daemon does not list it, or is a Nix without the protocol.
- **`nix-ninja: FAILED <output>`** is one failed step, and the last line about
  it decides where to look. `(derivation <path>)` means read that derivation's
  log, `nix log <path>`, which holds the command's own words; `(no derivation
  was produced)` means the driver refused to write one, so that log does not
  exist and the `caused by:` lines under it are all there is.
- **`nix-ninja: ABORTED`** names no derivation: it gives the count and points at
  the `FAILED` lines above it. A failure the driver reports as an abort rather
  than a failed step carries its own error there, with the causes under it.
  Either way the package's own log says only that a dependency failed.
- **`refused command: <the first 400 characters>`** under a failure is the
  driver declining to derive that step rather than the compiler failing. Either
  the step names a compiler or binutils program and `cc` is not on PATH, or a
  file the step writes is one the driver knows how to name and the command's
  arguments are not the ones it reads. The line stops at 400 characters, so
  the command in full is read from the rule in the build file.
- **A file not found inside a task** that exists in the source tree: the build
  file does not declare it. Ninja finds such a file because it shares one
  directory; a task sees only its inputs. If the project builds with ninja, the
  driver is expected to find it, and a report is welcome.
- **`does not appear to contain CMakeLists.txt`**, or `is not tracked by Git`:
  the source is a directory, and Nix copied only what Git tracks. Run
  `git init` once and `git add .`, then build again.
- **`the cached configuration is stale`**: configure read a file the cache had
  emptied. Name it in `configureSourceFilter`.
