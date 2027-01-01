# Design notes

> [!IMPORTANT]
> Read [dynamic derivations] first: this page assumes it.

Passages in the first person are the original author's and explain why the
project took its shape. Where the code has since gone another way, a NOTE says
so.

## Terms

The documents, the changelog and the gates use these words in one sense each.

| term | meaning |
|---|---|
| edge, step | One `build` statement of a `build.ninja`: a command with its inputs and outputs. |
| task | The Nix derivation the driver writes for one edge. Its builder is `nix-ninja-task`. |
| driver | The `nix-ninja` binary, which reads the `build.ninja` and writes the tasks. |
| local mode | The driver has each task built by the daemon and links the results into the build directory. The default. |
| DRV mode | The driver writes the tasks inside a derivation and builds none of them; Nix does afterwards. `NIX_NINJA_DRV` selects it, and `mkMesonPackage` and `mkCMakePackage` set it. |
| configuration A | Local mode outside any derivation, as from a shell. |
| configuration B | Local mode inside a derivation that has `recursive-nix`. `mkRecursivePackage` builds this way, and so does the consumer. |
| configuration C | DRV mode, inside a derivation that has `builder-rpc-v0`. A derivation is B or C, never both, and a result on one says nothing about the other. |
| the consumer | The one Linux distribution built with nix-ninja today, by this project's maintainer. It takes one revision of this repository at a time. That revision is its pin. |
| drop-in | A script of the consumer's that stands in for `cc` or `ninja` on `PATH` and calls the driver. |
| re-key | To change a derivation's hash, so that Nix builds it again although its result may be the same. |
| banked output | A task's result that is already in a store. After a re-key Nix asks for another derivation and does not find it. |
| price | What a change re-keys, measured by the `emission-price` gates. FREE: nothing already built is built again. MOVED: the tasks named are. GLOBAL RE-KEY: every task is, because the task binary changed. |
| the knob, the generation | The three variables that take both binaries out of a task's key and put a declared number there instead ([below](#keying-a-task-on-a-generation-rather-than-on-the-builder)). |
| reader | Code in the driver that finds the files one tool reads or writes and no edge declares. |
| class | One kind of fault that the driver has and ninja does not, such as a file that a tool reads and no edge names. |
| gate | A script that prints PASS, FAIL or NO ANSWER, which means that it could not find out. Only PASS counts. Most fail on the revision before a fix. An arm is one case of a gate. |
| leaf log | `nix log` of the derivation that failed, as opposed to the logs of those that only depended on it. |

## The path of a build

What the driver does, in order, and where that is in the code. Look for the
name rather than the line: line numbers change. Files without a folder are in
`crates/nix-ninja/src/`.

| step | what happens | where |
|---|---|---|
| 1 | The command line is read, and `-t` tools are handled. | `cli.rs` |
| 2 | n2 reads the `build.ninja` into a graph of steps and files. | `build` in `build.rs`; `vendor-n2/` |
| 3 | Steps whose inputs are ready are started, as many as the job budget allows. | `Scheduler::run` in `build.rs`; `JobPermits` in `task.rs` |
| 4 | For each step, the driver collects what its command reads: the declared inputs, and what the readers find. | `new_task` in `task.rs`; readers for single tools in `task/` |
| 5 | A compile gets the headers its source includes. | `discover_c_includes` in `task.rs`; `crates/deps-infer` |
| 6 | Files a command writes and does not declare become outputs. | `undeclared_outputs` in `task.rs`; `install_sources.rs` |
| 7 | The task is written as a derivation and added to the store. | `build_task_derivation` and `handle_derivation_result` in `task.rs`; `crates/nix-builder-rpc-client` |
| 8 | Nix builds it: in local mode at once, in DRV mode after the driver has ended. Inside, the inputs are put in place, the command runs, and the outputs are copied out. | `crates/nix-ninja-task`: `main.rs`, `derived_file.rs`, `patchelf.rs` |
| 9 | In local mode, the results are placed in the build directory at the end. | `symlink_derived_files` in `local.rs` |

What is kept from one driver to another:

| what | where |
|---|---|
| the derivation of each step, so that an install phase can use it again | `emitted.v1`, under `.nix-ninja-state` in the build directory, or in `$NIX_BUILD_TOP` inside a Nix build; `configure_state.rs` |
| when each step last ran and by which command, which decides whether it runs again, and the files it left beside its outputs | `made.v1`, in the same state directory; `placed_before.rs` |
| what the build directory held when the first pass walked it, so a later pass need not read the disk, and the directories taken away since | `configure.v1`, `removed-dirs`; `configure_state.rs` |
| the files earlier runs placed, as opposed to those the configure step wrote, when the build directory outlives the run | `placed.v1`; `configure_state.rs` |
| the files ninja itself would leave: `.ninja_log`, `.ninja_deps` | `ninja_state.rs` |
| headers found, for the retry of a killed build | `discovery_cache.rs` |
| what was read and uploaded, outside a build | `resolve_cache.rs` |
| headers scanned and tools found, for the many drivers of one build | `kept_scans.rs` in `crates/deps-infer`; `found_on_path.rs` |

Two parts belong to one mode only. In DRV mode a task whose inputs are not known
yet is finished by `subtool/dynamic_task.rs`, and `collect.rs` puts several
results into one directory. In local mode a few commands that run a build system
of their own are run by the driver itself (`local_edge.rs`).

To add a reader for a tool, start from one in `task/`, and see where `new_task`
calls it. A name it returns relative to the build directory is carried into the
task. An absolute name in the store is taken for a package and not for a file of
the project.

## Why ninja

