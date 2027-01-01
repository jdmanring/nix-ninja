# The driver's command line

`nix-ninja` stands in for `ninja`, so in ordinary use CMake or meson calls it
for you. This page is for the times you call it yourself: producing a
compilation database, reading the derivation one target becomes, or finding out
why an option you passed did nothing.

Terms (driver, task, edge, DRV mode, configuration A and B) are defined in
[the design notes](design.md#terms). How a step's output is kept is under
[what a step prints](design.md#what-a-step-prints).

## Where it reads and writes

The finished steps are in the Nix store, which is content addressed, so the
driver keeps no record of its own to mark a step current or to sweep: it derives
each step again from the build plan.

It does write ninja's two records, `.ninja_log` and `.ninja_deps`, into the
build directory once placement has finished (`ninja_state.rs`). They are for
other tools rather than for the driver: a caller that asks real ninja whether the
tree is up to date (`ninja -n`, meson-python's editable install) gets its answer
from them, and without them every edge reads as dirty. An edge is recorded only
when this run placed every one of its outputs, and each record claims no more
than that, so a record that is wrong shows ninja work to do rather than hiding
it. A failed run records nothing.

Neither file is read back to decide what to build, which is why the four
subtools listed under [accepted and ignored](#accepted-and-ignored) answer
nothing.

Beside ninja's records the driver keeps its own, under `.nix-ninja-state/<hash
of the build directory>/`: at `NIX_BUILD_TOP` inside a Nix build, in the build
directory otherwise, keyed by the build directory either way so two trees in one
build share nothing. `emitted.v1` is the derivation of each step, `made.v1`
when each step last ran and by which command, `configure.v1` what the build
directory held when the first pass walked it, `aside/` the files moved out of
the way of a step's own output, `removed-dirs` the directories taken away since
that walk, and `placing` the time a run began placing, deleted when it finishes,
so one left behind says a run was killed and which files it had already placed.
A pass after the first keeps further records beside these, keyed the same way.
The resolve cache is `.nix-ninja-resolve-cache.v1` in the build directory, the
NAR stamps are `.nix-ninja-nar-stamps.v1` at `NIX_BUILD_TOP`, and a directory
named by `NIX_NINJA_DISCOVERY_CACHE_DIR` holds
`.nix-ninja-discovery-cache.v1`. `is_state_dir` keeps the state directory and
the stamps out of the driver's own walks and out of what a step declares.

## Options

`-t list` prints every subtool. The rest of this table is what the flags do
to a build.

| option | effect |
|---|---|
| `-C DIR` | change to `DIR` before reading anything, as ninja does |
| `-f FILE` | the build file to read. Default `build.ninja` |
| `-j N` | steps at a time. `0` (the default) is the core count, as ninja means it |
| `-k N` | `1` (the default) stops at the first failed step. Any other value continues, which is the same as `NIX_NINJA_KEEP_GOING=1`. The COUNT is not honored: `-k 5` continues without limit, as `-k 0` does |
| `-l N` | the one-minute load average at which to admit less. `0`, the default, is off. At or above `N` the driver admits one step at a time until the load falls below it; below `N`, `-j` applies unchanged. It warns when given: load average counts processes waiting on the daemon, which this driver creates, so it reads high while no processor is starving |
| `-v`, `--verbose` | print what each step's command wrote, on stdout. The command itself is not echoed. Off by default. See [why this is not cosmetic](#why-verbose-output-matters) |
| `--version` | print `1.10.0`, the ninja version CMake and meson read to decide what they generate. It is not this project's version |
| `--nix-ninja-version` | print this project's version, the one `Cargo.toml` carries |
| `--system SYSTEM` | the system string written into every derivation, such as `aarch64-linux`. `NIX_NINJA_SYSTEM` is read next, then the host |
| `--allow-host-commands` | let a step that runs a program from outside the store leave the sandbox. Off by default. The daemon honors it only under `sandbox = relaxed` |
| `--store-dir DIR` | the Nix store. Default `/nix/store`, from `NIX_STORE` |
| `-t TOOL` | run a subtool instead of building |

`--help` omits nine flags, each for a reason. Three are hidden because a
package builder sets them rather than a person: `--is-output-derivation`
(`NIX_NINJA_DRV`) selects the output-derivation route, `--collect`
(`NIX_NINJA_COLLECT`) hands back one directory holding the files of every
requested target at their build paths, so a target may be phony, and
`--install COMMAND` (`NIX_NINJA_INSTALL`) runs COMMAND in the build tree with
every built file placed and hands back the `$out` it fills.
[Packaging](packaging.md) shows the builders that set them, and
[the design notes](design.md#terms) name the route each selects. The other six
are ninja's: `-j`, `-k` and `-l` set something and are in the table above,
where `--quiet`, `-d` and `-w` change nothing and are under
[accepted and ignored](#accepted-and-ignored). Generators pass them unasked, so
hiding them keeps `--help` to the flags a person chooses. All nine are still
accepted, so a flag missing from that list is missing from the short list and
not from the command line.

A target named after `--` (or as the last argument) is what to build. With no
target the driver builds the `default` statements of the build file, as ninja
does.

### Why verbose output matters

Without it, a step's output exists only in its own log, `nix log <drv>`. With
it, the step declares its transcript as one more output and the driver prints
it.

This is not a convenience flag. CMake compiles a probe with `-v -Wl,-v` and
parses the build output for the link line, its only source of
`CMAKE_<LANG>_IMPLICIT_LINK_LIBRARIES`. A build tool that accepts `-v` and
prints nothing records an empty list and then fails every Fortran link for want
of `-lgfortran`. A command that fails has no outputs, so its transcript is
lost with it; the driver runs it once more to print it, and a failed command
under `-v` can therefore run twice.

## Subtools

| subtool | what it does |
|---|---|
| `-t list` | list the subtools |
| `-t drv TARGET` | print the derivation one named target becomes, as JSON in `nix derivation show`'s shape |
| `-t compdb [RULES]` | print a compilation database, JSON, on stdout |
| `-t dynamic-task FILE` | the builder of a dynamic task derivation. You do not run this; the driver re-enters itself |

### -t drv

The derivation printed is the target's own, never its producers'. A target
resolves to several files and a phony target to files with other names, so
the driver accepts the name resolving to one derivation and refuses a target
that spans several, naming that fact rather than printing the first.

`-t drv` emits without building. It cannot therefore show a
narrowed compile, which exists only after a real drive, or anything an
emission decides at build time. To see a derivation that was really driven,
read the pass record: `.nix-ninja-state/<hash of the build directory>/emitted.v1`,
under `$NIX_BUILD_TOP` inside a build and in the build directory otherwise.

### -t compdb

`-t compdb` answers meson, which sends `-t compdb -x <rules>` to any build
tool that advertises ninja 1.9 or later.

- **`-x`** expands a response file into the command it names. Without it the
  entry names the response file, as ninja's own does.
- **RULES are not honored.** The driver cannot filter entries by rule name and
  says so on stderr; it emits every edge that asks for dependency scanning
  instead. Entries are keyed by file, so a superset is safe to consume.

Both the entry count and the refusal to filter go to stderr; the database is the
only thing on stdout.

## Accepted and ignored

These are accepted because something real passes them, and they change nothing
here.

| option | why it exists |
|---|---|
| `--quiet` | the driver's own lines are already progress or errors on stderr, and refusing the flag would exit 2 having built nothing |
| `-d MODE` | ninja's debug modes do not exist here. This tree's diagnostics are `NIX_NINJA_DIAG` and its neighbors, in the design notes' environment table |
| `-w FLAG` | warning adjustments. `-w dupbuild=err` asks for duplicate build statements to be an error and is ignored, so this driver is more permissive than the ninja the caller thinks it is running |
| `-t restat`, `-t clean`, `-t cleandead`, `-t recompact` | all four manage ninja's local records, which the driver writes and never reads back. `-t restat` also accepts paths that do not exist, which CMake passes |

An unknown `-t` name is refused with a message naming `-t list`.

## What is data and what is a message

stdout is data: `--version`, `--nix-ninja-version`, `-t list`, `-t drv`'s
JSON, `-t compdb`'s JSON, and a `-v` build's step output. A line the driver
means for a person to read is a message, and a message goes to stderr opening
with `nix-ninja:`, `nix-ninja-task:` or `nix-ninja-dynamic-task:`, so a log
line says which of the three wrote it. A script may read stdout and ignore
stderr, which is what the split is for.

The driver does not yet hold that rule everywhere, and `stdout-contract-sweep.sh`
holds the count rather than the rule: 28 diagnostics still print to stdout, four
of them the progress lines of `-t dynamic-task` and twenty-four in the task
binary behind conditions no fixture in the corpus meets. Moving those twenty-four
re-keys every banked compile in a consumer's store, so the repair is owed to a
batch. Inside a derivation it is latent rather than live, since a builder's two
streams reach the same derivation log and the `-v` transcript is written from
the child's pipes. Where it matters, read the prefix and not the stream.

Run outside a build, the mode is [configuration A](design.md#terms): the driver
has each step built by the daemon and links the results into the build
directory. A step's command runs inside its own derivation either way.

## What it exits with

| code | meaning |
|---|---|
| `0` | every target was built, a subtool answered, or `--help` printed the usage |
| `1` | the run failed: an edge failed, a subtool name none of `-t` accepts, or the driver could not finish. It is `1` however many edges failed, and a caller counts them from the `FAILED` lines, one per edge. A run that dies rather than finishing prints `nix-ninja: ABORTED` and the causes behind it |
| `2` | the command line was rejected: an unknown option, a missing value, or a value the flag cannot take. Nothing is built |
| `101` | the driver panicked, and what it printed is Rust's panic message rather than a `nix-ninja:` line |

A test suite's own build is the one route on which none of this holds. With
`PYTEST_CURRENT_TEST` and `NN_REAL_NINJA` both set, the driver replaces itself
with `NN_REAL_NINJA` before it contacts the daemon, so the status is that
program's and the table above never applies. `NN_REAL_NINJA` must be an
absolute path, because a bare name resolves through PATH, where the drop-in
sits, and a hand-off that leads back to the driver aborts with `1` and a
message rather than looping.

Inside a derivation the task binary exits with the status of the command it ran,
or `128` plus the signal number when the kernel killed it, so a step the memory
killer took exits `137`.

## Environment

Every `NIX_NINJA_*` variable the driver reads is in
[the design notes](design.md#environment-variables-the-driver-reads). The three
that select a mode rather than tune one are `NIX_NINJA_DRV`,
`NIX_NINJA_COLLECT` and `NIX_NINJA_INSTALL`, and the package builders set
them ([Packaging](packaging.md)).
