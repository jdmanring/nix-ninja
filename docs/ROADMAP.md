# Roadmap

The path from a driver that builds one project correctly to the best resumable
build system in the world. Nine milestones. `0.1` through `0.5` ask whether the
driver is right, `0.6` whether a stranger can run it, `0.7` whether it is worth
choosing, `0.8` whether it holds at scale and across machines, and `0.9` whether
anything depends on it. Each has an exit criterion, the work that satisfies it,
and the instrument that says whether it is met. No dates: a milestone ships when
its criterion is met and the named gate says so on a clean tree.

`0.1` and `0.2` are upstream's; they came with the project and both are
complete. From `0.3` on, the numbering is this project's own, and is written
here rather than proposed: it records how the work since has been organized, not
a plan awaiting ratification.

The tree is at **0.3.166** (`Cargo.toml`, and the newest row of
[the changelog](../CHANGELOG.md); `changelog-versions.sh` holds the manifest and
the row equal, and `status-contract.sh` the status page and the manifest). The first two
numbers name the milestone the work is currently toward, and they advance when
the milestone before is met and a gate says so, never because time passed. So
`0.3` means `0.1` and `0.2` are met and `0.3` is in progress rather than
finished, which is why its open classes are listed below. The third number
counts verified deliverables inside the milestone, so 166 says how much of `0.3`
is done and never that it is complete. A reader should not take any part of the
number as a claim that the milestone it names is finished.

