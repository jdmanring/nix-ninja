# Roadmap

The path from a driver that builds one project correctly to the best resumable
build system in the world. Nine milestones. `0.1` through `0.5` ask whether the
driver is right, `0.6` whether a stranger can run it, `0.7` whether it is worth
choosing, `0.8` whether it holds at scale and across machines, and `0.9` whether
anything depends on it. Each has an exit criterion, the work that satisfies it,
and the instrument that says whether it is met. No dates: a milestone ships when
its criterion is met and the named gate says so on a clean tree. A gate prints
its verdict and exits 0 for PASS, 1 for FAIL and 2 for NO ANSWER, meaning it
could not reach its subject; only a PASS meets a criterion.

`0.1` and `0.2` are upstream's; they came with the project and both are
complete. From `0.3` on, the numbering is this project's own, and is written
here rather than proposed: it records how the work since has been organized, not
a plan awaiting ratification.

The tree is at **0.3.171** (`Cargo.toml`, and the newest row of
[the changelog](../CHANGELOG.md); `changelog-versions.sh` holds the manifest and
the row equal, and `status-contract.sh` the status page and the manifest). The first two
numbers name the milestone the work is currently toward, and they advance when
the milestone before is met and a gate says so, never because time passed. So
`0.3` means `0.1` and `0.2` are met and `0.3` has not been declared met;
what is still open in it is listed below. The third number
counts verified deliverables inside the milestone, so 171 says how much of `0.3`
is done and never that it is complete. A reader should not take any part of the
number as a claim that the milestone it names is finished. The full rule, with
what a tag means and what is and is not a stable interface, is
[the release policy](RELEASE_POLICY.md).

## Milestones at a glance

Each row's state carries the date it was read. The criteria under each
milestone's heading are the contract; this table is the summary, and where the
two disagree the heading is right and the table is stale.

| version | milestone | the question it answers | the gate that decides it | state, 2026-12-21 |
|---|---|---|---|---|
| `0.1` | Correctness (upstream) | does a CMake project build end to end through the driver | the VM tests in `nix flake check` | met |
| `0.2` | Performance (upstream) | is the store-add path off the critical path, and is configure cached | `bench/e2e.sh`, with its record in `bench/records/` | met |
| `0.3` | Real-package resilience | does the driver build packages it was not written against | `run-all.sh` on configurations A and B (private, item 1), and one configuration B build of each package the consumer routes around the driver | open: no class is open; criterion 3 is read again at the revision to be tagged |
| `0.4` | The cost of a change | does an edit that emits nothing new leave banked outputs alone | `emission-price.sh`, `emission-price-b.sh` and `emission-price-knob.sh` | evidence recorded, not declared: the stable-builder knob (`6dc5137`, `1f97de2`) and its pricer exist; a milestone is declared only after the one before it |
| `0.5` | Verification | is a regression caught by something a reader of this repository can run | `nix flake check` on a clean clone, with the corpus published | open: item 1 |
| `0.6` | The destination | can someone who is not this project adopt it from the repository alone | the `0.5` checks on a stranger's clone, every closed class an arm | open: one distribution builds through the driver, and only by its author |
| `0.7` | The comparison | is it worth choosing, measured on four axes | a harness in `bench/` per axis | open: all four read on three small projects; large ones, `ccache`, `distcc` and a second machine are owed |
| `0.8` | Scale | does it hold at distribution size and across machines | `0.7`'s axes on a real distribution over two machines | open: item 9 is its first measurement |
| `0.9` | The ecosystem | does anyone else depend on it | an adopter outside this project, checkable by a third party | open |

The state of the tree today, class by class, is a table of 307 rows. It remains
in the private development repository, and the gate inventory beyond the published 107 is still
being published. [`STATUS.md`](STATUS.md) summarizes the public checkout and
marks private-only evidence explicitly. Work item 1 of milestone 0.5 is to
publish the remaining self-contained gates first, then prepare fixtures for
those coupled to private trees.

## Contents

The milestones, in order, each with its claim and exit criterion:

