# nix-ninja

A package built with [Nix][nix] is normally one builder compiling all of it in a
single run, keeping only the finished package. nix-ninja reads the plan CMake or
meson writes for [Ninja][ninja-build] and makes each step a Nix build of its own,
so no finished work is lost: every compiled file is kept and a later build
reuses it rather than compiling it again.

[![CI](https://github.com/jdmanring/nix-ninja/actions/workflows/ci.yml/badge.svg)](https://github.com/jdmanring/nix-ninja/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/github/license/jdmanring/nix-ninja)](LICENSE)

<!-- NO_BADGE: release -->

- **A stopped build goes on where it was.** Each finished step is kept.
- **A small edit is a small build.** A changed source file compiles one file and
  links again.
- **Finished files can be shared** through a Nix binary cache.

**State:** under development, and Linux only. Real packages build with Nix's
experimental features, and it runs on neither macOS nor Windows.

| You want to | Go to |
|---|---|
| know whether it fits | [When to use it](#when-to-use-it) |
| try it | [Start](#start) |
| repair a problem | [If it fails](#if-it-fails) |
| build a project of your own | [Packaging](docs/packaging.md) |
| let an AI assistant do it | [AGENTS.md](AGENTS.md) |

## When to use it

Use it for a C or C++ package that you build with Nix, when the package is large
and you often stop, change or repeat its build.

Do not use it when:

- **You do not use Nix.** Plain [Ninja][ninja-build] keeps its build directory
  and is faster.
- **The package is small.** From scratch, nix-ninja took 1.5 to 6.3 times as
  long as Ninja on the three small projects that were measured.
  [The comparison](docs/ROADMAP.md#07-the-comparison) has all numbers.
- **You need macOS or Windows.** Only Linux is supported.

## Requirements

- A project that CMake or meson builds. The plan the driver reads is the
  one those two write, and each has a package builder of its own; nothing
  else has been tried.
- Linux on `x86_64` or `aarch64`. Most testing is done on `x86_64`.
- Nix 2.36.0 or newer. 2.35.6 is too old: its daemon lacks the
  `add-to-store-scanning` feature the driver needs. `nix --version` shows the
  client, and step 1 changes the DAEMON, so read the daemon's version with
  `nix store info`, whose `Version:` line is the one that has to be new
  enough.
- The right to change the configuration of Nix on that machine.

[The status page](docs/STATUS.md#what-is-supported) says what was tested, and
with which version.

## Start

1. Add these lines to `/etc/nix/nix.conf`. On NixOS, use
   [the module](docs/packaging.md#the-host) in place of this step and the next.

   ```ini
   extra-experimental-features = nix-command flakes dynamic-derivations ca-derivations recursive-nix
   extra-system-features = builder-rpc-v0 recursive-nix
   ```

   Write both lines with their `extra-` prefix. A line spelled without it,
   `experimental-features`, replaces the list instead of adding to it, so a
   feature the machine already had is dropped without a word. That matters
   most in `~/.config/nix/nix.conf`, which takes precedence over
   `/etc/nix/nix.conf`: if that file already has a plain
   `experimental-features` line, change it to the `extra-` form rather than
   adding a second line. To undo all of this later, remove the two lines and
   restart the daemon as step 2 shows. Nothing else on the machine is changed.

   The experimental features are what the driver is written against. Of the two
   system features, `recursive-nix` is what lets a build start another
   build, which is how the driver builds inside a derivation, and
   `builder-rpc-v0` is the protocol it submits a build's steps through.
   [The terms](docs/design.md#terms) name the configuration each one enables.

2. Restart the Nix daemon, the background program that runs the builds. On a
   system with systemd:

   ```sh
   sudo systemctl restart nix-daemon
   ```

   On an init system without `systemctl` the service has another name. Under
   s6, which Artix uses, it is `nix-daemon-srv`:

   ```sh
   sudo s6-svc -r /run/service/nix-daemon-srv
   ```

   A restart prints nothing when it works, on either init system. Step 4 is
   where it shows: a store path means the daemon has the features, and a
   message about a disabled feature means it does not.

   `s6-svc -r` signals the supervisor, which stops the daemon and starts
   it again with the configuration it finds. Find the equivalent on another
   init system, then restart it with that system's own command. The daemon
   reads its configuration once, when it starts, so a restart is what makes
   step 1 take effect.

   Do it while no build is running. A restart during a build leaves the
   workers it already started with no one to supervise them, and the new
   daemon refuses every new client until that build ends.

3. Download nix-ninja:

   ```sh
   git clone https://github.com/jdmanring/nix-ninja
   cd nix-ninja
   ```

4. Build an example. The first time, this also compiles nix-ninja, so the run
   takes minutes rather than seconds.

   ```sh
   nix build --print-out-paths .#legacyPackages.x86_64-linux.example-hello
   ```

   It prints one line, a path that starts with `/nix/store/`. A warning,
   `Ignoring dynamic derivation`, is normal. On an `aarch64` machine, write
   `aarch64-linux` in place of `x86_64-linux`, here and in the next step.

5. Run the program that was built. It is the file `hello` under that path:

   ```sh
   "$(nix build --print-out-paths .#legacyPackages.x86_64-linux.example-hello)/hello"
   ```

   You see:

   ```
   Hello dynamic derivations!
   ```

`example-cmake-hello` is the same with CMake, and `example-header` has a header
of its own. Their sources are the folders under `modules/flake/examples/`, and
one folder can serve several attributes. The names are listed in
`modules/flake/packages.nix`, one line each, and those are the names steps 4 and
5 use.

`nix flake show` does not print them: each is a dynamic derivation's output
rather than an ordinary package, and that command prints only the ordinary
ones. For your own project, read
[Packaging with nix-ninja](docs/packaging.md).

## If it fails

| You see | Why | Do this |
|---|---|---|
| `experimental Nix feature '...' is disabled` | The daemon has not read the features. It has its own configuration, so features on your command line do not reach it | Repeat steps 1 and 2 |
| `does not provide attribute` and the name of the example | Without the experimental features the list of examples is empty. Nix also keeps the empty list in its evaluation cache | Repeat steps 1 and 2. Then add `--no-eval-cache` to the command in step 4 and in step 5 |
| `platform mismatch` | The name in the command is that of another kind of processor, or the computer is a Mac | Use the name of your processor, on Linux |
| `Operation 46 not allowed` | The project uses Fortran modules or C++20 modules, which two of the three package builders cannot build | Use [`mkRecursivePackage`](docs/packaging.md#which-builder) |

[Packaging](docs/packaging.md) explains the other messages. For a failure that is
not there, [open an issue](https://github.com/jdmanring/nix-ninja/issues/new/choose)
with the output of `nix --version` and `nix store info`, the failing derivation
and its log. For a question, start a
[discussion](https://github.com/jdmanring/nix-ninja/discussions).

## Demo

[![Recording of an incremental rebuild in a terminal](docs/demo.gif)](https://asciinema.org/a/711344)

One source file is changed, and only that file is compiled again. The recording
is the original demonstration of the project and shows an older folder layout.

## Documents

| To find out | Read |
|---|---|
| how to build a package, and what an error means | [Packaging](docs/packaging.md) |
| what is supported and tested today | [Status](docs/STATUS.md) |
| what a term such as re-key, knob or configuration B means | [Terms](docs/design.md#terms) |
| how the driver works, and the variables it reads | [Design notes](docs/design.md), which assumes [dynamic derivations](docs/dynamic-derivations.md) |
| what the driver's own options and subtools do | [The command line](docs/cli.md) |
| how headers of generated sources are found | [Dynamic dependency inference](docs/dynamic-deps.md) |
| what a Nix dynamic derivation is | [Dynamic derivations](docs/dynamic-derivations.md) |
| whether it is faster than Ninja, with the measurements | [The comparison](docs/ROADMAP.md#07-the-comparison) |
| what each milestone needs, what is met, and what comes next | [Roadmap](docs/ROADMAP.md#milestones-at-a-glance) |
| what each version changed | [Changelog](CHANGELOG.md) |
| what a version number promises | [Release policy](docs/RELEASE_POLICY.md) |
| how an AI assistant should use or change this project | [AGENTS.md](AGENTS.md) |
| which test script to run for a change, and how to add one | [The gates](gates/README.md) |
| what each benchmark record is | [Records](bench/records/README.md) |
| what became of each issue inherited from upstream | [Inherited issues](docs/todo.md) |
| how people are expected to behave here | [Code of conduct](CODE_OF_CONDUCT.md) |
| how the roadmap was decided, milestone by milestone | [The roadmap record](docs/history/roadmap-record.md) |

## Contributing

Pull requests are welcome and reviewed. [CONTRIBUTING.md](CONTRIBUTING.md) has
the commands for build and tests, and a throwaway Nix store that leaves your
system alone. [The design notes](docs/design.md) give the whole picture. For a
large change, start a
[discussion](https://github.com/jdmanring/nix-ninja/discussions) first.

| Folder | What is in it |
|---|---|
| `crates/nix-ninja` | the driver: reads the build plan and makes a Nix build of each step |
| `crates/nix-ninja-task` | runs one step inside its Nix build |
| `crates/deps-infer` | finds the headers that a source file includes |
| `crates/nix-builder-rpc-client` | talks to the Nix daemon |
| `vendor-n2/` | the parser for build plans, by Evan Martin; [VENDORING.md](vendor-n2/VENDORING.md) lists our changes |
| `gates/` | test scripts, most of them for one repaired fault each |
| `bench/` | benchmarks and their records |
| `contrib/` | the throwaway store for development |

## Security

Report a security problem in private, as [SECURITY.md](SECURITY.md) says. That
page also says what a source tree you do not trust can do.

## Origins

[PDT Partners][pdt] started nix-ninja as [pdtpartners/nix-ninja][upstream]. The
original design, the milestones `0.1` and `0.2`, and the choice of the parser
are theirs. This repository continues the project independently, and offers its
progress back if it is wanted. The main branch there last moved in July 2026.

The code here is written with the assistance of AI tools.

## License

[MIT](LICENSE). The copyright of the work PDT Partners did is theirs, and the
copyright of the work in this repository belongs to James Manring. You may use
nix-ninja in a product that you sell, as long as you keep the license text.
The parser in `vendor-n2/` has its own license, Apache-2.0.

[nix]: https://nixos.org/
[ninja-build]: https://ninja-build.org/
[pdt]: https://github.com/pdtpartners
[upstream]: https://github.com/pdtpartners/nix-ninja
