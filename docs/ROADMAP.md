# Roadmap

This page lists the open work in the order in which it is done, and what each
version needs before it is released. There are no dates: a milestone is met when
the check named for it passes.

The last release is `0.5.0`, which declared `0.5` (Verification) met on
2027-01-02. The milestone in progress is `0.6` (Adoption), and
[its section](#06-adoption) is the list of what it waits for.
`0.7` and later are defined here, and none of their work begins before
`0.6.0` ships.

The words with one fixed meaning (task, driver, configuration A, B and C, the
consumer, re-key, gate) are defined in [the design notes](design.md#terms).
What is supported today is on [the status page](STATUS.md), and what each
version changed is in [the changelog](../CHANGELOG.md).

## Milestones at a glance

A version number is a claim about what was delivered: no number names a
milestone until that milestone is met. `0.1`, `0.2`, `0.3`, `0.4` and `0.5` are
met, so the tree carries `0.5.0`; every delivery since is `0.5.0-dev.N`, and the
commit that meets `0.6` takes `0.6.0`. So a high count below means much of
the next milestone is done, not that it is met.
[The release policy](RELEASE_POLICY.md) has the full rule.

| version | the question | how it is decided | state on 2027-01-02 |
|---|---|---|---|
| `0.1` Correctness | does a CMake project build from start to end | the VM tests of `nix flake check` | met |
| `0.2` Performance | are uploads off the critical path, and is configure cached | `bench/e2e.sh` and its records | met |
| `0.3` Real packages | does it build packages it was not written against | the test scripts on configurations A and B, and one build of every package the consumer builds without it | met: no known faults, and every package the consumer routes built and matched |
| `0.4` The cost of a change | does an update of nix-ninja leave finished work alone | the `emission-price` gates | met: both criteria read on both halves at `53b3e67c`, and the eight owed package witnesses taken |
| `0.5` Verification | can a reader of this repository run what catches a regression | `nix flake check` on a clean clone, and each test script published or with a written reason | met: the check passed on a clean clone at `c4fee26a`, and each of the 22 private scripts has a written reason |
| `0.6` Adoption | can a stranger use it from this repository alone | the `0.5` checks, run by someone else | open |
| `0.7` The comparison | is it worth choosing | four measurements, each with a script in `bench/` | open: three small projects measured |
| `0.8` Scale | does it hold for a distribution, on more than one machine | the `0.7` measurements there | open |
| `0.9` The ecosystem | does anyone else depend on it | an adopter outside this project | open |

`0.1` and `0.2` came with the project from
[pdtpartners/nix-ninja](https://github.com/pdtpartners/nix-ninja). The numbering
from `0.3` on is this project's own.

`0.3` was declared met at the revision that had run these three checks:

1. every package that the consumer builds without the driver is built through it
   on configuration B, and its files are compared with those of the same package
   built with ninja;
2. a difference or failure that is the driver's fault is fixed, with a gate, and
   what the fix touches is built again;
3. the test scripts pass on configurations A and B.

The sequence is the rule. `0.3.0` first landed on `0d80f2c3`, which was tagged
before its CI result was read, and CI then failed on a lock file its own version
bump had left behind. `57ed21eb` repaired the lock, and `gates/manifest-lock.sh`
now refuses that disagreement before a tag can be placed. `v0.3.0` was then
placed on `e204b579`, where the `Cargo.toml` says `0.3.0`, the four `Cargo.lock`
entries that inherit it agree, and the pushed-head CI run was green before the
tag went there. So the tag names the release commit, and a release is tagged
that way: the pushed-head result is read first.

`git rev-parse v0.3.0^{commit}` in a clone reads which commit that is, so no
hash is written on this page that a later commit can make wrong; the changelog
row has the detail.

`1.0` is not a further milestone. It is the version for the time when `0.6` to
`0.9` are met and a release has passed without a new kind of fault.

## What does not work today

### Known faults

None is known today. A project that builds with ninja and not, or not in the same
way, with the driver has met one: it is listed here, with what it does and
whether it gives an error, until a release repairs it. What was repaired is in
[the changelog](../CHANGELOG.md).

### Limits

- **It is slower than ninja on every small project measured**, from scratch and
  after an edit. [The comparison](#07-the-comparison) has the numbers.
- **`mkMesonPackage` and `mkCMakePackage` cannot look into a generated file while
  they plan.** Fortran modules, C++20 modules, and lists such as a generated
  `.qrc` that name further inputs need `mkRecursivePackage`.
- **The driver reads a script, it does not run it.** It finds files that a shell or
  Python script names as they are written. One whose name is put together while
  the script runs is missing in the step, which fails and names it. Declare it.
- **A step starts without its old output.** Under ninja a command that adds to
  its output (`>> $out`) leaves a longer file each time it runs. Here the file is
  the one that the first run leaves.
- **A memory limit set on the builds is not seen from inside a build.** The
  sandbox has no `/sys/fs/cgroup`. Set `NIX_NINJA_HEAP_LIMIT_MIB`,
  `NIX_NINJA_PLACEMENT_WIDTH` and the number of jobs by hand.
- **The driver keeps memory for each step and does not give it back.** 0.074 MiB
  a task, linear, on the distribution builds, which projects to about 2.2 GiB at
  30,000 translation units. QtWebEngineCore went past that projection: a live
  heap of 14.82 GiB at about 21,000 tasks, and one reading of its peak resident
  memory at 8.2 GiB near 24,000, which is a different instrument from the live
  heap and does not make a trend with it. What holds the rest is not identified;
  item 6 has the figures and the next action.
- **No build has been spread over two machines, or shared between two.** Nix
  should provide both. Sharing was measured between two stores on one machine
  (item 9).
- **`example-nix` is built once a week and not for a pull request.** It is too
  large.

## The order of work

`0.3` is released, so this list begins with the work that waited for it.

1. **Item 1**, publish the remaining test scripts. Deferred: each one has a
   written reason instead, which the criterion allows.
2. **Item 17**, run more of the slow checks on a schedule.
3. **Item 9**, one build on two machines.
4. **Item 7**, the comparison on large projects, and then what it shows to be
   worth fixing.
5. **Item 18**, split the largest source file.

Items 6, 8 and 10 advance when a large build gives new numbers. Item 5 waits for
a machine.

## Work items

The numbers are fixed, because other documents cite them. Items 2, 3, 4 and 11
to 16 are finished; [the roadmap record](history/roadmap-record.md) has them.

| item | what | first action |
|---|---|---|
| 1 | Publish the test scripts that are still private | make a fixture for one that needs a private tree |
| 5 | Real packages on `aarch64` | build dtc on configuration B there |
| 6 | Three inherited questions without a diagnosis | a heap profile of the header search |
| 7 | The comparison on large projects | qtbase or LLVM against ninja |
| 8 | The driver's time and memory for each step | the same as item 6 |
| 9 | One build on two machines | a real build with a `builders` line |
| 10 | Less work in a second run | a profile of the driver in the second pass |
| 17 | Slow checks on a schedule | add the gates that need Nix |
| 18 | Split `task.rs` | one group of functions, moved without an edit |

### 1. Publish the test scripts

`gates/` has 120 of the scripts that check this project. 22 more are private,
the one that runs them all in turn among them, and so is the table of faults
they belong to. In `local/gates/` a published script is a link and a private one
a real file; one name is both, since the published copy of that pricer requires
the argument its private copy defaults. Some of them are about the consumer or
one machine and stay private. The others need a small project of their own in
place of the private tree they read.

The 22 reasons are written down, one per script, in
[the gates page](../gates/README.md#the-scripts-that-stay-private), which is
what the `0.5` criterion asks for in place of publishing. Publishing the
scripts themselves stays open, and one of them could move as it stands:
`local/gates/realise-at-task-repro.sh` reads nothing outside this tree. The
two that read one private thing need that reference taken out of their text
first.

### 5. Real packages on `aarch64`

CI builds the driver, runs its tests and passes the VM tests on `aarch64`. No
larger package has been built there. It needs a machine that is free for hours.

### 6. Inherited questions

- **Should the driver remember its derivations between runs outside a build?**
  It derives them again each time. Decide first whether that route is worth it:
  a package build does not use it.
- **Where the time of a large build goes.** On qtwebengine, the header search
  took 80 percent of the driver's time for the steps and adding derivations 4.6
  percent. About 5,500 s of the search was outside every timer; there are timers
  for it now, and no large build has been read with them.
- **What the driver keeps in memory.** One cause was found and fixed. What holds
  the rest is not known.

[The record](history/roadmap-record.md#6-open-in-the-inherited-issue-list) has
the measurements, and [the inherited issues](todo.md) the list they come from.

### 10. Less work in a second run

An install phase that runs the driver again uses the derivations of the first
run. On qtbase it used all 2,150. What a second run still costs, most expensive
first:

- the driver's own processor time;
- headers that a compile gets and does not read.
  `NIX_NINJA_NARROW_COMPILE_INPUTS` removes them. The results were the same files
  in every package compared. It is off, because switching it on builds
  everything once more;
- placing finished files in the build directory.

[The record](history/roadmap-record.md#10-what-a-second-pass-still-costs) has the
measurements.

### 17. Slow checks on a schedule

`example-nix`, two of the comparison scripts, and the audit of the locked crates
against the current advisories run every week (`.github/workflows/scheduled.yml`).
The rest of the gates that need Nix can join them.

### 18. Split `task.rs`

`crates/nix-ninja/src/task.rs` has more than 28,000 lines. It holds how a step
becomes a derivation, most of the readers, the job budget and the placement of
results. Some readers already have files of their own in `task/`. The rest
follows, one group at a time, and each move has to leave every derivation as it
was. It all stays in the same crate, since moving code into
`crates/nix-ninja-task` makes everyone build everything again. This comes after
`0.4.0`.

## 0.3 Real packages

The driver builds packages it was not written against. Ninja runs every command
in one shared directory, where it can read anything. A Nix build gives a step
only what it was told to give. So the work is to find what a command reads and
writes without saying so: a script that includes another, a tool that writes a
second file, a link to a library.

It is met when:

1. the test scripts pass on configurations A and B;
2. every fault that was fixed has a gate, a written reason why it cannot have
   one, or a package that shows it;
3. every package that the consumer builds without the driver builds through it
   on configuration B at the revision to be tagged, or the reason is outside the
   driver, such as a build that uses no ninja file;
4. no fault is open in [the list above](#known-faults).

## 0.4 The cost of a change

A new version of nix-ninja does not make everyone compile everything again. The
name of a finished step contains all that went into it, and by default that
includes the two programs of nix-ninja.
[Three variables](design.md#keying-a-task-on-a-generation-rather-than-on-the-builder)
put a number there in their place.

It is met when:

1. an update that does not change what a step writes costs no finished step;
2. an update that does change it moves that number, and is paid for once.

`gates/emission-price-knob.sh BASE_REV [HEAD_REV]` decides both. It emits one
compile at two revisions, three ways each: with the two builder variables
unset, with them set, and with the knob's number changed on one revision, which
is the arm that proves a verdict from this gate can move at all.
`NN_KNOB_DYNAMIC=1` adds a dynamic compile, which is the keys of the dynamic
derivations and therefore the driver half. `NN_KNOB_OUTPUTS=1` additionally
builds a compile and a link to compare the bytes they write; it is unset in
all three readings below. Each half it can exercise ends in one verdict line,
naming it FREE or MOVED under the knob, and a half it cannot exercise says so
rather than passing quietly.

```sh
NN_KNOB_DYNAMIC=1 gates/emission-price-knob.sh <banked> <to be tagged>
```

Five readings were taken, each with the range it covers: the first three on
2027-01-01, and the last two on 2027-01-02 at `53b3e67c`, the revision this
release was written from:

| range | what it printed | which criterion |
|---|---|---|
| `e204b579` to `02cf4352`: the release and the revisions after it | `FREE UNDER THE KNOB` on the dynamic half, and `task half: not exercised` because the task binary did not move | the first, on the driver half only |
| `77a6eda` to `e204b579`: the consumer's pin and the release | `MOVED UNDER THE KNOB` on both halves | the second |
| `2c98a457` to `a5d6de6a`: one version line and four lock entries, and nothing under `crates/` | `FREE UNDER THE KNOB` on both halves, while the same emission without the knob moved | the first, on both halves |
| `e204b579` to `53b3e67c`: 133 commits of documentation, gates, CI and comments | `FREE UNDER THE KNOB` on the driver half, while the same dynamic derivation without the knob moved; `task half: not exercised`, because the task binary did not move | the first, on the driver half |
| `77a6eda` to `53b3e67c`: the consumer's pin and this release | `MOVED UNDER THE KNOB` on both halves | the second |

The range that moved changes what a step writes: `0.2.0-dev.173` gave a QML
compile the modules its imports reach, and `0.2.0-dev.186` gave an install the
directory it names rather than the files it declares. So the second and fifth
readings are criterion 2's case and not a defect. The third and fourth are the
first criterion's own case: nothing in those ranges is code, the emission
without the knob moved and the emission with it did not. Both criteria are
therefore read on both halves, and the last two at the revision this release
was written from.

Before `0.4.0` is tagged:

1. Take both readings at the revision to be tagged, against the consumer's pin,
   and write the four verdict lines here. One of the two ranges has to exercise
   both halves, so a revision that moves the task binary alone will not do.
2. Witness on configuration B every status row whose package witness the
   private table still records as owed, spelled there `witness owed` or
   `Package witness owed`; a row already stating `built on B`, `verified B`
   or `B full` carries its witness.
3. Run the gates on both configurations and read the tally.
4. Have the record above read by someone who did not write it, and fix what
   that reading finds.
5. Read the changelog, move the manifest and the lock entries together, and tag
   the commit that meets the criteria, in that same commit.

The commits between `v0.3.0` and the revision this was written at change
documentation, the gates, CI and comments only, which is what the first reading
above depends on. That is why the question of whether `0.4` is declared at the
same revision as `0.3` was never about the code. It was answered by
carrying `0.4.0` on a fresh commit of its own: the manifest and the four lock
entries that inherit it move together there, which is what the release policy
asks of the commit a tag names.

One verification at `9690c7d3` read all of it before the tag: fmt, clippy and
1,476 workspace tests clean; the corpus green on both configurations, 88 arms on
A and 16 on B with one skipped by design; `nix flake check` green; three
packages built on configuration B beside the `dtc` probe; and every C example
passing except `example-fortran-module`, which fails with the `Operation 46`
limit that DRV mode documents. It is the reduction set and not a package
result; the readiness number stays the consumer's own corpus.

## 0.5 Verification

A change that brings back an old fault is caught by something that a reader of
this repository can run:

```sh
nix flake check
```

It runs the Rust tests, the format and lint checks, and builds the examples in
NixOS virtual machines: 26 checks, of which 16 are virtual machines. Those are
quick with `/dev/kvm` and run under emulation without it, several times slower:
CI's `aarch64` legs have no KVM and take that route. The Nix daemon needs the
experimental features that [the README](../README.md#start) lists. CI runs the
same on every push.

It is met when that passes on a clean clone, and each test script is published or
has a written reason why it is not.

That was read on 2027-01-01. A full clone of `origin/main` at `c4fee26a`, with
no private tree beside it, passed all 26 `x86_64-linux` checks in 5 minutes 47
seconds on a machine with `/dev/kvm`, and `aarch64-linux` was not run. Its
workspace tests reported 1,476 passed and 2 skipped. One check's pass is
conditional: the dependency audit compares the lockfile against the pinned
advisory database under `--ignore yanked`, because a sandbox has no crates.io
index. The reading is at `c4fee26a`, and a later commit that changes only
documentation does not change its pass/fail result. It can still re-key
checks whose fileset carries that documentation, so this is a result transfer,
not a derivation-identity claim. Each
of the 22 private scripts carries a written reason in
[the gates page](../gates/README.md#the-scripts-that-stay-private), which the
criterion allows in place of publishing it.

`0.5.0` was carried on a fresh commit of its own, as `0.4.0` was: the manifest
and the four lock entries that inherit it move together there, and no shipped
file changes. The criterion above is what this milestone claims. Publishing the
22 scripts stays open as work item 1, and items 5, 17 and 18 remain open in that
list: `aarch64` packages, slow checks on a schedule, and splitting `task.rs`
belong to the milestones after this one.

One verification at `b2d88144` read all of it before the tag: fmt, clippy and
1,476 workspace tests clean; the corpus green on both configurations at that
head, 88 arms on A and 16 on B with one skipped by design; `nix flake check`
green; three packages built on configuration B beside the `dtc` probe; and
every C example passing except `example-fortran-module`, which fails with the
`Operation 46` limit DRV mode documents. It is the reduction set and not a
package result; the readiness number stays the consumer's own corpus.

## 0.6 Adoption

Someone who is not part of this project uses nix-ninja from the repository alone,
for a distribution. One distribution is built with it today, by the maintainer.

It is met when, on a stranger's clone, `nix flake check` and the test scripts
pass, and every fixed fault has a gate there.

## 0.7 The comparison

nix-ninja is measured against other ways to resume a build. Each row below has a
script in `bench/`, and its readings are in `bench/records/`. They were taken on
2026-12-22 with three small CMake projects on one machine (24 threads, 8 jobs a
side). The machine had other work, so the counts mean more than the times.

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

How to read it:

- In row 1 ninja keeps its build directory. The driver's package unpacks and
  configures again, as a Nix package does.
- In rows 2 and 4 both sides are packages in a Nix sandbox. A ninja that keeps
  its build directory also resumes after a kill, so row 2 is about builds in a
  sandbox and not about ninja.
- The driver's counts in rows 2 and 4 include links, and ninja's do not. In row 2
  ninja is further along when it is killed.
- CMake gives its probes random names, so a Nix build repeats them every time. On
  zlib they are 17 of the 20 tasks that an edit builds.

Still to be measured: a project with a thousand files or more, `ccache` and
`distcc` in row 4, and a second machine in row 3.

It is met when each of the four has a number against its rival, made by a script
in this repository, with the machine and the package written beside it. A
measurement that nix-ninja loses is published like the others.

## 0.8 Scale

nix-ninja builds a distribution of the size of a desktop, without the driver
being what slows it down, and on more than one machine. Three things stand in the
way today: the driver's time for each step, the memory it keeps (both item 6),
and Nix itself, which answers the questions of one build one at a time.

It is met when a real distribution builds without the driver using up the
machine, and when the same build completes on two machines with finished files
fetched and not compiled again.

## 0.9 The ecosystem

Somebody other than the maintainer depends on nix-ninja: another distribution, or
a build system that does not write ninja files. The checks have to be public
enough that a third party can confirm it.

## What this project is not trying to do

- **It is not a new build system.** It reads the files that CMake, meson and
  others write for ninja.
- **It does not replace ninja.** For a small project, or without Nix, ninja is
  the better tool.
- **It is not a package manager or a distribution.**
- **It does not change Nix.** A defect of Nix is to be fixed in Nix.
- **It has no protocol of its own for building on other machines.** Nix has
  remote builders and binary caches.

## Open decisions

The maintainer takes them.

| decision | what waits for it |
|---|---|
| whether unread headers are removed by default (item 10) | less work in a second run; it builds everything once more |
| whether the consumer's stand-ins for `cc` and `ninja` move into this repository | the private test scripts that read them |
| a public binary cache, and who runs it | `0.9` |
| support for a build system that writes no ninja file, such as cargo or go | `0.9` |
| the oldest Rust version that is supported | a promise in the release policy; today it is the one that `flake.lock` pins |

## Risks

- **Nix's features are experimental and change.** A change there can break this
  project or make everything build again. The project follows Nix's main branch
  closely, to find out early.
- **One developer, one user.** `0.9` is the answer to that.
- **Part of the evidence is private.** Until item 1 is done, a reader cannot
  check every claim.
- **The scale is a projection.** The largest build had 23,428 steps, a
  qtwebengine round on the consumer's route that [the roadmap
  record](history/roadmap-record.md#6-open-in-the-inherited-issue-list) reads.
  What happens at several times that is not known.

## Changing this page

Where the table at the top and the section of a milestone differ, the section
counts. A change to what a milestone needs is a commit of its own, with the
reason. A finished item keeps its number, and its text moves to
[the roadmap record](history/roadmap-record.md). An open fault stays in the
list until its gate passes.