I really liked what LSP did for the editor ecosystem in that it standardized
how language-specific intelligence communicated with editors so that the work
didn't have to be repeated for every language <-> editor combination.

In the same vein, since dynamic derivations are complicated to get
right for arbitrary build graphs, I think it'll be wise to standardize on a
common format like Ninja build files. We won't repeat the work for each build
system. It would be hard to convince them to accept a Nix backend, but
outputting ninja files seems like a reasonable ask.

Ninja also has an ecosystem of ninja-compatible implementations like [samurai],
[turtle], and [n2]. While looking for a ninja parser and deciding what language
to implement this in, I found out that the original author of ninja was behind
[n2], which was implemented in Rust! I quickly got to work thinking it'll have
good synergy with the Nix community's bias towards the language. In retrospect,
this may introduce bootstrapping issues if we wanted to use `nix-ninja` to
build packages like LLVM in nixpkgs. I figured I'll worry about that later or
someone more courageous will reimplement this in C99.

### Topological order

Nix derivations depending on the output of other derivations need to be
generated in topological order. This is the same as how `ninja` and `n2` work
so `nix-ninja` just follows `n2`'s implementation.

Not all ninja build files are legal, so we also should try to detect cycles and
other undocumented behavior that other ninja implementations have.

### Handling inputs & outputs

Firstly, let's talk about how to handle inputs and outputs for each build
target. My initial approach was to modify the variable scope and replace how
`n2::graph::FileId` was resolved to filenames like `../main.cpp` with one from
the nix store. Then once the rule was evaluated it would read inputs from the
nix store, and then write outputs to content addressed output placeholders.

However, not all build commands use the `$in` and `$out` implicit variables.
For example:

```build.ninja
rule CUSTOM_COMMAND
 command = $COMMAND
 description = $DESC
 restat = 1

build src/libstore/libnixstore.so.p/schema.sql.gen.hh: CUSTOM_COMMAND ../src/libstore/schema.sql | /nix/store/4k90qpzh1a4sldhnf7cxwkm9c0agq4fp-bash-interactive-5.2p37/bin/bash
 DESC = Generating$ 'src/libstore/libnixstore.so.p/schema.sql.gen.hh'
 COMMAND = /nix/store/4k90qpzh1a4sldhnf7cxwkm9c0agq4fp-bash-interactive-5.2p37/bin/bash -c '{$ echo$ '"'"'R"__NIX_STR('"'"'$ &&$ cat$ ../src/libstore/schema.sql$ &&$ echo$ '"'"')__NIX_STR"'"'"';$ }$ >$ "$$1"' _ignored_argv0 src/libstore/libnixstore.so.p/schema.sql.gen.hh
```

The build target for `src/libstore/libnixstore.so.p/schema.sql.gen.hh` sets
the `COMMAND` variable with inputs and outputs hard-coded. The command contents
should be treated as a black box, so I believe the right approach is to leave
the command alone, and have it work as-is.

Since Nix derivations will have a cache miss if their inputs change, I want
only the precise inputs the build targets need. However, they also have to
mimic the original source directory hierarchy so that relative includes will
work. So I came up with `nix-ninja-task` which is responsible for three things:

1. Prepare source directory
   - For each input, which is a Union[StorePath, SingleDerivedBuiltPath] + a
     source-mapped file path, symlink it into `$NIX_BUILD_TOP` reconstructing
     the source directory structure.

2. Run the ninja build target

3. Copy build outputs to derivation output paths
   - NOTE: In the derivation, output paths are Nix placeholders but by the time
     `nix-ninja-task` runs, these are store paths already.

#### Configure-time symlinks and what they point at

Meson and CMake create shared-library SONAME aliases with `os.symlink` at
configure time. No ninja edge produces `liborc-0.4.so.0`, and the only trace
of it in the graph is a phony that lists it as an input, so a task cannot
reach it by asking the graph. The build-directory walk records such a link as
its link text and `nix-ninja-task` recreates it after input setup, where the
relative target resolves against whatever the task materialized.

Recreating the link is half of it. A link whose target is not also an input
is a dangling link, and it fails in a way that names neither the link nor the
build system:

```
ld: liblapack.so.3, needed by lib/liblapacke.so.3.12.0, not found
lib/liblapacke.so.3.12.0: undefined reference to `dgesvd_'
```

Nothing on that link's command line spells `liblapack.so.3`. It reaches the
linker through the recorded `DT_NEEDED` of a library the command does name,
and the build tree satisfies it with an alias. So a link naming a shared
library also carries the files the recorded aliases point at.

Reading each input's dynamic section would be more precise and is not
available at the point where a task is built: an input produced by another
edge is a placeholder for an output that does not exist yet, so there are no
bytes to parse. Carrying the alias targets is a graph-level answer that needs
none, at the cost of a link occasionally carrying a library it did not need.

The carry is confined to a link naming a shared library. Applying it to every
task would add inputs to every compile and every generator in a project that
has aliases at all, which changes what the driver emits for targets the fix
was not aimed at, and every emitted derivation is a cache key.

### Header files

Ninja build files are not intended to be written by humans, so there are many
popular build systems that target it like CMake and meson. However, when
generating these `build.ninja` files, the targets don't have header
dependencies declared. Instead, they use gcc to generate depfiles that it
later parses to cache the headers it processed:

```build.ninja
rule cpp_COMPILER
 command = g++ $ARGS -MD -MQ $out -MF $DEPFILE -o $out -c $in
 deps = gcc
 depfile = $DEPFILE_UNQUOTED
 description = Compiling C++ object $out