- [0.1 CORRECTNESS (upstream)](#01-correctness-upstream) and
  [0.2 PERFORMANCE (upstream)](#02-performance-upstream), both MET
- [0.3 REAL-PACKAGE RESILIENCE](#03-real-package-resilience), the milestone in
  progress
- [0.4 THE COST OF A CHANGE](#04-the-cost-of-a-change)
- [0.5 VERIFICATION](#05-verification)
- [0.6 THE DESTINATION](#06-the-destination)
- [0.7 THE COMPARISON](#07-the-comparison)
- [0.8 SCALE](#08-scale)
- [0.9 THE ECOSYSTEM](#09-the-ecosystem), after which [`1.0`](#06-the-destination)
  is a state rather than further work

And the supporting sections:

- [What does not work today](#what-does-not-work-today), the open list
- [Open decisions](#open-decisions), each with what it blocks
- [The order of work](#the-order-of-work), which items come next and why
- [The next concrete work, item by item](#the-next-concrete-work-item-by-item),
  18 items with a first action each; a finished one is short here and has its
  section in [the roadmap record](history/roadmap-record.md)
- [What could stop this](#what-could-stop-this), the risks
- [How a milestone ships](#how-a-milestone-ships)
- [Changing this file](#changing-this-file)

## Where this file comes from

This project continues `pdtpartners/nix-ninja`: the tree is
more than 1600 commits past the upstream commit it forked from, and the
milestone numbering above two is new. `docs/todo.md` records the state
of the issues that came with the project; this file is what comes after them.

## What this project is not trying to do

Named so a reader does not infer them, and so that a proposal in one of these
directions can be answered by pointing here rather than by argument.

- **It is not a new build system.** The input is a ninja file. Anything that
  emits one works, and anything that does not is out of scope. A cargo backend
  is named in `0.9` as an open question, not as a commitment.
- **It is not a replacement for ninja.** Real ninja runs the parts the driver
  cannot serve, and the drop-in routes to it rather than reimplementing it.
- **It is not a package manager or a distribution.** It builds packages; what
  goes into them is the consumer's decision.
- **It does not vendor or fork Nix.** It depends on experimental features and
  tracks Nix master through its own flake input. Where a defect is in Nix, the
  fix belongs in Nix, and the project says so rather than patching around it.
- **It is not a remote-execution protocol.** Distribution is expected to come
  from Nix's own builders and binary caches rather than from an implementation of
  `REAPI`, which `0.8` tests rather than builds.

## 0.1 CORRECTNESS (upstream)

A CMake project builds end to end through the driver. Phony targets are
supported past the original scope: aliases expand transitively, a phony over no
file is tolerated, and a source file the generator also marks as a phony output
still reaches the task that needs it. MET.

The criterion is upstream's, stated in its README; the milestone is this
project's to mark MET, and the phony work that finished the last of it landed
here in September.

## 0.2 PERFORMANCE (upstream)

Benchmarks exist for generation and end-to-end compilation; a configure step is
cached in its own derivation; a task's depfile is a declared output the driver
reads back. The store-add path left the critical path: uploads run concurrently,
a NAR streams, and a stamp map skips a file already known. MET, with its
measurement in `CHANGELOG.md` and the run it came from in `bench/records/`.

Same reading as `0.1`: the criterion is upstream's, and the depfile work that
satisfies it landed here.

## 0.3 REAL-PACKAGE RESILIENCE

THE CLAIM: the driver builds packages it was not written against, and every
failure becomes a class closed against an instrument that fails on the revision
before its fix.

This is where the project's work actually sits. Driving real packages is what
generated it. The classes fall into families, by what the driver or the task
binary had to learn:

- **Build-graph and target resolution.** What ninja's own graph says: scope,
  phony targets, the build-dir walk, and which pass owns a placed product.
- **Include and header resolution.** What the compiler reads, found from the
  command: generated headers, PCH, sibling-directory prefixes, macro arms that
  resolve to a file. The macro-arm reader has four axes and all four are closed:
  the delimiter a body is spelled with, the count of arms a macro has, an arm
  that sits above the build directory, and a define that lives in the
  translation unit's own body rather than in a header it includes.
- **Undeclared reads.** A file a COMMAND reads and no edge declares, so the
  sandbox stages nothing. The largest family, and the one still growing:
  `cmake -P` scripts and the modules they include, `cmake -E cmake_autogen`
  plans, XInclude, TableGen, rst includes, msgfmt ITS, swig `%include`, the
  `g-ir-scanner` filelist, protoc imports, valac `--pkg`, python `-m`, the
  `glib-mkenums` template-and-header arguments, and `glib-genmarshal`'s
  positional list. Every member is the same shape and is settled the same way: the
  CMake rule naming the command declares a dependency on none of the files that
  command reads, because the convention assumes a shared filesystem, so the
  test is never whether a `DEPENDS` exists. It is whether real ninja succeeds
  while the sandbox stages nothing, which puts the line in the driver.
- **Output placement and aliases.** Getting a produced artifact to the path the
  build expects: co-outputs, symlinks stored as link text, `DT_NEEDED`, a
  byproduct nobody declared, one path claimed by two spellings.
- **ExternalProject.** A build system inside a build system, whose steps write
  trees no edge declares. With a drop-in `ninja` the steps of a
  project on Ninja run in the package's sandbox and its files are built one by
  one; the readers of those trees serve every other route.
- **Outer-output machinery.** An output declared inside the outer output is
  staged and restored, and the placeholder must not survive into a real output.
- **Task-binary walls.** A directory both received and declared, build-dir
  deepening, four encoded lists each unbounded in the size of the package, the
  store-name cap.
- **Emitted PATH and environment.** What a task must be able to exec: a tool
  named by bare name, the compiler for an unnamed `dtrace`, and the variables
  forwarded into the environment.
- **Compiler and linker resolution.** Which compiler, which flags, whether an
  edge is a compile or a link, and the rpath a link carries.

Each closed class has a recorded instrument or witness, but the detailed
307-row class ledger is still private. [`STATUS.md`](STATUS.md) states that
boundary for a public reader instead of restating the classes: it shows what a
clone can check and says the class-by-class evidence is not here. Publishing the
corpus, and turning private witnesses into public arms, remains work item 1 of
milestone 0.5.
The trap that recurs is still worth stating: a reader emitting an absolute
spelling is dropped in silence by the wiring filters, so a fix can look active
and change nothing.

EXIT CRITERION, all four:

1. The corpus passes on both configurations, A and B, with the machine to
   itself.
2. Every class carries a gate arm, a named reason it cannot, or a witness on a
   real package. THE THIRD FORM IS NOT THE FIRST, and the rows in it are the
   conversion work still owed: a package witness is evidence about the
   package, while an arm is evidence about the revision before the fix, which
   is what survives the next change.
3. Every package the consumer routes around the driver's ninja route builds on
   configuration B at the revision to be tagged, or its entry names a reason
   outside the driver (an autotools or cargo build with no ninja graph). This
   criterion was missing until 2026-12-20, and its absence is how the class
   count read zero while five such packages failed: a class table counts what
   has been found, and a reroute is a failure the consumer stopped looking at.
4. No class is open in item 2.

Gate: `run-all.sh` for criteria 1 and 2, one `generator-edge-execution-b.sh`
build per rerouted package for criterion 3, and `roadmap-numbers.sh`, which
derives item 2's open count from the bullets not marked CLOSED, for
criterion 4. All three are in the private development repository until item 1
publishes them. Criterion 4 counts classes, not packages, because a class can
be found outside criterion 3's sweep: the packed-source class of 0.3.167 came
from a configuration C build.

## 0.4 THE COST OF A CHANGE

THE CLAIM: an edit that does not change what the driver emits does not re-key
the outputs of work already done.

Everything in a nix-ninja build is a cache key, so the question stopped being
"is it correct" and became "what does a change cost". Two axes, and both are
measured before anything lands:

- **The fileset axis.** An edit inside the task fileset moves the task binary,
  which is the builder of every plain task derivation, and re-keys every banked
  compile. An edit to the driver alone moves the dynamic derivations, which
  embed the plain one.
- **The emission axis.** A driver-only edit is free only if it does not change
  what the driver emits: `drv.inputs`, the emitted `$PATH`, `passAsFile`, the
  forwarded environment, the discovered input set. Seven shapes are priced
  on both configurations because one cannot answer it: a plain compile, a
  `deps = gcc` compile, a link, a generator, an app, a discovering compile with
  a generated input, and an LTO compile. All seven are emitted without building
  anything, which stops short of the merge where a discovering compile's inputs
  become final, so configuration B also drives one discovering compile for real
  and prices the derivation it records after that merge.

Both binaries sit in every task derivation as the builder string and again among
the inputs, while neither is an ingredient of the result. A knob takes both out
by mapping them to stable mount paths and keying on a declared generation
instead, as nix maps `/bin/sh` through `sandbox-paths`. Unset, every emitted
derivation is unchanged.

EXIT CRITERION, both:

1. A rebuild or rename of either binary costs the banked outputs nothing while
   its generation is unchanged.
2. A change that alters what a task WRITES moves the generation and pays once,
   deliberately.

Gate: `emission-price-knob.sh` for both. Its subject reading answers criterion
1, and its ABI-change control, which must move before the subject's reading
counts, answers criterion 2.

State, 2026-12-20: the knob's task half landed in `6dc5137` and its driver half
in `1f97de2`, both on 2026-09-06, and the `0.3.107` bump priced free under it
(the release policy gives the reading). That is evidence toward both criteria,
not a declaration. `0.4` cannot be declared before `0.3`; whether it is
declared at the same revision, by running these gates again there, is an open
decision below.

## 0.5 VERIFICATION

THE CLAIM: a change that breaks a closed class is caught before it lands, by
something a reader of this repository can run.

What you can run today, from a clone, with nothing else installed:

    nix flake check

That runs the Rust test suite under `cargo-nextest`, deps-infer's tests again
with its libclang scanner enabled, the format, clippy and
dependency checks, and sixteen NixOS VM tests that exercise dynamic-derivation
builds end to end, one per example shape: hello, header, multi-source,
shared-lib, generated-header, CMake order-only header, the dotdot source
include, dynamic deps, a run script, the Fortran module example, CMake
collect, CMake install, a CMake try_compile with a named target (configured
in the build and in a cached configure), Fortran/C interface detection and
meson install. `example-nix` has no VM test (below). Some closed
classes also carry a unit test here, and those are the ones that survive a
refactor; a class whose only instrument is a corpus gate is listed in `0.3` and
is what work item 1 is about. This sentence previously claimed every
unit-testable class had a test here, a universal form the count in `0.3` does
not support.

The counts, measured on a clean tree rather than stated: 26 checks, of which 16
are VM tests (`roadmap-numbers.sh` derives both), and 1257 Rust tests across the
workspace, all passing, a count read on 2026-12-22 that no gate derives. A reader who
wants a different number can run the same command and get it.

The same checks run on every push to `main` and every pull request, through
`.github/workflows/ci.yml`: a `build` job running the format, clippy and test
commands directly, a `lint` job running `nix flake check`, and one integration
job per VM test so a failure names the test rather than the check set.

Four of the examples the README names were BUILT and their outputs RUN, not
merely resolved: `example-hello`, `example-header`, `example-cmake-hello` and
`example-fortran-module-recursive` each produce a program that prints what the
example is for. Four more run under the VM tests rather than as a local build,
and `example-nix` is built but not run by any check (below). This section said "what you
can run" for a day before anything in it had been run; the distinction between
a command that resolves and one that works is the whole point of the section.

Two things to know before running it. The sixteen VM checks boot a NixOS machine, so
they need `/dev/kvm` and take a while; on a host without it they fail for that
reason and not because the tree is broken. And `nix flake check` needs the
experimental features the README lists, in the DAEMON's configuration as well as
the client's, or it fails with a message that blames the client.

The public current-state summary is `docs/STATUS.md`. Detailed class evidence
and the per-class gate records remain in the private `local/` repository while
work item 1 publishes the corpus. The status page says so rather than implying
that a reader can audit a class from this repository today.

EXIT CRITERION, both:

1. `nix flake check` passes on a clean clone.
2. The wider corpus is in the repository, or each class not ported carries a
   dated reason it is not.

Gate: `nix flake check` for criterion 1, run by CI on every push; for criterion
2, `roadmap-numbers.sh`'s corpus triage, which derives the published, held-back
and coupled counts in item 1 from the two trees.

## 0.6 THE DESTINATION

`0.1` through `0.5` answer whether the driver is RIGHT. This one answers whether
it is ADOPTABLE, which is what decides whether the rest mattered.

It was missing until now, and its absence is why the numbered list read as
open-ended. A ladder is not a plan until it says what the top is, and this file
described five rungs and then a list of things that were not milestones at all.
Three of the four items it carried were already work items below, restated.

THE CLAIM: someone who is not this project adopts nix-ninja from the published
repository alone, and points it at a distribution.

The destination is partly reached in one instance. One distribution builds
through the driver at per-translation-unit granularity, and of its three editions
that is the server; the two desktop editions are refused before their first
iteration, by the consumer's own resumability gate rather than by a build
failure, and the work to clear that refusal is recorded on the consumer's side.
So even the worked example is not yet a whole distribution through the driver.

What is missing is larger than that: a STRANGER cannot reach the same place. The
difference is the published apparatus rather than the driver, the corpus, the
failure signatures, and the record of what is already known to break.

The route is the 18 items below, which is where each one's first action lives.
What belongs here is the criterion they add up to.

EXIT CRITERION, all three, on a clone of this repository with nothing installed
but an experimental Nix:

1. `nix flake check` passes.
2. The wider corpus passes.
3. Every closed class carries a gate arm rather than a package witness.

Gate: the `0.5` gates run on that clone, by someone other than this project's
author, with the run recorded.

Two things are deliberately outside it, each named with what blocks it rather
than left to be assumed: real packages on `aarch64` wait on hardware (item 5), and a
second backend on whether the Nix data structures can come from `snix` at all,
which is an open question, not scheduled work.

`1.0` is not a further milestone. It is the version this project takes once
`0.6` has held across a release with no new class appearing, `0.7` has numbers on
all four axes, `0.8` has held at distribution scale across two machines, and
`0.9` has an adopter who is not the consumer. It is the marker for the state
where the remaining work is maintenance rather than development: the first moment
the claim describes the project rather than the last round of work, and the first
moment someone chooses it rather than reaching for it out of curiosity.

## 0.7 THE COMPARISON

THE CLAIM: nix-ninja is competitive with other resumable build systems, and the
comparison is measured rather than asserted.

Each axis has a harness under `bench/` and a reading on three small CMake
projects, taken on 2026-12-22 on one machine (24 threads, 8 jobs a side) and
kept in `bench/records/`. On all three an edit compiled one object on either
side and linked again. The clock goes to ninja in every row but one, the
restart of draco. The machine was doing other work, so a time is worth less
than a count and the records give its load.

| | zlib | yaml-cpp | draco |
|---|---|---|---|
| objects ninja compiles from scratch | 15 | 32 | 103 |
| **1. one source file edited:** work done again | 1 object and 2 other tasks, 17 CMake probes; ninja 1 object of 4 commands | 1 object and 1 other task, 2 CMake probes; ninja 1 object of 3 commands | 1 object and 1 other task, 6 CMake probes; ninja 1 object of 2 commands |
| time | 11.6 s; ninja 0.1 s | 5.2 s; ninja 0.5 s | 9.0 s; ninja 0.8 s |
| **2. killed partway:** finished before the kill | 10 of 17; ninja 12 of 15 | 15 of 33; ninja 21 of 32 | 74 of 104; ninja 80 of 103 |
| finished work done again | 0; ninja 12 | 0; ninja 21 | 0; ninja 80 |
| time after the restart | 11.8 s; ninja 1.7 s | 7.5 s; ninja 4.5 s | 12.0 s; ninja 16.6 s |
| **3. a second store, one file edited:** built, fetched | 3, 14 | 2, 31 | 2, 102 |
| **4. from scratch:** median of five | 11.4 s; ninja 1.8 s (6.3 times) | 11.4 s; ninja 5.4 s (2.1 times) | 31.8 s; ninja 20.7 s (1.5 times) |

On axis 1 ninja keeps its build directory, while the driver's package runs
unpack and configure again, as a Nix package does. On axes 2 and 4 both sides
are packages in a Nix sandbox; the driver's counts there include links and
ninja's do not. On axis 2 the kill comes when the driver has
started a number of tasks and ninja has finished as many compiles, so ninja is
further along when it dies. CMake names its configure probes at random, so
a Nix build repeats them every time: on zlib they are 17 of the 20 tasks an
edit builds. The consumer's route gives them to real ninja.

What is still owed: a project of a thousand files or more, where fixed costs
stop deciding the clock; `ccache` and `distcc` on axis 4; and a second machine
on axis 3, which here is two stores on one. A ninja that keeps its build
directory also resumes after a kill, so axis 2 is a claim about builds in a
sandbox, not about ninja.

Four claims, each measured on its own axis, each against a named baseline,
because one number cannot answer "is it better".

- **A source edit rebuilds one translation unit.** Against plain ninja on the
  same tree, same machine. This is the mechanism's central claim: one edge
  changed, one task re-keyed, the rest substituted from the Nix store. It is also
  the one most likely to hold, since the granularity is per edge by construction.
- **A killed build resumes without redoing completed work.** Against a restart
  from zero. A completed task is a valid store path, so only the tasks in
  flight at the kill are lost.
- **A compiled object substitutes across machines and users.** Through an
  ordinary Nix binary cache, with no remote-execution protocol to implement.
  The reading above has one machine and one user.
  This is the capability that is genuinely hard to match without reimplementing
  `REAPI`, and the most distinctive thing here if it holds.
- **Total wall clock from scratch.** Against plain ninja, `distcc` and `ccache`.
  No claim of speed stands without this one. It is
  also the axis most likely to lose, because a derivation per translation unit
  adds driver and store overhead that a plain `ninja` does not pay.

EXIT CRITERION, all three:

1. Each of the four axes carries a recorded number against its named baseline.
2. Each number was produced by a harness in this repository, with the machine,
   the package and the store state recorded beside it. A number from a machine
   nobody else has is evidence about that machine, and the harness is what makes
   it evidence about the project.
3. An axis that loses is published as a loss.

Gate: one harness per axis under `bench/` (`compare-incremental.sh`,
`compare-resume.sh`, `compare-substitution.sh`, `compare-cold.sh`), and a record
per run in `bench/records/`. The second and third also fail when their claim
does, and run weekly (item 17).

This milestone is deliberately placed before the two that follow, and it is the
one most likely to change the others: a measured loss on total wall clock does
not invalidate `0.3`, but it would change what the README should claim.

## 0.8 SCALE

`0.7` asks whether the driver is competitive at the size of a package. This one
asks whether it is competitive at the size of a build farm, which is where a
resumable builder either becomes the best in the world or stays a clever local
tool.

Three measured facts say the current answer is no. Each is carried with its
numbers in item 6 below, and is named here without them so that the figures
live in one place:

- **Where the wall clock goes.** Most of a campaign's time is unaccounted for by
  the driver's own instruments, and the term that holds it is a daemon round trip
  the driver could batch or memoize.
- **Retained memory.** The driver holds a little more per task than it releases,
  linearly. It runs outside the build cgroup, so no limit on the builds bounds
  it; `NIX_NINJA_HEAP_LIMIT_MIB` stops a run past half the machine's memory,
  which is a refusal and not a cure.
- **The daemon's serialization point.** Nix's `LocalStore` keeps its SQLite
  connection behind one mutex and holds it for each query. Inside a build, which
  is how a distribution runs the driver, Nix serves every connection of that
  build from one store object, so all of them take turns at one mutex however
  wide the driver runs. Outside a build the host's daemon gives each connection
  a process and a mutex of its own, and they meet only at SQLite's write lock.
  The driver opens one connection for each job, up to one for each GiB of free
  memory, either way.

THE CLAIM: nix-ninja builds a distribution the size of a desktop, or larger,
without the driver becoming the bottleneck, and it does so across more than one
machine.

Three axes, and the third is the one that separates this from every local
incremental builder:

- **The driver stops being the bottleneck.** Both measured slopes have to be
  explained before they can be fixed, and neither is diagnosed. This is the same
  first action item 6 already names: read the timers on a real build, profile the
  retention, then decide. A batch and a memo are different shapes and this
  project has twice tuned the wrong one by picking first.
- **A build survives the daemon's serialization point.** The mutex is in libstore
  and is not this project's to remove. What the driver decides is how many
  queries it causes: every path in a task's closure and every realise call is
  one. Steps that do nothing stop gaining at about twelve connections (nix 2.37,
  960 steps of 120 inputs, one process to a connection).
  Which queries to drop is a measurement before it is a design.
- **A build runs on more than one machine.** Nix already distributes ordinary
  derivations to remote builders and substitutes them through a binary cache,
  and every task here IS an ordinary derivation, so this capability should be
  inherited rather than built. Whether it is, at per-translation-unit
  granularity, is unmeasured. If it works, this is the claim no other
  per-translation-unit builder can make without implementing `REAPI`, and if it
  does not, the reason is a defect worth finding.

EXIT CRITERION, both, recorded as numbers on the axes `0.7` defines rather than
as a demonstration:

1. A real distribution builds through the driver with the machine's own
   resources never saturated by the driver.
2. The same build completes across two machines, with objects substituted
   rather than recompiled.

Gate: the `0.7` harnesses run on the distribution, and for criterion 2 a count
of objects the second machine substituted against those it built.

This milestone is where the project stops being a faster local build and becomes
infrastructure. It is deliberately after `0.7`: there is no point scaling a build
whose per-unit cost is unmeasured.

## 0.9 THE ECOSYSTEM

`0.8` makes the builder fast and distributed. This one makes it something other
people build on, which is the difference between a good tool and the standard.

THE CLAIM: this project is depended on by someone who is not its author, and the
apparatus that makes its claims checkable by a stranger is public.

Nothing here is required for the driver to be excellent, which is why it is last
and why each part is separately declinable. It is what "the best resumable build
system in the world" means beyond this repository's own numbers.

- **A second frontend.** The driver reads ninja files, so it already serves every
  build system that emits one. A build system that does NOT emit ninja is
  unreachable, and the honest question is whether that set matters. Named rather
  than assumed: `cargo` and `go` are the two whose scale would matter most.
- **A public cache.** Substitution is the mechanism's whole advantage and it
  currently depends on a cache the consumer runs. What it takes to offer one, and
  whether it is this project's to run, is a question before it is work.
- **The failure corpus, published.** `0.5` tracks this. It is the instrument that
  makes the claims here checkable by someone else, and until it is in the
  repository the wider corpus is evidence this project has and a reader does not.
- **Adoption by a distribution that is not the consumer's.** The strongest
  verification available, and the only one that tests the documents rather than
  the code, since a stranger has to follow them without the author present.

EXIT CRITERION, both:

1. At least one build system outside ninja, or one distribution outside the
   consumer's, depends on this project.
2. The corpus is public enough that a third party can run the check that says
   so.

Gate: that third party's run of the `0.6` gates against the adopter's build,
recorded where the adopter can cite it.

There is no milestone after this one. A project that is correct, verified,
competitive, scalable, distributed and adopted is finished in the sense that the
next work is maintenance, and `1.0` is the marker for that state.

## What does not work today

Named here because the README sends a reader to this file for the first of
them, and a roadmap that lists only the work done reads as a claim that
nothing is outstanding.

- **`example-nix` builds, and no pull request runs it.** Item 17 has it built on
  a schedule. It builds Nix itself per
  translation unit and is the largest example. At `0.3.162` it builds in
  configuration C and the `nix` it produces prints its version; three defects
  stood in the way, each fixed in that release: a bison grammar with its own
  location type, configure headers reached only through a produced header, and
  a library placed as a copy giving a linked binary a build-directory RPATH.
  The abort `ABORTED: submitting outer output`, a daemon refusal of a
  duplicate output named `out`, recurred in 0.3.163 under nixos-26.11: meson
  1.12 hands its ninja to the CMake it runs for a dependency lookup, and
  CMake's `cmTC_*` try-compile submitted the outer output first. That cause is
  established and fixed in 0.3.163; whether the earlier occurrence had the
  same cause is not. No VM test or flake check
  builds it.
- **The driver is slower than ninja on every small project measured.** From
  scratch and after an edit alike (`0.7` has the table). What it gives in
  return is measured too: no finished work is lost to a kill, and another store
  fetches what it would have compiled. No project of distribution size has been
  compared.
- **No open class in `0.3`, and `0.3` is not declared.** On 2026-12-20 the
  packages the consumer routes around the driver were built on configuration B
  against `0.3.166` and showed fifteen classes; `0.3.167` closed them. Until
  that measurement this line read "no open class" as well, because the class
  table counted what had been found and nothing counted the reroutes. `0.3`'s
  third criterion now does, and it has to be read again, every rerouted
  package built, at the revision to be tagged. Item 6 carries
  **three inherited items** with no diagnosis.
- **DRV mode cannot read a generated file while it resolves an edge.** Inside
  `builder-rpc-v0` the driver may not build anything, so an input it could
  learn only from the CONTENT of a generated file is not declared: the headers
  a generated gir header includes, the modules of a generated Rust crate root, the members
  of a generated `.grd` or `.qrc`. The task then fails in its own sandbox,
  naming the file. Configuration B builds the generated file first and reads
  it. No package has met this in DRV mode. A compile whose source is generated
  is the exception: it waits for every generated header it could include, among
  those the target needs, in the source's directory or one its command line
  names (`332a33f`); a directory named only in a response file is not read.
- **The driver has not been run at 30,000 translation units.** Its largest
  graph so far is qtwebengine's QtWebEngineCore, 23,428 edges, driven
  repeatedly on the consumer's route (the logs are the consumer's and are not
  in this repository). There `dyn` cost 0.64 s of thread time per resolved
  task, against the 0.084 s that smaller builds gave, and one reading of the
  driver's peak resident memory was 8.2 GiB; item 6 carries both. `0.8` states what has to be true
  at 30,000; nothing here has tested that size.
- **Nothing here has ever been built on more than one machine.** The capability
  is expected to come free from Nix, and an expectation is not a measurement.
  Item 9 is the one build that settles it.
- **A qtwebengine retry starts cold. OPEN.** The resolve memo is off inside a
  build by design and the NAR stamp file sits in the build's temporary
  directory, which goes with the failed derivation, so a retry of the outer
  derivation pays the `discover_c_includes` walk again. Item 11's cache is in
  the driver and stays off unless `NIX_NINJA_DISCOVERY_CACHE_DIR` names a
  directory. The consumer's build does not set it, so the cache has served
  no round.
- **A memory-cgroup kill can end a long recursive build with no task failed.
  CLOSED on the condition below.** One qtwebengine round ended this way: the kernel killed a daemon
  process and the client reported a daemon disconnect. What grew it was then
  measured on a later round: one placement request over a closure that was not
  yet built took a daemon worker to about six times that request's input
  derivation bytes, and the driver's watchdog re-sent the request while the
  first copy still ran. The driver now waits on a silent realise instead of
  re-sending it (`ecbe9d9`), and places outputs in waves by graph depth so
  each request covers a closure already built (`5edf8d6`). The class was held
  open until a round reached placement with both. A qtwebengine round with
  both changes in the driver has since placed all 80,267 of its outputs in
  235 waves and gone on to the final link, and none of the six newest
  qtwebengine round logs records a kill or a daemon disconnect. A round that
  ends in a kill reopens it.
- **The driver cannot see a memory limit from inside a build. OPEN.**
  `NIX_NINJA_MEMORY_CGROUP` names a directory the sandbox does not have, so on
  the route a package takes the setting is without effect (item 15).
- **Heavy links could exhaust the box.** Final link steps admitted alongside
  compiles with no deterministic isolation, so a bounded round still met
  a cgroup kill. Item 12 serializes them, now landed.

## Open decisions

Each is the maintainer's unless it says otherwise, and each names what it
blocks. A decision taken moves to the section it governs, with its date.

| decision | blocks | where it stands, 2026-12-20 |
|---|---|---|
| tagging `v0.4.0` | the consumer's next full build | waits on `0.3`'s four criteria |
| whether `0.4` is declared at the same revision as `0.3`, by running its gates again there | the version after `0.4.0` | open |
| turning header narrowing (`NIX_NINJA_NARROW_COMPILE_INPUTS`, item 10) on by default | the input-count term in item 10's follow-ons | it re-keys every banked compile, so it is taken at a boundary; the consumer holds no banked compiles at this date |
| moving the consumer's two drop-in shims into this repository | the coupled gates of item 1 that read them | open |
| whether a local drive is worth a derivation cache (item 6) | nothing scheduled | open; the consumer's route never sees it |
| whether a check builds `example-nix` | item 17 | taken 2026-12-22: weekly and on request, never on a pull request |
| a public binary cache, and whose it is | `0.9` | an open question before it is work |
| a second frontend for a build system that emits no ninja (`cargo`, `go`) | `0.9` | an open question before it is work |
| a second architecture | item 5 | tested in CI; real packages wait on hardware, not on a decision |
| a minimum supported Rust version | the release policy's toolchain statement | not measured for the workspace; CI builds with the nixpkgs toolchain the flake locks, and `vendor-n2` declares n2's own `1.81.0` |

## The order of work

The items below are numbered in the order they were written, which is not the
order to do them. Seven are finished: 3, 4, and 11 to 15. Each keeps its
number here as a short entry; its full section moved to
[the roadmap record](history/roadmap-record.md). Item 10's goal, an install
pass that reuses the build pass, is met, and its section lists the follow-ons
that measurement opened. The rest, in the order that unblocks the most:

1. **Every boundary is priced and then run.** Driver work reaches the consumer
   only when the consumer moves its pin, and the move re-keys whatever the
   batch re-keys. So changes are batched to a boundary, each is priced by the
   pricers of item 4 before it lands, and the corpus passes on both
   configurations, with the machine to itself, before the consumer is told the
   boundary is ready. This is the standing rhythm the rest happens inside.
2. **`0.3`'s exit.** It comes first because the consumer's next full build
   waits on that declaration. The rerouted packages are built on B again at the
   head to be tagged, and a class one of them shows is closed in item 2 before
   the tag, with a gate arm that fails on the revision before its fix.
3. **Item 1, publishing the corpus.** `0.3` exits on arms rather than package
   witnesses, and `0.5` on a corpus a stranger can run; both are this work. It
   also retires the risk that only the author can check a claim here.
4. **Items 16 and 17**, small and next to item 1: a stranger's first hour, and
   the slow checks on a schedule.
5. **Item 9, a remote builder.** One build on two machines. It also turns item
   7's substitution reading, two stores on one machine, into the claim `0.7`
   makes.
6. **Item 7's larger subjects**, then what they show to be worth fixing.
   Configure is the first candidate: CMake's probes are 17 of the 20 tasks that
   an edit to zlib builds.
7. **Item 18**, once item 1 has the gates that would catch a bad move.
8. **Items 6 and 8, and item 10's follow-ons**, are read from real
   qtwebengine rounds as they happen rather than scheduled: the inherited
   issues, the two measured slopes, and the re-check costs item 10 ranked by
   measured saving. Item 5 waits on hardware.

## The next concrete work, item by item

Each item names the artifact it changes and the first action that makes it
checkable. This is the part a contributor needs and an exit criterion does not
provide: what to open, and how to know the change is right.

### 1. Publish the wider corpus, cheapest group first

The instrument that verifies every closed class is not in this repository. A
triage over the whole corpus, measured rather than asserted, splits 123 gate
scripts three ways:

1. **Gates whose subject is a store-path literal.** 2 scripts, decided by
   the spelling in their code rather than by whether the path exists, since a
   collection changes the second and not the first; synthetic fixture paths
   (`aaaa…-fixture-1.0`) are excluded by their hash.
   `round-intercept-sweep.sh` reads the build log of a retained round's leaf
   derivation, which is NOT derivable (resolving the same subject by
   attribute returns a different derivation). The derivation has since been
   collected, but nix keeps build logs apart from the store, so the self-test
   the corpus runs still reads it and passes; it fails loud if the log goes.
   `glslang-sibling-local-repro.sh` is published for its fixture shape rather
   than as a runnable arm, and answers NO ANSWER until given a derivation of
   the reader's own.
2. **Gates that are self-contained.** 112 scripts. A copy into the repository,
   plus the one path assumption in the runner, which resolves its own directory
   and then expects the gates beside it.
3. **Gates coupled to a private tree on the executable path.** 9 scripts,
   judged on the code rather than on a comment, since a gate that merely
   mentions a consumer path in a comment is not coupled. Each needs its subject
   turned into a fixture first. Three read a consumer shim by design and report
   NO ANSWER when it is absent, which is correct and stays.

The split is exact and exhaustive over the 123 paths: 2 + 112 + 9 = 123, and no
script falls in two
groups. The work is therefore almost entirely group 2, which is a copy and one
runner assumption, and group 3, which is the real cost.

**Publishing is a copy; running is the cost.** Measured over the same corpus,
104 of the 123 scripts invoke nix (`build`, `eval`, `develop`, `shell`, or
`nix-store --realise`). The other 19 do not invoke it themselves (`land-ready.sh`
reaches `nix eval` through `roadmap-numbers.sh`), though 2 of those 19 query the
store without building:
`round-intercept-sweep.sh` reads `nix derivation show` and `nix log`, and
`qt-cmake-script-census.sh` reads `nix path-info` and `nix derivation show`, so
each needs a nix client and resident derivations. Some of the 19 still cannot
run in a public clone: several
read files that only the private development tree carries, so they fail or
answer NO ANSWER rather than proving their subject. The private reason list
records that per script in the separate `local/` repository.

6 of the 123 EXECUTE in a clean clone and are counted by the probe that derives
this number: `stdout-contract-sweep.sh`, `duplicate-predicate-sweep.sh`,
`cmake-byproducts-target-expression.sh`, `changelog-citations.sh`,
`status-contract.sh` and `changelog-versions.sh`. Two are corpus arms that
assert about this source tree: stdout behavior and duplicate predicates. Four
are public tools: the CMake target-expression check, the documentation citation
check, the status page's own contract check, and the changelog version
sequence. Five print a `PASS`-shaped verdict and CI asserts those five by
verdict text; the duplicate-predicate sweep exits non-zero on purpose because
its pairs are a candidate set to read, so it is asserted on a different pattern.

`daemon-gap-cpu-probe.sh` is NOT in that count and is not a gate: with no daemon
it answers `NO ANSWER` and exits 2, which the probe excludes, and with one it
samples live workers and prints no verdict. It is published to run by hand
during a watchdog gap.

Two earlier clean-clone counts were wrong: a grep for scripts without a Nix
call said 13, and a probe that scored any nonzero exit as "ran" said 5 without
separating tools from corpus arms. The second counted `round-intercept-sweep.sh`,
which needs a round log and reads a retained store path.

103 of 123 development-corpus paths are symlinked to published tools under
`gates/`; the private repository holds 20 scripts of its own and those 103
symlinks. `gates/` carries 107, because `gate-repo-lookup.sh`, `doc-paths.sh` and `inventory.sh` were
written in the public tree and have no private counterpart, and `emission-price-knob.sh` is
published with a private wrapper rather than a symlink. Its `REASONS.md` has one row per
private script.

The published set is every private script that carries no consumer path, no
home path, no private-run path and no resolvable store literal. Measured
2026-11-18 over the 101-path corpus: 20 are held back, for a consumer path, a
home path, a private-run path or a collected store path, with overlaps between
those classes. Package names are not a reason to hold one back: the exclusion is
paths and unpublished evidence, which is the line this file already draws. Two
scripts an audit found carrying no marker at all, `x265-symlink-repro.sh` and
`version-script-generated-repro.sh`, are published: their exclusion was
unexplained rather than justified. On 2026-11-22
`discovery-merge-two-claimants-b.sh` followed: its only private-run path was
a comment, and its repository lookup climbed a fixed depth, so it was fixed
and published. `generator-edge-execution-probe.sh` followed the same day:
its only barriers were comments naming a consumer-side request and the
private wrapper that runs it. `krb5-dotdot-include-repro.sh`,
`mtime-rebuild-repro.sh` and `outer-output-header-b.sh` followed: each copied the consumer's compiler
drop-in only to turn a `gcc -c` into a one-edge build file, so each now
writes that file itself. A recorder standing in for the driver received the
same edge, arguments and environment both ways, apart from the drop-in's
own marker variable, which only a `ninja` program word reads.
`qt-cmake-script-census.sh` was written for publication: it reads a target
derivation named on its command line and carries no path of its own. On 2026-12-06
`emission-price-knob.sh` was published as a copy that requires its base
revision. Its private file stays held back as a wrapper that keeps this
machine's nix-work lock and supplies the consumer's pin.

Publishing is a copy and a symlink, and the copy is verified byte for byte. The
standalone probe in `roadmap-numbers.sh` is unaffected by the new arrivals: it
skips any gate that invokes nix or is an `-inner.sh` helper, and every one of
the 71 gates added by the bulk copy is one or the other.

The coupled scripts that remain are about the consumer or one
machine by design, so a fixture would change their subject: two test the
consumer's own drop-ins, one drives a package through the consumer's ninja
drop-in, three read the consumer's pin or the daemon's sandbox mapping on
the machine that runs them, one checks the instructions file against
its private mirror, and one is the knob pricer's wrapper, which supplies
the consumer's pin. Those stay private.

Do them in that order: the first group proves the corpus can run outside its
original environment before the second depends on it.

### 2. Close the open classes (none open)

A class is named by what the driver has to learn, then by the package that
showed it. Real ninja builds each of these packages, because it reads and
writes one shared tree; that is what puts the fix in the driver rather than the
package. Every class found so far is closed, and
[the roadmap record](history/roadmap-record.md#2-closed-classes) has each with
its evidence. Members are found by building real packages, so a new one is
added here and reopens the item.

Two readings are owed, neither a class: the static musl set, witnessed by one
build of the consumer's wired static package, and qemu with every target,
whose `qemu_kvm` form builds.

### 3. Narrow the configure derivation's source

LANDED (`dc3ec7c`): the configure derivation takes a stub source, so a source
edit leaves `meson setup` cached. The record of how it was built and priced is in
[the roadmap record](history/roadmap-record.md#3-narrow-the-configure-derivations-source).

### 4. The cost-of-a-change instruments

LANDED as instruments: the five pricers are in `gates/`. Their blind spots are
the open part, and each is closed by a fixture of the shape production has. The
record is in [the roadmap record](history/roadmap-record.md#4-the-cost-of-a-change-instruments).

### 5. Multi-arch

The flake lists `aarch64-linux` since `78a34bd`, and on every push CI builds the
driver, runs its tests and passes the same VM tests on an `aarch64` runner,
which build the small examples there. What is left is real packages: no corpus
run, price or nixpkgs build has been made on `aarch64`, and that needs a
machine the project can use for hours. The first action is one configuration B
build of dtc on such a machine.

### 6. Open in the inherited issue list

None of these is a milestone item, because none has a diagnosis. They are
carried here so that the inherited list is not the only record of them.

- **Local-mode derivation caching.** A local drive re-derives instead of
  reading a persisted graph, so it adopts neither n2's database nor ninja's
  deps log, and the scheduler does no mtime dirtying. First action: decide
  whether the local route is worth a cache at all, since the consumer's route
  is inside a derivation and never sees it.
- **Where a campaign's wall clock goes.** In the distribution builds recorded
  in `docs/todo.md`, `dyn` read 82 percent of it and its
  instrument named none of that, because three `add_drv_to_store` call sites
  were untimed. The timers now exist and print `plain adddrv` and
  `sandbox adddrv`, and one qtwebengine round on the consumer's route has
  read them (a graph of 23,428 edges; the log is the consumer's and is not in
  this repository). The figures are summed thread time, not wall clock: of
  15,542 s of `dyn`, the three `add_drv_to_store` sites took 713 s, about 4.6
  percent, and dependency discovery took 12,474 s, 80 percent. On that build
  neither the memo nor the batch is the lever. About 5,500 s of the discovery
  time fell outside every timer that round carried. Timers for the deferral
  search, the deferral confirmation and the per-include classification were
  added after that round, so the first round that carries them is the first
  to measure that remainder; naming it comes before designing anything.
  The 0.084 s per task figure comes from the distribution builds and remains
  an elimination there.
- **Driver memory that is retained and never released.** Measured at a clean
  0.074 MiB per task, linear, on the distribution builds, which projected to
  about 2.2 GiB at 30,000 translation units. QtWebEngineCore went far past
  that projection: a live heap of 14.82 GiB at about 21,000 tasks. Profiling
  found one holder, a Python import-closure memo that walked each nested
  package once per nesting level, fixed in `15a67d4`. On the newest round one
  reading of the process's peak resident memory was 8.2 GiB at about 24,000
  resolved tasks; resident memory is not live heap, so that figure and the
  14.82 GiB above are different instruments and do not make a trend. Growth
  coincides with the discovery phase; what holds the rest is not identified. First action: a heap profile of the discovery phase, not
  another named candidate.

The 0.084 s and 0.074 MiB figures come from the distribution builds recorded
in `docs/todo.md`, which is a development note rather than a `bench/records/`
run, so they are reproducible from this repository but not from a benchmark
record. The qtwebengine figures come from the consumer's round logs, which
this repository does not hold. The README says which of its own numbers
trace to a record and which do not.

The inherited item on aarch64 hardware is item 5 above.

### 7. Build the comparison harness

The four harnesses exist and have readings on three small projects (`0.7`).
The next step is a large one: qtbase or LLVM, where the first question is
whether the ratio on axis 4 goes on falling as the graph grows, and then
`ccache` and `distcc` beside ninja there. The order was:

1. Incremental edit, against plain ninja. A small change to one source file,
   both builders, wall clock and the count of translation units actually
   rebuilt. The mechanism predicts one; the measurement is whether the driver
   adds overhead that eats it.
2. Resume after interruption. Kill a build partway, restart it, and count work
   redone rather than resumed.
3. Substitution. Build in one store, build an edited copy in another through a
   binary cache, and count what is fetched and what is built. Two machines are
   item 9.
4. Total wall clock from scratch, the axis most likely to lose, and so far it
   does.

The rule from `0.3` applies unchanged: a measurement needs a baseline that can
fail to differ from it. A plain-ninja run and a driver run that both took the
same wall clock because neither did any work is not a comparison, and the
harness has to be able to tell that apart from a real tie.

### 8. Diagnose the two measured slopes, then fix them

`0.8` states the claim and both limits are already measured as numbers, and both
are carried in item 6. Neither has a cause, and the first action is the same for
both: read what the instruments already print on a real build before designing
anything. The two entries are not restated here, so that a figure that moves
moves in one place; item 6 is the record.

### 9. Establish whether a remote builder already works

The cheapest and most valuable measurement in `0.8`, and it may be a measurement
rather than work. Nix distributes ordinary derivations to remote builders and
substitutes them through a binary cache; every task here is an ordinary
derivation; so the capability is either already present or blocked by something
specific. First action: run one real build with a `builders` line naming a second
machine and read whether the tasks are scheduled there or refused. The failure
mode is specific, and the answer decides whether `0.8`'s
third axis is a feature to build or a claim to verify.

### 10. Make an install pass reuse the build pass, then cut the re-check

A ninja-route package whose install phase runs the driver a second time
(`ninja install` over `all` with every output materialized) should find every
task it emitted in the build pass already realised. On qtbase 6.11.2 it does
not: the second pass emits a different derivation for every edge and rebuilds
the package. Read from one edge (the Xml precompiled header), three fields
differ between the passes:

- `NIX_NINJA_ALIASES` appears, because the build-dir walk reads the soname
  links the first pass PLACED as configure-time aliases (`read_build_dir`
  checks produced nodes for uploads only, not for aliases).
- `NIX_NINJA_INPUTS` grows from 510 to 852 entries, mostly headers under
  `include/QtCore/` uploaded from the first pass's placed copies where the
  first pass bound them through the producing edges' directories.
- `NIX_NINJA_MAKE_DIRS` gains the versioned private include dirs.

Two more fields followed on the real package: an output placed over a file
configure left (a 0-byte `qt6core_metatypes.json` that syncqt's
`-binaryDir` directory upload carries), and files written into the tree
between phases.

Where it stands: met, by a qtbase 6.11.2 round on `fb8c2d7` (driver only,
priced free on the corpus's five shapes). `5de3682` onward record what
configure left, journal what placement wrote, and make a later pass set that
aside, put back configure's version of a path placement replaced, and answer
the build-dir walk, include dirs and directory listings from configure's
record; `a92cdad` onward make a later pass inside a build reuse the task
derivation each edge recorded and derive unrecorded edges, edges whose
recorded inputs changed (`87d6c6b`), and consumers of a replaced edge's
outputs (`20cde62`, the meson-python reentrant leaf: the compile re-derived
while the link reused its recorded drv).
Every later pass prints how many tasks it reused, derived fresh, fell back on
(a recorded task gone from the store) and counted stale (a hook changed what
an edge read), so a round can stop on the last two. The placeholder residue
that used to re-run the whole build is refused at placement; a repair of its
pieces in place was tried and withdrawn when real compiler output placed
files naming neither path. In the round, the build pass built its 5
configure probes and no task, and the install pass reused all 2150 of its
tasks with none derived fresh, fallen back on or stale. Not covered: a file
written between phases that a command names directly, and a pass that
places only its targets can hide a hook's edit to a file it journals.

After it, in order of measured saving, each measured before it is designed:

- Driver CPU during emission (about one core): a flat profile of the second
  pass puts 28% in lossy UTF-8 path conversion and 7% in
  `discover_c_includes`; the call graph that names the callers is owed.
- Input narrowing to what a compile reads. Measured on one qtwebengine
  round: a heavy compile carries up to 32,677 inputs and its own depfile
  lists a few hundred of them, and in end-of-run placement the daemon's cost
  per build rose with the input count (inputs up 5.1 times from one wave to
  the next, cost up 4.5 times). Two gates were run against that round's own
  derivations. The driver's include scan covered every file the compiler
  read in 1,494 of 1,494 compiles (a random 1,500 of the round's 14,491
  built tasks, 6 of them not compiles). Compiling with only what the scan
  reaches gave byte-identical objects in all 47 compiles measured, 8 chosen
  for carrying over 5,000 inputs and 39 drawn at random; those 8 kept a
  median of about one input in 24. Narrowing headers alone, keeping every
  other input, was identical in 8 more heavy compiles and kept 25 to 57
  percent of their inputs. One
  hazard the gates found: a header missing from a task can compile silently
  against a copy elsewhere on the include path (a store abseil), so a scan
  miss would not always fail loudly. It re-keys every banked compile, so it
  is decided at a boundary. Header narrowing on the local discovery route is
  implemented behind `NIX_NINJA_NARROW_COMPILE_INPUTS` (0.3.150), off by
  default; turning it on is that boundary decision. Measured on one package
  (kcoreaddons, 0.3.151), 57 of 60 compiles narrow with identical output; a
  large tree is unmeasured. The static route and unread non-header inputs
  remain.
- Materialization into the build tree: its share of a re-check, and whether
  placement can be lazy or use hard links (`copy_not_link` names what must
  stay a copy; hard links across the store are EXDEV).
- The driver's serial work and a persistent per-edge derivation cache: in
  the qtbase build pass, resolution is 6.5 s and derivation adds 36 s of
  thread time against 456 s of daemon realise, so the cache is a small win.
- A width the consumer can change while a driver runs. n2's `Runner` reads
  `parallelism` on every scheduling tick. The task binary's fileset keeps
  only n2's manifest, `src/lib.rs` and benches, so a knob in n2's `Runner`
  no longer moves the task binary, unless it touches `lib.rs`. n2 has no
  jobserver client. Measure first whether the daemon's
  `max-jobs` on the inner connection also binds.

### 11. Cache discovery outputs across retries (qtwebengine priority)

LANDED: a fingerprint-keyed discovery cache in `NIX_NINJA_DISCOVERY_CACHE_DIR`.
Passing the directory from a retry loop is the consumer's side. Record:
[the roadmap record](history/roadmap-record.md#11-cache-discovery-outputs-across-retries-qtwebengine-priority).

### 12. Serialize link-phase tasks (qtwebengine priority)

LANDED: a link is admitted by the bytes it links, and a link-time optimized
one runs alone (`task_admission_weight`). Record:
[the roadmap record](history/roadmap-record.md#12-serialize-link-phase-tasks-qtwebengine-priority).

### 13. Make a signal-9 retry resume instead of restart (qtwebengine priority)

LANDED: a retry after a kill reuses the killed attempt's recorded derivations
through the same directory as item 11. Record:
[the roadmap record](history/roadmap-record.md#13-make-a-signal-9-retry-resume-instead-of-restart-qtwebengine-priority).

### 14. Build-phase progress heartbeat for consumer spin detection

LANDED: `nix-ninja: progress completed=C total=T active=A idle_for_s=S` on
stderr. Record:
[the roadmap record](history/roadmap-record.md#14-build-phase-progress-heartbeat-for-consumer-spin-detection).

### 15. Admit under the cgroup ceiling and name the kills (qtwebengine priority)

LANDED, for a driver that runs outside a derivation: admission and the heap
default honor `NIX_NINJA_MEMORY_CGROUP`, and failures name the kills. Record:
[the roadmap record](history/roadmap-record.md#15-admit-under-the-cgroup-ceiling-and-name-the-kills-qtwebengine-priority).

Inside a derivation it does nothing. The sandbox has no `/sys/fs/cgroup`, so
the driver warns once and goes by the host's free memory, which says nothing
about a limit set on the builds. A build with such a limit sets its job count,
`NIX_NINJA_HEAP_LIMIT_MIB` and `NIX_NINJA_PLACEMENT_WIDTH` by hand. The unit tests use a
directory of made-up counters; no drive under a real limit has been recorded.

### 16. Enable a NixOS host from this flake

`0.6` asks that a stranger can adopt the project from the repository alone, and
the host's configuration is the first thing they meet: a daemon with five
experimental features, `builder-rpc-v0` among its system features, and a Nix
that has the protocol. The first action is a NixOS module that sets them, used
by the VM tests themselves so that what they prove is what an adopter gets, and
a page on the three package builders.

After that, two parts, each when someone needs it: the stable-builder mapping
(an `extra-sandbox-paths` entry for each of the two binaries, as in
[the design notes](design.md)) as an
option of the same module, and a Home Manager or nix-darwin form.

### 17. Run the slow verification on a schedule

`example-nix` is the largest graph in the repository and no check builds it.
It is too slow for a pull request, and a hand run at each release finds a
break weeks late. It runs weekly in CI and on request, with the resume and
substitution harnesses of item 7 beside it, because those two print a verdict
as well as a number. A red run is read before the next release and does not
block a push.

The gates in `gates/` that need Nix are the next to join it, by the groups
of item 1: first those that need no fixture beyond their own file.

### 18. Split `task.rs`

`crates/nix-ninja/src/task.rs` is about 25,000 lines. It holds how an edge
becomes a derivation, most of the readers for one tool or another, the governor
that admits work, and placement. The readers for Qt, GObject, Rust, Sass,
TypeScript and a few more already have modules of their own under `task/`. The rest follows one group at a time,
as moves with no edit in them: each is priced, and each must emit the same
bytes for every shape. It waits on item 1, since a move is only safe where
something fails when it goes wrong. `gates/duplicate-predicate-sweep.sh` says
which questions the tree answers in two places.

## What could stop this

Every milestone above assumes the project keeps moving. These are the ways it
might not, named so that a stall is visible as one rather than as slow progress.

- **The dependency is experimental and moves under the project.** `0.4` exists
  precisely because an edit anywhere can re-key everything; the same is true of a
  Nix change the project does not control. This is not hypothetical: `docs/todo.md`
  records a nixpkgs boost/context patch that blocked all six NixOS VM checks from
  2026-08-29 until the nixpkgs pin moved in October, at which point they passed
  again without a change here. A single upstream decision cost six weeks of green
  checks and could as easily have cost a milestone's worth of work. The only
  hedge is tracking master closely and reading the failure as its own class
  rather than as a defect here, which the entry does.
- **The bus factor is one.** There is one developer and one consumer
  distribution. `0.9` names adoption by someone else as the mitigation, which is
  also its exit criterion, so this risk and that milestone are the same problem
  seen from two directions.
- **The verification apparatus is private.** The 307-row class table and the
  20 of the gate corpus's 123 scripts live outside this repository. `0.5` and
  work item 1 exist to publish them, and until they land, a claim that rests
  on them is checkable only by its author.
- **The scale claim is a projection.** `0.8`'s two slopes are measured at small n
  and extrapolated to 30,000 translation units. A linear fit over a small range is
  the classic way to be wrong, and the failure would appear first as a build that
  is merely slow rather than broken, which is the hardest kind to notice.
- **The comparison may lose.** `0.7` says so in advance. If total wall clock is
  worse than plain ninja, the honest response is to publish it and re-aim the
  claim at substitution and resumability, not to stop measuring.

## How a milestone ships

1. The work lands on `main` and the class it closes gains a gate that FAILS on
   the revision before the fix.
2. The gate joins the corpus on the configuration it can reach, and its
   registration names its verdict text.
3. The corpus passes on both configurations with the machine to itself.
4. A row is added to `CHANGELOG.md` pinning the commit and naming the gate.
5. The version moves only when its criterion is met, and never on its own while
   a re-key would land on a running build.
6. A milestone's declaration is tagged (`v0.4.0` for `0.3` met), as
   [the release policy](RELEASE_POLICY.md) says, and the row for that
   milestone in [the table at the top](#milestones-at-a-glance) gains the
   version and the date.

## Changing this file

A change to a milestone's criteria is a change to what "done" means. Make it in
one commit, with the evidence that justifies it, and say in the criterion's own
text when it was added and why, as `0.3`'s third criterion does. A decision
taken moves out of [Open decisions](#open-decisions) into the section it
governs. A finished work item keeps its number here as a short entry, and its
section moves to [the roadmap record](history/roadmap-record.md), so that a
number cited elsewhere still resolves.

The numbers in this file that describe the tree (commits past the fork point,
the work items, the open classes, the class table, the flake checks, the
corpus split) are derived and compared by `roadmap-numbers.sh`, a private gate
that `land-ready.sh` runs before anything lands; it reads this file and
`docs/*.md`, not `docs/history/`. Any other number carries the date it was
read.

## How this file is organized

The milestones run from whether the driver is right (`0.1` to `0.5`) to whether
anyone else can use it (`0.6` to `0.9`). From `0.3` on, each states a claim,
its exit criteria as a numbered list, and the gate that decides them; `0.1`
and `0.2` are upstream's and keep upstream's prose criteria. The table at the top
summarizes their state with a date; the open list, the decisions and the work
items follow, then the risks and the shipping rule.

It carries no dates promised for anything, no effort estimates in time, and no
milestone marked met that a gate cannot show is met. The finished work and the
closed classes live in [the roadmap record](history/roadmap-record.md), so this
file describes what is open.