The state of the tree today, class by class, is a table of 248 rows. It remains
in the private development repository, and the gate inventory beyond the published 103 is still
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
- [The order of work](#the-order-of-work), which items come next and why
- [The next concrete work, item by item](#the-next-concrete-work-item-by-item),
  15 items with a first action each
- [What could stop this](#what-could-stop-this), the risks
- [How a milestone ships](#how-a-milestone-ships)

## Where this file comes from

The project began when `pdtpartners/nix-ninja` stopped. Work continued here:
the tree is more than 1400 commits past the last upstream commit of May 2026,
and the milestone numbering above two is new. `docs/todo.md` records the state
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
here in September, after upstream stopped.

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
  trees no edge declares. Seven walls, each found by the next step failing.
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
248-row class ledger is still private. [`STATUS.md`](STATUS.md) states that
boundary for a public reader instead of restating the classes: it shows what a
clone can check and says the class-by-class evidence is not here. Publishing the
corpus, and turning private witnesses into public arms, remains work item 1 of
milestone 0.5.
The trap that recurs is still worth stating: a reader emitting an absolute
spelling is dropped in silence by the wiring filters, so a fix can look active
and change nothing.

EXIT CRITERION: the corpus passes on both configurations, and every class
carries a gate arm, a named reason it cannot, or a witness on a real package.
THE THIRD FORM IS NOT THE FIRST, and the rows in it are the conversion work
still owed: a package witness is evidence about the package, while an arm is
evidence about the revision before the fix, which is what survives the next
change.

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

EXIT CRITERION: a rebuild or rename of either binary costs the banked outputs
nothing while its generation is unchanged, and a change that alters what a task
WRITES moves the generation and pays once, deliberately.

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
include, dynamic deps, a run script, the C++20 Fortran-module example, CMake
collect, CMake install, a CMake try_compile with a named target (configured
in the build and in a cached configure), Fortran/C interface detection and
meson install. `example-nix` has no VM test (below). Some closed
classes also carry a unit test here, and those are the ones that survive a
refactor; a class whose only instrument is a corpus gate is listed in `0.3` and
is what work item 1 is about. This sentence previously claimed every
unit-testable class had a test here, a universal form the count in `0.3` does
not support.

The counts, measured on a clean tree rather than stated: 25 checks, of which 16
are VM tests, and 1156 Rust tests across the workspace, all passing. A reader who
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

EXIT CRITERION: `nix flake check` passes on a clean clone, and the wider corpus
is either in the repository or each unported class carries a dated reason it is
not.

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

The route is the 15 items below, which is where each one's first action lives.
What belongs here is the criterion they add up to.

EXIT CRITERION: a clone of this repository, with nothing installed but an
experimental Nix, runs `nix flake check` green and runs the wider corpus green,
and every closed class carries a gate arm rather than a package witness. Two
things are deliberately outside it, each named with what blocks it rather than
left to be assumed: multi-arch is blocked on hardware (item 5), and a second
backend on whether the Nix data structures can come from `snix` at all, which is
an open question, not scheduled work.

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

One axis has a harness and one subject's numbers; the other three have
neither. `bench/records/README.md` still says of the older end-to-end record
set: "no comparison against plain ninja, which is the comparison a performance
claim actually wants. Anyone quoting a speedup from this file is quoting
something that was not measured."

The first axis, an incremental edit, is measured by
`bench/compare-incremental.sh` on zlib 1.3.2 with `adler32.c` edited. Plain
ninja in a persistent build directory ran 4 commands and compiled 1 object in
0.10 s. The driver on configuration B, through `mkRecursivePackage`, built 20
task derivations in 9.1 s: 1 compile, the link, the soname link step, and 17
CMake `try_compile` probes, because that route runs configure again in a new
derivation and CMake names its probe directories at random. Both rebuild one
translation unit, so the mechanism's claim holds, and on wall clock the driver
loses by about ninety times on this edit. The consumer's route sends the
probes to real ninja instead (its ninja shim), so the 17 are this route's cost
rather than every user's. Two runs, on different driver revisions, gave the
same counts. It is one small subject on one machine, so it is a first reading
of the axis, not the recorded number the exit criterion asks for.

Four claims, each measured on its own axis, each against a named baseline,
because one number cannot answer "is it better".

- **A source edit rebuilds one translation unit.** Against plain ninja on the
  same tree, same machine. This is the mechanism's central claim: one edge
  changed, one task re-keyed, the rest substituted from the Nix store. It is also
  the one most likely to hold, since the granularity is per edge by construction.
- **A killed build resumes without redoing completed work.** Against a restart
  from zero. Already true per translation unit, because a completed task is a
  valid store path, but never measured as a number, and the two desktop editions
  are currently refused before their first iteration by the consumer's own
  resumability gate rather than resumed.
- **A compiled object substitutes across machines and users.** Through an
  ordinary Nix binary cache, with no remote-execution protocol to implement.
  This is the capability that is genuinely hard to match without reimplementing
  `REAPI`, and the most distinctive thing here if it holds.
- **Total wall clock from scratch.** Against plain ninja, `distcc` and `ccache`.
  The bench README names this as the comparison a performance claim wants. It is
  also the axis most likely to lose, because a derivation per translation unit
  adds driver and store overhead that a plain `ninja` does not pay.

EXIT CRITERION: each of the four axes carries a recorded number against its
named baseline, produced by a harness in this repository, with the machine,
the package and the store state recorded beside it. Axes that lose are published
as losses. THE THIRD FORM IS NOT THE FIRST, as in `0.3`: a number from a machine
nobody else has is evidence about that machine, and the harness is what makes it
evidence about the project.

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
  the driver could batch or memoise.
- **Retained memory.** The driver holds a little more per task than it releases,
  linearly, and nothing bounds it because it runs outside the build cgroup.
- **The daemon's serialization point.** Realise latency under a round is
  libstore's single state mutex, which no amount of local parallelism removes.
- Realise latency under a round is the daemon's single SQLite state mutex, which
  is a serialization point no amount of local parallelism removes.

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
  and is not this project's to remove, so the question is whether the driver can
  keep the daemon's work queue full enough that the mutex is not the constraint.
  That is a measurement before it is a design.
- **A build runs on more than one machine.** Nix already distributes ordinary
  derivations to remote builders and substitutes them through a binary cache,
  and every task here IS an ordinary derivation, so this capability should be
  inherited rather than built. Whether it is, at per-translation-unit
  granularity, is unmeasured. If it works, this is the claim no other
  per-translation-unit builder can make without implementing `REAPI`, and if it
  does not, the reason is a defect worth finding.

EXIT CRITERION: a real distribution builds through the driver with the machine's
own resources never saturated by the driver, and the same build completes across
two machines with objects substituted rather than recompiled. Recorded as
numbers on the same axes `0.7` defines, not as a demonstration.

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

EXIT CRITERION: at least one build system outside ninja, or one distribution
outside the consumer's, depends on this project, and the corpus is public enough
that a third party can run the check that says so.

There is no milestone after this one. A project that is correct, verified,
competitive, scalable, distributed and adopted is finished in the sense that the
next work is maintenance, and `1.0` is the marker for that state.

## What does not work today

Named here because the README sends a reader to this file for the first of
them, and a roadmap that lists only the work done reads as a claim that
nothing is outstanding.

- **`example-nix` builds, and no check runs it.** It builds Nix itself per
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
  builds it; only the development verification runs the binary.
- **One axis of four has been compared to another builder, on one small
  subject.** This is the largest gap on this page and the one a reader is most
  likely to assume away, because the mechanism sounds like it must be faster.
  The one reading, an incremental edit to zlib against plain ninja, has both
  rebuilding one translation unit and the driver losing on wall clock (`0.7`
  gives the numbers). Resume, cross-machine substitution and total wall clock
  are unmeasured. Until they are, the granularity is per translation unit by
  construction, which is a fact about the design, and no measurement here says
  what that is worth.
- **One open class in `0.3`**, which action item 2 below names, and
  **three inherited items** carried with no diagnosis, in item 6.
- **The driver has not been run at 30,000 translation units.** Its largest
  graph so far is qtwebengine's QtWebEngineCore, 23,428 edges, driven
  repeatedly on the consumer's route (the logs are the consumer's and are not
  in this repository). There `dyn` cost 0.64 s of thread time per resolved
  task, against the 0.084 s that smaller builds gave, and one reading of the
  driver's peak resident memory was 8.2 GiB; item 6 carries both. `0.8` states what has to be true
  at 30,000; nothing here has tested that size.
- **Nothing here has ever been built on more than one machine.** The capability
  is expected to come free from Nix, and an expectation is not a measurement.
  Item 9 is one afternoon that settles it.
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
- **Heavy links could exhaust the box.** Final link steps admitted alongside
  compiles with no deterministic isolation, so a bounded round still met
  a cgroup kill. Item 12 serializes them, now landed.

## The order of work

The items below are numbered in the order they were written, which is not the
order to do them. Seven are finished: 3, 4, and 11 to 15. Their sections stay
as the record of how each was done and measured. Item 10's goal, an install
pass that reuses the build pass, is met, and its section lists the follow-ons
that measurement opened. The rest, in the order that unblocks the most:

1. **Every boundary is priced and then run.** Driver work reaches the consumer
   only when the consumer moves its pin, and the move re-keys whatever the
   batch re-keys. So changes are batched to a boundary, each is priced by the
   pricers of item 4 before it lands, and the corpus passes on both
   configurations, with the machine to itself, before the consumer is told the
   boundary is ready. This is the standing rhythm the rest happens inside.
2. **Item 2's remaining classes** are not scheduled: both wait on a round
   that fails in their shape. The encoded entry, the one whose next step
   needed no new failure, closed with a `sassc` `@import` reader and a gtk+3
   build with its examples enabled.
3. **Item 1, publishing the corpus.** `0.3` exits on arms rather than package
   witnesses, and `0.5` on a corpus a stranger can run; both are this work. It
   also retires the risk that only the author can check a claim here.
4. **Item 9, a remote builder.** One afternoon, and the second machine it
   needs is the one `0.7`'s cross-machine axis needs too.
5. **Item 7's remaining axes**, resume first, because resuming a killed build
   is the claim the consumer depends on most; then cross-machine substitution,
   on item 9's machine; then total wall clock, last as `0.7` says.
6. **Items 6 and 8, and item 10's follow-ons**, are read from real
   qtwebengine rounds as they happen rather than scheduled: the inherited
   issues, the two measured slopes, and the re-check costs item 10 ranked by
   measured saving. Item 5 waits on hardware.

## The next concrete work, item by item

Each item names the artifact it changes and the first action that makes it
checkable. This is the part a contributor needs and an exit criterion does not
provide: what to open, and how to know the change is right.

### 1. Publish the wider corpus, cheapest group first

The instrument that verifies every closed class is not in this repository. A
triage over the whole corpus, measured rather than asserted, splits 120 gate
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
2. **Gates that are self-contained.** 110 scripts. A copy into the repository,
   plus the one path assumption in the runner, which resolves its own directory
   and then expects the gates beside it.
3. **Gates coupled to a private tree on the executable path.** 8 scripts,
   judged on the code rather than on a comment, since a gate that merely
   mentions a consumer path in a comment is not coupled. Each needs its subject
   turned into a fixture first. Two read a consumer shim by design and report
   NO ANSWER when it is absent, which is correct and stays.

The split is exact and exhaustive over the 120 paths: 2 + 110 + 8 = 120, and no
script falls in two
groups. The work is therefore almost entirely group 2, which is a copy and one
runner assumption, and group 3, which is the real cost.

**Publishing is a copy; running is the cost.** Measured over the same corpus,
101 of the 120 scripts invoke nix (`build`, `eval`, `develop`, `shell`, or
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

6 of the 120 EXECUTE in a clean clone and are counted by the probe that derives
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

101 of 120 development-corpus paths are symlinked to published tools under
`gates/`; the private repository holds 19 scripts of its own and those 101
symlinks. `gates/` carries 103, because `gate-repo-lookup.sh` was written in the
public tree and has no private counterpart, and `emission-price-knob.sh` is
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

### 2. Close the one open class

- **A macro arm.** CLOSED, and it took four axes rather than the one this item
  named. The reader now accepts the delimiter a body is spelled with
  (angle-bracket as well as double-quoted), keeps a single-arm macro when that
  arm is an angle include, resolves an arm against the directories the command
  names even when they sit above the build directory, and reads a define that
  lives in the translation unit's own text rather than only in its includes.
  Each axis was unmasked by the previous one closing, so the first three were
  landed before the package stopped failing: fixing one leaves the next fatal.
  The fixture that hid the third axis is the lesson worth carrying - it built
  two arms because its author reasoned "one arm is the ordinary case", which is
  the shape that passes rather than the shape production has. A control written
  to the passing shape asserts nothing.
- **An alias output read at its store path.** CLOSED as NOT A DRIVER DEFECT.
  All three named packages were driven on configuration B on 2026-11-06 and the
  edge never runs: libdatachannel built 81 of 81, libvpl built, and the alias
  dump was header-only, so the include scanner never made the read the row
  described. editorconfig-core-c compiles and fails on an unrelated install
  defect. A class whose only evidence is an error text, with no package that
  reaches the code, is a hypothesis rather than an open defect, and it is closed
  here rather than carried. Reopening it needs one concrete thing: a failing
  round whose kept build directory shows an edge consuming the alias.
- **An encoded entry that is not an absolute store path.** CLOSED on
  configuration B. Two mechanisms print the same text and the derivation name
  cannot tell them apart, and the raw value that would separate them is in no
  retained log, so the mechanism was read from the source: the failing task is
  gtk+3's `bloatpad` example, whose meson resource target yields a build path
  containing a space, the same shape as an earlier split already fixed, below
  the pin floor and so in every pin the consumer may take. The consumer builds
  gtk+3 with its examples disabled, which masks the edge, so the closing
  reading was a build with them enabled. The first such build reached the edge
  that produces the spaced path and stopped short of the compile that reads it,
  on a `sassc` `@import` the driver did not read. With that reader, gtk+3
  3.24.52 with examples built on B: the theme edge's derivation carries one
  input more than the failing one, the partial it imports, and the store holds
  the object compiled from bloatpad's generated resources and the linked
  example. That reading is
  about B: the consumer's route builds gtk+3 through the compiler drop-in, and
  dropping its examples override is the consumer's decision.
- **A generator that execs a tool by bare name.** CLOSED on configuration B
  for every member found. `a343cbf` carries `gcc-ar`, `gcc-nm` and
  `gcc-ranlib`; `495b77d` carries a name read from an inline `sh -c` string
  (zziplib's `tar`) or from a Python script's `subprocess` list (wayland's
  `doxygen`). Each lands on the PATH of the edge that names it and nowhere
  else, so the emitted PATH of every other task is unchanged; widening it for
  all tasks keeps its measured re-key bill and stays a batching decision.
  Driven on B from the fix, both failing edges ran. Members are found by
  driving real packages, and a new one reopens this class.
- **A generator reading data by its own location.** CLOSED on configuration
  B; the last paragraph below has the reading. The design question is
  ANSWERED, and the answer is in the code already: a symlinked input stays a
  link by design (`copy_not_link` is `!source_path.is_symlink()` first, in
  `derived_file.rs`), so a generator seeing a link where it expects a file is
  the placement rule working as written rather than a defect to route around.
  The precedence for changing that is the same class one step over: Qt's icon
  handling calls `QFileInfo::isSymLink` and treated every `.svg` placed as a
  link as an alias, so the copy rule grew a `.svg` arm rather than the
  generator being declared at fault. What remains is therefore a narrow
  decision with a precedent, not an open question: whether xkeyboard-config's
  keyboard data belongs in that list.

  MEASURED 2026-11-18, and it removes the precedent: the `.svg` arm works
  because that data carries an extension, and this data carries none. Of the
  295 files under `share/xkeyboard-config-2` in xkeyboard-config 2.49, 288 have
  no dot in the filename at all; only the rules XML does (4 `.xml`, 2 `.lst`,
  1 `.dtd`). So an extension arm cannot express this case, and adding one is
  not the change the precedent suggests. The rule's other arms are the shapes
  that could reach it: `header_like`, a `node_modules` component,
  `copy_required`, and `origin_relative_executable`. What is still NOT
  measured is the generator's own read: whether it opens the file by a path it
  resolved itself, or by a name it was handed. That is the reading that decides
  course, and it needs the failing round's build directory rather than the
  package. Until then the class is package-side, and the driver is behaving as
  designed.

  READ 2026-12-06 from the generator's source, and it reverses both readings
  above: `rules/generator/options.py` asks `is_symlink()` of every entry and
  reopens a link under its resolved name, so each placed store link misreads,
  in all five data sections, and the class is driver-side. An offline run of
  the real 2.48 generator found one layout that matches the plain tree byte
  for byte: regular files as copies, the eight upstream aliases as link text.
  Aliases uploaded as content exit 0 with 192 lines of different rules.
  `c9b06d1` places the data that way (0.3.131). The class stays open until
  xkeyboard-config is driven on configuration B and a gate arm carries an
  alias, a regular file in a second section and a file in a `*_vndr`
  subdirectory.

  DRIVEN 2026-12-10 on configuration B, and closed. The drive found two more
  members in 2.47, which has no `rules.generator`:
  `rules/compat/map-variants.py` reads `symbols/` from its own location
  (`2357c11`), and `rules/generate-options-symbols.py` reads every section
  and `rules/*.part` under `--xkb-config-root`, reopening links by their
  resolved name (`97985a6`, which also moves the copy decision into the
  driver as `NIX_NINJA_COPY_INPUTS`); 2.49 opens two compat lists 2.48 did
  not (`b4abd73`). With all three, 2.47 builds and its 293 installed data files
  equal the plain nixpkgs build's, and 2.49's generated `base` and `evdev`
  rules equal the unrestricted generator's byte for byte. Arms 37 and 38 of
  `reader-wiring-drv-repro.sh` carry the alias as link text, a second section
  and a `*_vndr` file on both tools that reopen links.

- **A command that renames the output inside its own path.** CLOSED on
  configuration B (0.3.143). zziplib 0.13.80 makes `zzipmmapped.pc` with
  `sed -e 's/zziplib/zzipmmapped/' zziplib.pc`, which also renames the
  output inside its `prefix=` line, so the whole-path restore left the
  placeholder's hash behind and placement refused the file. The restore now
  swaps each placeholder's whole 32-character hash after the whole paths; a
  repair by path fragments was withdrawn once, after it matched compiler
  output by chance, and a whole hash is not a fragment. zziplib now ships the
  same `prefix` plain nixpkgs does: the real hash with the renamed tail, a
  store path that does not exist, which is upstream's defect and not this
  driver's.
- **Undeclared writes that a later edge reads, silently.** CLOSED on
  configuration B for every member found (0.3.144). wayland 1.25.0's
  `xml-Client-doc` edge declares two outputs while doxygen writes every
  per-struct XML file beside them, and the next edge's `xsltproc` reads those
  through `document()`; the package built and its Client and Server API
  appendices came out as headers alone. zziplib 0.13.80's man page edge makes
  `man3` and declares only the `manpages.tar` it archives it into, and its
  install step failed. Both directories are now declared tree outputs that
  ride the declared files. Earlier members of this family (shaderc,
  compiler-rt) failed loudly; wayland's passed, which is why a member is
  closed by comparing the package with plain nixpkgs, not by its build
  succeeding. The reader for each member is a shape, so the next undeclared
  writer is found the same way, one package at a time.
- **A tree output loses its dotfiles.** FIXED in 0.3.161 (`43373c9`).
  wayland's `-doc` lacked `book/.nojekyll`: the task binary's tree copy
  skipped every name that starts with a dot, though it was written to skip
  tools' state DIRECTORIES (`.syncqt_staging` excepted). Only dot
  directories are skipped now; on configuration B wayland's `-doc` carries
  the file, 1 dot file in 86 files as plain nixpkgs has. The change alters
  what a task writes, so the task ABI moves with the pin that takes it.

Not a fifth class: the preprocessor fallback is now skipped when the TU is a
declared-but-unwritten generated file (the confirming `gcc -M` would die on
the absent TU itself, so the scan answer is kept without the spawn). That is
a refinement of the fallback's polarity, not a new failure shape: the static
scan still excludes Built inputs by design and the dynamic arm still covers
the TU at build time, so the class count above stands.

### 3. Narrow the configure derivation's source

LANDED. The configure cache was built and did not pay because `src` was an input, so any source edit rebuilt it.
The fix introduces a content-addressed `*-configure-src` derivation (`modules/flake/pkgs/mkMesonPackage/default.nix`) that stubs non-build file contents as empty mode-preserving files while preserving build system files (`meson.build`, `meson_options.txt`, `CMakeLists.txt`, `configure.ac`, `Makefile.am`, `*.cmake`, `*.in`) verbatim, so source edits leave `meson setup` cached. A file `meson setup` reads that the stub tree empties (a version read with `fs.read`) would leave the cached configuration stale, so the configure derivation records a checksum of every source file meson lists as a build-system file and the ninja derivation refuses to build when one differs.
Priced FREE by `emission-price.sh d7357cd`, verified by `run-all.sh`, and recorded in `CHANGELOG.md` (`dc3ec7c`).

### 4. The cost-of-a-change instruments

LANDED as instruments. The pricers are in the repository:
`gates/emission-price.sh` (configuration A, with the fileset question),
`gates/emission-price-b.sh` (configuration B, the consumer's route),
`gates/emission-price-knob.sh` (a task-binary move under the stable-builder
knob), `gates/emission-price-outer-write.sh` (an output declared inside the
outer output) and `gates/forwarded-env-price.sh` (a newly forwarded
variable). The first four run their controls before they print a price; the
last reports what the variable adds to the emitted bytes and input paths
against an emission with it unset, and asserts nothing.

What remains is their blind spots, each a shape no priced fixture carries.
The five pricers' fixtures run `gcc`, `printf`, and a `printf` generator
under `sh -c`, so no price reaches an edge whose command a reader triggers on:
swig, msgfmt, gir, nasm, flatc and sassc among them. For a reader change the
pricers say only that the shapes they carry did not move. What it adds to its
own edges is read from a gate that drives it, where one exists; a reader with
none has what it adds ungated. The other blind spot is a tool the host
resolves outside the store. The last one
found was the merge:
every shape was emitted without building, so a change to how discovery's
findings are merged read identical while it re-keyed real compiles, until
configuration B gained a shape it drives for real. A blind spot is closed by
a fixture of the shape that production has, with a control that reads
identical on the revision before.

### 5. Multi-arch

Blocked on hardware, not on code. The emitted platform comes from the host, so
the aarch64 path can be exercised without an aarch64 machine, but the VM tests
would need a builder. Do not add a second system to the flake until the checks
are per-system or a builder exists.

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

Axis 1 has its harness, `bench/compare-incremental.sh`, and one subject's
reading (`0.7`). Its next step is subjects beyond zlib, and a record kept in
the repository beside the machine and store state. Axes 2 to 4 have no
instrument yet. What follows was written before any of it existed, and is
still the order. The first action was
not a build change but a harness: take a real project, build it identically
under plain ninja and under the driver, on the same machine with the same store
state recorded beside each, and record both. `bench/e2e.sh` already produces the
driver's half of such a record and says in its own comments what it does not
establish; what is missing is the baseline beside it and a way to say which of
the two the numbers came from.

Do the four in this order, each measured before the next is started, because the
result of one may change what the next should claim:

1. Incremental edit, against plain ninja. A one-line change to one source file,
   both builders, wall clock and the count of translation units actually
   rebuilt. The mechanism predicts one; the measurement is whether the driver
   adds overhead that eats it.
2. Resume after interruption. Kill a build partway, restart it, and count work
   redone rather than resumed. Needs a way to distinguish the two in a log.
3. Cross-machine substitution. Build on one machine, realise the same derivation
   on another through a binary cache, and assert the object is the one the first
   machine produced rather than a rebuild.
4. Total wall clock from scratch. Last, because it is the axis most likely to
   lose and the numbers on the other three should exist before this one is run.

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
mode is specific and worth one afternoon, and the answer decides whether `0.8`'s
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

LANDED. Each retry of the outer qtwebengine derivation re-walked every
compile edge in `discover_c_includes`, with `dyn_discover` the dominant term
in the resolve breakdown. The resolve memo is off inside a build by design
and the NAR stamps die with the failed derivation, so every retry started
cold.

The fix is a fingerprint-keyed disk cache of the `Discovered` set per edge
(`crates/nix-ninja/src/discovery_cache.rs`, same `Fingerprint` family as
`resolve_cache.rs`: dir mtime, count, size sum, max mtime), in an explicit
directory (`NIX_NINJA_DISCOVERY_CACHE_DIR`) outside the walked build dir
and outside the source tree, passed by the retry loop. Entries carry the
driver stamp with whole-line equality, and a stale entry that adds or drops
an input fails loudly through the discovery-cache gate
(`discovery-cache-added-input.sh`: a hit emits the run-one derivation byte
for byte, an added input re-keys, and the re-keyed run equals the
cache-deleted run). Priced FREE by `emission-price.sh` (task `drvPath`
unmoved, five shapes identical), price recorded in
`local/pending/next-rekey-batch.md`. Passing the directory from the retry
loop is consumer-side work.

### 12. Serialize link-phase tasks (qtwebengine priority)

LANDED. Heavy final links admitted alongside compiles and exhausted the box
under a bounded floor. Admission already took the global weighted permit and
then the edge's ninja pool permit in global-then-pool order, which cannot
deadlock, but nothing isolated links deterministically.

The fix is an `is_link_task` predicate from the existing
`link_shaped_outputs` / `command_is_compile` /
`wants_dependency_discovery` family, with the ambiguous cases pinned
(krb5 `.so` compiles, meson `.so.p` objects, `.ol` / `.os`), giving link
tasks exclusive global admission weight in the same order.
Scheduling only, so emission-free by construction and proved by
`emission-price.sh` (task `drvPath` unmoved, five shapes identical).
Unit tests pin the predicate against `Readings` including every ambiguous
case plus the no-outputs and no-`.so`-output halves; the negative control
is the predicate reverted, which overlaps. Consumer wiring (governor
bounds, retry-loop classification, the fixed driver rev) stays
consumer-side. A parked exclusive waiter additionally latches light waiters
behind it, so a small-task stream cannot starve the link past the bail;
what the latch orders, the holder lines in item 15 name.

### 13. Make a signal-9 retry resume instead of restart (qtwebengine priority)

LANDED. A cgroup kill of the outer derivation discarded the resolve and the
realised task outputs with it, so the retry paid the full discovery walk
and rebuilt what the killed attempt already banked. Items 11 and 12 are
the two halves that make a retry cheap: the discovery map replays from
cache and heavy links stop killing the box. The third half is the
later-pass reuse record (`emitted.v1`, `files.v1`, `inputs.v1`) extended
across retries through the same explicit directory as item 11: each pass
journals every edge it derives there and merges on a clean exit, and a
first pass with no local record loads the killed attempt's exactly like
an earlier pass's, so reuse, fallback and the exit stale check answer
about the attempt before. The measurement that drove it: qtwebengine
iters 1-4 each carried exactly one signal-9 kill, and each retry re-paid
~15 min of resolve plus ~25-32 GB of re-emitted derivation JSON.

### 14. Build-phase progress heartbeat for consumer spin detection

LANDED. A zero-completion spin (inner driver burning CPU with no finished
builds and a frozen client log) was invisible to the consumer's retry loop,
whose stall watch read driver CPU as progress. The fix is two process-global
atomics (`COMPLETED_BUILDS`, `LAST_COMPLETED_MS`) beside the existing
resolve-phase counters in `crates/nix-ninja/src/task.rs`, recorded on
`Runner::wait`'s success path and emitted on stderr as
`nix-ninja: progress completed=C total=T active=A idle_for_s=S` on the 1st
and every 50th completion, plus unconditionally on the 300 s `recv_timeout`
tick so a zero-completion spin prints with growing `idle_for_s`. Stderr-only
by the `report_progress` precedent (a knob would be inert inside the
sandbox); emission-free by construction and proved by `emission-price.sh
d7357cd` (task `drvPath` unmoved, five shapes identical). Unit tests pin
`progress_line` formatting and counter advancement; `logging-contract-repro.sh`
confirms the stderr prefix and untouched stdout contract.

### 15. Admit under the cgroup ceiling and name the kills (qtwebengine priority)

LANDED. The admission governor and the heap default read host meminfo while
the killer enforces the sandbox cgroup ceiling, so a cgrouped round admitted
past its limit and failures never named the kills. `NIX_NINJA_MEMORY_CGROUP`
carries the cgroup path; admission and the heap default take the min with its
ceiling, and FAILED, permit-bail and stall lines name the `oom_kill` rise
while an edge is in flight. A permit wait with zero drain re-announces every
minute as a heartbeat and bails after thirty minutes naming held, budget,
weight, the waiting edge, and the five longest-held holder edges with their
weights and ages; the drain clock resets on a released permit and, for a
local edge, on the cumulative CPU of the edge's child processes read as a
subtree. A finished build does not reset it: the completions counter moves
on the scheduler thread the waiter itself parks, so that read was dead and
was removed in `9edebbb`. Unset keeps host-only behavior. Scheduling and
stderr only, so emission-free by construction and proved by
`emission-price.sh df404f1` (task `drvPath` `sgx22gc5` unmoved, five shapes
identical). Unit tests pin the ceiling readers, the min, the bail and the
drain reset; `logging-contract-repro.sh` holds the stderr contract.

## What could stop this

Every milestone above assumes the project keeps moving. These are the ways it
might not, named so that a stall is visible as one rather than as slow progress.
None is hypothetical: the first three are why upstream is dormant.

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
- **The verification apparatus is private.** The 248-row class table and the
  19 of the gate corpus's 120 scripts live outside this repository. `0.5` and
  work item 1 exist to publish them, and until they land, every claim here is
  checkable only by its
  author, which is the property that made upstream's work hard to continue.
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