```

However, in Nix it is awkward because:

1. We don't want to include all the header files in the derivation for gcc to
   discover because then they will all contribute to the derivation input hash.

2. We don't want to compile twice or check in depfiles to source control so that
   a second derivation can be generated using dependency info from the depfiles.

I wrote two implementations in `deps-infer` crate, (1) one that runs the
ninja build target and parses the depfile, and (2) one that just scans the file
for an include regex. (2) is 6x faster than (1) as of writing this, but it's
not preprocessor aware and misses computed includes, etc. Unfortunately, unless
we write a preprocessor in Rust, we may have to stick with (1) for correctness.

NOTE: As built, the scan (2) runs first and knows when it could not expand an
include (`retrieve_c_includes_checked`). Only then does the driver run the
compiler's preprocessor, and it adds what that lists to what the scan found
(`discover_c_includes`). An `#include MACRO` does not count when it sits in a
branch that needs a macro no scanned file and no flag defines: the compiler
never reaches it.

### Outputs no edge declares

A command can write a file its edge does not declare. Ninja leaves it on the
shared filesystem, where a later step or the install finds it; a task keeps only
its declared outputs. Two things recover such a file:

- A reader for the tool that writes it, where the command line says what will be
  written (`undeclared_outputs` in `task.rs`).
- For the install, CMake's own scripts. Every `cmake_install.cmake` names the
  files it copies before anything is built. A file that no edge declares and
  configure did not leave becomes an output of the command that names it, when
  exactly one does (`install_sources.rs`). The step then fails if the command
  does not write it.

A file named by several commands or by none is left out, and so are optional
installs. A copied directory succeeds when it is empty, so a run that places
everything reports the directories an install copies that hold no file.

### Two modes of `nix-ninja`

Inferring dependencies and writing every derivation takes time on a large graph
(about two minutes for Nix itself when this was first measured), so the driver
avoids doing it twice. How it can depends on where it runs.

In DRV mode, inside a derivation such as `mkMesonPackage` makes, the driver
writes the tasks and ends. It may not build anything, so a task whose inputs are
known only after another has run becomes a dynamic derivation. Nothing is kept
from one run to the next except what is in the store.

In local mode the driver builds each task through the daemon as it goes. It has
a build directory that can outlive the run. It copies each depfile there, for
ninja and not for itself: every run finds the headers by the same scan, so an
unchanged step comes out as the same derivation.

Inside a Nix build, a later pass reuses the derivation recorded for each step
whose inputs have not changed (`configure_state`). The driver does not work out
the inputs of such a step again: what the later steps need to know of it is in
the record too (`left.v1`). A step that failed, or that has no record, is worked
out as in a first pass.

A package may replace a built file, or one in a directory that a step wrote, and
ninja then leaves it until the step has to run again. So does the driver, by
ninja's rule (`runs_again`). The step runs if its command is another, if an
output is gone, if a step before it runs, or if an input is newer than its last
run or than the replaced file. When each step last ran, and by which command, is
recorded in `made.v1` (`placed_before.rs`). In two cases the driver makes the
file again where ninja would keep it: if the step writes files it does not
declare, and, outside a build, if the run before was stopped while it placed
its files. The second is outside a build only, because it is read from the
`placing` marker and that is written where the build directory outlives the run.

Outside a build, CMake or meson may run again between two runs. A journal,
`placed.v1`, tells the files that earlier runs placed from those that the
configure step wrote. A step that only passes on a file of the configure step is
given the version written last.

### Dependency inference on generated source files

A generated source includes headers of its own. `NixOS/nix`, for one, runs
`bison` to write `parser-tab.cc`, and the includes of that file are not known
until `bison` has run:

```build.ninja
build src/libexpr/parser-tab.cc src/libexpr/parser-tab.hh: CUSTOM_COMMAND ../src/libexpr/parser.y
build src/libexpr/libnixexpr.so.p/meson-generated_.._parser-tab.cc.o: cpp_COMPILER src/libexpr/parser-tab.cc
```

The compile's inputs are therefore found in a second phase, after the source is
built, and this can nest as deep as the generation does. [Dynamic
dependencies] describes how each mode does it.

### Keying a task on a generation rather than on the builder

`nix-ninja-task`'s store path appears in every plain task derivation twice,
as the `builder` string and again among the inputs, and the driver's appears
the same way in every dynamic one. Neither is an ingredient of the result. An
ordinary compile driven at `37672a4` and at `24c94aa`, with the task binaries
those revisions build, produces the same object byte for byte, sha256
`fd0a4751af5ddbf9a9d2a3824b77b6d2fbe0dc6c71b0acf242c9764ae87ac11b`, so moving
either binary recomputes outputs the store already holds.

Content addressing does not help. When a rebuilt step gives the same result, Nix
does not build the steps that use it (early cutoff). But to learn that a
compile's object is the same, the compile has to run, and the compiles are the
cost.

Nix already solves this for the shell. `/bin/sh` inside a sandbox is a stable
path mapped from a store path by `sandbox-paths`, which is why upgrading
busybox re-keys nothing. Three variables apply the same treatment to the two
binaries this project puts in every key:

    NIX_NINJA_TASK_BUILDER     stable path for nix-ninja-task
    NIX_NINJA_DRIVER_BUILDER   stable path for the driver
    NIX_NINJA_TASK_ABI         the generation the key uses instead

Set, the two binaries leave both the `builder` string and the input set, and
`NIX_NINJA_TASK_ABI` is emitted into the derivation's environment in their
place, for the dynamic derivation as well as the plain one. Unset, every
emitted derivation is byte for byte what it was. A generation set on its own
is not enough and does not reach the key: with both binaries still keyed on
their store paths it would distinguish nothing, so emitting it would re-key
the whole bank for no gain. The three are read by `stable_task_builder`,
`stable_driver_builder` and `task_abi`, and `task_builder_path` and
`driver_builder_path` choose the builder.

The mapping has to reach the daemon. The nix CLI forwards
`--option extra-sandbox-paths` for a trusted user and this project's rpc
client does not, so a driver run with the variables set and no daemon-side
entry fails every task with

```
executing '/nn/bin/nix-ninja-task': No such file or directory
```

The entry maps the stable path to the store path, in the daemon's own
configuration, and the daemon has to be restarted to read it:

    extra-sandbox-paths = /nn/bin/nix-ninja-task=/nix/store/<hash>-nix-ninja-task-<version>/bin/nix-ninja-task

A sandbox mounts the closure of a `sandbox-paths` entry, so neither binary
needs a static build; a mapped builder finds its own glibc with no input
declared.

Two configurations are refused rather than accepted with a warning: either
builder path without `NIX_NINJA_TASK_ABI`, and either builder path spelled
without a leading slash, since a sandbox mapping names an absolute path.
Both would otherwise key every task derivation on a generation that does not
exist, and a later change to what a task writes would reuse banked outputs
from a binary that wrote something else, with nothing in the log to say so.
The refusal is raised in `builder_path`, where the derivation is built,
rather than at startup: the driver re-enters itself as `-t dynamic-task`, so
a startup check would not be the guard the key depends on.

That is the trade the generation exists to control. A task derivation stops
recording which binary built it, so two binaries that would write different
bytes become indistinguishable by key, and `NIX_NINJA_TASK_ABI` is the only
thing separating them. A change to what a task writes must move it, and pays
one re-key deliberately. A change that fixes a task which previously failed
moves nothing, because a failing task banked no output to invalidate.

An ABI-keyed bank and a builder-keyed one are otherwise indistinguishable
from a build log, so the driver names the keying it used once per process on
stderr, and says nothing when neither builder path is set
(`report_keying_once`).

### Environment variables the driver reads

None is needed for an ordinary build. The three that key a task on a generation
are described above and are not repeated here. Four rows name where else they
are read as well: `NIX_NINJA_PLACEMENT_WIDTH`, `NIX_NINJA_RPC_HOST_ROUTE` and
`NIX_REMOTE` belong to `nix-builder-rpc-client`, and `NIX_STORE` is read here
and again by the task binary.

| variable | effect |
|---|---|
| `NIX_NINJA_IMPLICIT_INPUTS_LIMIT` | The implicit-input blanket sweeps every undeclared file in the build directory into a task, and applies only while that set is no larger than this. `0` switches the blanket off, which is what a test of a discovery mechanism wants: with the blanket on, the file under test arrives whether or not the mechanism found it. Default 512. |
| `NIX_NINJA_NO_BUILD_DIR_SCAN` | Set to anything, including the empty string, to skip the build-directory walk entirely. Presence is the whole test, so `=0` also disables it. |
| `NIX_NINJA_PASS_ENV` | Whitespace-separated names to forward into every task on top of the built-in allowlist. A name that is not itself set is an error rather than a skip, because a silently dropped variable surfaces as a build failure inside a sandbox. Every store path a value names becomes a task input, so a single path, a file inside one and a `:`-separated list all reach the sandbox. An absolute path outside the store is refused unless the build passes `--allow-host-commands`, and so is a value that spells the store directory but names no valid store path. A relative path is forwarded as written and is resolved inside the task. |
| `NIX_NINJA_PASSTHROUGH_ENV` | huggingface/nix-ninja's name for the same kind of list; both are read and their names joined. It follows `NIX_NINJA_PASS_ENV`'s rules, which are stricter than that fork's in one way: a listed name that is not set is an error, where the fork skips it. |
| `NIX_NINJA_ALLOW_HOST_COMMANDS` | `--allow-host-commands`. A build step whose command runs a program from the host (absolute, outside the store and the project, such as Apple's Metal toolchain) is marked `__noChroot`, which the daemon honors only under `sandbox = relaxed`. The test is lexical: the command is split on `;`, `\|`, `&` and newlines and the first word of each piece is read, so a quoted separator can mark a step that runs no host program, and a host program inside `sh -c` or after a shell keyword is missed and fails in the sandbox. Every other step keeps the sandbox; off, nothing emitted changes. |
| `NIX_NINJA_TASK_PRELUDE` | A script in the store that each task sources before its command, for settings computed when the task runs (a thread count from `NIX_BUILD_CORES`). It is forwarded like a `NIX_NINJA_PASS_ENV` name, so it becomes a task input; a prelude whose last command fails fails the task. Setting it moves no other emission, but the task binary that sources it is a new build, so a task derivation keyed on that binary re-keys once whether or not the variable is set. |
| `NIX_NINJA_RESOLVE_CACHE` | `0` disables the resolve cache, `1` enables it. Unset, it is on outside a nix build and off inside one, since a sandbox starts with no cache to read. |
| `NIX_NINJA_HEAP_LIMIT_MIB` | The driver stops with a message when its own live heap passes this while it resolves edges, instead of being killed later. Default: half of the machine's memory, which is also what `0` or a value that is not a number gives, and never above the cgroup limit where `NIX_NINJA_MEMORY_CGROUP` names one. Where the machine's memory cannot be read at all there is no bound, rather than a guessed one. |
| `NIX_NINJA_REALISE_AT_TASK` | `0` leaves each step unbuilt until something reads its output or the run ends, instead of building it as soon as its inputs are built ("When a step is built"). A step then names its built inputs as outputs of the steps that made them instead of by store path, so its derivation is written differently; the one Nix builds is the same. |
| `NIX_NINJA_PLACEMENT_WIDTH` | How many requests for finished outputs the driver has open at once when it places them. Each can cost the daemon a worker's memory, so a build under a memory limit lowers it. Default: the size of the connection pool, which is also the ceiling, so a larger number is clamped to it. |
| `NIX_NINJA_MEMORY_CGROUP` | The cgroup directory whose limit kills the builders, such as `/sys/fs/cgroup/nixbuild`. The driver then admits work by what that limit has left as well as by the machine's free memory, caps its heap limit at it, and names a kill it recorded. It works only where the driver can read the directory, which is outside a derivation: a build sandbox has no `/sys/fs/cgroup`, and there the driver warns once and goes on as if the variable were unset. |
| `NIX_NINJA_KEEP_GOING` | `1` continues past a failed edge instead of stopping at the first. The run still exits nonzero, carrying the failure count. |
| `NIX_NINJA_ASSUME_LTO` | `1` treats a compile and a link as link-time optimized unless `-fno-lto` is the last such flag on the command line or in `NIX_CFLAGS_COMPILE`, for a compiler wrapper that adds `-flto` out of the driver's sight. Such a compile is given the outer derivation's real output paths where it names them, so it is built again when they change. Any other value reads as unset. |
| `NIX_NINJA_MATERIALIZE_ALL` | Set to anything, a run places every step's output in the build directory and not only the targets', as an install that copies from there needs. |
| `NIX_NINJA_INPUTS_PER_WEIGHT` | How many inputs a step may have for each unit of the job budget it takes. Default 512. |
| `NIX_NINJA_DISCOVERY_CACHE_DIR` | A directory kept between runs. The driver stores in it what include discovery found and the derivations a run recorded, so a retry of a killed build repeats neither. Unset, both are off. |
| `NIX_NINJA_NARROW_COMPILE_INPUTS` | `1` removes from a compile the headers its include scan does not reach. It applies in local mode to a compile that has generated inputs. Off by default, because turning it on re-keys those compiles. |
| `NIX_NINJA_SCAN_SRC` | The unpacked source tree a dynamic task scans for includes. `mkMesonPackage` and `mkCMakePackage` set it; without it `src` is used, and an archive there is refused. |
| `NIX_NINJA_RPC_HOST_ROUTE` | `1` makes a driver outside a build treat the daemon as the host's although `NIX_BUILD_TOP` is set, for reproducing a build's derivations from a shell. |
| `NIX_NINJA_RAW_OUTER_PATHS` | Set to anything, every task is written with the outer derivation's real output paths and with what a link-time optimized link needs. A diagnostic; no build needs it. |
| `NIX_NINJA_NO_LOCAL_EDGES` | Set to anything, the few commands the driver runs itself in the build directory (a cargo build, an ExternalProject step) become tasks like any other. A gate uses it as its control. |
| `NIX_NINJA_DIAG`, `NIX_NINJA_DEBUG_DISCOVERY`, `NIX_NINJA_DEBUG_DEFER` | Set to anything, print on stderr where each output is placed from, how each compile's includes were found, and why a compile waited for a generated header. With narrowing on, `NIX_NINJA_DIAG` also names each compile kept whole and the rule that kept it, with the file where a file's directive decided it. |
| `NIX_NINJA_SYSTEM` | Overrides the system string emitted into task derivations when set and non-empty. `--system` overrides both it and the host platform. Linux and darwin (`macos` maps to `darwin`) are mapped; any other platform answers a value naming the override. |
| `NN_NIX_NINJA` | The consumer's mark that `ninja` on PATH is this driver. Set to a non-empty value, a step whose command names that same file is a local edge rather than a task, and an ExternalProject step that builds with ninja is one too (`local_edge_member`). Unset, and where no `ninja` resolves on PATH, both are tasks as usual. |
| `PYTEST_CURRENT_TEST`, `NN_REAL_NINJA` | Both set non-empty, the invocation is handed to real ninja with its arguments unchanged before any daemon contact (`test_suite_real_ninja`), and the process is replaced, so the exit status is that program's rather than this one's. `NN_REAL_NINJA` must be absolute: a bare name resolves through PATH, where the drop-in sits. The child is given `NIX_NINJA_HANDED_TO_REAL_NINJA`, and seeing it on entry aborts rather than handing off in a loop. |
| `NIX_STORE` | The store directory. `--store-dir` sets it from the command line and wins over the environment. The task binary reads it too, so a task writes the store path it was given rather than assuming `/nix/store`. |
| `NIX_REMOTE` | The daemon's socket, which the daemon sets inside a `builder-rpc-v0` sandbox (`SOCKET_ENV`). Unset, the client connects to Nix's standard `/nix/var/nix/daemon-socket/socket`; a value whose scheme is not `unix:` is refused by name rather than guessed at. |
| `NIX_ATTRS_JSON_FILE` | Under `__structuredAttrs` no attribute is an environment variable, so the outer derivation's output names are the keys of `outputs` in the file this names, and `builder_output_names` reads them from there. Without it, and without the `outputs` variable, the driver takes `out` alone, which for a multi-output package leaves `$lib` and `$dev` unrewritten. Read once per process, since it holds every attribute of the package. |

`NIX_NINJA_IMPLICIT_INPUTS_LIMIT`, `NIX_NINJA_PLACEMENT_WIDTH`,
`NIX_NINJA_INPUTS_PER_WEIGHT` and the two lists of names refuse a value they
cannot use rather than replace it by the default. The distinction matters most
for the blanket limit: a mistyped value that fell back to the default ran with
the blanket on, so a gate that sets it to `0` to test a discovery mechanism
would exercise the blanket instead and report a pass either way.

`NIX_NINJA_DRV`, `NIX_NINJA_COLLECT` and `NIX_NINJA_INSTALL` select a mode. The
package builders set them ([Packaging](packaging.md)).

The rest are not settings. The driver writes these into a task's environment and
the task binary reads them back inside the sandbox: `NIX_NINJA_ALIASES`,
`NIX_NINJA_COPY_INPUTS`, `NIX_NINJA_INPUTS`, `NIX_NINJA_MAKE_DIRS`,
`NIX_NINJA_MKDIRS`, `NIX_NINJA_OUTER_LINKS`, `NIX_NINJA_OUTPUTS`,
`NIX_NINJA_REQUIRED_OUTPUTS`, `NIX_NINJA_RSPFILE_CONTENT`,
`NIX_NINJA_RSPFILE_PATH` and `NIX_NINJA_VERBOSE_LOG`. The driver also lists some
of them in the derivation's `passAsFile`, so their values travel in a file: Nix
writes each one out and the task reads it from a variable ending in `Path`
(`NIX_NINJA_INPUTSPath`, `NIX_NINJA_OUTPUTSPath`), taking whichever of the two
forms is set (`inline_or_pass_as_file`). `NIX_NINJA_INPUTS` and
`NIX_NINJA_OUTPUTS` are always listed, since at Chromium scale the input map is
megabytes and an environment string over the kernel's limit kills the task
before it starts; `NIX_NINJA_MAKE_DIRS`, `NIX_NINJA_ALIASES`,
`NIX_NINJA_REQUIRED_OUTPUTS` and `NIX_NINJA_RSPFILE_CONTENT` only where they
apply.

`NIX_NINJA_DEPFILE` is an ordinary variable rather than one of the file forms,
and is read by nothing yet. It names the depfile among a task's outputs so that
a collect step can take it by identity rather than by matching paths, and no
step in this tree reads it: what a local-mode run needs is the depfile adopted
as an output at all, which `accepted_depfile_output` decides and the
environment does not.

A dynamic task is told with `NIX_NINJA_SCAN_ROOT` where its source was unpacked,
if not beside the build directory, and with `NIX_NINJA_SCAN_COMMAND` whose
include flags to follow, if not those of its own command. A driver sets
`NIX_NINJA_LOCAL_EDGE_JOBS` for a driver it starts, and
`NIX_NINJA_HANDED_TO_REAL_NINJA` for a real ninja, to notice a loop.

### What a step sees of the environment

A task runs no setup hooks, so what a tool reads from the environment has to be
forwarded by name. `forwarded_to_tasks` in `crates/nix-ninja/src/task.rs` lists
the names and says for each which steps get it: those that link, those that
carry the compiler wrapper, those that run one named tool, or all of them. The
store paths a value names become inputs of the step.

A step that is one compiler run with `-c` that loads no other code (a plugin, a
`-wrapper`, a specs file, a response file, a clang configuration file) gets none
of the variables a compiler does not read: `XDG_DATA_DIRS`, `PYTHONPATH`,
`PYTHONHASHSEED`, `XML_CATALOG_FILES`, `PKG_CONFIG_PATH`, g-ir-scanner's library
path, and `NIX_LDFLAGS`, which the wrapper reads only to link. Each of them
would put its store paths, or its value, into the compile's key, so an update of
CMake alone would compile everything again. A compile behind a launcher or a
shell keeps them all, since what else the command runs is not known.

`PYTHONHASHSEED` is there for what a script writes: Python's setup hook pins it
to 0, and without it a script that walks a set of strings writes them in an
order that changes from run to run.

### What a step prints

A step's output is in its own log, `nix log <drv>`. With `-v`, as with ninja, it
also goes to the driver's stdout, because configure tools read it there: CMake
learns a compiler's search paths from it, and some projects learn the processor
from the text of a compile meant to fail. A step then declares its transcript as
one more output (`verbose_log_path`).

A step that fails has no outputs, so its transcript is lost with it. Nix's error
quotes the last lines of the log, 25 unless `log-lines` says otherwise, or none
where Nix prints the log itself. When that quote does not reach back to the line
that names the command, the driver runs the command once more in a derivation
whose only output is the transcript and prints that (`failed_output.rs`). A
command that fails under `-v` can therefore run twice.

### Explicit /nix/store references

Since `meson setup build` configures in a Nix environment, either locally with
`nix-shell` or inside a Nix derivation, the generated `build.ninja` usually
carries hard-coded references to `/nix/store` paths:

```build.ninja
build src/libutil/libnixutil.so.p/archive.cc.o: cpp_COMPILER ../src/libutil/archive.cc
 DEPFILE = src/libutil/libnixutil.so.p/archive.cc.o.d
 DEPFILE_UNQUOTED = src/libutil/libnixutil.so.p/archive.cc.o.d
 ARGS = -Isrc/libutil/libnixutil.so.p -Isrc/libutil -I../src/libutil -I../src/libutil/widecharwidth -Isrc/libutil/linux -I../src/libutil/linux -Isrc/libutil/unix -I../src/libutil/unix -I/nix/store/47zbszclyyy55nb5z7dvpcki4x5g99v4-libarchive-3.7.7-dev/include -I/nix/store/c303g1m646jv9rir4zv49q1ggphsh9b5-nlohmann_json-3.11.3/include -I/nix/store/8kcw2s7dd48vlfgy64qdlf8c9983ikg8-libblake3-1.5.5/include -I/nix/store/73cqf7hqf4mwc3pbmgkpyl473bahn3s4-openssl-3.3.2-dev/include -I/nix/store/zvdysv520xmqd4yc684c4rhvr44mvvby-libsodium-1.0.20-dev/include -I/nix/store/m69rxkn1154drqhcbnqjr6i7xbar4yb4-brotli-1.1.0-dev/include -I/nix/store/x94kpcx52cs705iwlzan0y2h9m0mqqfb-libcpuid-0.7.0/include/libcpuid -flto=auto -fdiagnostics-color=always -D_GLIBCXX_ASSERTIONS=1 -D_FILE_OFFSET_BITS=64 -Wall -Winvalid-pch -std=c++2a -O3 -include config-util.hh -Wdeprecated-copy -Werror=suggest-override -Werror=switch -Werror=switch-enum -Werror=unused-result -Wignored-qualifiers -Wimplicit-fallthrough -Wno-deprecated-declarations -fPIC -DBOOST_CONTEXT_DYN_LINK=1 -DBOOST_COROUTINES_DYN_LINK=1 -DBOOST_ALL_NO_LIB -pthread
```

In `$ARGS` that path is
`-I/nix/store/47zbszclyyy55nb5z7dvpcki4x5g99v4-libarchive-3.7.7-dev/include`,
and it has to be an input of the step or it is missing inside the sandbox. Every
string a step works with is scanned for spellings of a store path: its command
line, the value of a variable it is given, the content of a file it reads. A
spelling that exists on disk becomes an entry of the step's `inputSrcs`, with
two exceptions: one that names a derivation, since a `.drv` is not a file a step
reads, and one of the outer derivation's own outputs, which the section below
takes up. The scan is hand-written rather than a regular expression, because
compiling the expression alone came to a tenth of what a
step that builds one compile executes, and the shape it recognizes is fixed:
32 characters of Nix's base-32 alphabet, a dash, then a name
(`store_path_spellings`).

#### The outer derivation's own output

The existence check above is not sufficient on its own. A package that
installs headers into its own output during the build and then compiles
against them puts that output on the command line:

```
gcc -I$out/private/nss -I$out/public/nss -c ../../lib/util/utf8.c -o utf8.o
```

`$out` exists on disk at that point, so it passes the check, but it is not a
valid store path until the build that produces it finishes. Adding it to
`inputSrcs` is refused:

```
AddToStore: remote error: path '/nix/store/...-nss-3.112.5' is not valid
```

Only the objects that actually open a header there fail, while every command
in the build names the directory, which makes the failure look unrelated to
the flag that causes it.

Excluding the outer output is half an answer: the header then has no carrier
and the compiler reports it missing. The files are instead copied out of the
outer output and staged under `.nn-outer` at the output's own layout, and a
matching search path is added to the command. Both halves belong in the
driver, which runs in the outer build and can read those files. Dependency
discovery cannot do it: for a compile, discovery runs inside the task
sandbox, where the outer output does not exist.

The search paths are derived from the command line before outer output paths
are rewritten to placeholders. A command that names no directory inside its
own output produces none, and its derivation is unchanged.

A package that stages headers into its own output also writes there, and an
edge then declares an output inside it. That path is refused for the same
reason the include was, and it does not relativize under the build
directory, so the edge cannot be built at all. Such an output is written
under `.nn-outer` instead, at the output's own layout, and the driver copies
the result into the real output once the task has run. The two halves share
one directory: a read finds what was staged in, and a write lands beside it.

The command has to agree with the declared output. It still spells the path
inside the outer output, and the placeholder rewrite would send that
spelling to a store path present nowhere in the sandbox, so the task would
write where the command sent it and be checked somewhere else. The staged
pairs are applied ahead of the placeholder map, and only for an output that
moved: a command that merely reads from the outer output keeps the
placeholder it already had.

Three places derive an output's location from the same graph names, and they
have to agree. The derivation is built from one, the finished task's outputs
are resolved through another, and the graph node the caller asked for is
found through a third. A staged write that reaches only the first is refused
by the second; one that reaches only the first two resolves to nothing at
the third.

The placement is the driver's and it happens before the next task is
generated. A header reached through an include path is not a declared input
of the compile that opens it, so no request for that compile would place it,
and the include staging above reads the real output from disk.

Where the driver runs inside the outer derivation, the refusal stands: the
output is submitted as a derivation output rather than held on disk, so a
staged write has nowhere to be copied back to.

#### A stand-in for the outer output's path

Many packages write their install path into what they compile, from a `-D` flag
or a `config.h`. The path holds the hash of the outer derivation, so a step that
saw it would be built again for every change to the package, one line in one
source file included.

A step therefore sees a stand-in of the same length, whose hash is computed from
the output's name (`outer_rewrite_map`): on its command line, in its environment
and in the files uploaded for it. When a file is placed in the build directory
the real path is written over the stand-in, byte for byte (`restore_placed`),
inside compressed debug sections as well.

Links that configure left in the build directory go to every step, and qemu puts
the install path into their names. Those names take the stand-in too, unless the
step names the real path elsewhere and so depends on it already
(`alias_names_take_the_placeholder`).

A swap needs the path in one piece, and three kinds of step do not leave it so:

- A link-time optimized compile stores its strings compressed and checksummed.
- A compile whose `-D` names the path can have it split by the compiler into
  constants between instructions.
- So can one that reads the path from a header, which its command line does not
  show.

The first two are given the real path from the start. For the third, in local
mode, what a step compiles from source is read as soon as it is built, whether
its rule has `deps = gcc` or not, and a step whose output holds the stand-in in
pieces is run again with the real path before anything links it
(`carries_split_placeholder`). A header that a build step wrote holds the
stand-in itself, so a step given the real path gets a copy of such an input with
the real path written in (`with_outer_paths`). Those steps depend on the outer
derivation; the rest do not. A file in which a piece is still left is not
placed: the run stops and names it.

Inside an output derivation (`NIX_NINJA_DRV`) nothing is placed, so nothing
could swap a path back, and every step sees the real one.

### When a step is built

In local mode the driver writes a step's derivation and asks the daemon to
build it at once, while the step still holds its share of the job budget
(`realise_at_task`). Its inputs are the outputs of steps that finished the
same way, so a request never waits for another request's build, and the
number of steps running is the number the driver admitted. The outputs are
linked into the build directory at the end, from what the daemon already
answered.

A step's derivation names those inputs by their store paths
(`name_built_inputs`). Named as outputs of the steps that made them, Nix would
look each path up, write the same derivation with the paths in place and build
that one, and record the outputs under both.

The budget is `-j`, tapered by available memory: the full count while at least
half the machine's memory is available, one at a fifth or less, and between the
two scaled in proportion (`budget_for_memory`), and cut to one while the
one-minute load average is at or above `-l`. A step takes one unit, plus one for
each 512 inputs it declares (`INPUTS_PER_WEIGHT`,
`NIX_NINJA_INPUTS_PER_WEIGHT`). A link takes the larger of that and its linked
bytes at one unit plus one for each 64 MiB (`LINKED_BYTES_PER_WEIGHT`), up to
the whole budget. It takes the whole budget outright once a task of the run has
been compiled for link-time optimization, because such a link runs a compiler
on every core, or when an input is not built yet.

Inside an output derivation (`NIX_NINJA_DRV`) nothing is built by the driver,
so none of this applies.

### More than one file from the outer derivation

Inside a derivation (`NIX_NINJA_DRV`) the driver hands back one derivation
as the outer derivation's output, and that output is normally the task that
builds the one requested file. Two modes hand back a directory instead, by
writing one more derivation, run by `nix-ninja-task` and keyed on the
builder exactly as a task is (`task_binary_derivation`), whose `out` becomes
the outer output (`crates/nix-ninja/src/collect.rs`):

- `--collect` (`NIX_NINJA_COLLECT`) copies the files of every requested
  target into `$out` at their build paths, so a target may be phony, such as
  `all`. A file outside the build directory is refused, because it has no
  build path below `$out`.
- `--install COMMAND` (`NIX_NINJA_INSTALL`) runs COMMAND, such as
  `cmake --install . --prefix "$out"`, in the build tree. A generated install
  script names files by absolute path, so the source tree as configuring left
  it is uploaded and `nix-ninja-task --source` copies it back to its original
  location, links kept, before every file a task produced is placed over it.
  Afterwards `--materialize` replaces each link in `$out` that names a store
  path outside it with a copy; a link naming a file inside `$out`, such as a
  library's soname alias, stays a link.

`mkCMakePackage` and `mkMesonPackage` expose these as `targets = [ ... ]` and
`install = true`. A package passing only `target` gets the derivation it got
before.

With `install`, `mkCMakePackage` passes install directories relative to the
prefix and links with the install RPATH (`$ORIGIN/../lib`), because a task has
already rewritten each built file's RPATH and `cmake --install` would find no
build-tree RPATH to replace. The installed tree of `example-cmake-install` then
refers to no per-step output.

`meson install` writes under the configure-time prefix, which on this route
is `/nonexistent`, so `mkMesonPackage` installs into a destination directory
and moves that prefix to `$out`. Meson has no project-wide install RPATH, so
an installed meson binary comes out of the install with the RPATH a task gave
it, naming the per-step outputs of the libraries it links. The install task
then rewrites every dynamic ELF in the installation whose RPATH names a step
output (`fix_installed_rpaths`): a needed library the installation contains is
found through `$ORIGIN`, and a step output's entry is dropped unless a needed
library is found nowhere else. `example-meson-install`'s `bin/main` finds both
of its libraries through `$ORIGIN/../lib`, and its closure holds no step
output. A path compiled in from the prefix
(`get_option('prefix')`) names `/nonexistent` in either builder's output.

A directory a task produced is placed over the configured tree file by file,
and a configure-time file already at one of its paths is kept rather than
replaced.

### Implicit /nix/store references

Some references are to binaries like `g++`, and meson writes them without an
absolute path. The binary need not be the first argument either:

```build.ninja
rule STATIC_LINKER
 command = rm -f $out && ar $LINK_ARGS $out $in
 description = Linking static target $out
```

In the example above `ar` comes from a store path that `meson` found on `$PATH`,
so the command line is split into words (`deps_infer::words::split`) and each
program it names is looked up on the caller's `$PATH`, outside the sandbox
(`which_store_path_opt`). A word whose answer lies inside the store becomes an
input of the step, and `<store>/bin` of it is added to the step's `$PATH`; a
word that resolves to nothing contributes nothing, and the step then fails with
the tool's own message. The command's own program is looked up first, then the
names a script it runs would exec (`script_bare_programs`), plus the ones the
scanners beside it in `task.rs` find, each written for an edge that lost a tool
no edge declared.

The answer is kept for the rest of the build: in the process, and in a file
beside the NAR stamps in `$NIX_BUILD_TOP` that the build's other drivers read,
keyed by the `$PATH` it was found on (`found_on_path`). Nearly every step names
one compiler and a lookup asks every directory before the one that holds it, so
the next driver then searches none. Only an answer that stands while `$PATH`
does is kept, and nothing is kept outside a build.

In my research, it seems like CMake does generate with absolute paths, so
perhaps we could add an option to `meson` upstream to generate rules with
absolute paths to binaries.

[samurai]: https://github.com/michaelforney/samurai
[turtle]: https://github.com/raviqqe/turtle-build
[n2]: https://github.com/evmar/n2
[dynamic derivations]: ./dynamic-derivations.md
[dynamic dependencies]: ./dynamic-deps.md
